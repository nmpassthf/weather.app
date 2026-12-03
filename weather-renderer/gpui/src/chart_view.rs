//! Interactive Recent & Daily temperature charts: smooth viewport zoom/pan,
//! automatic history pagination, keyboard/pointer/touch inspection, and frosted glass framing.
mod daily;
mod recent;

use chrono::{Datelike, Local};
use gpui_kit::{
    base::plot::PathCache,
    component::{ActiveTheme, WindowExt as _, tooltip::Tooltip},
};
use gpui_kit::{prelude::*, *};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use weather_gui_core::{
    AnimationSpeed,
    presentation::{LocalCalendarDay, TemperaturePlotSample, multi_day_date_time_label},
};
use weather_schema::{DailyTemperaturePoint, PassedWeatherChart};

use crate::{
    chart_model::{self, DailyMetrics, DailyZoom, History, Observation, Viewport, hit, key_index},
    runtime_bridge::{DisplayState, Phase},
    style::{
        ControlVariant, Palette, glass_card, icon_button, label, section_header, tabular,
        tactile_button,
    },
};

fn daily_series_colors(p: Palette) -> [(bool, Hsla); 2] {
    [(true, p.temp_warm), (false, p.temp_cool)]
}

const HISTORY_RETRY_LABEL: &str = "历史加载失败 · 重试";

pub(crate) struct LoadHistory;
pub(crate) struct ScrollPage(pub f32);

pub(crate) struct Charts {
    history: History,
    daily_rows: Arc<Vec<DailyTemperaturePoint>>,
    recent: Arc<Vec<Observation>>,
    samples: Arc<Vec<TemperaturePlotSample>>,
    viewport: Viewport,
    viewport_motion: Option<(Viewport, Instant)>,
    recent_selected: Option<String>,
    daily_inspector: daily::Inspector,
    daily_entrance: Rc<RefCell<daily::Entrance>>,
    daily_subscriptions: Vec<Subscription>,
    focus: [FocusHandle; 2],
    bounds: [Rc<Cell<Bounds<Pixels>>>; 2],
    loading: bool,
    closed: bool,
    occluded: bool,
    animation_speed: AnimationSpeed,
    hold: Option<Task<()>>,
    touch: ChartTouch,
    daily_extent: Option<chart_model::Extent>,
    recent_extent: Option<chart_model::Extent>,
    forecast_boundary: Option<usize>,
    recent_state: RecentState,
    recent_path: Rc<RefCell<PathCache>>,
    atmosphere: weather_gui_core::presentation::WeatherAtmosphere,
}

#[derive(Default)]
struct ChartTouch {
    serial: u64,
    current: Option<(bool, chart_model::TouchInspection)>,
}

impl ChartTouch {
    fn start(&mut self, daily: bool, x: f32, y: f32) -> u64 {
        self.serial = self.serial.wrapping_add(1);
        self.current = Some((daily, chart_model::TouchInspection::new(x, y)));
        self.serial
    }

    fn clear(&mut self) {
        self.current = None;
    }

    fn get_mut(&mut self, daily: bool) -> Option<&mut chart_model::TouchInspection> {
        self.current
            .as_mut()
            .filter(|(owner, _)| *owner == daily)
            .map(|(_, touch)| touch)
    }

    fn active(&self, daily: bool) -> bool {
        self.current
            .as_ref()
            .is_some_and(|(owner, touch)| *owner == daily && touch.active)
    }

    fn activate(&mut self, daily: bool, serial: u64) -> Option<(f32, f32)> {
        if self.serial != serial {
            return None;
        }
        self.get_mut(daily)
            .and_then(|touch| touch.activate().then_some(touch.last))
    }

    fn invalidate_recent(&mut self) -> bool {
        if self.current.as_ref().is_some_and(|(daily, _)| !daily) {
            self.clear();
            true
        } else {
            false
        }
    }
}

#[derive(Default)]
struct RecentState {
    source: Vec<PassedWeatherChart>,
    weather_event_revision: u64,
    effect_generation: usize,
}

impl RecentState {
    fn sync(
        &mut self,
        display: &DisplayState,
        history_changed: bool,
        selected: &mut Option<String>,
    ) -> bool {
        let rows = display
            .weather
            .as_ref()
            .map(|w| w.passedchart.as_slice())
            .unwrap_or_default();
        let rows_changed = self.source != rows;
        if history_changed {
            self.effect_generation = self.effect_generation.wrapping_add(1);
        }
        if rows_changed || self.weather_event_revision != display.weather_event_revision {
            *selected = None;
            self.effect_generation = self.effect_generation.wrapping_add(1);
        }
        self.weather_event_revision = display.weather_event_revision;
        if rows_changed {
            self.source = rows.to_vec();
        }
        rows_changed
    }

    fn sync_inspection(
        &mut self,
        display: &DisplayState,
        history_changed: bool,
        selected: &mut Option<String>,
        touch: &mut ChartTouch,
    ) -> (bool, bool) {
        let previous_key = self.effects_key();
        let rows_changed = self.sync(display, history_changed, selected);
        let cancel_hold = previous_key != self.effects_key() && touch.invalidate_recent();
        (rows_changed, cancel_hold)
    }

    fn effects_key(&self) -> (&'static str, usize) {
        ("recent-chart-effects", self.effect_generation)
    }
}

impl EventEmitter<LoadHistory> for Charts {}
impl EventEmitter<ScrollPage> for Charts {}

fn reading(value: Option<f64>) -> String {
    value
        .map(|v| format!("{v:.1} °C"))
        .unwrap_or_else(|| "暂无".into())
}

fn local_day() -> Option<LocalCalendarDay> {
    let now = Local::now();
    LocalCalendarDay::new(now.year(), now.month(), now.day())
}

fn has_daily_reading(point: &DailyTemperaturePoint) -> bool {
    point.max_temperature.is_some_and(f64::is_finite)
        || point.min_temperature.is_some_and(f64::is_finite)
}

