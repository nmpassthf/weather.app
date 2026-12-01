//! Production charts: bounded visible geometry, original-value inspection and date anchors.
mod daily;
mod recent;

use chrono::{Datelike, Local};
use gpui_kit::{base::plot::PathCache, component::ActiveTheme};
use gpui_kit::{prelude::*, *};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
    sync::Arc,
};
use weather_gui_core::presentation::{
    LocalCalendarDay, TemperaturePlotSample, multi_day_date_time_label,
};
use weather_schema::{DailyTemperaturePoint, PassedWeatherChart};

use crate::{
    chart_model::{self, DailyMetrics, DailyZoom, History, Observation, Viewport, hit, key_index},
    runtime_bridge::{DisplayState, Phase},
};

// Legacy 3e9ba8c styles.css: max uses --warning, min uses --accent.
// Resolve from each render's palette, shared by the painter and legend.
fn daily_series_colors(p: crate::legacy_style::Palette) -> [(bool, Hsla); 2] {
    [(true, p.warning), (false, p.accent)]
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
    viewport_motion: Option<(Viewport, std::time::Instant)>,
    recent_selected: Option<String>,
    daily_inspector: daily::Inspector,
    daily_entrance: Rc<RefCell<daily::Entrance>>,
    daily_subscriptions: Vec<Subscription>,
    focus: [FocusHandle; 2],
    bounds: [Rc<Cell<Bounds<Pixels>>>; 2],
    loading: bool,
    closed: bool,
    hold: Option<Task<()>>,
    touch: ChartTouch,
    daily_extent: Option<chart_model::Extent>,
    recent_extent: Option<chart_model::Extent>,
    forecast_boundary: Option<usize>,
    recent_state: RecentState,
    recent_path: Rc<RefCell<PathCache>>,
    atmosphere: weather_gui_core::presentation::WeatherAtmosphere,
}
/// The shared timer may inspect only the gesture that scheduled it.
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
/// Event identity survives coalesced display updates without treating render/resize as events.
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
            // Legacy renderHistory replaces the inspector along with the animated paths.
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
            // Only daily gains keyboard entry; recent retains its existing policy.
            focus: [cx.focus_handle(), cx.focus_handle().tab_stop(true)],
            bounds: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            loading: true,
            closed: false,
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
    pub fn sync(&mut self, display: &DisplayState, cx: &mut Context<Self>) {
        let history_changed = self.history.station != display.history.station
            || self.history.generation != display.history.generation;
        if history_changed {
            self.viewport_motion = None;
            self.recent_selected = None;
            self.daily_inspector = daily::Inspector::default();
            self.hold = None;
            self.touch.clear();
        }
        if !Arc::ptr_eq(&self.history.points, &display.history.points) {
            self.viewport_motion = None;
            self.daily_rows = Arc::new(chart_model::daily_chart_rows(&display.history.points));
            self.daily_extent = chart_model::Extent::from_values(
                self.daily_rows
                    .iter()
                    .flat_map(|p| [p.max_temperature, p.min_temperature])
                    .flatten(),
            );
            self.forecast_boundary = self.daily_rows.iter().position(|p| p.forecast);
        }
        self.daily_entrance
            .borrow_mut()
            .sync(&self.history, &display.history);
        self.daily_inspector.sync(&self.daily_rows);
        self.viewport.sync_history(
            &self.history,
            &display.history,
            &self.daily_rows,
            self.daily_width(),
        );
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
            // Tab acquisition is observed synchronously, before a MouseMove can
            // overwrite modality ahead of GPUI's deferred focus notification.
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
    fn presented_viewport(&self) -> Viewport {
        let Some((from, started)) = &self.viewport_motion else {
            return self.viewport.clone();
        };
        let progress = (started.elapsed().as_secs_f32() / 0.22).min(1.);
        let progress = 1. - (1. - progress).powi(3);
        let mut view = self.viewport.clone();
        view.intervals = from.intervals + (self.viewport.intervals - from.intervals) * progress;
        let start = from.start(&self.daily_rows)
            + (self.viewport.start(&self.daily_rows) - from.start(&self.daily_rows)) * progress;
        view.set(&self.daily_rows, start, self.daily_width());
        view
    }
    fn zoom_daily(&mut self, input: DailyZoom) {
        let from = self.presented_viewport();
        self.viewport
            .zoom(&self.daily_rows, self.daily_width(), input);
        self.viewport_motion = Some((from, std::time::Instant::now()));
    }
    fn pan_daily(&mut self, delta: f32, smooth: bool) {
        let from = self.presented_viewport();
        self.viewport
            .pan(&self.daily_rows, delta, self.daily_width());
        self.viewport_motion = smooth.then(|| (from, std::time::Instant::now()));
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
        if let Some(selection) = pointer_selection_rows(
            position,
            self.bounds[usize::from(daily)].get(),
            daily,
            &self.presented_viewport(),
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
                        .timer(std::time::Duration::from_millis(chart_model::LONG_PRESS_MS))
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
            return "悬停 / 点按查看真实数据；← → Home End Enter 空格；横向滚动浏览历史".into();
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
        let viewport = if cx.reduce_motion() {
            self.viewport.clone()
        } else {
            self.presented_viewport()
        };
        let moving = self
            .viewport_motion
            .as_ref()
            .is_some_and(|(_, started)| started.elapsed().as_millis() < 220)
            && !cx.reduce_motion();
        let start = if daily { viewport.start(&points) } else { 0. };
        let intervals = if daily {
            viewport.intervals.max(1.)
        } else {
            recent.len().saturating_sub(1).max(1) as f32
        };
        let bounds_cell = self.bounds[slot].clone();
        let selected = self.index(daily);
        // Cached when data changes, never a full-history scan per pointer frame.
        let extent = if daily {
            self.daily_extent
        } else {
            self.recent_extent
        }
        .unwrap_or_default();
        let len = self.len(daily);
        let forecast_boundary = self.forecast_boundary;
        let palette = crate::legacy_style::Palette::new(cx.theme().mode.is_dark(), self.atmosphere);
        let cache = self.recent_path.clone();
        let effects_key = self.recent_state.effects_key();
        let inspector_rows = recent.clone();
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
                    // Normalize only the extent-clamped anchor at the actual measured
                    // width. No notify, history request, or render/resize retry loop.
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
                        effects.sample(cx.background_executor().now(), cx.reduce_motion())
                    })
                });
                if entrance.is_some_and(|e| e.running) {
                    window.request_animation_frame();
                }
                if let Some(content) = daily_tooltip
                    && let Some(anchor) =
                        daily::tooltip_anchor(&geometry, &tooltip_rows, selected, extent)
                {
                    let target = daily::tooltip_bounds(bounds);
                    let mut tooltip =
                        daily::tooltip(content, palette, target.size.width).into_any_element();
                    let measured = tooltip.layout_as_root(
                        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                        window,
                        cx,
                    );
                    let origin = daily::tooltip_origin(anchor, target, measured);
                    // Escape only the daily plot mask, not weather-scroll or
                    // any enclosing clip. Capture comes from before chart overflow.
                    let ancestor_clip = captured_tooltip_clip.as_ref().expect("daily plot").get();
                    window.defer_draw(tooltip, origin, 4, Some(ancestor_clip));
                }
                let tooltip = tooltip_data.map(|(i, time, value)| {
                    let time = time
                        .as_deref()
                        .filter(|s| !s.trim().is_empty())
                        .map(|s| multi_day_date_time_label(Some(s), local_day()))
                        .unwrap_or_else(|| format!("第 {} 个时段", i + 1));
                    let mut tooltip = recent::tooltip(time, value, palette, bounds.size.width);
                    let measured = tooltip.layout_as_root(
                        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
                        window,
                        cx,
                    );
                    let geometry = recent::Geometry {
                        bounds,
                        len: recent_len,
                        extent,
                    };
                    let origin = recent::tooltip_origin(
                        bounds.origin + point(px(geometry.x(i as f32)), px(geometry.y(value))),
                        bounds,
                        measured,
                    );
                    tooltip.prepaint_at(origin, window, cx);
                    tooltip
                });
                let inspector = effects.as_ref().and_then(|effects| {
                    effects.update(cx, |effects, cx| {
                        recent::inspector(
                            &recent::Geometry {
                                bounds,
                                len: recent_len,
                                extent,
                            },
                            &inspector_rows,
                            selected,
                            effects,
                            palette,
                            window,
                            cx,
                        )
                    })
                });
                let daily_entrance = daily.then(|| {
                    let frame = daily_entrance.borrow_mut().sample(
                        &geometry,
                        &daily_rows,
                        extent,
                        cx.background_executor().now(),
                        cx.reduce_motion(),
                    );
                    if frame.running {
                        window.request_animation_frame();
                    }
                    frame
                });
                let daily_inspector = daily
                    .then(|| {
                        daily::inspector(
                            daily::InspectorInput {
                                geometry: &geometry,
                                rows: &daily_rows,
                                selected,
                            },
                            &mut daily_fade.borrow_mut(),
                            extent,
                            palette,
                            window,
                            cx,
                        )
                    })
                    .flatten();
                (
                    geometry,
                    entrance,
                    tooltip,
                    inspector,
                    daily_inspector,
                    daily_entrance,
                )
            },
            move |bounds,
                  (geometry, entrance, tooltip, inspector, daily_inspector, daily_entrance),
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
                        },
                        entrance.expect("recent prepaint samples entrance"),
                        palette,
                        &mut cache.borrow_mut(),
                        window,
                        cx,
                    );
                } else {
                    window.with_content_mask(Some(geometry.mask()), |window| {
                        let entrance = daily_entrance
                            .as_ref()
                            .expect("daily prepaint samples entrance");
                        let (first, last) = geometry.metrics().visible_range(geometry.start);
                        if let Some(forecast) = daily::forecast_annotation(
                            &geometry,
                            points.len(),
                            forecast_boundary,
                            palette,
                        ) {
                            window.paint_quad(forecast.region);
                            for dash in forecast.boundary {
                                window.paint_path(dash.path, dash.color);
                            }
                        }
                        daily::paint_grid(&geometry, points.len(), palette, window);
                        daily::paint_dates(&geometry, &points, first, last, palette, window, cx);
                        for (path, color) in daily::animated_paths(
                            &points,
                            first,
                            last,
                            |i, v| entrance.project(&geometry, &points, extent, i, v),
                            palette,
                            entrance,
                        ) {
                            window.paint_path(path, color);
                        }
                        if let Some(mut inspector) = daily_inspector {
                            inspector.paint(window, cx);
                        }
                    });
                }
                if let Some(mut inspector) = inspector {
                    inspector.paint(window, cx);
                }
                if let Some(mut tooltip) = tooltip {
                    tooltip.paint(window, cx);
                }
                // Claim the raw direct-touch stream before GPUI's platform 500ms/8px
                // recognizer, so the legacy 420ms/10px contract is under our control.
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
                "最近十八次真实温度观测，方向键选择观测".into()
            })
            .when(daily, |d| {
                d.track_focus(&self.focus[slot])
                    .hover_listener_mode(daily::Inspector::HOVER_MODE)
                    .border_1()
                    .border_color(
                        if self.focus[slot].is_focused(window) && window.last_input_was_keyboard() {
                            palette.accent.opacity(0.5)
                        } else {
                            transparent_black()
                        },
                    )
                    .bg(palette.solid.opacity(0.55))
                    .rounded(px(10.))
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
                        if daily {
                            this.daily_focus_changed(true, false, cx);
                        }
                        this.pointer(daily, e.position, cx);
                    }),
                )
            })
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                this.pointer(daily, e.position, cx)
            }))
            .on_hover(cx.listener(move |this, hovered, window, cx| {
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
                    this.focus[slot].focus(window, cx);
                    if daily {
                        this.daily_focus_changed(true, false, cx);
                    }
                    this.pointer(daily, e.position(), cx);
                }))
            })
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                let active = if daily {
                    this.daily_inspector.active_index(&this.daily_rows)
                } else {
                    this.index(false)
                };
                if let Some(i) = key_index(&e.keystroke.key, active, this.len(daily)) {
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
                    this.zoom_daily(DailyZoom::Pinch(e.delta));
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
                    // Old scroll column reserves chartHeight + 16px; labels
                    // now live inside the 148px plot rather than a second row.
                    .when(daily, |d| d.pb(px(16.)).child(daily::axis(extent, palette)))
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
/// Pointer inspection has no mutable viewport or event context: only keyboard
/// navigation may reveal a selected point or ask for older history.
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
    let index = hit(
        f32::from(position.x - bounds.left()),
        f32::from(bounds.size.width),
        start,
        intervals,
        len,
    )?;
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

// Preserve the unrelated recent CPU test's adapter without giving production
// daily consumers a raw History index space.
#[cfg(test)]
fn pointer_selection(
    position: Point<Pixels>,
    bounds: Bounds<Pixels>,
    daily: bool,
    viewport: &Viewport,
    history: &History,
    recent_len: usize,
) -> Option<String> {
    pointer_selection_rows(
        position,
        bounds,
        daily,
        viewport,
        &chart_model::daily_chart_rows(&history.points),
        recent_len,
    )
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

/// Two display slots retain one chart entity, request identity and focus state.
/// Distinct parent element IDs scope this entity's per-slot element state.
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
        let p = crate::legacy_style::Palette::new(cx.theme().mode.is_dark(), self.atmosphere);
        use crate::legacy_style::{kicker, label};
        div()
            .min_w_0()
            .h_full()
            .font_features(FontFeatures(Arc::new(vec![("tnum".into(), 1)])))
            .p(px(22.))
            .border_1()
            .border_color(p.line)
            .bg(p.solid)
            .rounded(px(22.))
            .rounded_tr(px(8.))
            .shadow(vec![p.detail_shadow()])
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(18.))
                    .mb(px(16.))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .child(kicker("过去观测", p))
                            .child(label("温度变化", 18., 720.)),
                    )
                    .child(
                        label(
                            self.recent
                                .last()
                                .map(|r| {
                                    multi_day_date_time_label(r.0.time.as_deref(), local_day())
                                })
                                .unwrap_or_default(),
                            10.,
                            400.,
                        )
                        .text_color(p.muted),
                    ),
            )
            .child(
                div()
                    .relative()
                    .min_h(px(139.))
                    .when(recent_empty, |d| {
                        d.child(if self.loading {
                            div()
                                .h(px(108.))
                                .flex()
                                .items_center()
                                .justify_center()
                                .text_color(p.muted)
                                .child("—")
                        } else {
                            div()
                                .my(px(20.))
                                .text_size(px(11.))
                                .text_center()
                                .text_color(p.muted)
                                .child("暂无连续观测数据")
                        })
                    })
                    .when(!recent_empty, |d| {
                        d.child(self.plot(false, window, cx)).child(
                            label("悬停 / 长按查看", 10., 400.)
                                .mt(px(9.))
                                .pl(px(28.))
                                .text_color(p.muted.opacity(0.78)),
                        )
                    })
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
// Daily card surface only: legacy styles.css .daily-temperature-* (3e9ba8c).
// The enclosing weather slot owns placement, not another card border/fill.
fn daily_card_surface(p: crate::legacy_style::Palette) -> Div {
    div()
        .min_w_0()
        .p(px(16.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface_muted.opacity(0.80))
        .text_color(p.text)
        .rounded(px(16.))
        .rounded_br(px(5.))
}

// Failed pagination can only resume on a new horizontal user input, never on
// sync/render. History::begin remains the sole owner of clearing the error.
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

fn daily_source(history: &History, closed: bool) -> &'static str {
    if let Some(request) = &history.pending {
        if request.before.is_some() {
            "正在加载更早历史…"
        } else {
            "正在读取历史…"
        }
    } else if history.error.is_some() {
        if history.points.is_empty() {
            // Legacy leaves the first-request source unchanged on failure.
            "正在读取历史…"
        } else if slide_history_retry_available(history, closed) {
            "历史分段加载失败 · 可重试滑动"
        } else {
            "历史分段加载失败 · 请点击「历史加载失败 · 重试」"
        }
    } else if history.initialized {
        if history.more {
            "DB 历史分段加载 · 最新预报"
        } else {
            "DB 全部历史 · 最新预报"
        }
    } else {
        "DB 历史 · 最新预报"
    }
}

fn daily_header(source: &'static str, p: crate::legacy_style::Palette) -> Div {
    use crate::legacy_style::{kicker, label};
    div()
        .flex()
        .min_w_0()
        .items_end()
        .justify_between()
        .gap(px(16.))
        .mb(px(10.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(4.))
                .child(kicker("历史与预测", p))
                .child(label("每日最高 / 最低气温", 13., 700.)),
        )
        .child(
            label(source, 9., 400.)
                .id("daily-source")
                .role(Role::Status)
                .flex_shrink_0()
                .text_color(p.muted),
        )
}

fn daily_empty_state(history: &History) -> (bool, String) {
    if let Some(error) = &history.error {
        (false, format!("气温历史读取失败：{error}"))
    } else if history.pending.is_some() {
        (true, "—".into())
    } else {
        (false, "暂无历史/预报气温数据".into())
    }
}

fn daily_placeholder(loading: bool, text: String, p: crate::legacy_style::Palette) -> Div {
    div()
        .text_color(p.muted)
        .when(loading, |d| {
            d.h(px(108.)).flex().items_center().justify_center()
        })
        .when(!loading, |d| d.my(px(20.)).text_size(px(11.)).text_center())
        .child(text)
}

fn daily_legend(p: crate::legacy_style::Palette) -> Div {
    let [(_, max_color), (_, min_color)] = daily_series_colors(p);
    div()
        .flex()
        .gap(px(12.))
        .mt(px(6.))
        .pl(px(28.))
        .text_size(px(10.))
        .text_color(p.muted)
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(5.))
                .child(daily_swatch(max_color))
                .child("最高温")
                .child(daily_swatch(min_color).ml(px(5.)))
                .child("最低温"),
        )
        .child(div().opacity(0.78).child("左右滑动 · 悬停 / 长按查看"))
}

