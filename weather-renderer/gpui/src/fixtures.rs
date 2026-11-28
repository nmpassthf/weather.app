//! Compile-time-only P0 corpus adapter. Never constructs a service, path, or client.
mod history;

use crate::runtime_bridge::{Command, DisplayState, Phase};
use serde_json::Value;
use weather_schema::{
    AppConfig, DailyTemperaturePoint, StationConfig, StationRef, WeatherSnapshot,
};

/// Completion diagnostics live in Preview's retained update task, not DisplayState:
/// retries/reloads cannot re-arm them, and render never consumes the allowance.
pub(crate) struct FirstReadyTrace {
    pending: bool,
}
impl FirstReadyTrace {
    pub(crate) fn new(mode: &crate::RunMode, trace_enabled: bool) -> Self {
        Self {
            pending: matches!(mode, crate::RunMode::Fixture(_)) && trace_enabled,
        }
    }

    pub(crate) fn take(
        &mut self,
        entity: gpui_kit::EntityId,
        display: &DisplayState,
    ) -> Option<ReadyCompletion> {
        if !self.pending || display.phase != Phase::Ready {
            return None;
        }
        // Consume before updating, including when the weak entity update fails.
        self.pending = false;
        Some(ReadyCompletion {
            entity,
            revision: display.trace_revision,
        })
    }
}

pub(crate) struct ReadyCompletion {
    entity: gpui_kit::EntityId,
    revision: u64,
}
impl ReadyCompletion {
    #[cfg(feature = "gui-fixture-profiler")]
    pub(crate) fn correlation(&self) -> (gpui_kit::EntityId, u64) {
        (self.entity, self.revision)
    }

    pub(crate) fn apply_body_done(&self) -> String {
        format!(
            "ready-apply-body-done id={:?} revision={}",
            self.entity, self.revision
        )
    }

    pub(crate) fn update_returned(&self, applied: &anyhow::Result<()>) -> String {
        format!(
            "ready-update-returned id={:?} revision={} weak_update_ok={}",
            self.entity,
            self.revision,
            applied.is_ok()
        )
    }
}

/// Initial fixture viewport only: owned by Preview alongside its existing page
/// handle, not by DisplayState (retry/selection must not re-arm positioning).
#[derive(Clone)]
pub(crate) struct DailyPosition {
    page: gpui_kit::ScrollHandle,
    anchor: gpui_kit::ScrollAnchor,
    pending: std::rc::Rc<std::cell::Cell<bool>>,
}
impl DailyPosition {
    pub(crate) fn new(
        mode: &crate::RunMode,
        page: &gpui_kit::ScrollHandle,
        read_option: impl FnOnce() -> Option<std::ffi::OsString>,
    ) -> Option<Self> {
        // Do not even read the test option in Production, including fixture builds.
        if !matches!(mode, crate::RunMode::Fixture(_))
            || read_option().as_deref() != Some(std::ffi::OsStr::new("daily"))
        {
            return None;
        }
        Some(Self {
            page: page.clone(),
            anchor: gpui_kit::ScrollAnchor::for_handle(page.clone()),
            pending: std::rc::Rc::new(std::cell::Cell::new(true)),
        })
    }

    pub(crate) fn for_display(&self, display: &DisplayState) -> Option<Self> {
        (self.pending.get() && display.phase == Phase::Ready && display.weather.is_some())
            .then(|| self.clone())
    }

    fn take_request(
        &self,
        viewport: gpui_kit::Bounds<gpui_kit::Pixels>,
        chart: Option<gpui_kit::Bounds<gpui_kit::Pixels>>,
    ) -> bool {
        let valid = |bounds: gpui_kit::Bounds<gpui_kit::Pixels>| {
            let values = [
                f32::from(bounds.origin.x),
                f32::from(bounds.origin.y),
                f32::from(bounds.size.width),
                f32::from(bounds.size.height),
            ];
            values.iter().all(|v| v.is_finite()) && values[2] > 0. && values[3] > 0.
        };
        valid(viewport) && chart.is_some_and(valid) && self.pending.replace(false)
    }

