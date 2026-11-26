//! Opt-in fixture journal export, not a rendering repair or a completeness proof.
//!
//! The library profiler remains global even when our runtime gate is off: it
//! installs power observers (including a wake-triggered task/update), timings,
//! allocations and histograms. This collector adds no task, update or frame demand.
//! PlatformSignal is downstream of native callback admission. Draws are completed
//! work, skips are conditionally suppressed, and views require >=500us self time.
//! Windowless events are context, never evidence for our entity/window or pixels.
//! The public collector exposes finalized entries, not the private offered/pending
//! tail. Even an empty, zero-loss terminal export leaves absence INCONCLUSIVE.

use crate::{RunMode, fixtures::ReadyCompletion};
use gpui_kit::profiler::journal::{
    DrainedEntries, ForegroundEvent, ForegroundJournal, ForegroundJournalCollector,
    ForegroundJournalEntry, FrameSkipReason, FrameStateChange, IntervalBoundary,
};
use gpui_kit::profiler::{FrameTiming, PresentTiming};
use gpui_kit::{BackgroundExecutor, EntityId, FrameRequestSource, WindowId};
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    time::Instant,
};

const PREFIX: &str = "weather-gpui-journal ";
const MAX_RECORDS: usize = 512;
const MAX_BYTES: usize = 256 * 1024; // Includes start/end markers, prefixes and newlines.
const END_RESERVE: usize = 4096;
const MAX_STRING_BYTES: usize = 96; // UTF-8 input bytes, before bounded JSON escaping.

/// The closure is not evaluated in Production or when the existing trace policy
/// is off. In particular those paths do not acquire a journal, ID or clock.
pub(crate) fn capture_if_enabled<T>(
    mode: &RunMode,
    trace: bool,
    capture: impl FnOnce() -> T,
) -> Option<T> {
    (matches!(mode, RunMode::Fixture(_)) && trace).then(capture)
}

#[derive(Default, PartialEq, Eq)]
enum Lifetime {
    #[default]
    AwaitingToken,
    Recording,
    Finished,
}
impl Lifetime {
    // Only the existing FirstReadyTrace token can start us. Its gate selects the
    // first Ready; this state merely consumes the returned result and Closed once.
    fn returned(&mut self, token: Option<&ReadyCompletion>, ok: bool) -> bool {
        if *self != Self::AwaitingToken || token.is_none() {
            return false;
        }
        *self = if ok { Self::Recording } else { Self::Finished };
        ok
    }

    fn closed(&mut self) -> bool {
        let recording = *self == Self::Recording;
        *self = Self::Finished;
        recording
    }
}

#[derive(Clone, Copy)]
struct Correlation {
    entity: EntityId,
    revision: u64,
    window: WindowId,
    origin: Instant,
    start: Instant,
}
impl Correlation {
    fn fields(self) -> Value {
        json!({"entity_id": self.entity.as_u64(), "revision": self.revision,
            "window_id": self.window.as_u64(), "start_us": offset(self.origin, self.start)})
    }

    fn start_line(self) -> String {
        line(
            json!({"marker": "start", "schema": 1, "correlation": self.fields(),
            "clock": "preview_executor_origin_us", "origin_us": 0,
            "publication_tail_verified": false, "absence_inference": "INCONCLUSIVE",
            "missing_terminal": "INCONCLUSIVE", "max_records": MAX_RECORDS,
            "max_bytes": MAX_BYTES, "max_string_bytes": MAX_STRING_BYTES,
            "projection": "no_task_locations_stacks_or_trace_copies"}),
        )
    }
}

struct Interval {
    collector: ForegroundJournalCollector,
    correlation: Correlation,
    start_bytes: usize,
    start_export_completed: bool,
}

pub(crate) struct FixtureJournal {
    journal: ForegroundJournal,
    window: WindowId,
    clock: BackgroundExecutor,
    origin: Instant,
    lifetime: Lifetime,
    interval: Option<Interval>,
}
impl FixtureJournal {
    pub(crate) fn new(
        journal: ForegroundJournal,
        window: WindowId,
        clock: BackgroundExecutor,
    ) -> Self {
        let origin = clock.now();
        Self {
            journal,
            window,
            clock,
            origin,
            lifetime: Lifetime::default(),
            interval: None,
        }
    }