fn daily_swatch(color: Hsla) -> Div {
    div()
        .w(px(13.))
        .h(px(3.))
        .flex_shrink_0()
        .rounded_full()
        .bg(color)
}

impl Render for Charts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use crate::legacy_style::{Palette, ShellControl, shell_button};
        self.bind_daily_events(window, cx);
        let daily_empty = self.daily_extent.is_none();
        let p = Palette::new(cx.theme().mode.is_dark(), self.atmosphere);
        let (loading, empty_text) = daily_empty_state(&self.history);
        daily_card_surface(p)
            .child(
                daily_header(daily_source(&self.history, self.closed), p).child(
                    div()
                        .flex()
                        .gap(px(4.))
                        .when(self.history.error.is_some(), |d| {
                            d.child(
                                shell_button("history-retry", p, ShellControl::Quiet, window, cx)
                                    .child("重试")
                                    .accessibility_label(HISTORY_RETRY_LABEL)
                                    .disabled(self.closed || self.history.pending.is_some())
                                    .on_click(cx.listener(|_, _, _, cx| cx.emit(LoadHistory))),
                            )
                        })
                        .child(
                            shell_button("chart-zoom-out", p, ShellControl::Quiet, window, cx)
                                .size(px(26.))
                                .p_0()
                                .rounded(px(7.))
                                .child("−")
                                .accessibility_label("缩小气温图表")
                                .disabled(daily_empty)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.zoom_daily(DailyZoom::Out);
                                    cx.notify();
                                })),
                        )
                        .child(
                            shell_button("chart-zoom-in", p, ShellControl::Quiet, window, cx)
                                .size(px(26.))
                                .p_0()
                                .rounded(px(7.))
                                .child("+")
                                .accessibility_label("放大气温图表")
                                .disabled(daily_empty)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.zoom_daily(DailyZoom::In);
                                    cx.notify();
                                })),
                        ),
                ),
            )
            .child(
                div()
                    .relative()
                    .min_w_0()
                    .min_h(px(184.))
                    .when(daily_empty, |d| {
                        d.child(daily_placeholder(loading, empty_text, p))
                    })
                    .when(!daily_empty, |d| {
                        d.child(self.plot(true, window, cx))
                            .child(daily_legend(p))
                            .when_some(self.history.error.clone(), |d, error| {
                                // Preserve the existing visible error detail;
                                // legacy used a toast, outside this surface batch.
                                d.child(daily_placeholder(
                                    false,
                                    format!("更早气温历史加载失败：{error}"),
                                    p,
                                ))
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
    use super::RecentState;
    use super::{History, PlotGeometry, Viewport, key_index, pointer_selection_rows};
    use crate::chart_model::daily_chart_rows;
    use crate::runtime_bridge::{DisplayState, apply_engine_event, apply_weather_reply};
    use gpui_kit::{Bounds, Pixels, point, px, size};
    use std::sync::Arc;
    use weather_gui_core::GuiEngineEvent;
    use weather_schema::{PassedWeatherChart, StationRef, WeatherSnapshot};

    #[test]
    fn daily_eligible_projection_raw_pages_keep_loading_and_entrance_identity() {
        use super::{daily_source, history_boundary_request};
        let mut h = History::default();
        h.reset(Some("北京".into()));
        let reset = h.clone();
        let mut viewport = Viewport::default();
        let mut entrance = super::daily::Entrance::default();
        // No new pause: even consecutive all-missing raw pages remain eligible
        // for existing boundary dispatch, including keyboard reach_past(None).
        for day in [24, 23, 22] {
            let previous = h.clone();
            let request = h.begin().unwrap();
            assert!(!history_boundary_request(&h, false, 0., None));
            assert!(h.begin().is_none());
            let date = format!("2026-11-{day}");
            h.complete(
                &request,
                Ok(weather_schema::GetTemperatureHistoryResponse {
                    points: vec![weather_schema::DailyTemperaturePoint {
                        date: date.clone(),
                        forecast: true,
                        ..Default::default()
                    }],
                    next_before_date: Some(date.clone()),
                    has_more_history: true,
                }),
            );
            let rows = daily_chart_rows(&h.points);
            assert!(rows.is_empty());
            entrance.sync(&previous, &h);
            viewport.sync_history(&previous, &h, &rows, 640.);
            assert_eq!(viewport.intervals, 0.);
            assert_eq!(viewport.date, None);
            assert_eq!(h.points.len(), (25 - day) as usize);
            assert_eq!(h.accepted_request.as_ref(), Some(&request));
            assert_eq!(h.before.as_ref(), Some(&date));
            assert!(h.more && h.initialized);
            for input in [None, Some(12.)] {
                assert!(history_boundary_request(&h, false, 0., input));
                assert!(!history_boundary_request(&h, true, 0., input));
            }
        }
        let previous = h.clone();
        let failed = h.begin().unwrap();
        h.complete(&failed, Err("offline".into()));
        entrance.sync(&previous, &h);
        assert_eq!(h.accepted_request, previous.accepted_request);
        for input in [None, Some(0.), Some(f32::NAN), Some(12.)] {
            assert!(!history_boundary_request(&h, false, 0., input));
        }
        assert!(daily_source(&h, false).contains("重试"));
        let previous = h.clone();
        let retry = h.begin().unwrap(); // explicit load remains available
        assert_ne!(retry.id, failed.id);
        assert_eq!(retry.before, failed.before);
        h.complete(
            &retry,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: (1..=21)
                    .map(|day| weather_schema::DailyTemperaturePoint {
                        date: format!("2026-11-{day:02}"),
                        max_temperature: Some(0.),
                        min_temperature: None,
                        forecast: day >= 11,
                    })
                    .collect(),
                next_before_date: Some("2026-11-01".into()),
                has_more_history: true,
            }),
        );
        let rows = daily_chart_rows(&h.points);
        viewport.sync_history(&previous, &h, &rows, 640.);
        assert_eq!(rows.len(), 21);
        assert_eq!(viewport.intervals, 9.);
        assert_eq!(viewport.date.as_deref(), Some("2026-11-09"));
        let g = PlotGeometry {
            bounds: Bounds::new(point(px(0.), px(0.)), size(px(640.), px(148.))),
            start: viewport.start(&rows),
            intervals: viewport.intervals,
            len: rows.len(),
        };
        let extent = super::chart_model::Extent { min: -1., max: 1. };
        for before in [&previous, &reset] {
            // ordinary and coalesced pagination
            entrance.sync(before, &h);
            assert!(
                !entrance
                    .sample(&g, &rows, extent, std::time::Instant::now(), false)
                    .running
            );
        }
        // An accepted missing-only page with unchanged projection still cancels.
        let (initial, mut finite) = daily_default_span_history();
        entrance.sync(&initial, &finite);
        let finite_rows = daily_chart_rows(&finite.points);
        let g = daily_default_span_geometry(
            &finite,
            &Viewport {
                intervals: 6.,
                ..Default::default()
            },
            640.,
        );
        assert!(
            entrance
                .sample(&g, &finite_rows, extent, std::time::Instant::now(), false)
                .running
        );
        let previous = finite.clone();
        let request = finite.begin().unwrap();
        finite.complete(
            &request,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: vec![weather_schema::DailyTemperaturePoint {
                    date: "2026-10-31".into(),
                    ..Default::default()
                }],
                next_before_date: Some("2026-10-31".into()),
                has_more_history: true,
            }),
        );
        assert_eq!(daily_chart_rows(&finite.points), finite_rows);
        entrance.sync(&previous, &finite);
        assert!(
            !entrance
                .sample(&g, &finite_rows, extent, std::time::Instant::now(), false)
                .running
        );
        assert!(history_boundary_request(&finite, false, 0., None));
    }

    fn daily_default_span_history() -> (History, History) {
        let mut h = History::default();
        h.reset(Some("北京".into()));
        let before = h.clone();
        let request = h.begin().unwrap();
        h.complete(
            &request,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: (1..=7)
                    .map(|day| weather_schema::DailyTemperaturePoint {
                        date: format!("2026-11-{day:02}"),
                        max_temperature: Some(20.),
                        min_temperature: Some(-5.),
                        forecast: true,
                    })
                    .collect(),
                has_more_history: true,
                next_before_date: Some("2026-11-01".into()),
            }),
        );
        (before, h)
    }
    fn daily_default_span_prepend(h: &mut History) {
        let request = h.begin().unwrap();
        assert!(request.before.is_some());
        h.complete(
            &request,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: (1..=31)
                    .map(|day| weather_schema::DailyTemperaturePoint {
                        date: format!("2026-10-{day:02}"),
                        max_temperature: Some(19.),
                        min_temperature: Some(-6.),
                        forecast: false,
                    })
                    .collect(),
                has_more_history: true,
                next_before_date: Some("2026-10-01".into()),
            }),
        );
        assert_eq!(h.accepted_request.as_ref(), Some(&request));
    }
    fn daily_default_span_geometry(h: &History, v: &Viewport, width: f32) -> PlotGeometry {
        let rows = daily_chart_rows(&h.points);
        PlotGeometry {
            bounds: Bounds::new(point(px(0.), px(0.)), size(px(width), px(148.))),
            start: v.metrics(&rows, width).clamp_start(v.start(&rows)),
            intervals: v.intervals,
            len: rows.len(),
        }
    }

    // Match Scenario::state's direct publication without inventing acceptance.
    fn daily_fixture_history(len: usize, forecast: usize) -> History {
        let first = chrono::NaiveDate::from_ymd_opt(2026, 6, 17).unwrap();
        let mut history = History::default();
        history.station = Some("北京".into());
        history.initialized = true;
        history.points = Arc::new(
            (0..len)
                .map(|i| weather_schema::DailyTemperaturePoint {
                    date: (first + chrono::Days::new(i as u64)).to_string(),
                    max_temperature: Some(20.),
                    min_temperature: Some(-5.),
                    forecast: i >= forecast,
                })
                .collect(),
        );
        history
    }

    fn daily_fixture_sync(
        previous: &History,
        next: &History,
        viewport: &mut Viewport,
        entrance: &mut super::daily::Entrance,
    ) {
        assert!(next.initialized);
        assert!(next.accepted_request.is_none());
        assert!(next.pending.is_none());
        // Charts::sync ordering and its unmeasured width fallback, followed by
        // the actual measured-prepaint normalization. No App/Window is needed.
        let rows = daily_chart_rows(&next.points);
        entrance.sync(previous, next);
        viewport.sync_history(previous, next, &rows, 320.);
        viewport.clamp(&rows, 640.);
        assert!(
            !entrance
                .sample(
                    &daily_default_span_geometry(next, viewport, 640.),
                    &rows,
                    crate::chart_model::Extent { min: -5., max: 20. },
                    std::time::Instant::now(),
                    false,
                )
                .running
        );
    }

    #[test]
    fn daily_eligible_projection_direct_fixture_empty_then_initial_default() {
        let mut history = daily_fixture_history(40, 30);
        history.points = Arc::new(
            history
                .points
                .iter()
                .cloned()
                .map(|mut row| {
                    row.max_temperature = None;
                    row.min_temperature = None;
                    row
                })
                .collect(),
        );
        let mut viewport = Viewport::default();
        let mut entrance = super::daily::Entrance::default();
        daily_fixture_sync(&History::default(), &history, &mut viewport, &mut entrance);
        assert_eq!(viewport, Viewport::default());
        let previous = history.clone();
        history.points = daily_fixture_history(40, 30).points;
        daily_fixture_sync(&previous, &history, &mut viewport, &mut entrance);
        assert_eq!(viewport.intervals, 9.);
        assert_eq!(viewport.start(&daily_chart_rows(&history.points)), 28.);
        assert!(!viewport.explicit_zoom);
    }

    #[test]
    fn daily_fixture_initialization_direct_publication_and_measured_clamp() {
        for (len, forecast, intervals, start) in [(40, 30, 9., 28.), (7, 0, 6., 0.)] {
            let history = daily_fixture_history(len, forecast);
            let mut viewport = Viewport::default();
            let mut entrance = super::daily::Entrance::default();
            daily_fixture_sync(&History::default(), &history, &mut viewport, &mut entrance);
            assert_eq!(viewport.intervals, intervals);
            assert_eq!(viewport.start(&history.points), start);
            assert_eq!(
                viewport.date.as_ref(),
                Some(&history.points[start as usize].date)
            );
            assert!(!viewport.explicit_zoom);
            assert!(
                (viewport.metrics(&history.points, 640.).spacing - 580. / intervals).abs() < 0.0001
            );
        }
    }

    #[test]
    fn daily_fixture_initialization_zoom_and_unaccepted_replacements_preserve_ownership() {
        for manual in [false, true] {
            let mut history = daily_fixture_history(40, 30);
            let mut viewport = Viewport::default();
            let mut entrance = super::daily::Entrance::default();
            daily_fixture_sync(&History::default(), &history, &mut viewport, &mut entrance);
            assert_eq!(viewport.intervals, 9.);
            if manual {
                viewport.zoom(&history.points, 640., super::DailyZoom::Out);
                assert_eq!(viewport.intervals, 11.25);
                assert!(viewport.explicit_zoom);
            }
            viewport.set(&history.points, 10.25, 640.);
            let saved = viewport.clone();
            for _ in 0..3 {
                daily_fixture_sync(&history, &history, &mut viewport, &mut entrance);
                assert_eq!(viewport, saved);
            }
            let previous = history.clone();
            history.points = Arc::new(history.points.as_ref().clone());
            daily_fixture_sync(&previous, &history, &mut viewport, &mut entrance);
            assert_eq!(viewport, saved);
            let previous = history.clone();
            // This different payload would default to I7 if it were accepted.
            history.points = daily_fixture_history(40, 0).points;
            daily_fixture_sync(&previous, &history, &mut viewport, &mut entrance);
            assert_eq!(viewport, saved);
            // A later empty payload may clear the date via measured clamp, but
            // is not a station/generation reset or permission to choose I again.
            let empty = daily_fixture_history(0, 0);
            daily_fixture_sync(&history, &empty, &mut viewport, &mut entrance);
            daily_fixture_sync(&empty, &history, &mut viewport, &mut entrance);
            assert_eq!(viewport.intervals, saved.intervals);
            assert_eq!(viewport.explicit_zoom, manual);
        }
    }

    #[test]
    fn daily_fixture_initialization_empty_then_nonempty_and_existing_reset() {
        let mut history = daily_fixture_history(0, 0);
        let mut viewport = Viewport::default();
        let mut entrance = super::daily::Entrance::default();
        daily_fixture_sync(&History::default(), &history, &mut viewport, &mut entrance);
        assert_eq!(viewport, Viewport::default());
        let previous = history.clone();
        history.points = daily_fixture_history(7, 0).points;
        daily_fixture_sync(&previous, &history, &mut viewport, &mut entrance);
        assert_eq!(viewport.intervals, 6.);
        assert_eq!(viewport.date.as_ref(), Some(&history.points[0].date));
        for station in ["北京", "上海"] {
            viewport.zoom(&history.points, 640., super::DailyZoom::Out);
            assert!(viewport.explicit_zoom);
            let previous = history.clone();
            history.reset(Some(station.into()));
            entrance.sync(&previous, &history);
            viewport.sync_history(
                &previous,
                &history,
                &daily_chart_rows(&history.points),
                320.,
            );
            assert_eq!(viewport, Viewport::default());
            let previous = history.clone();
            history.points = daily_fixture_history(40, 30).points;
            history.initialized = true;
            daily_fixture_sync(&previous, &history, &mut viewport, &mut entrance);
            assert_eq!(viewport.intervals, 9.);
            assert_eq!(viewport.start(&history.points), 28.);
            assert!(!viewport.explicit_zoom);
        }
    }

    #[cfg(feature = "gui-fixtures")]
    #[test]
    fn daily_fixture_initialization_real_scenario_shared_consumer() {
        // Only compiled synthetic JSON and DTO constructors; never start Bridge.
        let scenario = crate::fixtures::Scenario::load("normal").unwrap();
        let state = scenario.state().unwrap();
        assert!(state.fixture && state.ready);
        assert_eq!(state.history.points.len(), 40);
        assert_eq!(
            state.history.points.iter().position(|p| p.forecast),
            Some(30)
        );
        let mut viewport = Viewport::default();
        let mut entrance = super::daily::Entrance::default();
        daily_fixture_sync(
            &History::default(),
            &state.history,
            &mut viewport,
            &mut entrance,
        );
        assert_eq!(viewport.intervals, 9.);
        assert_eq!(viewport.start(&state.history.points), 28.);
        viewport.zoom(&state.history.points, 640., super::DailyZoom::Out);
        assert_eq!(viewport.intervals, 11.25);
        viewport.set(&state.history.points, 10.25, 640.);
        let saved = viewport.clone();
        let duplicate = scenario.state().unwrap();
        daily_fixture_sync(
            &state.history,
            &duplicate.history,
            &mut viewport,
            &mut entrance,
        );
        assert_eq!(viewport, saved);
        assert!(viewport.explicit_zoom);
    }

    #[test]
    fn daily_default_span_accepted_prepend_clamps_and_cancels_initial_entrance() {
        let (before, mut h) = daily_default_span_history();
        let mut v = Viewport::default();
        let mut entrance = super::daily::Entrance::default();
        // Same ordering as Charts::sync; begin and completion may be coalesced.
        entrance.sync(&before, &h);
        v.sync_history(&before, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v.intervals, 6.);
        assert!(!v.explicit_zoom);
        assert_eq!(h.points.len(), 7);
        let now = std::time::Instant::now();
        let extent = crate::chart_model::Extent { min: -6., max: 20. };
        let g = daily_default_span_geometry(&h, &v, 640.);
        assert!(entrance.sample(&g, &h.points, extent, now, false).running);
        let old = h.clone();
        let anchor = v.date.clone();
        daily_default_span_prepend(&mut h);
        assert_eq!(h.points.len(), 38);
        assert_eq!(h.points.iter().position(|p| p.forecast), Some(31));
        assert_eq!(v.start(&h.points), 31.); // Date restored before recomputing I.
        entrance.sync(&old, &h);
        v.sync_history(&old, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v.intervals, 8.);
        assert_eq!(v.start(&h.points), 29.);
        assert_ne!(v.date, anchor); // Explicit unavoidable physical-extent exception.
        assert!(!v.explicit_zoom);
        let g = daily_default_span_geometry(&h, &v, 640.);
        assert_eq!(f32::from(g.x(31.)), 175.);
        assert_eq!(
            pointer_selection_rows(point(g.x(31.), px(50.)), g.bounds, true, &v, &h.points, 0),
            Some("2026-11-01".into())
        );
        assert!(!entrance.sample(&g, &h.points, extent, now, false).running);
        let saved = v.clone();
        for _ in 0..3 {
            entrance.sync(&h, &h);
            v.sync_history(&h, &h, &daily_chart_rows(&h.points), 640.);
            v.clamp(&h.points, 640.); // Ordinary measured render normalization.
            let g = daily_default_span_geometry(&h, &v, 640.);
            assert_eq!(f32::from(g.x(31.)), 175.);
            assert!(!entrance.sample(&g, &h.points, extent, now, false).running);
            assert_eq!(v, saved);
        }
    }

    #[test]
    fn daily_default_span_all_zoom_inputs_preserve_manual_span_on_prepend_resize() {
        use super::DailyZoom;
        for inputs in [
            [DailyZoom::Out, DailyZoom::In],
            [DailyZoom::In, DailyZoom::Out],
            [DailyZoom::Pinch(0.25), DailyZoom::Pinch(-0.2)],
        ] {
            let (before, mut h) = daily_default_span_history();
            let mut v = Viewport::default();
            v.sync_history(&before, &h, &daily_chart_rows(&h.points), 640.);
            let initial = v.intervals;
            v.zoom(&h.points, 640., inputs[0]);
            assert_ne!(v.intervals, initial); // Real effective prior user zoom.
            assert!(v.explicit_zoom);
            v.zoom(&h.points, 640., inputs[1]);
            assert_eq!(v.intervals, 6.);
            let date = v.date.clone();
            let previous = h.clone();
            daily_default_span_prepend(&mut h);
            v.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
            assert_eq!(v.date, date);
            assert_eq!(v.intervals, 6.);
            assert_eq!(v.start(&h.points), 31.);
            let g = daily_default_span_geometry(&h, &v, 640.);
            assert_eq!(f32::from(g.x(31.)), 30.);
            assert_eq!(
                pointer_selection_rows(point(g.x(31.), px(50.)), g.bounds, true, &v, &h.points, 0),
                Some("2026-11-01".into())
            );
            // Move off the right extent before checking exact resize identity;
            // boundary starts still obey DailyMetrics' physical f32 clamp.
            v.pan(&h.points, v.metrics(&h.points, 640.).spacing * 0.75, 640.);
            assert_eq!(v.start(&h.points), 30.25);
            let saved = v.clone();
            for width in [200., 320., 1280., 640.] {
                v.clamp(&h.points, width);
                v.sync_history(&h, &h, &daily_chart_rows(&h.points), width);
                assert_eq!(v, saved);
            }
            // Further accepted pagination must keep the override as well.
            let previous = h.clone();
            let request = h.begin().unwrap();
            h.complete(
                &request,
                Ok(weather_schema::GetTemperatureHistoryResponse {
                    points: vec![weather_schema::DailyTemperaturePoint {
                        date: "2026-09-30".into(),
                        max_temperature: Some(18.),
                        min_temperature: None,
                        forecast: false,
                    }],
                    ..Default::default()
                }),
            );
            v.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
            assert_eq!(v, saved);
            assert_eq!(v.start(&h.points), 31.25);
        }
    }

    #[test]
    fn daily_default_span_coalesced_generation_page_initializes_without_entrance_replay() {
        let (before, old) = daily_default_span_history();
        let mut v = Viewport::default();
        v.sync_history(&before, &old, &daily_chart_rows(&old.points), 640.);
        v.zoom(&old.points, 640., super::DailyZoom::Out);
        assert!(v.explicit_zoom);
        let mut h = old.clone();
        h.reset(h.station.clone());
        let request = h.begin().unwrap();
        h.complete(
            &request,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: old.points.as_ref().clone(),
                has_more_history: true,
                next_before_date: Some("2026-11-01".into()),
            }),
        );
        daily_default_span_prepend(&mut h);
        let mut entrance = super::daily::Entrance::default();
        entrance.sync(&old, &h);
        v.sync_history(&old, &h, &daily_chart_rows(&h.points), 640.);
        assert!(!v.explicit_zoom);
        assert_eq!(v.intervals, 8.);
        assert_eq!(v.start(&h.points), 29.);
        let g = daily_default_span_geometry(&h, &v, 640.);
        assert!(
            !entrance
                .sample(
                    &g,
                    &h.points,
                    crate::chart_model::Extent { min: -6., max: 20. },
                    std::time::Instant::now(),
                    false
                )
                .running
        );
    }

    // Ordinary CPU tests of the same builders consumed by Charts::render.
    // No App, Window, platform, runtime bridge or graphical harness is created.
    #[test]
    fn daily_surface_legacy_card_header_legend_and_state_styles() {
        use crate::legacy_style::Palette;
        use gpui_kit::Styled;
        use weather_gui_core::presentation::weather::WeatherAtmosphere;
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            let mut card = super::daily_card_surface(p);
            let style = card.style();
            assert_eq!(style.padding.top, Some(px(16.).into()));
            assert_eq!(style.padding.right, Some(px(16.).into()));
            assert_eq!(style.border_widths.top, Some(px(1.).into()));
            assert_eq!(style.border_color, Some(p.line));
            assert_eq!(style.background, Some(p.surface_muted.opacity(0.80).into()));
            assert_eq!(style.text.color, Some(p.text));
            assert_eq!(style.corner_radii.top_left, Some(px(16.).into()));
            assert_eq!(style.corner_radii.top_right, Some(px(16.).into()));
            assert_eq!(style.corner_radii.bottom_left, Some(px(16.).into()));
            assert_eq!(style.corner_radii.bottom_right, Some(px(5.).into()));
            assert!(
                style.box_shadow.is_none(),
                "legacy daily block has no shadow"
            );

            let mut header =
                super::daily_header(super::daily_source(&History::default(), false), p);
            assert_eq!(header.style().gap.width, Some(px(16.).into()));
            assert_eq!(header.style().margin.bottom, Some(px(10.).into()));
            let mut legend = super::daily_legend(p);
            assert_eq!(legend.style().gap.width, Some(px(12.).into()));
            assert_eq!(legend.style().margin.top, Some(px(6.).into()));
            assert_eq!(legend.style().padding.left, Some(px(28.).into()));
            assert_eq!(legend.style().text.color, Some(p.muted));
            // Fixed old CSS values, including inherited --warning in dark mode.
            let colors = super::daily_series_colors(p);
            assert_eq!(
                colors,
                [
                    (true, gpui_kit::rgb(0xad681e).into()),
                    (
                        false,
                        gpui_kit::rgb(if dark { 0x72d1d0 } else { 0x087f86 }).into()
                    ),
                ]
            );
            for (_, color) in colors {
                let mut swatch = super::daily_swatch(color);
                assert_eq!(swatch.style().size.width, Some(px(13.).into()));
                assert_eq!(swatch.style().size.height, Some(px(3.).into()));
                assert_eq!(swatch.style().background, Some(color.into()));
            }
            let mut loading = super::daily_placeholder(true, "—".into(), p);
            assert_eq!(loading.style().size.height, Some(px(108.).into()));
            assert_eq!(loading.style().text.color, Some(p.muted));
            let mut empty = super::daily_placeholder(false, "empty".into(), p);
            assert_eq!(empty.style().margin.top, Some(px(20.).into()));
            assert_eq!(empty.style().margin.bottom, Some(px(20.).into()));
            assert_eq!(empty.style().text.color, Some(p.muted));
        }
    }

    #[test]
    fn daily_series_theme_colors_follow_current_palette_not_weather() {
        use crate::legacy_style::Palette;
        use weather_gui_core::presentation::weather::WeatherAtmosphere;
        for dark in [false, true, false] {
            for weather in [
                WeatherAtmosphere::Clear,
                WeatherAtmosphere::Cloudy,
                WeatherAtmosphere::Rain,
                WeatherAtmosphere::Storm,
                WeatherAtmosphere::Snow,
                WeatherAtmosphere::Fog,
                WeatherAtmosphere::Unknown,
            ] {
                let p = Palette::new(dark, weather);
                assert_eq!(
                    super::daily_series_colors(p),
                    [
                        (true, gpui_kit::rgb(0xad681e).into()),
                        (
                            false,
                            gpui_kit::rgb(if dark { 0x72d1d0 } else { 0x087f86 }).into()
                        ),
                    ]
                );
            }
        }
    }

    #[test]
    fn daily_surface_source_and_empty_copy_follow_real_history_transitions() {
        use super::{daily_empty_state, daily_source};
        use weather_schema::{DailyTemperaturePoint, GetTemperatureHistoryResponse};
        let mut h = History::default();
        h.reset(Some("北京".into()));
        assert_eq!(daily_source(&h, false), "DB 历史 · 最新预报");
        assert_eq!(
            daily_empty_state(&h),
            (false, "暂无历史/预报气温数据".into())
        );
        let request = h.begin().unwrap();
        assert_eq!(daily_source(&h, false), "正在读取历史…");
        assert_eq!(daily_empty_state(&h), (true, "—".into()));
        h.complete(&request, Err("timeout".into()));
        assert_eq!(daily_source(&h, false), "正在读取历史…");
        assert_eq!(
            daily_empty_state(&h),
            (false, "气温历史读取失败：timeout".into())
        );
        let retry = h.begin().unwrap();
        assert_eq!(daily_empty_state(&h), (true, "—".into()));
        h.complete(
            &retry,
            Ok(GetTemperatureHistoryResponse {
                points: vec![DailyTemperaturePoint {
                    date: "2026-11-10".into(),
                    max_temperature: Some(10.),
                    min_temperature: Some(0.),
                    forecast: false,
                }],
                has_more_history: true,
                next_before_date: Some("2026-11-09".into()),
            }),
        );
        assert_eq!(daily_source(&h, false), "DB 历史分段加载 · 最新预报");
        let next = h.begin().unwrap();
        assert_eq!(daily_source(&h, false), "正在加载更早历史…");
        h.complete(&next, Err("timeout".into()));
        assert_eq!(daily_source(&h, false), "历史分段加载失败 · 可重试滑动");
        assert!(!daily_source(&h, true).contains("滑动"));
        // Both the explicit button and a new boundary slide can retry this page.
        assert!(h.initialized && h.more && h.pending.is_none());
        assert_eq!(h.error.as_deref(), Some("timeout"));
        assert_eq!(
            h.points.len(),
            1,
            "presentation cannot discard loaded points"
        );
        let retry = h.begin().unwrap();
        assert!(h.error.is_none());
        assert_eq!(daily_source(&h, false), "正在加载更早历史…");
        assert_eq!(retry.before, next.before);
        h.complete(&retry, Ok(GetTemperatureHistoryResponse::default()));
        assert_eq!(daily_source(&h, false), "DB 全部历史 · 最新预报");
        assert_eq!(h.points.len(), 1);
        h.reset(Some("上海".into()));
        let request = h.begin().unwrap();
        h.complete(&request, Ok(GetTemperatureHistoryResponse::default()));
        assert_eq!(daily_source(&h, false), "DB 全部历史 · 最新预报");
        assert_eq!(
            daily_empty_state(&h),
            (false, "暂无历史/预报气温数据".into())
        );
    }

    fn failed_daily_page() -> History {
        use weather_schema::{DailyTemperaturePoint, GetTemperatureHistoryResponse};
        let mut history = History::default();
        history.reset(Some("北京".into()));
        let first = history.begin().unwrap();
        history.complete(
            &first,
            Ok(GetTemperatureHistoryResponse {
                points: (10..=12)
                    .map(|day| DailyTemperaturePoint {
                        date: format!("2026-11-{day}"),
                        max_temperature: Some(10.),
                        min_temperature: Some(0.),
                        forecast: false,
                    })
                    .collect(),
                has_more_history: true,
                next_before_date: Some("2026-11-09".into()),
            }),
        );
        let next = history.begin().unwrap();
        history.complete(&next, Err("timeout".into()));
        history
    }

    #[test]
    fn daily_slide_retry_uses_real_history_lifecycle_and_preserves_anchor() {
        use super::history_boundary_request;
        use weather_schema::{DailyTemperaturePoint, GetTemperatureHistoryResponse};
        let mut h = failed_daily_page();
        let points = h.points.clone();
        let cursor = h.before.clone();
        let mut viewport = Viewport {
            intervals: 1.,
            ..Default::default()
        };
        viewport.set(&h.points, 0.25, 320.);
        let anchor = viewport.clone();
        for _ in 0..3 {
            // sync and keyboard have no horizontal input; render never calls this.
            assert!(!history_boundary_request(&h, false, 0., None));
            assert!(!history_boundary_request(&h, false, 0., Some(0.)));
        }
        // Legacy scroll uses the resulting boundary, not a direction filter.
        for dx in [-12., 12.] {
            assert!(history_boundary_request(&h, false, 0.75, Some(dx)));
        }
        assert_eq!(h.error.as_deref(), Some("timeout"));
        assert!(Arc::ptr_eq(&points, &h.points));
        assert_eq!(h.before, cursor);
        let retry = h.begin().unwrap();
        assert!(h.error.is_none());
        assert!(Arc::ptr_eq(&points, &h.points));
        assert_eq!(retry.before, cursor);
        for _ in 0..3 {
            assert!(!history_boundary_request(&h, false, 0., Some(12.)));
            assert!(h.begin().is_none());
        }
        h.complete(&retry, Err("timeout again".into()));
        assert!(!history_boundary_request(&h, false, 0.25, None));
        assert!(history_boundary_request(&h, false, 0.25, Some(12.)));
        let next_retry = h.begin().unwrap();
        assert_ne!(retry.id, next_retry.id);
        assert_eq!(retry.before, next_retry.before);
        assert!(Arc::ptr_eq(&points, &h.points));
        assert!(h.error.is_none());
        h.complete(&retry, Err("stale failure".into()));
        assert_eq!(h.pending.as_ref(), Some(&next_retry));
        assert!(h.error.is_none());
        h.complete(
            &next_retry,
            Ok(GetTemperatureHistoryResponse {
                points: vec![DailyTemperaturePoint {
                    date: "2026-11-09".into(),
                    max_temperature: Some(9.),
                    min_temperature: Some(-1.),
                    forecast: false,
                }],
                has_more_history: true,
                next_before_date: Some("2026-11-08".into()),
            }),
        );
        assert_eq!(h.points.len(), 4);
        assert_eq!(&h.points[1..], points.as_slice());
        assert_eq!(viewport, anchor);
        assert_eq!(viewport.start(&h.points), 1.25);
        assert!(!history_boundary_request(
            &h,
            false,
            viewport.start(&h.points),
            Some(12.)
        ));
        h.reset(Some("上海".into()));
        h.complete(&next_retry, Err("old station".into()));
        assert!(h.error.is_none());
        assert!(h.points.is_empty());
        assert!(!history_boundary_request(&h, false, 0., Some(12.)));
    }

    #[test]
    fn daily_narrow_metrics_extent_clamp_never_retries_failed_history() {
        let h = failed_daily_page();
        let mut v = Viewport {
            intervals: 2.,
            ..Default::default()
        };
        v.set(&h.points, 0.9, 200.);
        v.clamp(&h.points, 640.);
        assert_eq!(v.start(&h.points), 0.);
        let saved = v.clone();
        // The measured-frame clamp and zoom clamp have no horizontal input.
        for _ in 0..3 {
            assert!(!super::history_boundary_request(
                &h,
                false,
                v.start(&h.points),
                None
            ));
            v.clamp(&h.points, 640.);
            assert_eq!(v, saved);
        }
        for dx in [-12., 12.] {
            let mut input = v.clone();
            input.pan(&h.points, dx, 200.);
            assert!(super::history_boundary_request(
                &h,
                false,
                input.start(&h.points),
                Some(dx)
            ));
        }
        assert_eq!(h.error.as_deref(), Some("timeout"));
        assert!(h.pending.is_none());
    }

    #[test]
    fn daily_slide_retry_rejects_ineligible_states_and_invalid_input() {
        use super::{daily_source, history_boundary_request};
        let h = failed_daily_page();
        assert!(!history_boundary_request(&h, true, 0., Some(12.)));
        assert!(!daily_source(&h, true).contains("滑动"));
        for start in [0.7501, 1., f32::NAN, f32::INFINITY] {
            assert!(!history_boundary_request(&h, false, start, Some(12.)));
        }
        for dx in [0., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            assert!(!history_boundary_request(&h, false, 0., Some(dx)));
        }
        for case in 0..9 {
            let mut invalid = h.clone();
            match case {
                0 => invalid.more = false,
                1 => invalid.initialized = false,
                2 => invalid.station = None,
                3 => invalid.before = None,
                4 => invalid.before = Some("invalid".into()),
                5 => invalid.before = Some("2026-11-11".into()),
                6 => invalid.points = Arc::default(),
                7 => {
                    for p in Arc::make_mut(&mut invalid.points) {
                        p.max_temperature = None;
                        p.min_temperature = None;
                    }
                }
                _ => {
                    invalid.begin().unwrap();
                }
            }
            assert!(
                !history_boundary_request(&invalid, false, 0., Some(12.)),
                "case {case}"
            );
            assert!(
                !daily_source(&invalid, false).contains("滑动"),
                "case {case}"
            );
        }
    }

    fn weather_event_fixture() -> (DisplayState, WeatherSnapshot, RecentState, Option<String>) {
        let snapshot = WeatherSnapshot {
            station: Some(StationRef {
                name: "北京".into(),
                ..Default::default()
            }),
            passedchart: vec![
                PassedWeatherChart {
                    time: Some("2026-11-01 10:00".into()),
                    temperature: Some(10.),
                    ..Default::default()
                },
                PassedWeatherChart {
                    time: Some("2026-11-01 11:00".into()),
                    temperature: Some(12.),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        let mut display = DisplayState {
            station: Some("北京".into()),
            ..Default::default()
        };
        display.history.reset(display.station.clone());
        // Initial query takes the same acceptance path as drive, with no GUI/runtime startup.
        apply_weather_reply(&mut display, 1, "北京".into(), 1, snapshot.clone());
        let mut recent = RecentState::default();
        let mut selected = None;
        assert!(recent.sync(&display, true, &mut selected));
        assert_eq!(display.weather_event_revision, 0);
        (display, snapshot, recent, selected)
    }

    #[test]
    fn weather_reset_invalidates_only_owned_recent_touch_and_old_timer() {
        use super::ChartTouch;
        assert_eq!(crate::chart_model::LONG_PRESS_MS, 420);
        for daily in [false, true] {
            for active in [false, true] {
                let (mut display, snapshot, mut recent, _) = weather_event_fixture();
                let mut selected = Some("0".into());
                let mut touch = ChartTouch::default();
                let serial = touch.start(daily, 90., 40.);
                if active {
                    assert_eq!(touch.activate(daily, serial), Some((90., 40.)));
                }
                let history = display.history.points.clone();
                let history_generation = display.history.generation;
                // Repeated sync and a rejected other-station event cannot cancel either owner.
                assert_eq!(
                    recent.sync_inspection(&display, false, &mut selected, &mut touch),
                    (false, false)
                );
                let mut rejected = snapshot.clone();
                rejected.station.as_mut().unwrap().name = "上海".into();
                apply_engine_event(
                    &mut display,
                    GuiEngineEvent::Weather {
                        snapshot: Box::new(rejected),
                    },
                );
                assert_eq!(
                    recent.sync_inspection(&display, false, &mut selected, &mut touch),
                    (false, false)
                );
                assert_eq!(selected.as_deref(), Some("0"));
                assert_eq!(touch.get_mut(daily).unwrap().active, active);
                apply_engine_event(
                    &mut display,
                    GuiEngineEvent::Weather {
                        snapshot: Box::new(snapshot),
                    },
                );
                let (changed, cancel_hold) =
                    recent.sync_inspection(&display, false, &mut selected, &mut touch);
                assert!(!changed);
                assert_eq!(cancel_hold, !daily);
                assert_eq!(selected, None);
                assert!(!Arc::ptr_eq(&history, &display.history.points));
                assert_eq!(display.history.generation, history_generation + 1);
                assert!(!display.history.initialized);
                if daily {
                    // This recent-only consumer cannot own the daily timer.
                    // Charts::sync separately retires daily's changed generation.
                    assert_eq!(touch.get_mut(true).unwrap().active, active);
                    assert_eq!(touch.activate(true, serial), Some((90., 40.)));
                    assert!(touch.get_mut(true).unwrap().active);
                    assert_eq!(touch.get_mut(true).unwrap().moved(95., 40.), 5.);
                    assert!(touch.get_mut(false).is_none());
                } else {
                    // Same methods used by the scheduled callback and Moved handler.
                    assert_eq!(touch.activate(false, serial), None);
                    assert!(touch.get_mut(false).is_none());
                    let new_serial = touch.start(false, 100., 40.);
                    assert_eq!(touch.activate(false, serial), None); // Old callback cannot activate replacement.
                    assert!(!touch.get_mut(false).unwrap().active);
                    assert_eq!(touch.activate(false, new_serial), Some((100., 40.)));
                    assert_eq!(touch.get_mut(false).unwrap().moved(104., 40.), 4.);
                    assert!(touch.get_mut(false).unwrap().active);
                }
            }
        }
    }

    #[test]
    fn accepted_same_weather_events_rekey_recent_effects_and_retire_daily_history() {
        let (mut display, snapshot, mut recent, mut selected) = weather_event_fixture();
        let history_points = display.history.points.clone();
        let history_generation = display.history.generation;
        for revision in 1..=2 {
            selected = Some("1".into());
            let key = recent.effects_key();
            apply_engine_event(
                &mut display,
                GuiEngineEvent::Weather {
                    snapshot: Box::new(snapshot.clone()),
                },
            );
            assert_eq!(display.weather_event_revision, revision);
            assert_eq!(display.weather.as_ref(), Some(&snapshot));
            assert!(!recent.sync(&display, false, &mut selected)); // No geometry rebuild.
            assert_ne!(recent.effects_key(), key);
            assert_eq!(selected, None);
            assert!(!Arc::ptr_eq(&display.history.points, &history_points));
            assert_eq!(display.history.generation, history_generation + revision);
            assert!(!display.history.initialized);
            selected = Some("0".into());
            let key = recent.effects_key();
            for width in [380., 400., 401.25] {
                // Resize uses geometry only; the production key remains stable on repeat sync.
                let geometry = super::recent::Geometry {
                    bounds: Bounds::new(point(px(0.), px(0.)), size(px(width), px(112.))),
                    len: 2,
                    extent: crate::chart_model::Extent { min: 10., max: 12. },
                };
                assert_eq!(geometry.x(0.), 28. * width / 320.);
                assert!(!recent.sync(&display, false, &mut selected));
                assert_eq!(recent.effects_key(), key);
                assert_eq!(selected.as_deref(), Some("0"));
            }
        }
        // The watch display can coalesce events; identity must survive equal final values.
        let key = recent.effects_key();
        for _ in 0..2 {
            apply_engine_event(
                &mut display,
                GuiEngineEvent::Weather {
                    snapshot: Box::new(snapshot.clone()),
                },
            );
        }
        assert_eq!(display.weather_event_revision, 4);
        assert!(!recent.sync(&display, false, &mut selected));
        assert_ne!(recent.effects_key(), key);
        assert_eq!(selected, None);
    }

    #[test]
    fn rejected_weather_and_unrelated_events_preserve_effects_and_selection() {
        let (mut display, snapshot, mut recent, _) = weather_event_fixture();
        let mut selected = Some("1".into());
        let key = recent.effects_key();
        for station in [Some("上海"), None] {
            let mut rejected = snapshot.clone();
            rejected.station = station.map(|name| StationRef {
                name: name.into(),
                ..Default::default()
            });
            apply_engine_event(
                &mut display,
                GuiEngineEvent::Weather {
                    snapshot: Box::new(rejected),
                },
            );
            assert!(!recent.sync(&display, false, &mut selected));
            assert_eq!(recent.effects_key(), key);
            assert_eq!(selected.as_deref(), Some("1"));
        }
        for (station, generation) in [("北京", 0), ("上海", 1)] {
            apply_weather_reply(
                &mut display,
                1,
                station.into(),
                generation,
                WeatherSnapshot::default(),
            );
            assert!(!recent.sync(&display, false, &mut selected));
            assert_eq!(recent.effects_key(), key);
            assert_eq!(selected.as_deref(), Some("1"));
        }
        for event in [
            GuiEngineEvent::Status {
                status: Default::default(),
            },
            GuiEngineEvent::Fetch {
                topic: "test".into(),
                event: Default::default(),
            },
            GuiEngineEvent::Refresh {
                topic: "test".into(),
                event: Default::default(),
            },
            GuiEngineEvent::Log {
                level: "info",
                message: "test".into(),
            },
        ] {
            apply_engine_event(&mut display, event);
            assert!(!recent.sync(&display, false, &mut selected));
            assert_eq!(recent.effects_key(), key);
            assert_eq!(selected.as_deref(), Some("1"));
        }
        assert_eq!(display.weather_event_revision, 0);
        assert_eq!(display.weather, Some(snapshot.clone()));
        display.station = None;
        apply_engine_event(
            &mut display,
            GuiEngineEvent::Weather {
                snapshot: Box::new(snapshot),
            },
        );
        assert_eq!(display.weather_event_revision, 0);
        assert!(!recent.sync(&display, false, &mut selected));
        assert_eq!(recent.effects_key(), key);
        assert_eq!(selected.as_deref(), Some("1"));
    }

    #[test]
    fn weather_event_boundaries_keep_snapshot_and_reconnect_identity_explicit() {
        let (mut display, snapshot, mut recent, mut selected) = weather_event_fixture();
        // Connection text alone does not represent an accepted weather event.
        let key = recent.effects_key();
        for connection in ["failed", "connecting", "connected"] {
            display.connection = connection.into();
            assert!(!recent.sync(&display, false, &mut selected));
            assert_eq!(recent.effects_key(), key);
        }
        // Recovery publishes a Weather event through the same production adapter.
        let mut cached = snapshot.clone();
        cached.stale = true; // Stale data is accepted, unlike an obsolete request identity.
        apply_engine_event(
            &mut display,
            GuiEngineEvent::Weather {
                snapshot: Box::new(cached),
            },
        );
        assert_eq!(display.weather_event_revision, 1);
        assert!(!recent.sync(&display, false, &mut selected));
        assert_ne!(recent.effects_key(), key);
        display.station = Some("上海".into());
        display.history.reset(display.station.clone());
        let key = recent.effects_key();
        assert!(!recent.sync(&display, true, &mut selected));
        assert_ne!(recent.effects_key(), key); // Existing station/history generation behavior.
        let key = recent.effects_key();
        apply_engine_event(
            &mut display,
            GuiEngineEvent::Weather {
                snapshot: Box::new(snapshot.clone()),
            },
        );
        assert_eq!(display.weather_event_revision, 1); // Old-station event rejected.
        assert!(!recent.sync(&display, false, &mut selected));
        assert_eq!(recent.effects_key(), key);
        let mut current = snapshot;
        current.station.as_mut().unwrap().name = "上海".into();
        apply_engine_event(
            &mut display,
            GuiEngineEvent::Weather {
                snapshot: Box::new(current),
            },
        );
        assert_eq!(display.weather_event_revision, 2);
        assert!(!recent.sync(&display, false, &mut selected));
        assert_ne!(recent.effects_key(), key);
    }

    fn fixture(start: f32, intervals: f32) -> (History, Viewport, Bounds<Pixels>) {
        let mut history = History::default();
        history.points = Arc::new(
            (1..=28)
                .map(|d| weather_schema::DailyTemperaturePoint {
                    date: format!("2026-11-{d:02}"),
                    max_temperature: Some(5.),
                    min_temperature: Some(5.),
                    forecast: false,
                })
                .collect(),
        );
        history.initialized = true;
        history.more = true;
        let mut viewport = Viewport {
            intervals,
            ..Default::default()
        };
        viewport.set(&history.points, start, 320.);
        (
            history,
            viewport,
            Bounds::new(point(px(36.), px(10.)), size(px(360.), px(170.))),
        )
    }
    #[test]
    fn pointer_inspection_preserves_fractional_viewport() {
        let (history, viewport, bounds) = fixture(5.25, 9.);
        let before = viewport.clone();
        for (x, index) in [(21.6667, 5), (355., 15)] {
            assert_eq!(
                pointer_selection_rows(
                    point(bounds.left() + px(x), px(80.)),
                    bounds,
                    true,
                    &viewport,
                    &history.points,
                    0
                ),
                Some(history.points[index].date.clone())
            );
            assert_eq!(viewport, before);
            assert!(history.pending.is_none());
        }
        // Rounding must not inspect an adjacent raw point hidden by the plot clip.
        assert_eq!(
            pointer_selection_rows(
                point(bounds.left(), px(80.)),
                bounds,
                true,
                &viewport,
                &history.points,
                0
            ),
            None
        );
        let (history, viewport, bounds) = fixture(1.25, 9.);
        let before = viewport.clone();
        for position in [
            point(bounds.left() - px(12.), px(80.)),
            point(bounds.left() + px(50.), bounds.bottom() + px(1.)),
        ] {
            assert_eq!(
                pointer_selection_rows(position, bounds, true, &viewport, &history.points, 0),
                None
            );
            assert_eq!(viewport, before);
            assert!(history.pending.is_none());
        }
        // The keyboard path retains explicit reveal and reaches the history edge.
        let mut keyboard = viewport;
        let i = key_index("home", Some(5), history.points.len()).unwrap();
        keyboard.reveal(&history.points, i, 320.);
        assert_eq!(keyboard.start(&history.points), 0.);
        let i = key_index("end", Some(i), history.points.len()).unwrap();
        keyboard.reveal(&history.points, i, 320.);
        assert_eq!(keyboard.start(&history.points), 18.);
    }
    #[test]
    fn daily_plot_clips_neighbours_and_selection_before_fixed_axis() {
        let (_, _, bounds) = fixture(5.9, 1.);
        let geometry = PlotGeometry {
            bounds,
            start: 5.9,
            intervals: 1.,
            len: 28,
        };
        assert!((f32::from(geometry.x(5.) - bounds.left()) + 240.).abs() < 0.001);
        assert!((f32::from(geometry.x(6.) - bounds.left()) - 60.).abs() < 0.001);
        // Same-temperature neighbour segment crosses the left plot edge, but
        // the production paint mask excludes the fixed axis and an old guide.
        let mask = geometry.mask();
        assert_eq!(mask.bounds, bounds);
        let segment = Bounds::from_corners(
            point(geometry.x(5.), px(80.)),
            point(geometry.x(6.), px(82.)),
        );
        assert_eq!(segment.intersect(&mask.bounds).left(), bounds.left());
        assert!(!mask.bounds.contains(&point(geometry.x(5.), px(80.))));
        assert!(
            !mask
                .bounds
                .contains(&point(bounds.left() - px(1.), px(80.)))
        );
        assert!(mask.bounds.contains(&point(geometry.x(6.), px(80.))));
    }
}