    pub(crate) fn attach(self, slot: gpui_kit::Div) -> gpui_kit::Stateful<gpui_kit::Div> {
        use gpui_kit::{InteractiveElement, StatefulInteractiveElement};
        let anchor = self.anchor.clone();
        slot.on_children_prepainted(move |children, window, cx| {
            // The daily slot's anchor and its child geometry have now prepainted;
            // weather-scroll has already measured its viewport. Invalid geometry
            // requests no frame. Ordinary renders may try again, without a loop.
            if self.take_request(self.page.bounds(), children.first().copied()) {
                crate::trace_event(format_args!(
                    "fixture-section request=daily viewport={:?} chart={:?}",
                    self.page.bounds(),
                    children.first()
                ));
                // Public ScrollAnchor defers the offset until after this frame.
                // Queue exactly one following refresh so normal Div prepaint
                // clamps it. Neither callback re-arms or schedules itself.
                self.anchor.scroll_to(window, cx);
                let page = self.page.clone();
                window.on_next_frame(move |window, _| {
                    crate::trace_event(format_args!(
                        "fixture-section offset-set=daily offset={:?} (before normal clamp)",
                        page.offset()
                    ));
                    window.refresh();
                });
            }
        })
        .id("daily-chart-slot")
        .anchor_scroll(Some(anchor))
    }
}