/// Expands eligible daily rows into a true calendar-proportional timeline: if `N` calendar days
/// are missing between two measured dates (`(d2 - d1).num_days() == N + 1`), inserts `N` calendar
/// placeholder days (`max = None, min = None`) so the dashed gap spans the exact `N`-day width.
fn daily_timeline_rows(raw_points: &[DailyTemperaturePoint]) -> Vec<DailyTemperaturePoint> {
    let eligible = chart_model::daily_chart_rows(raw_points);
    if eligible.len() <= 1 {
        return eligible;
    }
    let mut timeline: Vec<DailyTemperaturePoint> = Vec::with_capacity(eligible.len());
    for row in eligible {
        if let Some(prev) = timeline.last()
            && let (Ok(d1), Ok(d2)) = (
                chrono::NaiveDate::parse_from_str(&prev.date, "%Y-%m-%d"),
                chrono::NaiveDate::parse_from_str(&row.date, "%Y-%m-%d"),
            )
        {
            let diff = (d2 - d1).num_days();
            if (2..=366).contains(&diff) {
                let gap_forecast = prev.forecast && row.forecast;
                for step in 1..diff {
                    if let Some(missing_date) = d1.checked_add_days(chrono::Days::new(step as u64))
                    {
                        timeline.push(DailyTemperaturePoint {
                            date: missing_date.format("%Y-%m-%d").to_string(),
                            max_temperature: None,
                            min_temperature: None,
                            forecast: gap_forecast,
                        });
                    }
                }
            }
        }
        timeline.push(row);
    }
    timeline
}

fn nearest_measured_index(rows: &[DailyTemperaturePoint], candidate: usize) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let idx = candidate.min(rows.len() - 1);
    if has_daily_reading(&rows[idx]) {
        return Some(idx);
    }
    for offset in 1..rows.len() {
        if let Some(left) = idx.checked_sub(offset)
            && has_daily_reading(&rows[left])
        {
            return Some(left);
        }
        let right = idx + offset;
        if right < rows.len() && has_daily_reading(&rows[right]) {
            return Some(right);
        }
    }
    None
}

fn step_measured_daily_index(
    key: &str,
    selected: Option<usize>,
    rows: &[DailyTemperaturePoint],
) -> Option<usize> {
    if rows.is_empty() {
        return None;
    }
    let current =
        nearest_measured_index(rows, selected.unwrap_or(rows.len() - 1).min(rows.len() - 1))?;
    match key {
        "left" => (0..current)
            .rev()
            .find(|&i| has_daily_reading(&rows[i]))
            .or(Some(current)),
        "right" => ((current + 1)..rows.len())
            .find(|&i| has_daily_reading(&rows[i]))
            .or(Some(current)),
        "home" => (0..rows.len()).find(|&i| has_daily_reading(&rows[i])),
        "end" => (0..rows.len()).rev().find(|&i| has_daily_reading(&rows[i])),
        "enter" | "space" | " " => Some(current),
        _ => None,
    }
}

