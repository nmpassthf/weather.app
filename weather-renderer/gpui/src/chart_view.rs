//! Production charts: bounded visible geometry, original-value inspection and date anchors.
use chrono::{Datelike, Local};
use gpui_kit::{base::Disableable, component::button::Button, prelude::*, *};
use std::{cell::Cell, rc::Rc, sync::Arc};
use weather_gui_core::presentation::{
    LocalCalendarDay, TemperaturePlotSample, multi_day_date_label, multi_day_date_time_label,
    temperature_history_tick_indices,
};
use weather_schema::PassedWeatherChart;

use crate::{
    chart_model::{self, History, Observation, Viewport, hit, key_index},
    runtime_bridge::{DisplayState, Phase},
};

pub(crate) struct LoadHistory;
pub(crate) struct ScrollPage(pub f32);
pub(crate) struct Charts {
    history: History,
    recent: Arc<Vec<Observation>>,
    samples: Arc<Vec<TemperaturePlotSample>>,
    viewport: Viewport,
    selected: [Option<String>; 2],
    focus: [FocusHandle; 2],
    bounds: [Rc<Cell<Bounds<Pixels>>>; 2],
    loading: bool,
    closed: bool,
    hold: Option<Task<()>>,
    touch: Option<chart_model::TouchInspection>,
    daily_extent: Option<chart_model::Extent>,
    recent_extent: Option<chart_model::Extent>,
    forecast_boundary: Option<usize>,
    recent_source: Vec<PassedWeatherChart>,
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
            recent: Arc::default(),
            samples: Arc::default(),
            viewport: Viewport::default(),
            selected: [None, None],
            focus: [cx.focus_handle(), cx.focus_handle()],
            bounds: std::array::from_fn(|_| Rc::new(Cell::new(Bounds::default()))),
            loading: true,
            closed: false,
            hold: None,
            touch: None,
            daily_extent: None,
            recent_extent: None,
            forecast_boundary: None,
            recent_source: Vec::new(),
        }
    }
    pub fn sync(&mut self, display: &DisplayState, cx: &mut Context<Self>) {
        if self.history.station != display.history.station
            || self.history.generation != display.history.generation
        {
            self.viewport = Viewport::default();
            self.selected = [None, None];
            self.hold = None;
            self.touch = None;
        }
        if !Arc::ptr_eq(&self.history.points, &display.history.points) {
            self.daily_extent = chart_model::Extent::from_values(
                display
                    .history
                    .points
                    .iter()
                    .flat_map(|p| [p.max_temperature, p.min_temperature])
                    .flatten(),
            );
            self.forecast_boundary = display.history.points.iter().position(|p| p.forecast);
        }
        self.history = display.history.clone();
        self.viewport.initialize(&self.history.points);
        let rows = display
            .weather
            .as_ref()
            .map(|w| w.passedchart.as_slice())
            .unwrap_or_default();
        if self.recent_source != rows {
            let (recent, samples) = chart_model::recent(rows);
            self.recent_extent =
                chart_model::Extent::from_values(recent.iter().filter_map(|p| p.0.temperature));
            self.recent_source = rows.to_vec();
            self.recent = Arc::new(recent);
            self.samples = Arc::new(samples);
        }
        if matches!(display.phase, Phase::Closing | Phase::Closed) {
            self.hold = None;
            self.touch = None;
        }
        self.loading = display.phase == Phase::Loading;
        self.closed = matches!(display.phase, Phase::Closing | Phase::Closed);
        self.reach_past(cx);
        cx.notify();
    }
    fn len(&self, daily: bool) -> usize {
        if daily {
            self.history.points.len()
        } else {
            self.recent.len()
        }
    }
    fn date(&self, daily: bool, index: usize) -> String {
        if daily {
            self.history.points[index].date.clone()
        } else {
            self.recent[index].0.time.clone().unwrap_or_default()
        }
    }
    fn index(&self, daily: bool) -> Option<usize> {
        let selected = self.selected[usize::from(daily)].as_ref()?;
        if daily {
            self.history
                .points
                .binary_search_by(|p| p.date.cmp(selected))
                .ok()
        } else {
            selected
                .parse::<usize>()
                .ok()
                .filter(|i| *i < self.recent.len())
        }
    }
    fn select(&mut self, daily: bool, index: usize, cx: &mut Context<Self>) {
        self.selected[usize::from(daily)] = Some(if daily {
            self.date(true, index)
        } else {
            index.to_string()
        });
        cx.notify();
    }
    fn reach_past(&self, cx: &mut Context<Self>) {
        if !self.closed
            && self.history.initialized
            && self.history.more
            && self.history.pending.is_none()
            && self.history.error.is_none()
            && self.viewport.start(&self.history.points) <= 0.75
        {
            cx.emit(LoadHistory);
        }
    }
    fn pointer(&mut self, daily: bool, position: Point<Pixels>, cx: &mut Context<Self>) {
        if let Some(selection) = pointer_selection(
            position,
            self.bounds[usize::from(daily)].get(),
            daily,
            &self.viewport,
            &self.history,
            self.recent.len(),
        ) {
            self.selected[usize::from(daily)] = Some(selection);
            cx.notify();
        }
    }
    fn touch_event(&mut self, daily: bool, event: &TouchDragEvent, cx: &mut Context<Self>) {
        match event.phase {
            TouchPhase::Started => {
                self.touch = Some(chart_model::TouchInspection::new(
                    f32::from(event.position.x),
                    f32::from(event.position.y),
                ));
                self.hold = Some(cx.spawn(async move |weak, cx| {
                    cx.background_executor()
                        .timer(std::time::Duration::from_millis(chart_model::LONG_PRESS_MS))
                        .await;
                    let _ = weak.update(cx, |this, cx| {
                        let position = this
                            .touch
                            .as_mut()
                            .and_then(|t| t.activate().then_some(t.last));
                        if let Some((x, y)) = position {
                            this.pointer(daily, point(px(x), px(y)), cx);
                        }
                    });
                }));
            }
            TouchPhase::Moved => {
                if let Some(touch) = self.touch.as_mut() {
                    let dy = f32::from(event.position.y) - touch.last.1;
                    let dx = touch.moved(f32::from(event.position.x), f32::from(event.position.y));
                    if touch.active {
                        self.pointer(daily, event.position, cx);
                    } else if touch.cancelled {
                        self.hold = None;
                        if dy.abs() > dx.abs() {
                            cx.emit(ScrollPage(dy));
                        } else if daily {
                            let width = f32::from(self.bounds[1].get().size.width);
                            let start = self.viewport.start(&self.history.points)
                                - dx / (width - 60.).max(1.) * self.viewport.intervals;
                            self.viewport.set(&self.history.points, start);
                            self.reach_past(cx);
                            cx.notify();
                        }
                    }
                }
            }
            TouchPhase::Ended | TouchPhase::Cancelled => {
                self.hold = None;
                self.touch = None;
                self.selected[usize::from(daily)] = None;
                cx.notify();
            }
        }
    }
    fn inspect(&self, daily: bool) -> String {
        let Some(index) = self.index(daily) else {
            return "悬停 / 点按查看真实数据；← → Home End Enter 空格；横向滚动浏览历史".into();
        };
        if daily {
            let p = &self.history.points[index];
            format!(
                "{} · {} · 最高 {} · 最低 {}",
                multi_day_date_label(Some(&p.date), local_day()),
                if p.forecast { "预报" } else { "历史观测" },
                reading(p.max_temperature),
                reading(p.min_temperature)
            )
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
        let points = self.history.points.clone();
        let recent = self.recent.clone();
        let samples = self.samples.clone();
        let start = if daily {
            self.viewport.start(&points)
        } else {
            0.
        };
        let intervals = if daily {
            self.viewport.intervals.max(1.)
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
        let min = extent.min;
        let span = (extent.max - min).max(1.);
        let max = min + span;
        let singleton = self.len(daily) == 1;
        let forecast_boundary = self.forecast_boundary;
        let view = cx.entity().downgrade();
        let drawing = canvas(
            move |bounds, _, _| {
                bounds_cell.set(bounds);
            },
            move |bounds, _, window, _| {
                let geometry = PlotGeometry {
                    bounds,
                    start,
                    intervals,
                    singleton,
                };
                window.with_content_mask(Some(geometry.mask()), |window| {
                    let x = |index| geometry.x(index);
                    let y = |v: f64| bounds.top() + px(16. + ((max - v) / span) as f32 * 134.);
                    let first = start.floor().max(0.) as usize;
                    let last = (start + intervals).ceil() as usize + 1;
                    for ratio in [0., 0.5, 1.] {
                        stroke(
                            window,
                            &[
                                point(bounds.left(), y(min + span * ratio)),
                                point(bounds.right(), y(min + span * ratio)),
                            ],
                            0x72989b,
                        );
                    }
                    if daily {
                        if let Some(i) = forecast_boundary {
                            let boundary = x(i as f32 - 0.5).max(bounds.left()).min(bounds.right());
                            window.paint_quad(fill(
                                Bounds::from_corners(
                                    point(boundary, bounds.top()),
                                    bounds.bottom_right(),
                                ),
                                rgba(0xedb96b18),
                            ));
                            stroke(
                                window,
                                &[
                                    point(boundary, bounds.top()),
                                    point(boundary, bounds.bottom()),
                                ],
                                0xc89d62,
                            );
                        }
                        for (high, color) in [(true, 0xef7459), (false, 0x50b5ed)] {
                            let mut segment = Vec::new();
                            let range_start = first.saturating_sub(1).min(points.len());
                            let range_end = (last + 1).min(points.len());
                            for (offset, p) in points[range_start..range_end].iter().enumerate() {
                                let i = range_start + offset;
                                if let Some(v) = if high {
                                    p.max_temperature
                                } else {
                                    p.min_temperature
                                } {
                                    let pos = point(x(i as f32), y(v));
                                    segment.push(pos);
                                    if i >= first && i <= last {
                                        window.paint_quad(fill(
                                            Bounds::new(
                                                pos - point(px(2.), px(2.)),
                                                size(px(4.), px(4.)),
                                            ),
                                            rgb(color),
                                        ));
                                    }
                                } else {
                                    stroke(window, &segment, color);
                                    segment.clear();
                                }
                            }
                            stroke(window, &segment, color);
                        }
                    } else {
                        let line: Vec<_> = samples
                            .iter()
                            .map(|p| point(x(p.position as f32), y(p.temperature)))
                            .collect();
                        stroke(window, &line, 0xef7459);
                        for (i, r) in recent.iter().enumerate() {
                            if let Some(v) = r.0.temperature {
                                let p = point(x(i as f32), y(v));
                                window.paint_quad(fill(
                                    Bounds::new(p - point(px(2.), px(2.)), size(px(4.), px(4.))),
                                    rgb(0xef7459),
                                ));
                            }
                        }
                    }
                    if let Some(i) = selected {
                        stroke(
                            window,
                            &[
                                point(x(i as f32), bounds.top()),
                                point(x(i as f32), bounds.bottom()),
                            ],
                            0x97aeb4,
                        );
                    }
                });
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
                        }
                        this.touch_event(daily, e, cx)
                    });
                });
            },
        )
        .w_full()
        .h(px(170.));
        let mut ticks: Vec<(f32, String)> = Vec::new();
        if daily {
            let step = (intervals / 7.).ceil().max(1.) as usize;
            for i in (start.ceil() as usize..self.len(true))
                .take(intervals.ceil() as usize + 1)
                .step_by(step)
            {
                ticks.push((
                    ((i as f32 - start) / intervals).clamp(0., 1.),
                    multi_day_date_label(Some(&self.history.points[i].date), local_day()),
                ));
            }
        } else {
            for i in temperature_history_tick_indices(self.recent.len() as f64) {
                let time = self.recent[i as usize]
                    .0
                    .time
                    .as_deref()
                    .unwrap_or("未知时间");
                let time = time.split(['T', ' ']).next_back().unwrap_or(time);
                ticks.push((i as f32 / intervals, time.chars().take(5).collect()));
            }
        }
        div()
            .id(if daily { "daily-chart" } else { "recent-chart" })
            .test_support()
            .role(Role::Group)
            .aria_label(if daily {
                "每日最高最低温度，橙色最高蓝色最低；方向键选择真实日期"
            } else {
                "最近十八次真实温度观测，方向键选择观测"
            })
            .track_focus(&self.focus[slot])
            .border_1()
            .border_color(rgb(if self.focus[slot].is_focused(window) {
                0xef7459
            } else {
                0x72989b
            }))
            .rounded_md()
            .overflow_hidden()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, window, cx| {
                    this.focus[slot].focus(window, cx);
                    this.pointer(daily, e.position, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                this.pointer(daily, e.position, cx)
            }))
            .on_hover(cx.listener(move |this, hovered, _, cx| {
                if !hovered {
                    this.selected[slot] = None;
                    cx.notify();
                }
            }))
            .on_click(cx.listener(move |this, e: &ClickEvent, window, cx| {
                this.focus[slot].focus(window, cx);
                this.pointer(daily, e.position(), cx);
            }))
            .on_key_down(cx.listener(move |this, e: &KeyDownEvent, _, cx| {
                if let Some(i) = key_index(&e.keystroke.key, this.index(daily), this.len(daily)) {
                    this.select(daily, i, cx);
                    if daily {
                        this.viewport.reveal(&this.history.points, i);
                        this.reach_past(cx);
                    }
                    cx.stop_propagation();
                }
            }))
            .on_pinch(cx.listener(move |this, e: &PinchEvent, _, cx| {
                if daily && e.delta.is_finite() {
                    this.viewport.intervals =
                        (this.viewport.intervals / (1. + e.delta).max(0.1)).clamp(1., 60.);
                    cx.notify();
                    cx.stop_propagation();
                }
            }))
            .on_scroll(cx.listener(move |this, e: &ScrollEvent, _, cx| {
                if daily {
                    let delta = e.delta.pixel_delta(px(30.));
                    let width = f32::from(this.bounds[slot].get().size.width);
                    let dx = f32::from(delta.x);
                    if dx.abs() > 0. {
                        let start = this.viewport.start(&this.history.points)
                            - dx / (width - 60.).max(1.) * this.viewport.intervals;
                        this.viewport.set(&this.history.points, start);
                        this.reach_past(cx);
                        cx.notify();
                        cx.stop_propagation();
                    }
                }
            }))
            .child(
                div()
                    .flex()
                    .child(
                        div()
                            .w(px(36.))
                            .flex_shrink_0()
                            .h(px(170.))
                            .flex()
                            .flex_col()
                            .justify_between()
                            .child(format!("{max:.0}°"))
                            .child(format!("{:.0}°", min + span / 2.))
                            .child(format!("{min:.0}°")),
                    )
                    .child(div().flex_1().min_w_0().child(drawing)),
            )
            .child(
                div()
                    .ml(px(66.))
                    .mr(px(30.))
                    .relative()
                    .h(px(28.))
                    .text_xs()
                    .children(ticks.into_iter().map(|(ratio, t)| {
                        div()
                            .absolute()
                            .left(relative(if singleton { 0.5 } else { ratio }))
                            .ml(px(-18.))
                            .child(t)
                    })),
            )
    }
}
/// Pointer inspection has no mutable viewport or event context: only keyboard
/// navigation may reveal a selected point or ask for older history.
fn pointer_selection(
    position: Point<Pixels>,
    bounds: Bounds<Pixels>,
    daily: bool,
    viewport: &Viewport,
    history: &History,
    recent_len: usize,
) -> Option<String> {
    if !bounds.contains(&position) {
        return None;
    }
    let (start, intervals, len) = if daily {
        (
            viewport.start(&history.points),
            viewport.intervals,
            history.points.len(),
        )
    } else {
        (0., recent_len.saturating_sub(1).max(1) as f32, recent_len)
    };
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
        singleton: len == 1,
    };
    let point_x = geometry.x(index as f32);
    if point_x < bounds.left() || point_x > bounds.right() {
        return None;
    }
    Some(if daily {
        history.points[index].date.clone()
    } else {
        index.to_string()
    })
}