#[derive(Clone)]
pub struct Scenario {
    name: String,
    data: Value,
    normal: Value,
}
impl Scenario {
    pub(crate) fn load(name: &str) -> anyhow::Result<Self> {
        let corpus: Value =
            serde_json::from_str(include_str!("../../gpui-p0/fixtures/scenarios.json"))?;
        let cases = corpus["cases"]
            .as_array()
            .ok_or_else(|| anyhow::anyhow!("invalid P0 corpus"))?;
        // Diagnostic pagination reuses the unmodified normal snapshot/forty rows.
        // All other names, including unknown names, retain the existing lookup.
        let corpus_name = match name {
            "history-pagination" | "history-pagination-error" => "normal",
            _ => name,
        };
        let case = cases
            .iter()
            .find(|c| c["id"] == corpus_name)
            .ok_or_else(|| anyhow::anyhow!("unknown P0 fixture `{name}`"))?;
        Ok(Self {
            name: name.into(),
            data: case["data"].clone(),
            normal: cases[0]["data"].clone(),
        })
    }
    pub(crate) fn state(&self) -> anyhow::Result<DisplayState> {
        let mut state = DisplayState {
            phase: Phase::Ready,
            fixture: true,
            connection: format!("FIXTURE · {} · 无生产连接", self.name),
            source: "本地合成夹具 · 非真实天气",
            ready: true,
            ..Default::default()
        };
        let config = self.data.get("config").unwrap_or(&self.normal["config"]);
        state.config = Some(AppConfig {
            config_version: 2,
            stations: serde_json::from_value::<Vec<StationConfig>>(config["stations"].clone())?,
            ..Default::default()
        });
        let mut snapshot = self
            .data
            .get("snapshot")
            .unwrap_or(&self.normal["snapshot"])
            .clone();
        if !snapshot.is_null() {
            // P0 predates optional debug; collections must remain present for protobuf DTO serde.
            snapshot["debug"] = Value::Null;
            state.weather = Some(serde_json::from_value::<WeatherSnapshot>(snapshot)?);
        }
        state.station = state
            .weather
            .as_ref()
            .and_then(|w| w.station.as_ref())
            .map(|s| s.name.clone());
        let points = self
            .data
            .get("points")
            .or_else(|| self.data.get("history"))
            .unwrap_or(&self.normal["history"]);
        state.history.points = std::sync::Arc::new(serde_json::from_value::<
            Vec<DailyTemperaturePoint>,
        >(points.clone())?);
        state.history.station = state.station.clone();
        state.history.initialized = true;
        if self.history_enabled() {
            state.history.before = state.history.points.first().map(|p| p.date.clone());
            state.history.more = true;
        }
        if self.name == "empty-stations" {
            state.history.points = Default::default();
        }
        state.error = self.data["error"].as_str().map(str::to_owned);
        if self.name == "engine-disconnected" {
            state.phase = Phase::Failed;
            state.ready = false;
            state.error = Some("模拟引擎断开 · 无生产连接；重试仅重放夹具".into());
        }
        if self.name == "corrupt-radar" {
            let radar = state
                .weather
                .as_mut()
                .and_then(|w| w.radar.as_mut())
                .expect("normal P0 radar");
            radar.image_resource_id = self.data["resource_id"].as_str().map(str::to_owned);
        }
        if let Some(snapshot) = &state.weather
            && let Some(station) = &snapshot.station
        {
            state
                .summaries
                .insert(station.name.clone(), snapshot.clone());
        }
        Ok(state)
    }
    pub(crate) fn search_delay(&self, query: &str) -> std::time::Duration {
        let millis = self.data["requests"]
            .as_array()
            .and_then(|requests| requests.iter().find(|r| r["query"] == query))
            .and_then(|r| r["delay_ms"].as_u64())
            .unwrap_or(0);
        std::time::Duration::from_millis(220 + millis)
    }
    pub(crate) fn command(&self, state: &mut DisplayState, command: Command) {
        match command {
            Command::Retry | Command::Reload | Command::Restart => {
                if let Ok(initial) = self.state() {
                    *state = initial;
                }
            }
            Command::Search(query) => {
                state.query = query;
                state.searching = false;
                let mut results = self.data["results"].as_array().cloned().unwrap_or_default();
                if let Some(pages) = self.data["pages"].as_array() {
                    results = pages
                        .iter()
                        .filter_map(Value::as_array)
                        .flatten()
                        .cloned()
                        .collect();
                }
                if results.is_empty() {
                    results.push(self.normal["snapshot"]["station"].clone());
                }
                let mut seen = std::collections::HashSet::new();
                state.search = results
                    .into_iter()
                    .filter_map(|v| serde_json::from_value::<StationRef>(v).ok())
                    .filter(|s| seen.insert(s.unified_uuid.clone()))
                    .collect();
            }
            Command::Theme(theme) => state.theme = theme,
            Command::Debug(debug) => state.debug = debug,
            Command::SaveStations(stations) => {
                if let Some(config) = state.config.as_mut() {
                    config.stations = stations;
                }
            }
            Command::Image(id) => {
                state.image = Default::default();
                state.image.id = Some(id);
                state.image.error = Some(if self.name == "corrupt-radar" {
                    let hex = self.data["hex"].as_str().expect("P0 corrupt bytes");
                    let bytes = (0..hex.len())
                        .step_by(2)
                        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("P0 hex"))
                        .collect();
                    crate::image_model::decode(weather_gui_core::ResourceBytes {
                        bytes,
                        content_type: "image/png".into(),
                    })
                    .expect_err("P0 corrupt image")
                    .to_string()
                } else {
                    "夹具不下载生产图片".into()
                });
            }
            Command::CloseImage => state.image = Default::default(),
            Command::ClearSelection => {
                state.station = None;
                state.weather = None;
            }
            Command::Stop => {
                state.ready = false;
                state.connection = "FIXTURE · 已模拟停止".into();
            }
            Command::Diagnostics => state
                .logs
                .push("FIXTURE · 所有操作仅在内存中；不打开配置、cache、DB或引擎".into()),
            Command::History | Command::Hidden(_) => {}
            Command::Select(station) => self.select(state, Some(&station)),
            Command::RestoreSelection(station) => self.select(state, station.as_deref()),
        }
    }
    fn select(&self, state: &mut DisplayState, station: Option<&str>) {
        // Only an already displayed snapshot is a proven no-op. Other selections
        // (including an empty restore) retain the existing unsupported feedback.
        let unchanged = station.is_some()
            && station == state.station.as_deref()
            && state
                .weather
                .as_ref()
                .and_then(|w| w.station.as_ref())
                .is_some_and(|s| Some(s.name.as_str()) == station);
        crate::trace_event(format_args!(
            "fixture-selection revision={} outcome={}",
            state.trace_revision,
            if unchanged {
                "unchanged-snapshot"
            } else {
                "unsupported"
            }
        ));
        if !unchanged {
            state.error = Some("夹具仅展示所选场景快照，不查询其他站点".into());
        }
    }
}