impl Charts {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            history: History::default(),
            daily_rows: Arc::default(),
            recent: Arc::default(),
            samples: Arc::default(),
            viewport: Viewport::default(),
            viewport_motion: None,
            recent_selected: None,
            daily_inspector: daily::Inspector::default(),
            daily_entrance: Rc::default(),
            daily_subscriptions: Vec::new(),
            focus: [cx.focus_handle(), cx.focus_handle().tab_stop(true)],
            bounds: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            loading: true,
            closed: false,
            occluded: false,
            animation_speed: AnimationSpeed::Standard,
            hold: None,
            touch: ChartTouch::default(),
            daily_extent: None,
            recent_extent: None,
            forecast_boundary: None,
            recent_state: RecentState::default(),
            recent_path: Rc::default(),
            atmosphere: weather_gui_core::presentation::WeatherAtmosphere::Unknown,
        }
    }

    pub fn set_occluded(&mut self, occluded: bool, cx: &mut Context<Self>) {
        if self.occluded == occluded {
            return;
        }
        self.occluded = occluded;
        if occluded {
            self.hold = None;
            self.touch.clear();
            let mut changed = self.daily_inspector.hide();
            if self.recent_selected.take().is_some() {
                changed = true;
            }
            if changed {
                cx.notify();
            }
        }
    }

    pub fn sync(&mut self, display: &DisplayState, cx: &mut Context<Self>) {
        self.animation_speed = display.animation_speed;
        if self.animation_speed.is_disabled() {
            self.viewport_motion = None;
        }
        let history_changed = self.history.station != display.history.station
            || self.history.generation != display.history.generation;
        if history_changed {
            self.viewport_motion = None;
            self.recent_selected = None;
            self.daily_inspector = daily::Inspector::default();
            self.hold = None;
            self.touch.clear();
        }
        let width = self.daily_width();
        if !Arc::ptr_eq(&self.history.points, &display.history.points) {
            self.daily_rows = Arc::new(daily_timeline_rows(&display.history.points));
            self.daily_extent = chart_model::Extent::from_values(
                self.daily_rows
                    .iter()
                    .flat_map(|p| [p.max_temperature, p.min_temperature])
                    .flatten(),
            );
            self.forecast_boundary = self.daily_rows.iter().position(|p| p.forecast);
            // Preserve in-flight right-anchored zoom animation across pagination prepends:
            // `Viewport` anchors by ISO date string so `from` shifts seamlessly with prepended days.
            if let Some((from, _)) = &mut self.viewport_motion {
                from.clamp(&self.daily_rows, width);
            }
        }
        self.daily_entrance
            .borrow_mut()
            .sync(&self.history, &display.history);
        self.daily_inspector.sync(&self.daily_rows);
        self.viewport
            .sync_history(&self.history, &display.history, &self.daily_rows, width);
        self.history = display.history.clone();
        let (rows_changed, cancel_hold) = self.recent_state.sync_inspection(
            display,
            history_changed,
            &mut self.recent_selected,
            &mut self.touch,
        );
        if cancel_hold {
            self.hold = None;
        }
        if rows_changed {
            let (recent, samples) = chart_model::recent(&self.recent_state.source);
            self.recent_extent =
                chart_model::Extent::from_values(recent.iter().filter_map(|p| p.0.temperature));
            self.recent = Arc::new(recent);
            self.samples = Arc::new(samples);
        }
        if matches!(display.phase, Phase::Closing | Phase::Closed) {
            self.hold = None;
            self.touch.clear();
        }
        self.atmosphere = weather_gui_core::presentation::weather_atmosphere(
            crate::weather_view::description(display.weather.as_ref()),
        );
        self.loading = display.phase == Phase::Loading;
        self.closed = matches!(display.phase, Phase::Closing | Phase::Closed);
        self.reach_past(None, cx);
        cx.notify();
    }

    fn len(&self, daily: bool) -> usize {
        if daily {
            self.daily_rows.len()
        } else {
            self.recent.len()
        }
    }

    fn index(&self, daily: bool) -> Option<usize> {
        if daily {
            self.daily_inspector.visible_index(&self.daily_rows)
        } else {
            self.recent_selected
                .as_ref()?
                .parse::<usize>()
                .ok()
                .filter(|i| *i < self.recent.len())
        }
    }

    fn select(&mut self, daily: bool, index: usize, cx: &mut Context<Self>) {
        if daily {
            self.daily_inspector.show(&self.daily_rows, index);
        } else {
            self.recent_selected = Some(index.to_string());
        }
        cx.notify();
    }

    fn daily_focus_changed(&mut self, focused: bool, keyboard: bool, cx: &mut Context<Self>) {
        if self.daily_inspector.focus_changed(
            &self.daily_rows,
            focused,
            keyboard,
            self.touch.active(true),
        ) {
            cx.notify();
        }
    }

    fn bind_daily_events(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.daily_subscriptions.is_empty() {
            return;
        }
        let handle = self.focus[1].clone();
        let owner_window = window.window_handle().window_id();
        let mut previous_size = window.viewport_size();
        self.daily_subscriptions = vec![
            cx.on_focus(&handle, window, |this, window, cx| {
                this.daily_focus_changed(true, window.last_input_was_keyboard(), cx);
            }),
            cx.on_blur(&handle, window, |this, _, cx| {
                this.daily_focus_changed(false, false, cx);
            }),
            cx.observe_keystrokes(move |this, _, window, cx| {
                if window.window_handle().window_id() == owner_window
                    && this.daily_inspector.keyboard_dispatched(
                        &this.daily_rows,
                        this.focus[1].is_focused(window),
                        this.touch.active(true),
                    )
                {
                    cx.notify();
                }
            }),
            cx.observe_window_bounds(window, move |this, window, cx| {
                let next_size = window.viewport_size();
                if this
                    .daily_inspector
                    .window_resized(previous_size, next_size)
                {
                    cx.notify();
                }
                previous_size = next_size;
            }),
        ];
    }

    fn daily_width(&self) -> f32 {
        let width = f32::from(self.bounds[1].get().size.width);
        if width > 0. { width } else { 320. }
    }

    fn motion_duration_secs(&self, base_secs: f32) -> f32 {
        self.animation_speed.scale_secs(base_secs)
    }

    fn presented_viewport(&self) -> (Viewport, bool) {
        let Some((from, started)) = &self.viewport_motion else {
            return (self.viewport.clone(), false);
        };
        let dur = self.motion_duration_secs(0.22);
        if dur <= 0. {
            return (self.viewport.clone(), false);
        }
        let raw_progress = (started.elapsed().as_secs_f32() / dur).min(1.);
        let running = raw_progress < 1.;
        let progress = 1. - (1. - raw_progress).powi(3);
        let width = self.daily_width();
        let mut view = self.viewport.clone();
        view.intervals = from.intervals + (self.viewport.intervals - from.intervals) * progress;
        let start = if (from.intervals - self.viewport.intervals).abs() > 1e-4
            && !self.daily_rows.is_empty()
        {
            let right_edge = width.max(60.) - 30.;
            let from_m = from.metrics(&self.daily_rows, width);
            let to_m = self.viewport.metrics(&self.daily_rows, width);
            let from_right = from_m.clamp_start(from.start(&self.daily_rows))
                + (right_edge - from_m.origin_x()) / from_m.spacing;
            let to_right = to_m.clamp_start(self.viewport.start(&self.daily_rows))
                + (right_edge - to_m.origin_x()) / to_m.spacing;
            let right_anchor = from_right + (to_right - from_right) * progress;
            let view_m = view.metrics(&self.daily_rows, width);
            right_anchor - (right_edge - view_m.origin_x()) / view_m.spacing
        } else {
            from.start(&self.daily_rows)
                + (self.viewport.start(&self.daily_rows) - from.start(&self.daily_rows)) * progress
        };
        view.set(&self.daily_rows, start, width);
        (view, running)
    }

    fn zoom_daily(&mut self, input: DailyZoom, cx: &mut Context<Self>) {
        let (from, _) = self.presented_viewport();
        self.viewport
            .zoom(&self.daily_rows, self.daily_width(), input);
        self.viewport_motion =
            (!self.animation_speed.is_disabled()).then(|| (from, Instant::now()));
        self.reach_past(None, cx);
    }

    fn reset_daily_viewport(&mut self) {
        if self.daily_rows.is_empty() {
            return;
        }
        let (from, _) = self.presented_viewport();
        self.viewport = Viewport::default();
        self.viewport
            .initialize(&self.daily_rows, self.daily_width());
        self.viewport_motion =
            (!self.animation_speed.is_disabled()).then(|| (from, Instant::now()));
    }

    fn pan_daily(&mut self, delta: f32, smooth: bool) {
        let (from, _) = self.presented_viewport();
        self.viewport
            .pan(&self.daily_rows, delta, self.daily_width());
        self.viewport_motion =
            (smooth && !self.animation_speed.is_disabled()).then(|| (from, Instant::now()));
    }

    fn reach_past(&self, horizontal_input: Option<f32>, cx: &mut Context<Self>) {
        if history_boundary_request(
            &self.history,
            self.closed,
            self.viewport
                .metrics(&self.daily_rows, self.daily_width())
                .clamp_start(self.viewport.start(&self.daily_rows)),
            horizontal_input,
        ) {
            cx.emit(LoadHistory);
        }
    }

    fn pointer(&mut self, daily: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        if self.occluded {
            return;
        }
        let (vp, _) = self.presented_viewport();
        if let Some(selection) = pointer_selection_rows(
            position,
            self.bounds[usize::from(daily)].get(),
            daily,
            &vp,
            &self.daily_rows,
            self.recent.len(),
        ) {
            if daily {
                if let Ok(index) = self.daily_rows.binary_search_by(|p| p.date.cmp(&selection)) {
                    self.daily_inspector.show(&self.daily_rows, index);
                }
            } else {
                self.recent_selected = Some(selection);
            }
            cx.notify();
        }
    }

    fn touch_event(&mut self, daily: bool, event: &TouchDragEvent, cx: &mut Context<Self>) {
        match event.phase {
            TouchPhase::Started => {
                let serial = self.touch.start(
                    daily,
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                );
                self.hold = Some(cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(Duration::from_millis(chart_model::LONG_PRESS_MS))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        let position = this.touch.activate(daily, serial);
                        if let Some((x, y)) = position {
                            this.pointer(daily, point(px(x), px(y)), cx);
                        }
                    });
                }));
            }
            TouchPhase::Moved => {
                if let Some(touch) = self.touch.get_mut(daily) {
                    let dy = f32::from(event.position.y) - touch.last.1;
                    let dx = touch.moved(f32::from(event.position.x), f32::from(event.position.y));
                    if touch.active {
                        self.pointer(daily, event.position, cx);
                    } else if touch.cancelled {
                        self.hold = None;
                        if dy.abs() > dx.abs() {
                            cx.emit(ScrollPage(dy));
                        } else if daily && dx.is_finite() && dx != 0. {
                            self.pan_daily(dx, false);
                            self.reach_past(Some(dx), cx);
                            cx.notify();
                        }
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                let was_active = self.touch.active(daily);
                if self.touch.get_mut(daily).is_some() {
                    self.hold = None;
                    self.touch.clear();
                }
                if daily {
                    if was_active {
                        self.daily_inspector.hide();
                    }
                } else {
                    self.recent_selected = None;
                }
                cx.notify();
            }
        }
    }

    fn inspect(&self, daily: bool) -> String {
        let Some(index) = self.index(daily) else {
            if daily {
                return daily::INSPECTION_LABEL.into();
            }
            return "悬停或按左右方向键查看近期实况温度观测".into();
        };
        if daily {
            daily::TooltipContent::selected(&self.daily_rows, Some(index), local_day())
                .expect("selected daily row")
                .accessible_name()
        } else {
            let p = &self.recent[index].0;
            format!(
                "{} · 观测 {}",
                multi_day_date_time_label(p.time.as_deref(), local_day()),
                reading(p.temperature)
            )
        }
    }

    fn plot(&self, daily: bool, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let slot = usize::from(daily);
        let points = self.daily_rows.clone();
        let recent = self.recent.clone();
        let samples = self.samples.clone();
        let motion_disabled = cx.reduce_motion() || self.animation_speed.is_disabled();
        let (viewport, moving) = if motion_disabled {
            (self.viewport.clone(), false)
        } else {
            self.presented_viewport()
        };
        let start = if daily { viewport.start(&points) } else { 0. };
        let intervals = if daily {
            viewport.intervals.max(1.)
        } else {
            recent.len().saturating_sub(1).max(1) as f32
        };
        let bounds_cell = self.bounds[slot].clone();
        let selected = self.index(daily);
        let extent = if daily {
            self.daily_extent
        } else {
            self.recent_extent
        }
        .unwrap_or_default();
        let len = self.len(daily);
        let forecast_boundary = self.forecast_boundary;
        let palette = Palette::new(cx.theme().mode.is_dark(), self.atmosphere);
        let cache = self.recent_path.clone();
        let effects_key = self.recent_state.effects_key();
        let tooltip_data = (!daily)
            .then(|| {
                selected.and_then(|i| {
                    self.recent
                        .get(i)
                        .and_then(|p| p.0.temperature.map(|v| (i, p.0.time.clone(), v)))
                })
            })
            .flatten();
        let daily_tooltip = daily
            .then(|| daily::TooltipContent::selected(&points, selected, local_day()))
            .flatten();
        let tooltip_clip = daily.then(daily::TooltipAncestorClip::default);
        let captured_tooltip_clip = tooltip_clip.clone();
        let tooltip_rows = points.clone();
        let daily_rows = points.clone();
        let daily_fade = self.daily_inspector.fade.clone();
        let daily_entrance = self.daily_entrance.clone();
        let recent_len = recent.len();
        let view = cx.entity().downgrade();
        let measure_view = view.clone();

        let drawing = canvas(
            move |bounds, window, cx| {
                bounds_cell.set(bounds);
                if daily && moving {
                    window.request_animation_frame();
                }
                let geometry = PlotGeometry {
                    bounds,
                    start: if daily {
                        DailyMetrics::new(f32::from(bounds.size.width), intervals, len)
                            .clamp_start(start)
                    } else {
                        start
                    },
                    intervals,
                    len,
                };
                if daily {
                    let _ = measure_view.update(cx, |this, _| {
                        this.viewport
                            .clamp(&this.daily_rows, f32::from(bounds.size.width));
                    });
                }

                let effects = (!daily).then(|| {
                    window.use_keyed_state(effects_key, cx, |_, _| recent::Effects::default())
                });
                let entrance = effects.as_ref().map(|effects| {
                    effects.update(cx, |effects, cx| {
                        effects.sample(cx.background_executor().now(), motion_disabled)
                    })
                });
                if entrance.is_some_and(|e| e.running) {
                    window.request_animation_frame();
                }

                let recent_inspector = effects.as_ref().and_then(|effects| {
                    effects.update(cx, |effects, cx| {
                        let (opacity, running) = effects.inspector.sample(
                            selected,
                            cx.background_executor().now(),
                            motion_disabled,
                        );
                        if running {
                            window.request_animation_frame();
                        }
                        effects.inspector.selected.map(|idx| (idx, opacity))
                    })
                });

                if let Some(content) = daily_tooltip
                    && let Some(anchor) =
                        daily::tooltip_anchor(&geometry, &tooltip_rows, selected, extent)
                {
                    let target = daily::tooltip_bounds(bounds);
                    let mut tip =
                        daily::tooltip(content, palette, target.size.width).into_any_element();
                    let measured = tip.layout_as_root(
                        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                        window,
                        cx,
                    );
                    let origin = daily::tooltip_origin(anchor, target, measured);
                    let ancestor_clip = captured_tooltip_clip.as_ref().expect("daily plot").get();
                    window.defer_draw(tip, origin, 4, Some(ancestor_clip));
                }

                let recent_tooltip = tooltip_data.map(|(i, time, value)| {
                    let time = time
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| multi_day_date_time_label(Some(s), local_day()))
                        .unwrap_or_else(|| format!("第 {} 个时段", i + 1));
                    let mut tip = recent::tooltip(time, value, palette, bounds.size.width);
                    let measured = tip.layout_as_root(
                        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                        window,
                        cx,
                    );
                    let g = recent::Geometry {
                        bounds,
                        len: recent_len,
                        extent,
                    };
                    let origin = recent::tooltip_origin(
                        bounds.origin + point(px(g.x(i as f32)), px(g.y(value))),
                        bounds,
                        measured,
                    );
                    tip.prepaint_at(origin, window, cx);
                    tip
                });

                let daily_entrance_frame = daily.then(|| {
                    let frame = daily_entrance.borrow_mut().sample(
                        &geometry,
                        &daily_rows,
                        extent,
                        cx.background_executor().now(),
                        motion_disabled,
                    );
                    if frame.running {
                        window.request_animation_frame();
                    }
                    frame
                });

                let daily_inspector_sample = daily.then(|| {
                    let mut fade = daily_fade.borrow_mut();
                    let (opacity, running) = fade.sample(
                        selected.and_then(|i| daily_rows.get(i)),
                        cx.background_executor().now(),
                        motion_disabled,
                    );
                    if running {
                        window.request_animation_frame();
                    }
                    fade.active_row(&daily_rows)
                        .map(|(idx, row)| (idx, row.clone(), opacity))
                });

                (
                    geometry,
                    entrance,
                    recent_tooltip,
                    recent_inspector,
                    daily_inspector_sample.flatten(),
                    daily_entrance_frame,
                )
            },
            move |bounds,
                  (
                geometry,
                entrance,
                recent_tooltip,
                recent_inspector,
                daily_inspector_sample,
                daily_entrance_frame,
            ),
                  window,
                  cx| {
                if !daily {
                    recent::paint(
                        recent::PaintInput {
                            geometry: &recent::Geometry {
                                bounds,
                                len: recent.len(),
                                extent,
                            },
                            rows: &recent,
                            samples: &samples,
                            inspector: recent_inspector,
                        },
                        entrance.expect("recent prepaint samples entrance"),
                        palette,
                        &mut cache.borrow_mut(),
                        window,
                        cx,
                    );
                } else {
                    window.with_content_mask(Some(geometry.mask()), |window| {
                        let entrance = daily_entrance_frame
                            .as_ref()
                            .expect("daily prepaint samples entrance");
                        let metrics = geometry.metrics();
                        let (first, last) = metrics.visible_range(geometry.start);
                        let forecast = daily::forecast_annotation(
                            &geometry,
                            points.len(),
                            forecast_boundary,
                            palette,
                        );
                        let forecast_label_x = forecast.as_ref().map(|f| f.label_x);
                        if let Some(forecast) = forecast {
                            window.paint_quad(forecast.region);
                            for dash in forecast.boundary {
                                window.paint_path(dash.path, dash.color);
                            }
                        }
                        daily::paint_grid(&geometry, palette, window);
                        daily::paint_dates(
                            &geometry,
                            &points,
                            (first, last),
                            forecast_label_x,
                            palette,
                            window,
                            cx,
                        );
                        for (path, color) in daily::animated_paths(
                            &points,
                            first,
                            last,
                            metrics.spacing,
                            |i, v| entrance.project(&geometry, extent, i, v),
                            palette,
                            entrance,
                        ) {
                            window.paint_path(path, color);
                        }
                        if let Some((idx, row, opacity)) = daily_inspector_sample {
                            daily::paint_inspector(
                                &geometry, &row, idx, opacity, extent, palette, window,
                            );
                        }
                    });
                }
                if let Some(mut tip) = recent_tooltip {
                    tip.paint(window, cx);
                }
                window.on_mouse_event(move |e: &TouchDragEvent, phase, window, cx| {
                    if !phase.bubble() || !bounds.contains(&e.start_position) {
                        return;
                    }
                    if e.phase == TouchPhase::Started {
                        window.prevent_default();
                    }
                    let _ = view.update(cx, |this, cx| {
                        if e.phase == TouchPhase::Started {
                            this.focus[slot].focus(window, cx);
                            if daily {
                                this.daily_focus_changed(true, false, cx);
                            }
                        }
                        this.touch_event(daily, e, cx)
                    });
                });
            },
        )
        .w_full()
        .h(px(if daily { daily::HEIGHT } else { recent::HEIGHT }));

        let chart = div()
            .id(if daily { "daily-chart" } else { "recent-chart" })
            .test_support()
            .role(Role::Group)
            .aria_label(if daily {
                self.inspect(true)
            } else {
                "最近实况温度观测曲线，方向键或指针悬停查看观测点".into()
            })
            .when(daily, |d| {
                d.track_focus(&self.focus[slot])
                    .hover_listener_mode(daily::Inspector::HOVER_MODE)
                    .border_1()
                    .border_color(
                        if self.focus[slot].is_focused(window) && window.last_input_was_keyboard() {
                            palette.accent.opacity(0.6)
                        } else {
                            palette.border
                        },
                    )
                    .bg(palette.fill_subtle)
                    .rounded(px(12.))
                    .overflow_hidden()
            })
            .when(!daily, |d| {
                d.cursor_crosshair()
                    .on_mouse_down(MouseButton::Left, |_, window, cx| {
                        window.prevent_default();
                        cx.stop_propagation();
                    })
            })
            .when(daily, |d| {
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                        this.focus[slot].focus(window, cx);
                        this.daily_focus_changed(true, false, cx);
                        this.pointer(daily, e.position, cx);
                    }),
                )
            })
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| {
                if window.has_active_dialog(cx) {
                    this.set_occluded(true, cx);
                    return;
                }
                this.pointer(daily, e.position, cx)
            }))
            .on_hover(cx.listener(move |this, hovered, window, cx| {
                if this.occluded || window.has_active_dialog(cx) {
                    return;
                }
                if daily {
                    if this
                        .daily_inspector
                        .physical_hover_changed(*hovered, window.last_input_was_touch())
                    {
                        cx.notify();
                    }
                } else if !hovered {
                    this.recent_selected = None;
                    cx.notify();
                }
            }))
            .when(daily, |d| {
                d.on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                    if this.occluded || window.has_active_dialog(cx) {
                        return;
                    }
                    this.focus[slot].focus(window, cx);
                    this.daily_focus_changed(true, false, cx);
                    this.pointer(daily, e.position(), cx);
                }))
            })
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let next_idx = if daily {
                    let active = this.daily_inspector.active_index(&this.daily_rows);
                    step_measured_daily_index(&e.keystroke.key, active, &this.daily_rows)
                } else {
                    key_index(&e.keystroke.key, this.index(false), this.len(false))
                };
                if let Some(i) = next_idx {
                    this.select(daily, i, cx);
                    if daily {
                        this.viewport
                            .reveal(&this.daily_rows, i, this.daily_width());
                        this.reach_past(None, cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .on_pinch(cx.listener(move |this, e: &PinchEvent, _, cx| {
                if daily && this.bounds[slot].get().contains(&e.position) && e.delta.is_finite() {
                    this.zoom_daily(DailyZoom::Pinch(e.delta), cx);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                if daily && this.bounds[slot].get().contains(&e.position) {
                    let delta = e.delta.pixel_delta(px(30.));
                    let dx = f32::from(if e.modifiers.shift && delta.x == px(0.) {
                        delta.y
                    } else {
                        delta.x
                    });
                    if dx.is_finite() && dx != 0. {
                        this.pan_daily(dx, !e.delta.precise());
                        this.reach_past(Some(dx), cx);
                        cx.notify();
                        cx.stop_propagation();
                    }
                }
            }))
            .child(
                div()
                    .flex()
                    .when(daily, |d| d.child(daily::axis(extent, palette)))
                    .child(div().flex_1().min_w_0().child(drawing)),
            )
            .into_any_element();

        if let Some(clip) = tooltip_clip {
            clip.wrap(chart).into_any_element()
        } else {
            chart
        }
    }
}

fn pointer_selection_rows(
    position: Point<Pixels>,
    bounds: Bounds<Pixels>,
    daily: bool,
    viewport: &Viewport,
    rows: &[DailyTemperaturePoint],
    recent_len: usize,
) -> Option<String> {
    if !bounds.contains(&position) {
        return None;
    }
    if !daily {
        return recent::Geometry {
            bounds,
            len: recent_len,
            extent: Default::default(),
        }
        .hit(position)
        .map(|i| i.to_string());
    }
    let (start, intervals, len) = (
        viewport
            .metrics(rows, f32::from(bounds.size.width))
            .clamp_start(viewport.start(rows)),
        viewport.intervals,
        rows.len(),
    );
    let raw_index = hit(
        f32::from(position.x - bounds.left()),
        f32::from(bounds.size.width),
        start,
        intervals,
        len,
    )?;
    let index = nearest_measured_index(rows, raw_index)?;
    let geometry = PlotGeometry {
        bounds,
        start,
        intervals,
        len,
    };
    let point_x = geometry.x(index as f32);
    if point_x < bounds.left() || point_x > bounds.right() {
        return None;
    }
    Some(rows[index].date.clone())
}

struct PlotGeometry {
    bounds: Bounds<Pixels>,
    start: f32,
    intervals: f32,
    len: usize,
}

impl PlotGeometry {
    fn metrics(&self) -> DailyMetrics {
        DailyMetrics::new(f32::from(self.bounds.size.width), self.intervals, self.len)
    }

    fn x(&self, index: f32) -> Pixels {
        self.bounds.left() + px(self.metrics().x(index, self.start))
    }

    fn mask(&self) -> ContentMask<Pixels> {
        ContentMask {
            bounds: self.bounds,
        }
    }
}

pub(crate) struct RecentChart(pub Entity<Charts>);

impl View for RecentChart {
    fn entity_id(&self) -> Option<EntityId> {
        Some(self.0.entity_id())
    }

    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        self.0.update(cx, |this, cx| this.recent_card(window, cx))
    }
}

impl IntoElement for RecentChart {
    type Element = ViewElement<Self>;
    fn into_element(self) -> Self::Element {
        ViewElement::new(self)
    }
}

impl Charts {
    fn recent_card(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let recent_empty = self.recent.len() < 2;
        let p = Palette::new(cx.theme().mode.is_dark(), self.atmosphere);
        let latest_time = self
            .recent
            .last()
            .map(|r| multi_day_date_time_label(r.0.time.as_deref(), local_day()))
            .unwrap_or_default();

        glass_card(p)
            .h_full()
            .flex()
            .flex_col()
            .justify_between()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(section_header("activity", "近期实况气温", p))
                    .when(!latest_time.is_empty(), |d| {
                        d.child(tabular(latest_time, 11., 450.).text_color(p.muted))
                    }),
            )
            .child(
                div()
                    .relative()
                    .flex_1()
                    .min_h(px(148.))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .when(recent_empty, |d| {
                        d.child(
                            label(
                                if self.loading {
                                    "正在读取近期观测序列…"
                                } else {
                                    "暂无连续实况温度观测"
                                },
                                12.5,
                                430.,
                            )
                            .text_center()
                            .text_color(p.muted),
                        )
                    })
                    .when(!recent_empty, |d| d.child(self.plot(false, window, cx)))
                    .child(
                        div()
                            .id("recent-inspector")
                            .test_support()
                            .role(Role::Status)
                            .aria_label(self.inspect(false))
                            .size(px(0.))
                            .overflow_hidden(),
                    ),
            )
    }
}