    pub(crate) fn returned(
        &mut self,
        token: Option<&ReadyCompletion>,
        applied: &anyhow::Result<()>,
    ) {
        if !self.lifetime.returned(token, applied.is_ok()) {
            return;
        }
        let (entity, revision) = token
            .expect("lifetime requires the existing Ready token")
            .correlation();
        let correlation = Correlation {
            entity,
            revision,
            window: self.window,
            origin: self.origin,
            start: self.clock.now(),
        };
        let collector = self.journal.collector();
        let start = correlation.start_line();
        let start_export_completed = io::stderr().lock().write_all(start.as_bytes()).is_ok();
        self.interval = Some(Interval {
            collector,
            correlation,
            start_bytes: start.len(),
            start_export_completed,
        });
    }

    pub(crate) fn closed(&mut self) {
        if !self.lifetime.closed() {
            return;
        }
        if let Some(mut interval) = self.interval.take() {
            // This sample and drain precede the existing Closed mutation. No
            // App/window update is performed for collection. No Drop fallback.
            let end = self.clock.now();
            let drained = interval.collector.collect_unseen();
            let output = encode_closed(
                interval.correlation,
                end,
                &drained,
                interval.start_bytes,
                interval.start_export_completed,
            );
            // Errors/partial transport mean no trustworthy terminal record. Do
            // not panic, retry, or manufacture completion in a cleanup callback.
            let _ = write_export(&mut io::stderr().lock(), &output);
        }
    }
}

fn write_export(writer: &mut impl Write, output: &str) -> io::Result<()> {
    writer.write_all(output.as_bytes())
}

// Native scheduler Instant is std::time::Instant. Samples come from the captured
// executor, not the independent trace_event clock. Classify before microsecond
// quantization; a sub-microsecond pre-start event must not become post-Ready.
fn offset(origin: Instant, at: Instant) -> i64 {
    if at >= origin {
        at.duration_since(origin).as_micros() as i64
    } else {
        -(origin.duration_since(at).as_micros() as i64)
    }
}

fn relation(start: Instant, end: Instant, from: Instant, to: Instant) -> &'static str {
    if end < start || to < from {
        "invalid"
    } else if end < from {
        "pre_interval"
    } else if start > to {
        "after_interval"
    } else if start < from && end > to {
        "spans_both"
    } else if start < from {
        "spans_start"
    } else if end > to {
        "spans_end"
    } else {
        "within_interval"
    }
}

fn line(value: Value) -> String {
    // All dynamic strings are bounded before serialization; no Debug dump.
    format!("{PREFIX}{value}\n")
}

fn bounded(value: &str) -> (&str, usize) {
    let mut end = value.len().min(MAX_STRING_BYTES);
    while !value.is_char_boundary(end) {
        end -= 1;
    }
    (&value[..end], value.len() - end)
}

fn draw_fields(t: FrameTiming, origin: Instant) -> Value {
    json!({"window_id": t.window_id.as_u64(), "draw_start_us": offset(origin, t.draw_start),
        "draw_end_us": offset(origin, t.draw_end), "dirty_at_us": t.dirty_at.map(|v| offset(origin, v)),
        "signal_at_us": t.signal_at.map(|v| offset(origin, v)), "invalidations": t.invalidations,
        "refresh_interval_us": t.refresh_interval.map(|v| v.as_micros() as u64),
        "request_layout_us": t.phases.request_layout.as_micros() as u64,
        "prepaint_us": t.phases.prepaint.as_micros() as u64, "paint_us": t.phases.paint.as_micros() as u64})
}
fn present_fields(t: PresentTiming, origin: Instant) -> Value {
    json!({"window_id": t.window_id.as_u64(), "present_start_us": offset(origin, t.present_start),
        "present_end_us": offset(origin, t.present_end),
        "animation_interval_us": t.animation_interval.map(|v| v.as_micros() as u64)})
}
fn skip_reason(reason: FrameSkipReason) -> &'static str {
    match reason {
        FrameSkipReason::NoRenderNeeded => "NoRenderNeeded",
        FrameSkipReason::InactiveFrameRateLimit => "InactiveFrameRateLimit",
        FrameSkipReason::ThermalFrameRateLimit => "ThermalFrameRateLimit",
        FrameSkipReason::LowPowerFrameRateLimit => "LowPowerFrameRateLimit",
    }
}

struct Projection {
    value: Value,
    window: Option<WindowId>,
    post_ready_signal: bool,
    omitted_string_bytes: usize,
}