#[cfg(test)]
mod ready_completion_tests {
    use super::*;
    use crate::RunMode;

    #[test]
    fn gate_uses_actual_run_mode_and_existing_trace_policy() {
        let scenario = Scenario::load("normal").unwrap();
        let mut display = scenario.state().unwrap();
        let entity = gpui_kit::EntityId::from(1);
        for trace_enabled in [false, true] {
            let mut production = FirstReadyTrace::new(&RunMode::Production, trace_enabled);
            assert!(display.fixture);
            assert!(production.take(entity, &display).is_none());
        }
        let mode = RunMode::Fixture(scenario);
        let mut tracing_off = FirstReadyTrace::new(&mode, false);
        assert!(tracing_off.take(entity, &display).is_none());
        assert!(tracing_off.take(entity, &display).is_none());
        // Display flags are not an authority for the actual run mode.
        display.fixture = false;
        let mut tracing_on = FirstReadyTrace::new(&mode, true);
        assert!(tracing_on.take(entity, &display).is_some());
    }

    #[test]
    fn first_ready_pair_keeps_the_same_entity_and_revision() {
        let scenario = Scenario::load("normal").unwrap();
        let mut display = scenario.state().unwrap();
        let mut trace = FirstReadyTrace::new(&RunMode::Fixture(scenario), true);
        let entity = gpui_kit::EntityId::from(7);
        for phase in [Phase::Loading, Phase::Failed, Phase::Closing, Phase::Closed] {
            display.phase = phase;
            assert!(trace.take(entity, &display).is_none());
        }
        display.phase = Phase::Ready;
        display.trace_revision = 42;
        let completion = trace.take(entity, &display).unwrap();
        // Later state changes cannot rewrite the already-consumed correlation.
        display.trace_revision = 43;
        assert!(trace.take(gpui_kit::EntityId::from(8), &display).is_none());
        assert_eq!(
            completion.apply_body_done(),
            format!("ready-apply-body-done id={entity:?} revision=42")
        );
        assert_eq!(
            completion.update_returned(&Ok(())),
            format!("ready-update-returned id={entity:?} revision=42 weak_update_ok=true")
        );
    }

    #[test]
    fn ready_completion_does_not_rearm_on_replay_or_repeat() {
        let scenario = Scenario::load("normal").unwrap();
        let mode = RunMode::Fixture(scenario.clone());
        let mut trace = FirstReadyTrace::new(&mode, true);
        let entity = gpui_kit::EntityId::from(1);
        let mut display = scenario.state().unwrap();
        assert!(trace.take(entity, &display).is_some());
        assert!(trace.take(entity, &display).is_none());
        for command in [Command::Retry, Command::Reload, Command::Restart] {
            scenario.command(&mut display, command);
            assert_eq!(display.phase, Phase::Ready);
            assert!(trace.take(entity, &display).is_none());
        }
        let mut new_preview_trace = FirstReadyTrace::new(&mode, true);
        assert!(new_preview_trace.take(entity, &display).is_some());
    }