struct PlotGeometry {
    bounds: Bounds<Pixels>,
    start: f32,
    intervals: f32,
    singleton: bool,
}
impl PlotGeometry {
    fn x(&self, index: f32) -> Pixels {
        if self.singleton {
            self.bounds.left() + self.bounds.size.width / 2.
        } else {
            self.bounds.left()
                + px(30.
                    + (index - self.start) * (f32::from(self.bounds.size.width) - 60.).max(1.)
                        / self.intervals)
        }
    }
    fn mask(&self) -> ContentMask<Pixels> {
        ContentMask {
            bounds: self.bounds,
        }
    }
}

fn stroke(window: &mut Window, points: &[Point<Pixels>], color: u32) {
    if points.len() < 2 {
        return;
    }
    let mut path = PathBuilder::stroke(px(2.));
    path.move_to(points[0]);
    for p in &points[1..] {
        path.line_to(*p);
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, rgb(color));
    }
}
impl Render for Charts {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let daily_empty = self.daily_extent.is_none();
        let recent_empty = self.recent.is_empty();
        div()
            .flex()
            .flex_col()
            .gap_3()
            .child(div().text_xl().child("最近温度观测 · 最多18点"))
            .when(recent_empty, |d| {
                d.child(if self.loading {
                    "正在加载观测…"
                } else {
                    "暂无有效温度观测"
                })
            })
            .when(!recent_empty, |d| d.child(self.plot(false, window, cx)))
            .child(
                div()
                    .id("recent-inspector")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(self.inspect(false))
                    .child(self.inspect(false)),
            )
            .child(
                div()
                    .text_xl()
                    .child("每日最高 / 最低温度 · 橙色最高 / 蓝色最低"),
            )
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("history-load")
                            .label(if self.history.error.is_some() {
                                "历史加载失败 · 重试"
                            } else if self.history.pending.is_some() {
                                "正在加载历史…"
                            } else if self.history.more {
                                "加载更早历史"
                            } else if self.history.initialized {
                                "已到历史末页"
                            } else {
                                "读取历史"
                            })
                            .disabled(
                                self.closed
                                    || self.history.pending.is_some()
                                    || (self.history.initialized && !self.history.more),
                            )
                            .on_click(cx.listener(|_, _, _, cx| cx.emit(LoadHistory))),
                    )
                    .child(
                        Button::new("chart-zoom-in")
                            .label("放大")
                            .disabled(daily_empty)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.viewport.intervals = (this.viewport.intervals / 1.25).max(1.);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("chart-zoom-out")
                            .label("缩小")
                            .disabled(daily_empty)
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.viewport.intervals = (this.viewport.intervals * 1.25).min(60.);
                                cx.notify();
                            })),
                    ),
            )
            .when_some(self.history.error.clone(), |d, e| {
                d.child(format!("历史读取失败，保留已有数据：{e}"))
            })
            .when(daily_empty, |d| {
                d.child(if self.history.pending.is_some() {
                    "正在读取历史与预报…"
                } else {
                    "暂无历史 / 预报温度数据"
                })
            })
            .when(!daily_empty, |d| d.child(self.plot(true, window, cx)))
            .child(
                div()
                    .id("daily-inspector")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(self.inspect(true))
                    .child(self.inspect(true)),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::{History, PlotGeometry, Viewport, key_index, pointer_selection};
    use gpui_kit::{Bounds, Pixels, point, px, size};
    use std::sync::Arc;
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
        viewport.set(&history.points, start);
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
                pointer_selection(
                    point(bounds.left() + px(x), px(80.)),
                    bounds,
                    true,
                    &viewport,
                    &history,
                    0
                ),
                Some(history.points[index].date.clone())
            );
            assert_eq!(viewport, before);
            assert!(history.pending.is_none());
        }
        // Rounding must not inspect an adjacent raw point hidden by the plot clip.
        assert_eq!(
            pointer_selection(
                point(bounds.left(), px(80.)),
                bounds,
                true,
                &viewport,
                &history,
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
                pointer_selection(position, bounds, true, &viewport, &history, 0),
                None
            );
            assert_eq!(viewport, before);
            assert!(history.pending.is_none());
        }
        // The keyboard path retains explicit reveal and reaches the history edge.
        let mut keyboard = viewport;
        let i = key_index("home", Some(5), history.points.len()).unwrap();
        keyboard.reveal(&history.points, i);
        assert_eq!(keyboard.start(&history.points), 0.);
        let i = key_index("end", Some(i), history.points.len()).unwrap();
        keyboard.reveal(&history.points, i);
        assert_eq!(keyboard.start(&history.points), 18.);
    }
    #[test]
    fn daily_plot_clips_neighbours_and_selection_before_fixed_axis() {
        let (_, _, bounds) = fixture(5.9, 1.);
        let geometry = PlotGeometry {
            bounds,
            start: 5.9,
            intervals: 1.,
            singleton: false,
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