fn slide_history_retry_available(history: &History, closed: bool) -> bool {
    !closed
        && history.initialized
        && history.more
        && history.pending.is_none()
        && history.station.is_some()
        && history.before.as_ref().is_some_and(|before| {
            chart_model::valid_date(before)
                && history.points.first().is_some_and(|p| before <= &p.date)
        })
        && history.points.iter().any(|p| {
            [p.max_temperature, p.min_temperature]
                .into_iter()
                .flatten()
                .any(f64::is_finite)
        })
}

fn history_boundary_request(
    history: &History,
    closed: bool,
    start: f32,
    horizontal_input: Option<f32>,
) -> bool {
    !closed
        && history.initialized
        && history.more
        && history.pending.is_none()
        && start <= 0.75
        && (history.error.is_none()
            || (horizontal_input.is_some_and(|dx| dx.is_finite() && dx != 0.)
                && slide_history_retry_available(history, closed)))
}

fn daily_source_caption(history: &History, closed: bool) -> &'static str {
    if let Some(request) = &history.pending {
        if request.before.is_some() {
            "正在加载更早历史记录…"
        } else {
            "正在读取历史气温…"
        }
    } else if history.error.is_some() {
        if history.points.is_empty() {
            "历史气温读取未完成"
        } else if slide_history_retry_available(history, closed) {
            "更早历史加载失败 · 继续向左滑动可重试"
        } else {
            "历史分段加载失败 · 可点击重试"
        }
    } else if history.initialized {
        if history.more {
            "横向滚动可加载更早历史"
        } else {
            "已加载全部历史与最新预报"
        }
    } else {
        "实测历史与未来趋势"
    }
}