    #[test]
    fn returned_error_is_reported_without_details_or_rearming() {
        let scenario = Scenario::load("normal").unwrap();
        let display = scenario.state().unwrap();
        let mut trace = FirstReadyTrace::new(&RunMode::Fixture(scenario), true);
        let entity = gpui_kit::EntityId::from(1);
        let completion = trace.take(entity, &display).unwrap();
        let applied = Err(anyhow::anyhow!(
            "entity released; detail must not be logged"
        ));
        assert_eq!(
            completion.update_returned(&applied),
            format!("ready-update-returned id={entity:?} revision=0 weak_update_ok=false")
        );
        assert!(applied.is_err());
        assert!(trace.take(entity, &display).is_none());
    }
}

#[cfg(test)]
mod fixture_position_tests {
    use super::*;
    use crate::RunMode;
    use gpui_kit::{Bounds, ScrollHandle, point, px, size};

    fn geometry() -> Bounds<gpui_kit::Pixels> {
        Bounds::new(point(px(-10.), px(0.)), size(px(700.), px(320.)))
    }

    fn position(page: &ScrollHandle) -> DailyPosition {
        DailyPosition::new(
            &RunMode::Fixture(Scenario::load("normal").unwrap()),
            page,
            || Some("daily".into()),
        )
        .unwrap()
    }

    #[test]
    fn production_never_consumes_option_or_changes_page_offset() {
        let page = ScrollHandle::new();
        page.set_offset(point(px(0.), px(-42.)));
        assert!(
            DailyPosition::new(&RunMode::Production, &page, || {
                panic!("Production must not read fixture positioning options")
            })
            .is_none()
        );
        assert_eq!(page.offset(), point(px(0.), px(-42.)));
    }

    #[test]
    fn only_exact_daily_opt_in_arms_fixture_without_mutating_data_or_scroll() {
        let scenario = Scenario::load("normal").unwrap();
        let before = format!("{:?}", scenario.state().unwrap());
        let mode = RunMode::Fixture(scenario.clone());
        let page = ScrollHandle::new();
        for option in [
            None,
            Some(""),
            Some("unknown"),
            Some("Daily"),
            Some("daily "),
        ] {
            assert!(DailyPosition::new(&mode, &page, || option.map(Into::into)).is_none());
            assert_eq!(page.offset(), point(px(0.), px(0.)));
        }
        assert!(DailyPosition::new(&mode, &page, || Some("daily".into())).is_some());
        assert_eq!(page.offset(), point(px(0.), px(0.)));
        assert_eq!(format!("{:?}", scenario.state().unwrap()), before);
        assert_eq!(scenario.state().unwrap().history.points.len(), 40);
    }

    #[test]
    fn waits_for_ready_snapshot_and_valid_prepaint_geometry() {
        let section = position(&ScrollHandle::new());
        let mut display = Scenario::load("normal").unwrap().state().unwrap();
        for phase in [Phase::Loading, Phase::Failed, Phase::Closing, Phase::Closed] {
            display.phase = phase;
            assert!(section.for_display(&display).is_none());
        }
        display.phase = Phase::Ready;
        let weather = display.weather.take();
        assert!(section.for_display(&display).is_none());
        display.weather = weather;
        assert!(section.for_display(&display).is_some());
        let good = geometry();
        assert!(!section.take_request(good, None));
        for bad in [
            Bounds::default(),
            Bounds::new(good.origin, size(px(0.), px(100.))),
            Bounds::new(good.origin, size(px(100.), px(-1.))),
            Bounds::new(point(px(f32::NAN), px(0.)), good.size),
            Bounds::new(good.origin, size(px(f32::INFINITY), px(100.))),
        ] {
            assert!(!section.take_request(bad, Some(good)));
            assert!(!section.take_request(good, Some(bad)));
            assert!(section.for_display(&display).is_some());
        }
        assert!(section.take_request(good, Some(good)));
        assert!(!section.take_request(good, Some(good)));
    }