fn project(entry: &ForegroundJournalEntry, c: Correlation, end: Instant) -> Projection {
    let mut window = None;
    let mut times = None;
    let mut shape = "point";
    let mut omitted_string_bytes = 0;
    let mut post_ready_signal = false;
    let (kind, detail) = match *entry {
        ForegroundJournalEntry::Event(event) => {
            shape = "span";
            times = Some((event.start_time(), event.end_time()));
            match event {
                ForegroundEvent::Draw(t) => {
                    window = Some(t.window_id);
                    ("Draw", draw_fields(t, c.origin))
                }
                ForegroundEvent::Present(t) => {
                    window = Some(t.window_id);
                    ("Present", present_fields(t, c.origin))
                }
                ForegroundEvent::View(t) => {
                    let (name, omitted) = bounded(t.name);
                    omitted_string_bytes = omitted;
                    (
                        "View",
                        json!({"name": name, "phase": t.phase.as_str(),
                        "self_duration_us": t.self_duration.as_micros() as u64}),
                    )
                }
                ForegroundEvent::TaskPoll(_) => ("TaskPoll", json!({})),
                ForegroundEvent::Action(t) => {
                    let (name, omitted) = bounded(t.name);
                    omitted_string_bytes = omitted;
                    ("Action", json!({"name": name}))
                }
                ForegroundEvent::Input(t) => {
                    let (name, omitted) = bounded(t.kind);
                    omitted_string_bytes = omitted;
                    (
                        "Input",
                        json!({"kind": name, "caused_invalidation": t.caused_invalidation}),
                    )
                }
                ForegroundEvent::SmallPolls(t) => (
                    "SmallPolls",
                    json!({"count": t.summary.count,
                    "total_poll_us": t.summary.total.as_micros() as u64}),
                ),
            }
        }
        ForegroundJournalEntry::PlatformSignal(t) => {
            window = Some(t.window_id);
            times = Some((t.handled_at, t.handled_at));
            post_ready_signal =
                t.window_id == c.window && t.handled_at >= c.start && t.handled_at <= end;
            (
                "PlatformSignal",
                json!({"handled_at_us": offset(c.origin, t.handled_at),
                "signal_at_us": t.signal_at.map(|v| offset(c.origin, v)),
                "source": match t.source { FrameRequestSource::NativeCallback => "NativeCallback",
                    FrameRequestSource::LocalSchedule => "LocalSchedule" }}),
            )
        }
        ForegroundJournalEntry::ReentrantFrameSkipped { window_id, at } => {
            window = Some(window_id);
            times = Some((at, at));
            ("ReentrantFrameSkipped", json!({}))
        }
        ForegroundJournalEntry::FrameState(state) => match state {
            FrameStateChange::Pending {
                window_id,
                dirty_at,
            } => {
                window = Some(window_id);
                times = Some((dirty_at, dirty_at));
                (
                    "FramePending",
                    json!({"dirty_at_us": offset(c.origin, dirty_at)}),
                )
            }
            FrameStateChange::Closed { window_id, at } => {
                window = Some(window_id);
                times = Some((at, at));
                ("WindowClosed", json!({}))
            }
        },
        ForegroundJournalEntry::Boundary(boundary) => match boundary {
            IntervalBoundary::Presented(t) => {
                shape = "span";
                window = Some(t.presentation.window_id);
                times = Some((t.frame.draw_start, t.presentation.present_end));
                (
                    "PresentedBoundary",
                    json!({"draw": draw_fields(t.frame, c.origin),
                    "present": present_fields(t.presentation, c.origin)}),
                )
            }
            IntervalBoundary::FrameSkipped(t) => {
                window = Some(t.window_id);
                times = Some((t.at, t.at));
                ("FrameSkipped", json!({"reason": skip_reason(t.reason)}))
            }
            IntervalBoundary::Idle { ended_at } => {
                times = Some((ended_at, ended_at));
                ("Idle", json!({}))
            }
            IntervalBoundary::PowerTransition { ended_at } => {
                times = Some((ended_at, ended_at));
                ("PowerTransition", json!({}))
            }
        },
        ForegroundJournalEntry::Discontinuity { lost } => {
            shape = "untimed";
            ("Discontinuity", json!({"lost": lost}))
        }
    };
    Projection {
        value: json!({"marker": "record", "kind": kind, "shape": shape,
        "window_id": window.map(|v| v.as_u64()),
        "attribution": if window.is_some() { "window_only_not_entity" } else { "uncorrelated_context" },
        "start_us": times.map(|(a, _)| offset(c.origin, a)),
        "end_us": times.map(|(_, b)| offset(c.origin, b)),
        "time_class": times.map(|(a, b)| relation(a, b, c.start, end)).unwrap_or("untimed"),
        "string_bytes_omitted": omitted_string_bytes, "detail": detail }),
        window,
        post_ready_signal,
        omitted_string_bytes,
    }
}