fn daily_legend(p: Palette) -> Div {
    let [(_, max_color), (_, min_color)] = daily_series_colors(p);
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(px(12.))
        .mt(px(10.))
        .px(px(4.))
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().w(px(12.)).h(px(3.)).rounded_full().bg(max_color))
                        .child(label("最高温", 11., 500.).text_color(p.text_secondary)),
                )
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .child(div().w(px(12.)).h(px(3.)).rounded_full().bg(min_color))
                        .child(label("最低温", 11., 500.).text_color(p.text_secondary)),
                ),
        )
        .child(
            label("横向滚动或双指缩放浏览历史 · 悬停查看单日详情", 11., 420.).text_color(p.muted),
        )
}

impl Render for Charts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.bind_daily_events(window, cx);
        let daily_empty = self.daily_extent.is_none();
        let p = Palette::new(cx.theme().mode.is_dark(), self.atmosphere);
        let source_text = daily_source_caption(&self.history, self.closed);

        let empty_text = if let Some(error) = &self.history.error {
            format!("气温历史读取失败：{error}")
        } else if self.history.pending.is_some() {
            "正在读取历史与预报气温…".into()
        } else {
            "暂无历史或预报气温数据".into()
        };

        glass_card(p)
            .flex()
            .flex_col()
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .mb(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .min_w_0()
                            .child(section_header("thermometer", "每日最高 / 最低气温", p))
                            .child(
                                label(source_text, 11., 430.)
                                    .id("daily-source")
                                    .role(Role::Status)
                                    .truncate()
                                    .text_color(p.muted),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .flex_shrink_0()
                            .when(self.history.error.is_some(), |d| {
                                d.child(
                                    tactile_button(
                                        "history-retry",
                                        ControlVariant::Subtle,
                                        p,
                                        window,
                                        cx,
                                    )
                                    .h(px(26.))
                                    .px(px(10.))
                                    .accessibility_label(HISTORY_RETRY_LABEL)
                                    .disabled(self.closed || self.history.pending.is_some())
                                    .child(label("重试", 11.5, 580.))
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(LoadHistory))),
                                )
                            })
                            .when(self.viewport.explicit_zoom && !daily_empty, |d| {
                                d.child(
                                    tactile_button(
                                        "chart-zoom-reset",
                                        ControlVariant::Ghost,
                                        p,
                                        window,
                                        cx,
                                    )
                                    .h(px(26.))
                                    .px(px(8.))
                                    .accessibility_label("重置图表缩放")
                                    .child(label("重置", 11., 520.).text_color(p.accent))
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.reset_daily_viewport();
                                            cx.notify();
                                        },
                                    )),
                                )
                            })
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(2.))
                                    .p(px(2.))
                                    .rounded(px(8.))
                                    .bg(p.fill_subtle)
                                    .border_1()
                                    .border_color(p.border)
                                    .child(
                                        icon_button(
                                            "chart-zoom-out",
                                            "zoom-out",
                                            13.5,
                                            p,
                                            window,
                                            cx,
                                        )
                                        .size(px(24.))
                                        .rounded(px(6.))
                                        .accessibility_label("缩小气温图表")
                                        .tooltip(|window, cx| {
                                            Tooltip::new("缩小时间跨度（最长一年）")
                                                .build(window, cx)
                                        })
                                        .disabled(
                                            daily_empty
                                                || self.viewport.intervals
                                                    >= chart_model::MAX_DAILY_INTERVALS,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.zoom_daily(DailyZoom::Out, cx);
                                                cx.notify();
                                            }),
                                        ),
                                    )
                                    .child(
                                        icon_button(
                                            "chart-zoom-in",
                                            "zoom-in",
                                            13.5,
                                            p,
                                            window,
                                            cx,
                                        )
                                        .size(px(24.))
                                        .rounded(px(6.))
                                        .accessibility_label("放大气温图表")
                                        .tooltip(|window, cx| {
                                            Tooltip::new("放大时间跨度").build(window, cx)
                                        })
                                        .disabled(daily_empty || self.viewport.intervals <= 1.)
                                        .on_click(
                                            cx.listener(|this, _, _, cx| {
                                                this.zoom_daily(DailyZoom::In, cx);
                                                cx.notify();
                                            }),
                                        ),
                                    ),
                            ),
                    ),
            )
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .min_h(px(196.))
                    .when(daily_empty, |d| {
                        d.flex()
                            .items_center()
                            .justify_center()
                            .child(label(empty_text, 12.5, 430.).text_color(p.muted))
                    })
                    .when(!daily_empty, |d| {
                        d.child(self.plot(true, window, cx))
                            .child(daily_legend(p))
                            .when_some(self.history.error.clone(), |d, error| {
                                d.child(
                                    label(format!("更早气温历史加载失败：{error}"), 11.5, 430.)
                                        .mt(px(8.))
                                        .text_color(p.danger),
                                )
                            })
                    }),
            )
            .child(
                div()
                    .id("daily-inspector")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(self.inspect(true))
                    .size(px(0.))
                    .overflow_hidden(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{
        History, Viewport, daily_timeline_rows, has_daily_reading, history_boundary_request,
        pointer_selection_rows, step_measured_daily_index,
    };
    use gpui_kit::{Bounds, point, px, size};
    use weather_schema::DailyTemperaturePoint;

    #[test]
    fn missing_calendar_days_expand_proportionally_instead_of_single_fixed_slot() {
        let raw = vec![
            DailyTemperaturePoint {
                date: "2026-11-20".into(),
                max_temperature: Some(16.),
                min_temperature: Some(6.),
                forecast: false,
            },
            // Missing 3 full days: Nov 21, Nov 22, Nov 23
            DailyTemperaturePoint {
                date: "2026-11-24".into(),
                max_temperature: Some(12.),
                min_temperature: Some(2.),
                forecast: false,
            },
        ];
        let timeline = daily_timeline_rows(&raw);
        assert_eq!(
            timeline.len(),
            5,
            "missing 3 days between Nov 20 and Nov 24 must occupy 5 calendar slots (indices 0..=4)"
        );
        assert_eq!(timeline[0].date, "2026-11-20");
        assert!(has_daily_reading(&timeline[0]));
        for (idx, expected) in [(1, "2026-11-21"), (2, "2026-11-22"), (3, "2026-11-23")] {
            assert_eq!(timeline[idx].date, expected);
            assert!(!has_daily_reading(&timeline[idx]));
        }
        assert_eq!(timeline[4].date, "2026-11-24");
        assert!(has_daily_reading(&timeline[4]));

        // Keyboard stepping skips unmeasured gap placeholders cleanly
        assert_eq!(
            step_measured_daily_index("left", Some(4), &timeline),
            Some(0)
        );
        assert_eq!(
            step_measured_daily_index("right", Some(0), &timeline),
            Some(4)
        );
    }

    #[test]
    fn boundary_pagination_triggers_near_left_edge_and_retries_only_on_explicit_slide() {
        let mut h = History::default();
        h.reset(Some("北京".into()));
        let req = h.begin().unwrap();
        h.complete(
            &req,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: vec![DailyTemperaturePoint {
                    date: "2026-11-24".into(),
                    max_temperature: Some(12.),
                    min_temperature: Some(2.),
                    forecast: false,
                }],
                next_before_date: Some("2026-11-24".into()),
                has_more_history: true,
            }),
        );
        assert!(history_boundary_request(&h, false, 0.5, None));
        assert!(!history_boundary_request(&h, false, 2.0, None));
        assert!(!history_boundary_request(&h, true, 0.0, Some(10.)));

        let failed = h.begin().unwrap();
        h.complete(&failed, Err("network timeout".into()));
        assert!(!history_boundary_request(&h, false, 0.0, None));
        assert!(history_boundary_request(&h, false, 0.0, Some(16.)));
    }

    #[test]
    fn pointer_hit_testing_selects_visible_date_and_ignores_clipped_points() {
        let rows = (1..=10)
            .map(|d| DailyTemperaturePoint {
                date: format!("2026-11-{d:02}"),
                max_temperature: Some(15.),
                min_temperature: Some(5.),
                forecast: d > 5,
            })
            .collect::<Vec<_>>();
        let mut vp = Viewport::default();
        vp.initialize(&rows, 400.);
        let bounds = Bounds::new(point(px(20.), px(20.)), size(px(400.), px(168.)));
        let hit_date = pointer_selection_rows(point(px(50.), px(60.)), bounds, true, &vp, &rows, 0);
        assert!(hit_date.is_some());
        assert!(
            pointer_selection_rows(point(px(5.), px(60.)), bounds, true, &vp, &rows, 0).is_none()
        );
    }
}