    #[test]
    fn one_shot_is_shared_across_renders_and_resets_only_with_preview_lifetime() {
        let page = ScrollHandle::new();
        let section = position(&page);
        let scenario = Scenario::load("normal").unwrap();
        let mut display = scenario.state().unwrap();
        let first_render = section.for_display(&display).unwrap();
        let another_render = section.for_display(&display).unwrap();
        assert!(first_render.take_request(geometry(), Some(geometry())));
        assert!(!another_render.take_request(geometry(), Some(geometry())));
        for command in [Command::Retry, Command::Reload, Command::Restart] {
            scenario.command(&mut display, command);
            assert!(section.for_display(&display).is_none());
        }
        // A new Preview constructs a new page handle and one-shot; no global flag.
        let new_page = ScrollHandle::new();
        let new_section = position(&new_page);
        assert!(new_section.for_display(&display).is_some());
        assert!(new_section.take_request(geometry(), Some(geometry())));
        assert_eq!(new_page.offset(), point(px(0.), px(0.)));
        assert!(DailyPosition::new(&RunMode::Fixture(scenario), &new_page, || None).is_none());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixture_summaries_contain_only_the_embedded_selected_snapshot() {
        for case in ["normal", "all-missing", "empty-stations", "corrupt-radar"] {
            let state = Scenario::load(case).unwrap().state().unwrap();
            if let Some(snapshot) = &state.weather {
                let station = snapshot.station.as_ref().unwrap();
                assert_eq!(state.summaries.len(), 1, "{case}");
                assert_eq!(state.summaries.get(&station.name), Some(snapshot), "{case}");
                for configured in &state.config.as_ref().unwrap().stations {
                    if configured.name != station.name {
                        assert!(!state.summaries.contains_key(&configured.name), "{case}");
                    }
                }
            } else {
                assert!(state.summaries.is_empty(), "{case}");
            }
        }
    }

    #[test]
    fn fixture_current_snapshot_select_and_restore_are_idempotent() {
        for case in ["normal", "refresh-failure", "engine-disconnected"] {
            let scenario = Scenario::load(case).unwrap();
            let mut state = scenario.state().unwrap();
            let station = state.station.clone().unwrap();
            let before = format!("{state:?}");
            scenario.command(&mut state, Command::Select(station.clone()));
            assert_eq!(format!("{state:?}"), before, "{case}");
            scenario.command(&mut state, Command::RestoreSelection(Some(station)));
            assert_eq!(format!("{state:?}"), before, "{case}");
        }
    }

    #[test]
    fn fixture_unsupported_selection_still_warns_without_replacing_weather() {
        let scenario = Scenario::load("normal").unwrap();
        for command in [
            Command::Select("上海-上海市".into()),
            Command::RestoreSelection(Some("上海-上海市".into())),
            Command::RestoreSelection(None),
        ] {
            let mut state = scenario.state().unwrap();
            let before = state.clone();
            scenario.command(&mut state, command);
            assert_eq!(
                state.error.as_deref(),
                Some("夹具仅展示所选场景快照，不查询其他站点")
            );
            assert_eq!(state.station, before.station);
            assert_eq!(state.weather, before.weather);
            assert_eq!(state.summaries, before.summaries);
            assert_eq!(state.weather_event_revision, before.weather_event_revision);
            assert_eq!(state.history.points, before.history.points);
            let error = state.error.clone();
            scenario.command(&mut state, Command::Select(before.station.unwrap()));
            assert_eq!(
                state.error, error,
                "a same-station click must not clear feedback"
            );
        }
        let mut state = scenario.state().unwrap();
        let station = state.station.clone().unwrap();
        state.weather = None;
        scenario.command(&mut state, Command::Select(station));
        assert!(
            state.error.is_some(),
            "no snapshot is not an idempotent selection"
        );
    }
}