fn encode_closed(
    c: Correlation,
    end: Instant,
    drained: &DrainedEntries,
    start_bytes: usize,
    start_export_completed: bool,
) -> String {
    let mut output = String::new();
    let mut eligible = 0;
    let mut emitted = 0;
    let mut mismatched = 0;
    let mut record_cap_omitted = 0;
    let mut byte_cap_omitted = 0;
    let mut record_bytes_omitted = 0;
    let mut string_fields_truncated = 0;
    let mut string_bytes_omitted = 0;
    let mut discontinuities = 0;
    let mut discontinuity_lost = 0u64;
    let mut returned_signals = 0;
    let mut emitted_signals = 0;
    for entry in &drained.entries {
        if let ForegroundJournalEntry::Discontinuity { lost } = entry {
            discontinuities += 1;
            discontinuity_lost = discontinuity_lost.saturating_add(*lost);
        }
        let projection = project(entry, c, end);
        if projection.window.is_some_and(|window| window != c.window) {
            mismatched += 1;
            continue;
        }
        // Untimed global discontinuities and all windowless context survive
        // attribution filtering, even when they must be counted as cap omissions.
        eligible += 1;
        returned_signals += usize::from(projection.post_ready_signal);
        string_fields_truncated += usize::from(projection.omitted_string_bytes > 0);
        string_bytes_omitted += projection.omitted_string_bytes;
        let record = line(projection.value);
        if emitted == MAX_RECORDS {
            record_cap_omitted += 1;
            record_bytes_omitted += record.len();
        } else if start_bytes + output.len() + record.len() + END_RESERVE > MAX_BYTES {
            byte_cap_omitted += 1;
            record_bytes_omitted += record.len();
        } else {
            output.push_str(&record);
            emitted += 1;
            emitted_signals += usize::from(projection.post_ready_signal);
        }
    }
    let truncated = record_cap_omitted + byte_cap_omitted + string_fields_truncated > 0;
    let terminal = line(json!({"marker": "end", "correlation": c.fields(),
        "end_us": offset(c.origin, end), "endpoint": "before_closed_mutation",
        "start_export_completed": start_export_completed, "terminal_export_completed": true,
        "publication_tail_verified": false, "interval_assessment": "INCONCLUSIVE",
        "absence_inference": "INCONCLUSIVE",
        "handler_entry_evidence": if emitted_signals > 0 { "OBSERVED" } else { "INCONCLUSIVE" },
        "returned_entries_total": drained.entries.len(),
        "returned_non_discontinuity_records": drained.entries.len() - discontinuities,
        "eligible_records": eligible, "mismatched_window_records": mismatched,
        "emitted_records": emitted, "omitted_records": record_cap_omitted + byte_cap_omitted,
        "record_cap_omitted": record_cap_omitted, "byte_cap_omitted": byte_cap_omitted,
        "record_bytes_omitted": record_bytes_omitted,
        "string_fields_truncated": string_fields_truncated, "string_bytes_omitted": string_bytes_omitted,
        "truncated": truncated, "library_lost": drained.lost,
        "discontinuity_records": discontinuities, "discontinuity_lost": discontinuity_lost,
        "lost_matches_discontinuities": drained.lost == discontinuity_lost,
        "returned_matching_interval_signals": returned_signals,
        "emitted_matching_interval_signals": emitted_signals,
        "start_and_record_bytes": start_bytes + output.len(), "max_bytes": MAX_BYTES}));
    // Fixed-schema terminal has no externally sized strings. Reserve it before
    // selecting records so a capped interval still ends with its integrity data.
    assert!(terminal.len() <= END_RESERVE);
    output.push_str(&terminal);
    output
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        fixtures::{FirstReadyTrace, Scenario},
        runtime_bridge::{Command, Phase},
    };
    use gpui_kit::profiler::journal::{
        FrameSkipped, InputTiming, PlatformSignal, PollSummary, PresentedFrame, SmallPollFlush,
    };
    use gpui_kit::profiler::{
        ActionTiming, DrawPhases, TaskTiming, ViewPhase, ViewTiming, YieldTime,
    };
    use std::{cell::Cell, time::Duration};

    fn correlation() -> Correlation {
        let origin = Instant::now();
        Correlation {
            entity: EntityId::from(7),
            revision: 42,
            window: WindowId::from(3),
            origin,
            start: origin + Duration::from_micros(100),
        }
    }
    fn at(c: Correlation, us: u64) -> Instant {
        c.origin + Duration::from_micros(us)
    }
    fn signal(c: Correlation, handled: u64, window: WindowId) -> ForegroundJournalEntry {
        ForegroundJournalEntry::PlatformSignal(PlatformSignal {
            window_id: window,
            signal_at: Some(at(c, 50)),
            handled_at: at(c, handled),
            source: FrameRequestSource::NativeCallback,
        })
    }
    fn draw(c: Correlation, start: u64, end: u64) -> FrameTiming {
        FrameTiming {
            window_id: c.window,
            dirty_at: Some(at(c, 5)),
            invalidations: 2,
            draw_start: at(c, start),
            draw_end: at(c, end),
            refresh_interval: None,
            signal_at: Some(at(c, 50)),
            phases: DrawPhases::default(),
        }
    }
    fn values(output: &str) -> Vec<Value> {
        output
            .lines()
            .map(|v| serde_json::from_str(v.strip_prefix(PREFIX).unwrap()).unwrap())
            .collect()
    }
    fn export(c: Correlation, entries: Vec<ForegroundJournalEntry>, lost: u64) -> String {
        encode_closed(
            c,
            at(c, 200),
            &DrainedEntries { entries, lost },
            c.start_line().len(),
            true,
        )
    }

    #[test]
    fn capture_gate_uses_mode_not_display_flag_and_never_calls_disabled_factory() {
        let scenario = Scenario::load("normal").unwrap();
        let mut display = scenario.state().unwrap();
        let calls = Cell::new(0);
        for mode in [RunMode::Production, RunMode::Fixture(scenario)] {
            for trace in [false, true] {
                display.fixture = !matches!(mode, RunMode::Fixture(_));
                let before = calls.get();
                let captured = capture_if_enabled(&mode, trace, || {
                    calls.set(before + 1);
                    ()
                });
                let expected = matches!(mode, RunMode::Fixture(_)) && trace;
                assert_eq!(captured.is_some(), expected);
                assert_eq!(calls.get() - before, usize::from(expected));
                let mut existing_gate = FirstReadyTrace::new(&mode, trace);
                assert_eq!(
                    existing_gate.take(EntityId::from(7), &display).is_some(),
                    expected
                );
            }
        }
    }

    #[test]
    fn existing_token_first_success_keeps_correlation_and_never_rearms() {
        let scenario = Scenario::load("normal").unwrap();
        let mut display = scenario.state().unwrap();
        let mut gate = FirstReadyTrace::new(&RunMode::Fixture(scenario.clone()), true);
        let mut lifetime = Lifetime::default();
        display.phase = Phase::Loading;
        let entity = EntityId::from(7);
        assert!(!lifetime.returned(gate.take(entity, &display).as_ref(), true));
        display.phase = Phase::Ready;
        display.trace_revision = 42;
        let token = gate.take(entity, &display).unwrap();
        assert_eq!(token.correlation(), (entity, 42));
        assert!(lifetime.returned(Some(&token), true));
        display.trace_revision = 43;
        for command in [Command::Retry, Command::Reload, Command::Restart] {
            scenario.command(&mut display, command);
            assert!(!lifetime.returned(gate.take(EntityId::from(8), &display).as_ref(), true));
        }
        assert!(!lifetime.returned(Some(&token), true));
        assert!(lifetime.closed());
        assert!(!lifetime.closed());
        assert!(!lifetime.returned(Some(&token), true));
    }

    #[test]
    fn first_error_or_closed_before_ready_permanently_finishes_allowance() {
        let scenario = Scenario::load("normal").unwrap();
        let display = scenario.state().unwrap();
        let mut gate = FirstReadyTrace::new(&RunMode::Fixture(scenario), true);
        let token = gate.take(EntityId::from(7), &display).unwrap();
        let mut failed = Lifetime::default();
        assert!(!failed.returned(Some(&token), false));
        assert!(!failed.returned(gate.take(EntityId::from(7), &display).as_ref(), true));
        assert!(!failed.returned(Some(&token), true));
        assert!(!failed.closed());
        let mut closed = Lifetime::default();
        assert!(!closed.closed());
        assert!(!closed.returned(Some(&token), true));
    }

    #[test]
    fn empty_zero_loss_terminal_export_cannot_prove_absence_or_completeness() {
        let c = correlation();
        let start = values(&c.start_line()).pop().unwrap();
        assert_eq!(start["missing_terminal"], "INCONCLUSIVE");
        let output = export(c, vec![], 0);
        let terminal = values(&output).pop().unwrap();
        assert_eq!(terminal["returned_entries_total"], 0);
        assert_eq!(terminal["library_lost"], 0);
        assert_eq!(terminal["terminal_export_completed"], true);
        assert_eq!(terminal["publication_tail_verified"], false);
        assert_eq!(terminal["interval_assessment"], "INCONCLUSIVE");
        assert_eq!(terminal["absence_inference"], "INCONCLUSIVE");
        assert_eq!(terminal["handler_entry_evidence"], "INCONCLUSIVE");
        assert_eq!(terminal["truncated"], false);
        let failed_start = encode_closed(
            c,
            at(c, 200),
            &DrainedEntries::default(),
            c.start_line().len(),
            false,
        );
        assert_eq!(values(&failed_start)[0]["start_export_completed"], false);
    }

    #[test]
    fn matching_handler_time_not_source_time_proves_only_positive_entry() {
        let c = correlation();
        let output = export(c, vec![signal(c, 150, c.window)], 0);
        let rows = values(&output);
        assert_eq!(rows[0]["time_class"], "within_interval");
        assert_eq!(rows[0]["detail"]["signal_at_us"], 50);
        assert_eq!(rows[0]["detail"]["handled_at_us"], 150);
        assert_eq!(rows[0]["attribution"], "window_only_not_entity");
        assert_eq!(rows[1]["handler_entry_evidence"], "OBSERVED");
        assert_eq!(rows[1]["emitted_matching_interval_signals"], 1);
        assert_eq!(rows[1]["absence_inference"], "INCONCLUSIVE");
        assert_eq!(rows[1]["correlation"]["revision"], 42);
        assert_eq!(rows[1]["correlation"]["entity_id"], c.entity.as_u64());
        assert_eq!(rows[1]["correlation"]["window_id"], c.window.as_u64());
        assert_eq!(rows[1]["correlation"]["start_us"], 100);
        assert_eq!(rows[1]["end_us"], 200);
    }

    #[test]
    fn other_window_and_windowless_context_cannot_supply_bound_window_evidence() {
        let c = correlation();
        let output = export(
            c,
            vec![
                signal(c, 150, WindowId::from(4)),
                ForegroundJournalEntry::Event(ForegroundEvent::View(ViewTiming {
                    name: "weather_gpui::Preview",
                    phase: ViewPhase::Prepaint,
                    start: at(c, 110),
                    end: at(c, 160),
                    self_duration: Duration::from_micros(500),
                })),
                ForegroundJournalEntry::Event(ForegroundEvent::Input(InputTiming {
                    kind: "MouseMove",
                    start: at(c, 110),
                    end: at(c, 120),
                    caused_invalidation: true,
                })),
            ],
            0,
        );
        let rows = values(&output);
        for row in &rows[..2] {
            assert_eq!(row["attribution"], "uncorrelated_context");
            assert!(row["window_id"].is_null());
        }
        assert_eq!(rows[2]["mismatched_window_records"], 1);
        assert_eq!(rows[2]["eligible_records"], 2);
        assert_eq!(rows[2]["handler_entry_evidence"], "INCONCLUSIVE");
    }

    #[test]
    fn public_task_and_control_projections_keep_context_and_point_semantics() {
        let c = correlation();
        let mut task = TaskTiming::placeholder();
        task.start = at(c, 90);
        task.end = YieldTime(at(c, 160));
        let entries = vec![
            ForegroundJournalEntry::Event(ForegroundEvent::TaskPoll(task)),
            ForegroundJournalEntry::Event(ForegroundEvent::Action(ActionTiming {
                name: "fixture_action",
                start: at(c, 110),
                end: at(c, 120),
            })),
            ForegroundJournalEntry::Event(ForegroundEvent::SmallPolls(SmallPollFlush {
                since: at(c, 90),
                until: at(c, 160),
                summary: PollSummary {
                    count: 3,
                    total: Duration::from_micros(12),
                },
            })),
            ForegroundJournalEntry::Boundary(IntervalBoundary::PowerTransition {
                ended_at: at(c, 130),
            }),
            ForegroundJournalEntry::FrameState(FrameStateChange::Pending {
                window_id: c.window,
                dirty_at: at(c, 5),
            }),
            ForegroundJournalEntry::FrameState(FrameStateChange::Closed {
                window_id: c.window,
                at: at(c, 180),
            }),
            ForegroundJournalEntry::ReentrantFrameSkipped {
                window_id: c.window,
                at: at(c, 140),
            },
            ForegroundJournalEntry::Boundary(IntervalBoundary::FrameSkipped(FrameSkipped {
                window_id: c.window,
                at: at(c, 150),
                reason: FrameSkipReason::NoRenderNeeded,
            })),
        ];
        let output = export(c, entries, 0);
        let rows = values(&output);
        assert_eq!(rows[0]["time_class"], "spans_start");
        assert!(rows[0]["detail"].as_object().unwrap().is_empty());
        for row in &rows[..4] {
            assert_eq!(row["attribution"], "uncorrelated_context");
        }
        assert_eq!(rows[2]["detail"]["count"], 3);
        assert_eq!(rows[2]["detail"]["total_poll_us"], 12);
        assert_eq!(rows[4]["time_class"], "pre_interval");
        for row in &rows[4..8] {
            assert_eq!(row["shape"], "point");
        }
        assert_eq!(rows[7]["detail"]["reason"], "NoRenderNeeded");
        assert_eq!(rows[8]["handler_entry_evidence"], "INCONCLUSIVE");
        assert!(!output.contains("location"));
        let mut local = PlatformSignal {
            window_id: c.window,
            signal_at: None,
            handled_at: at(c, 150),
            source: FrameRequestSource::LocalSchedule,
        };
        let projected = project(
            &ForegroundJournalEntry::PlatformSignal(local),
            c,
            at(c, 200),
        );
        assert!(projected.value["detail"]["signal_at_us"].is_null());
        assert_eq!(projected.value["detail"]["source"], "LocalSchedule");
        local.window_id = WindowId::from(4);
        assert!(
            !project(
                &ForegroundJournalEntry::PlatformSignal(local),
                c,
                at(c, 200)
            )
            .post_ready_signal
        );
    }

    #[test]
    fn projection_preserves_completion_spans_and_draw_start_not_dirty_time() {
        let c = correlation();
        for (start, end, expected) in [
            (10, 90, "pre_interval"),
            (90, 120, "spans_start"),
            (110, 150, "within_interval"),
            (190, 210, "spans_end"),
            (90, 210, "spans_both"),
            (210, 220, "after_interval"),
            (120, 110, "invalid"),
        ] {
            let p = project(
                &ForegroundJournalEntry::Event(ForegroundEvent::Draw(draw(c, start, end))),
                c,
                at(c, 200),
            );
            assert_eq!(p.value["time_class"], expected);
            assert_eq!(p.value["start_us"], start);
            assert_eq!(p.value["detail"]["dirty_at_us"], 5);
            assert_eq!(p.value["end_us"], end);
        }
        let before_origin = c.origin - Duration::from_micros(20);
        assert_eq!(offset(c.origin, before_origin), -20);
        // Classify actual Instants, even if output microseconds round together.
        assert_eq!(
            relation(
                c.start - Duration::from_nanos(1),
                c.start - Duration::from_nanos(1),
                c.start,
                at(c, 200)
            ),
            "pre_interval"
        );
        let entry = ForegroundJournalEntry::Boundary(IntervalBoundary::Presented(PresentedFrame {
            frame: draw(c, 90, 120),
            presentation: PresentTiming {
                window_id: c.window,
                present_start: at(c, 125),
                present_end: at(c, 130),
                animation_interval: None,
            },
        }));
        let p = project(&entry, c, at(c, 200));
        assert_eq!(p.value["time_class"], "spans_start");
        assert_eq!(p.value["detail"]["draw"]["draw_start_us"], 90);
        assert_eq!(p.value["detail"]["present"]["present_start_us"], 125);
        let output = export(
            c,
            vec![signal(c, 99, c.window), signal(c, 201, c.window)],
            0,
        );
        assert_eq!(
            values(&output).last().unwrap()["handler_entry_evidence"],
            "INCONCLUSIVE"
        );
    }

    #[test]
    fn global_loss_survives_window_filter_and_all_caps() {
        let c = correlation();
        let mut entries = vec![
            ForegroundJournalEntry::Boundary(IntervalBoundary::Idle {
                ended_at: at(c, 150)
            });
            MAX_RECORDS + 1
        ];
        entries.push(signal(c, 150, WindowId::from(4)));
        entries.push(ForegroundJournalEntry::Discontinuity { lost: 7 });
        let output = export(c, entries, 7);
        let end = values(&output).pop().unwrap();
        assert_eq!(end["library_lost"], 7);
        assert_eq!(end["discontinuity_records"], 1);
        assert_eq!(end["discontinuity_lost"], 7);
        assert_eq!(end["lost_matches_discontinuities"], true);
        assert_eq!(end["record_cap_omitted"], 2);
        assert_eq!(end["interval_assessment"], "INCONCLUSIVE");
        let mismatch = export(
            c,
            vec![ForegroundJournalEntry::Discontinuity { lost: 3 }],
            7,
        );
        assert_eq!(
            values(&mismatch).last().unwrap()["lost_matches_discontinuities"],
            false
        );
    }

    #[test]
    fn record_cap_and_terminal_order_have_exact_accounting() {
        let c = correlation();
        let mut entries = vec![
            ForegroundJournalEntry::Boundary(IntervalBoundary::Idle {
                ended_at: at(c, 150)
            });
            MAX_RECORDS + 8
        ];
        entries.push(signal(c, 150, c.window));
        let output = export(c, entries, 0);
        let rows = values(&output);
        assert_eq!(rows.len(), MAX_RECORDS + 1);
        assert!(rows[..MAX_RECORDS].iter().all(|v| v["marker"] == "record"));
        let end = rows.last().unwrap();
        assert_eq!(end["marker"], "end");
        assert_eq!(end["emitted_records"], MAX_RECORDS);
        assert_eq!(end["omitted_records"], 9);
        assert_eq!(end["returned_matching_interval_signals"], 1);
        assert_eq!(end["emitted_matching_interval_signals"], 0);
        assert_eq!(end["handler_entry_evidence"], "INCONCLUSIVE");
        assert_eq!(end["byte_cap_omitted"], 0);
        assert_eq!(end["truncated"], true);
        assert!(c.start_line().len() + output.len() <= MAX_BYTES);
    }

    #[test]
    fn byte_and_unicode_string_caps_bound_real_serialization() {
        let c = correlation();
        let name: &'static str = Box::leak("\0".repeat(400).into_boxed_str());
        let entry = ForegroundJournalEntry::Event(ForegroundEvent::View(ViewTiming {
            name,
            phase: ViewPhase::Paint,
            start: at(c, 120),
            end: at(c, 150),
            self_duration: Duration::from_micros(600),
        }));
        let output = export(c, vec![entry; MAX_RECORDS], 0);
        let rows = values(&output);
        let end = rows.last().unwrap();
        assert!(end["byte_cap_omitted"].as_u64().unwrap() > 0);
        assert_eq!(end["string_fields_truncated"], MAX_RECORDS);
        assert_eq!(
            end["string_bytes_omitted"],
            MAX_RECORDS * (400 - MAX_STRING_BYTES)
        );
        assert_eq!(end["record_cap_omitted"], 0);
        assert!(c.start_line().len() + output.len() <= MAX_BYTES);
        assert_eq!(end["interval_assessment"], "INCONCLUSIVE");
        let text = "天气🌦".repeat(40);
        let (short, omitted) = bounded(&text);
        assert!(short.len() <= MAX_STRING_BYTES);
        assert!(text.is_char_boundary(short.len()));
        assert_eq!(short.len() + omitted, text.len());
    }

    #[test]
    fn interrupted_export_has_no_manufactured_terminal_or_drop_output() {
        struct LimitedWriter {
            remaining: usize,
            bytes: Vec<u8>,
        }
        impl Write for LimitedWriter {
            fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
                if self.remaining == 0 {
                    return Err(io::Error::other("synthetic sink failure"));
                }
                let count = bytes.len().min(self.remaining);
                self.bytes.extend_from_slice(&bytes[..count]);
                self.remaining -= count;
                Ok(count)
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let c = correlation();
        let output = export(c, vec![signal(c, 150, c.window)], 0);
        let first_record_bytes = output.find('\n').unwrap() + 1;
        let mut sink = LimitedWriter {
            remaining: first_record_bytes,
            bytes: vec![],
        };
        assert!(write_export(&mut sink, &output).is_err());
        let retained = String::from_utf8(sink.bytes).unwrap();
        assert_eq!(values(&retained).len(), 1);
        assert_eq!(values(&retained)[0]["marker"], "record");
        assert_eq!(
            values(&c.start_line())[0]["missing_terminal"],
            "INCONCLUSIVE"
        );
        let mut complete = vec![];
        write_export(&mut complete, &output).unwrap();
        assert_eq!(String::from_utf8(complete).unwrap(), output);
    }
}
