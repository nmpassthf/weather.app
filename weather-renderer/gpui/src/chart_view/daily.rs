//! Pure GPU vector rendering for the daily high/low temperature history & forecast chart,
//! with smart non-overlapping date ticks, diurnal spread connectors, and unclipped tooltips.
use gpui_kit::{
    AnyElement, App, Bounds, ContentMask, Div, Element, ElementId, GlobalElementId, Hsla,
    InspectorElementId, IntoElement, LayoutId, PaintQuad, Path, PathBuilder, Pixels, Point, Role,
    Size, TextAlign, TextRun, Window,
    base::plot::{Grid, label::Text},
    canvas, div, fill, point,
    prelude::*,
    px, size,
};
use std::time::Instant;
use weather_schema::DailyTemperaturePoint;

use crate::{
    chart_model::Extent,
    style::{Palette, label, tabular},
};
use weather_gui_core::presentation::{LocalCalendarDay, multi_day_date_label};

pub(super) const HEIGHT: f32 = 168.;
const TOP_Y: f32 = 18.;
const MID_Y: f32 = 70.;
const BOT_Y: f32 = 122.;
const GRID_Y: [f32; 3] = [BOT_Y, MID_Y, TOP_Y];
const DATE_BASELINE_Y: f32 = 152.;
pub(super) const AXIS_WIDTH: f32 = 42.;

/// Only an accepted initial History request arms the entrance reveal.
#[derive(Default)]
pub(super) struct Entrance {
    pub(super) armed: bool,
    pub(super) started: Option<Instant>,
    width: Option<f32>,
    metrics: Option<std::rc::Rc<EntranceMetrics>>,
}

impl Entrance {
    pub(super) fn sync(
        &mut self,
        previous: &crate::chart_model::History,
        next: &crate::chart_model::History,
    ) {
        let replaced = previous.station != next.station || previous.generation != next.generation;
        if replaced {
            *self = Self::default();
        }
        if next.accepted_request != previous.accepted_request
            && next
                .accepted_request
                .as_ref()
                .is_some_and(|request| request.before.is_none())
        {
            *self = Self::default();
            self.armed = true;
        } else if !std::sync::Arc::ptr_eq(&previous.points, &next.points) {
            self.cancel();
        }
    }

    fn cancel(&mut self) {
        self.armed = false;
        self.started = None;
        self.metrics = None;
    }

    pub(super) fn sample(
        &mut self,
        geometry: &super::PlotGeometry,
        rows: &[DailyTemperaturePoint],
        extent: Extent,
        now: Instant,
        reduced: bool,
    ) -> EntranceFrame {
        if !self.armed {
            return EntranceFrame::finished();
        }
        let width = f32::from(geometry.bounds.size.width);
        if self.width.is_some_and(|old| (width - old).abs() >= 1.) {
            self.cancel();
            return EntranceFrame::finished();
        }
        self.width.get_or_insert(width);
        if self.started.is_none() && reduced {
            self.cancel();
            return EntranceFrame::finished();
        }
        let metrics = self
            .metrics
            .get_or_insert_with(|| std::rc::Rc::new(EntranceMetrics::new(rows, geometry, extent)))
            .clone();
        let started = *self.started.get_or_insert(now);
        let elapsed = now.saturating_duration_since(started).as_secs_f32();
        let ease = gpui_kit::base::animation::cubic_bezier(0.23, 1., 0.32, 1.);
        let mut progress = [1.; 2];
        let mut running = false;
        for (series, prog) in progress.iter_mut().enumerate() {
            if metrics.total[series] > 0. {
                let delay = series as f32 * 0.035;
                *prog = ease(((elapsed - delay) / 0.360).clamp(0., 1.));
                running |= elapsed < delay + 0.360;
            }
        }
        if !running {
            self.cancel();
            return EntranceFrame::finished();
        }
        EntranceFrame {
            progress,
            metrics: Some(metrics),
            running,
        }
    }
}

struct EntranceMetrics {
    distances: Vec<[Option<f32>; 2]>,
    total: [f32; 2],
}

impl EntranceMetrics {
    fn new(rows: &[DailyTemperaturePoint], geometry: &super::PlotGeometry, extent: Extent) -> Self {
        let m = geometry.metrics();
        let points: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let x = m.content_x(i as f32);
                [row.max_temperature, row.min_temperature]
                    .map(|v| v.map(|v| point(px(x), y(extent, v))))
            })
            .collect();
        let mut distances = vec![[None; 2]; rows.len()];
        let mut total = [0.; 2];
        for series in 0..2 {
            let mut prev: Option<Point<Pixels>> = None;
            let mut dist = 0.;
            for (i, pair) in points.iter().enumerate() {
                if let Some(next) = pair[series] {
                    if let Some(p) = prev {
                        let len = f32::from(next.x - p.x).hypot(f32::from(next.y - p.y));
                        dist += len;
                        total[series] += len;
                    } else {
                        dist = 0.;
                    }
                    distances[i][series] = Some(dist);
                    prev = Some(next);
                } else {
                    prev = None;
                }
            }
        }
        Self { distances, total }
    }
}

pub(super) struct EntranceFrame {
    progress: [f32; 2],
    metrics: Option<std::rc::Rc<EntranceMetrics>>,
    pub(super) running: bool,
}

impl EntranceFrame {
    fn finished() -> Self {
        Self {
            progress: [1.; 2],
            metrics: None,
            running: false,
        }
    }

    pub(super) fn project(
        &self,
        geometry: &super::PlotGeometry,
        extent: Extent,
        index: usize,
        value: f64,
    ) -> Point<Pixels> {
        point(
            geometry.x(index as f32),
            geometry.bounds.top() + y(extent, value),
        )
    }

    fn line_opacity(&self, series: usize) -> f32 {
        0.45 + 0.55 * self.progress[series]
    }

    fn revealed_segment<'a>(
        &self,
        series: usize,
        start: usize,
        points: &'a [Point<Pixels>],
    ) -> std::borrow::Cow<'a, [Point<Pixels>]> {
        let Some(metrics) = &self.metrics else {
            return std::borrow::Cow::Borrowed(points);
        };
        if self.progress[series] >= 1. {
            return std::borrow::Cow::Borrowed(points);
        }
        let limit = metrics.total[series] * self.progress[series];
        let mut result = Vec::new();
        for (offset, &pt) in points.iter().enumerate() {
            let Some(distance) = metrics
                .distances
                .get(start + offset)
                .and_then(|d| d[series])
            else {
                break;
            };
            if distance > limit {
                if offset > 0
                    && !result.is_empty()
                    && let Some(before) = metrics.distances[start + offset - 1][series]
                    && (distance - before) > 0.
                {
                    result.push(
                        points[offset - 1]
                            + (pt - points[offset - 1]) * ((limit - before) / (distance - before)),
                    );
                }
                break;
            }
            result.push(pt);
        }
        std::borrow::Cow::Owned(result)
    }
}

#[derive(Default)]
pub(super) struct Inspector {
    active_date: Option<String>,
    visible: bool,
    focused: bool,
    pub(super) fade: std::rc::Rc<std::cell::RefCell<InspectorFade>>,
}

impl Inspector {
    pub(super) const HOVER_MODE: gpui_kit::HoverListenerMode =
        gpui_kit::HoverListenerMode::InputModalityIndependent;

    pub(super) fn physical_hover_changed(&mut self, hovered: bool, touch_input: bool) -> bool {
        !hovered && !touch_input && self.hide()
    }

    pub(super) fn sync(&mut self, rows: &[DailyTemperaturePoint]) {
        let measured = |p: &&DailyTemperaturePoint| {
            p.max_temperature.is_some_and(f64::is_finite)
                || p.min_temperature.is_some_and(f64::is_finite)
        };
        if self
            .active_index(rows)
            .and_then(|i| rows.get(i))
            .is_none_or(|r| !measured(&r))
        {
            self.active_date = rows
                .iter()
                .filter(measured)
                .find(|p| p.forecast)
                .or_else(|| rows.iter().rev().find(measured))
                .map(|p| p.date.clone());
            self.hide();
        }
    }

    pub(super) fn active_index(&self, rows: &[DailyTemperaturePoint]) -> Option<usize> {
        let date = self.active_date.as_ref()?;
        rows.binary_search_by(|p| p.date.cmp(date)).ok()
    }

    pub(super) fn visible_index(&self, rows: &[DailyTemperaturePoint]) -> Option<usize> {
        self.visible.then(|| self.active_index(rows)).flatten()
    }

    pub(super) fn show(&mut self, rows: &[DailyTemperaturePoint], index: usize) -> bool {
        let Some(row) = rows.get(index) else {
            return false;
        };
        self.active_date = Some(row.date.clone());
        self.visible = true;
        true
    }

    pub(super) fn hide(&mut self) -> bool {
        std::mem::replace(&mut self.visible, false)
    }

    pub(super) fn focus_changed(
        &mut self,
        rows: &[DailyTemperaturePoint],
        focused: bool,
        keyboard: bool,
        long_press_active: bool,
    ) -> bool {
        let gained = focused && !self.focused;
        self.focused = focused;
        if !focused && !long_press_active {
            self.hide()
        } else if gained && keyboard {
            self.active_index(rows).is_some_and(|i| self.show(rows, i))
        } else {
            false
        }
    }

    pub(super) fn keyboard_dispatched(
        &mut self,
        rows: &[DailyTemperaturePoint],
        focused: bool,
        long_press_active: bool,
    ) -> bool {
        self.focused != focused && self.focus_changed(rows, focused, true, long_press_active)
    }

    pub(super) fn window_resized(&mut self, before: Size<Pixels>, after: Size<Pixels>) -> bool {
        before != after && self.hide()
    }
}

#[derive(Default)]
pub(super) struct InspectorFade {
    started: Option<Instant>,
    from: f32,
    target: f32,
    reversing_start: f32,
    factor: f32,
    duration: f32,
    retained: Option<DailyTemperaturePoint>,
}

impl InspectorFade {
    pub(super) fn sample(
        &mut self,
        selected: Option<&DailyTemperaturePoint>,
        now: Instant,
        reduced: bool,
    ) -> (f32, bool) {
        let elapsed = self
            .started
            .map_or(1., |t| now.saturating_duration_since(t).as_secs_f32());
        let progress = if self.duration > 0. {
            (elapsed / self.duration).min(1.)
        } else {
            1.
        };
        let eased = gpui_kit::base::animation::cubic_bezier(0.23, 1., 0.32, 1.)(progress);
        let value = self.from + (self.target - self.from) * eased;
        let target = if selected.is_some() { 1. } else { 0. };
        if let Some(row) = selected
            && self.retained.as_ref() != Some(row)
        {
            self.retained = Some(row.clone());
        }
        if self.target != target {
            self.factor = if progress < 1. && target == self.reversing_start {
                (eased * self.factor + 1. - self.factor).abs().clamp(0., 1.)
            } else {
                1.
            };
            self.reversing_start = self.target;
            self.from = value;
            self.target = target;
            self.started = Some(now);
            self.duration = (if reduced { 0.0001 } else { 0.120 }) * self.factor;
            return (value, self.duration > 0.);
        }
        (value, progress < 1.)
    }

    pub(super) fn active_row<'a>(
        &self,
        rows: &'a [DailyTemperaturePoint],
    ) -> Option<(usize, &'a DailyTemperaturePoint)> {
        let retained = self.retained.as_ref()?;
        let index = rows.binary_search_by(|p| p.date.cmp(&retained.date)).ok()?;
        rows.get(index).map(|r| (index, r))
    }
}

#[derive(Clone, Default)]
pub(super) struct TooltipAncestorClip(std::rc::Rc<std::cell::Cell<Option<ContentMask<Pixels>>>>);

impl TooltipAncestorClip {
    fn capture(&self, mask: ContentMask<Pixels>) {
        self.0.set(Some(mask));
    }

    pub(super) fn get(&self) -> ContentMask<Pixels> {
        self.0
            .get()
            .expect("daily tooltip prepaint is inside its ancestor-clip capture")
    }

    pub(super) fn wrap(self, plot: AnyElement) -> impl IntoElement {
        TooltipPlot { plot, clip: self }
    }
}

struct TooltipPlot {
    plot: AnyElement,
    clip: TooltipAncestorClip,
}

impl IntoElement for TooltipPlot {
    type Element = Self;
    fn into_element(self) -> Self {
        self
    }
}

impl Element for TooltipPlot {
    type RequestLayoutState = ();
    type PrepaintState = ();

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static std::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, ()) {
        (self.plot.request_layout(window, cx), ())
    }

    fn prepaint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.clip.capture(window.content_mask());
        self.plot.prepaint(window, cx);
        self.clip.0.set(None);
    }

    fn paint(
        &mut self,
        _: Option<&GlobalElementId>,
        _: Option<&InspectorElementId>,
        _: Bounds<Pixels>,
        _: &mut (),
        _: &mut (),
        window: &mut Window,
        cx: &mut App,
    ) {
        self.plot.paint(window, cx);
    }
}

pub(super) fn y(extent: Extent, value: f64) -> Pixels {
    if (extent.max - extent.min).abs() < 1e-6 {
        px(MID_Y)
    } else {
        px((f64::from(BOT_Y)
            - (value - extent.min) / (extent.max - extent.min).max(1.) * f64::from(BOT_Y - TOP_Y))
            as f32)
    }
}

#[derive(Debug, PartialEq)]
pub(super) struct TooltipContent {
    date: String,
    raw_date: String,
    source: &'static str,
    max: String,
    min: String,
}

impl TooltipContent {
    pub(super) fn selected(
        rows: &[DailyTemperaturePoint],
        selected: Option<usize>,
        today: Option<LocalCalendarDay>,
    ) -> Option<Self> {
        let row = rows.get(selected?)?;
        let short = if row.date.len() >= 10 {
            row.date[5..10].replace('-', "/")
        } else {
            row.date.clone()
        };
        let friendly = multi_day_date_label(Some(&row.date), today);
        let raw_date = if friendly != short {
            short
        } else {
            String::new()
        };
        Some(Self {
            date: friendly,
            raw_date,
            source: if row.forecast { "预测" } else { "实测" },
            max: crate::weather_view::value(row.max_temperature, "°", 1),
            min: crate::weather_view::value(row.min_temperature, "°", 1),
        })
    }

    pub(super) fn accessible_name(&self) -> String {
        format!(
            "{} {}，最高温 {}，最低温 {}",
            self.date, self.source, self.max, self.min
        )
    }
}

pub(super) const INSPECTION_LABEL: &str =
    "每日最高和最低气温趋势，悬停、拖动或按左右方向键查看详情";

pub(super) fn tooltip_bounds(plot: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        plot.origin - point(px(AXIS_WIDTH), px(0.)),
        size(plot.size.width + px(AXIS_WIDTH), plot.size.height),
    )
}

pub(super) fn tooltip_anchor(
    geometry: &super::PlotGeometry,
    rows: &[DailyTemperaturePoint],
    selected: Option<usize>,
    extent: Extent,
) -> Option<Point<Pixels>> {
    let index = selected?;
    let row = rows.get(index)?;
    let top = [row.max_temperature, row.min_temperature]
        .into_iter()
        .flatten()
        .filter(|v| v.is_finite())
        .map(|v| y(extent, v))
        .reduce(Pixels::min)
        .unwrap_or(px(MID_Y));
    Some(point(geometry.x(index as f32), geometry.bounds.top() + top))
}

pub(super) fn tooltip_origin(
    anchor: Point<Pixels>,
    target: Bounds<Pixels>,
    measured: Size<Pixels>,
) -> Point<Pixels> {
    let half = (measured.width / 2.).min((target.size.width / 2. - px(4.)).max(px(0.)));
    let center = anchor
        .x
        .max(target.left() + half + px(4.))
        .min(target.right() - half - px(4.));
    let above = anchor.y - measured.height - px(10.);
    point(
        center - measured.width / 2.,
        if above < target.top() + px(2.) {
            anchor.y + px(10.)
        } else {
            above
        },
    )
}

pub(super) fn tooltip(
    content: TooltipContent,
    palette: Palette,
    width: Pixels,
) -> gpui_kit::Stateful<Div> {
    let available = (width - px(8.)).max(px(0.));
    div()
        .id("daily-temperature-tooltip")
        .role(Role::Tooltip)
        .aria_label(content.accessible_name())
        .flex()
        .items_center()
        .gap(px(12.))
        .min_w(px(176.).min(available))
        .max_w(available)
        .px(px(11.))
        .py(px(7.))
        .border_1()
        .border_color(palette.border_strong)
        .rounded(px(10.))
        .bg(palette.card_elevated)
        .shadow(vec![palette.popover_shadow()])
        .text_color(palette.text)
        .whitespace_nowrap()
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(64.))
                .gap(px(2.))
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(5.))
                        .child(label(content.date, 11.5, 630.).truncate())
                        .when(!content.raw_date.is_empty(), |d| {
                            d.child(tabular(content.raw_date, 10., 430.).text_color(palette.muted))
                        }),
                )
                .child(label(content.source, 9.5, 480.).text_color(palette.muted)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(label("最高", 9.5, 450.).text_color(palette.muted))
                .child(tabular(content.max, 12., 650.).text_color(palette.temp_warm)),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(1.))
                .child(label("最低", 9.5, 450.).text_color(palette.muted))
                .child(tabular(content.min, 12., 650.).text_color(palette.temp_cool)),
        )
}

pub(super) struct AnnotationDash {
    pub path: Path<Pixels>,
    pub color: Hsla,
}

pub(super) struct ForecastAnnotation {
    pub region: PaintQuad,
    pub boundary: Vec<AnnotationDash>,
    pub label_x: Pixels,
}

fn vertical_dashes(
    top: Pixels,
    height: f32,
    x: Pixels,
    dash: f32,
    color: Hsla,
) -> Vec<AnnotationDash> {
    let mut paths = Vec::new();
    let mut offset = 0.;
    while offset < height {
        let mut path = PathBuilder::stroke(px(1.));
        path.move_to(point(x, top + px(offset)));
        path.line_to(point(x, top + px((offset + dash).min(height))));
        if let Ok(path) = path.build() {
            paths.push(AnnotationDash { path, color });
        }
        offset += dash * 2.;
    }
    paths
}

pub(super) fn forecast_annotation(
    geometry: &super::PlotGeometry,
    len: usize,
    first_forecast: Option<usize>,
    palette: Palette,
) -> Option<ForecastAnnotation> {
    let index = first_forecast.filter(|&i| i < len)?;
    let m = geometry.metrics();
    let raw_boundary = if index == 0 {
        0.
    } else {
        (m.content_x((index - 1) as f32) + m.content_x(index as f32)) * 0.5
    };
    let boundary_x = geometry.bounds.left() + px(raw_boundary - m.scroll(geometry.start));
    let top = geometry.bounds.top() + px(8.);
    let h = BOT_Y + 8.;
    let region = fill(
        Bounds::new(
            point(boundary_x, top),
            size(px((m.content_width - raw_boundary).max(0.)), px(h)),
        ),
        palette.accent.opacity(0.045),
    );
    let boundary = vertical_dashes(top, h, boundary_x, 4., palette.accent.opacity(0.36));
    Some(ForecastAnnotation {
        region,
        boundary,
        label_x: boundary_x + px(8.),
    })
}

pub(super) fn axis(extent: Extent, palette: Palette) -> impl IntoElement {
    let span = (extent.max - extent.min).max(1.);
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let labels = [0., 0.5, 1.]
                .into_iter()
                .zip(GRID_Y)
                .map(|(ratio, y_pos)| {
                    Text::new(
                        crate::weather_view::value(Some(extent.min + ratio * span), "°", 0),
                        point(px(AXIS_WIDTH - 8.), px(y_pos)),
                        palette.muted,
                    )
                    .font_size(px(10.5))
                    .align(TextAlign::Right)
                })
                .collect();
            paint_labels(labels, bounds.origin, window, cx);
        },
    )
    .w(px(AXIS_WIDTH))
    .flex_shrink_0()
    .h(px(HEIGHT))
}

pub(super) fn paint_grid(geometry: &super::PlotGeometry, palette: Palette, window: &mut Window) {
    let plot = Bounds::new(
        geometry.bounds.origin,
        size(geometry.bounds.size.width, px(HEIGHT)),
    );
    Grid::new()
        .y(GRID_Y.map(px))
        .stroke(palette.border)
        .dash_array(&[px(3.), px(3.)])
        .paint(&plot, window);
}

/// Computes the baseline label stride for the given point spacing.
pub(super) fn date_tick_step(spacing: f32) -> usize {
    if !spacing.is_finite() || spacing <= 0. {
        return 1;
    }
    (52. / spacing).ceil().max(1.) as usize
}

/// Formats compact axis date labels (`今天` / `明天` / `MM/DD`, or `YY/MM/DD` across year changes)
/// so zoomed-out historical axes stay concise instead of repeating 10-char `YYYY-MM-DD`.
fn axis_date_label(
    date_str: &str,
    spacing: f32,
    today: Option<LocalCalendarDay>,
    reference_year: Option<i32>,
) -> (String, bool) {
    let friendly = multi_day_date_label(Some(date_str), today);
    if friendly == "今天" {
        return (friendly, true);
    }
    if friendly == "明天" || (friendly == "昨天" && spacing >= 48.) {
        return (friendly, false);
    }
    if let Ok(parsed) = chrono::NaiveDate::parse_from_str(date_str, "%Y-%m-%d") {
        use chrono::Datelike;
        let show_year = reference_year.is_some_and(|ry| ry != parsed.year());
        let formatted = if show_year {
            format!(
                "{:02}/{:02}/{:02}",
                parsed.year().rem_euclid(100),
                parsed.month(),
                parsed.day()
            )
        } else {
            format!("{:02}/{:02}", parsed.month(), parsed.day())
        };
        return (formatted, false);
    }
    (friendly, false)
}

/// Pure horizontal interval filter: accepts candidate `(center_x, width, priority)` items in
/// priority order (e.g. `今天` first, then right-to-left historical ticks), rejecting any label
/// that clips plot edges or collides within `min_gap` of an already accepted tick.
fn non_overlapping_indices(
    candidates: &[(f32, f32, bool)],
    plot_width: f32,
    min_gap: f32,
) -> Vec<usize> {
    let mut order: Vec<usize> = (0..candidates.len()).collect();
    // Priority items (`今天`) win first; remaining ticks resolve right-to-left to match right-anchored zoom.
    order.sort_by(|&a, &b| {
        candidates[b]
            .2
            .cmp(&candidates[a].2)
            .then_with(|| b.cmp(&a))
    });
    let mut occupied: Vec<(f32, f32)> = Vec::with_capacity(candidates.len());
    let mut accepted = Vec::with_capacity(candidates.len());
    for idx in order {
        let (center_x, width, _) = candidates[idx];
        let half = width * 0.5;
        let left = center_x - half;
        let right = center_x + half;
        if left < 2. || right > plot_width - 2. {
            continue;
        }
        let padded_left = left - min_gap;
        let padded_right = right + min_gap;
        if occupied
            .iter()
            .any(|&(ol, or)| padded_left < or && padded_right > ol)
        {
            continue;
        }
        occupied.push((left, right));
        accepted.push(idx);
    }
    accepted.sort_unstable();
    accepted
}

pub(super) fn paint_dates(
    geometry: &super::PlotGeometry,
    points: &[DailyTemperaturePoint],
    range: (usize, usize),
    forecast_label_x: Option<Pixels>,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) {
    use chrono::Datelike;

    let (first, last) = range;
    let m = geometry.metrics();
    let step = date_tick_step(m.spacing) as i64;
    let today = super::local_day();
    let plot_width = f32::from(geometry.bounds.size.width);

    if let Some(fx) = forecast_label_x {
        let local_x = fx - geometry.bounds.left();
        if local_x >= px(4.) && local_x <= geometry.bounds.size.width - px(28.) {
            paint_labels(
                vec![
                    Text::new(
                        "预报",
                        point(local_x, px(14.)),
                        palette.accent.opacity(0.85),
                    )
                    .font_size(px(9.5))
                    .align(TextAlign::Left),
                ],
                geometry.bounds.origin,
                window,
                cx,
            );
        }
    }

    // Anchor tick stride to `今天` (or the rightmost date) in calendar/index space so
    // prepending older history pages never shifts existing date ticks by 1 day.
    let anchor_index = points
        .iter()
        .position(|r| multi_day_date_label(Some(&r.date), today) == "今天")
        .or_else(|| points.len().checked_sub(1))
        .unwrap_or(0);
    let anchor_date = points
        .get(anchor_index)
        .and_then(|r| chrono::NaiveDate::parse_from_str(&r.date, "%Y-%m-%d").ok());
    let ref_year = anchor_date
        .map(|d| d.year())
        .or_else(|| Some(chrono::Local::now().year()));

    let mut tick_texts: Vec<Text> = Vec::new();
    let mut tick_priorities: Vec<bool> = Vec::new();

    for (i, row) in points
        .iter()
        .enumerate()
        .take(last.saturating_add(1))
        .skip(first)
    {
        let (text_str, is_today) = axis_date_label(&row.date, m.spacing, today, ref_year);
        if !is_today && step > 1 {
            let aligned = if let (Some(ad), Ok(cd)) = (
                anchor_date,
                chrono::NaiveDate::parse_from_str(&row.date, "%Y-%m-%d"),
            ) {
                (ad - cd).num_days().rem_euclid(step) == 0
            } else {
                (anchor_index as i64 - i as i64).rem_euclid(step) == 0
            };
            if !aligned {
                continue;
            }
        }
        let local_x = px(m.x(i as f32, geometry.start));
        tick_texts.push(
            Text::new(
                text_str,
                point(local_x, px(DATE_BASELINE_Y)),
                if is_today {
                    palette.accent
                } else {
                    palette.muted
                },
            )
            .font_size(px(10.))
            .align(TextAlign::Center),
        );
        tick_priorities.push(is_today);
    }

    // Measure exact shaped widths and cull any colliding ticks before painting.
    let mut shaped = Vec::with_capacity(tick_texts.len());
    let mut candidates = Vec::with_capacity(tick_texts.len());
    for (lbl, is_today) in tick_texts.into_iter().zip(tick_priorities) {
        let mut font = crate::style::numeric_font();
        font.weight = lbl.font_weight;
        let run = TextRun {
            len: lbl.text.len(),
            font,
            color: lbl.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(lbl.text.clone(), lbl.font_size, &[run], None);
        let width_f32 = f32::from(line.width());
        candidates.push((f32::from(lbl.origin.x), width_f32, is_today));
        shaped.push((lbl, line));
    }

    for keep in non_overlapping_indices(&candidates, plot_width, 10.) {
        let (lbl, line) = &shaped[keep];
        let at =
            geometry.bounds.origin + label_origin(lbl, line.width(), line.ascent, line.descent);
        let _ = line.paint(at, lbl.font_size, TextAlign::Left, None, window, cx);
    }
}

fn label_origin(label: &Text, width: Pixels, ascent: Pixels, descent: Pixels) -> Point<Pixels> {
    let x = match label.align {
        TextAlign::Center => width / 2.,
        TextAlign::Right => width,
        _ => px(0.),
    };
    label.origin - point(x, (label.font_size - ascent - descent) / 2. + ascent)
}

fn paint_labels(labels: Vec<Text>, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
    for lbl in labels {
        let mut font = crate::style::numeric_font();
        font.weight = lbl.font_weight;
        let run = TextRun {
            len: lbl.text.len(),
            font,
            color: lbl.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(lbl.text.clone(), lbl.font_size, &[run], None);
        let at = origin + label_origin(&lbl, line.width(), line.ascent, line.descent);
        let _ = line.paint(at, lbl.font_size, TextAlign::Left, None, window, cx);
    }
}

fn circle_path(center: Point<Pixels>, radius: f32) -> Option<Path<Pixels>> {
    let mut b = PathBuilder::fill();
    let r = point(px(radius), px(radius));
    b.move_to(center + point(px(radius), px(0.)));
    b.arc_to(r, px(0.), false, true, center - point(px(radius), px(0.)));
    b.arc_to(r, px(0.), false, true, center + point(px(radius), px(0.)));
    b.close();
    b.build().ok()
}

fn are_dates_consecutive(earlier: &str, later: &str) -> bool {
    let Ok(d1) = chrono::NaiveDate::parse_from_str(earlier, "%Y-%m-%d") else {
        return false;
    };
    let Ok(d2) = chrono::NaiveDate::parse_from_str(later, "%Y-%m-%d") else {
        return false;
    };
    (d2 - d1).num_days() == 1
}

fn dashed_line_paths(
    from: Point<Pixels>,
    to: Point<Pixels>,
    dash: f32,
    gap: f32,
    stroke_width: f32,
) -> Vec<Path<Pixels>> {
    let dx = f32::from(to.x - from.x);
    let dy = f32::from(to.y - from.y);
    let len = dx.hypot(dy);
    if !len.is_finite() || len <= 0.5 {
        return Vec::new();
    }
    let ux = dx / len;
    let uy = dy / len;
    let step = (dash + gap).max(1.);
    let mut out = Vec::new();
    let mut d = 0.;
    while d < len {
        let end = (d + dash).min(len);
        if end - d >= 0.6 {
            let mut b = PathBuilder::stroke(px(stroke_width));
            b.move_to(point(from.x + px(ux * d), from.y + px(uy * d)));
            b.line_to(point(from.x + px(ux * end), from.y + px(uy * end)));
            if let Ok(path) = b.build() {
                out.push(path);
            }
        }
        d += step;
    }
    out
}

pub(super) fn animated_paths(
    points: &[DailyTemperaturePoint],
    first: usize,
    last: usize,
    spacing: f32,
    project: impl Fn(usize, f64) -> Point<Pixels>,
    palette: Palette,
    entrance: &EntranceFrame,
) -> Vec<(Path<Pixels>, Hsla)> {
    if points.is_empty() {
        return Vec::new();
    }
    let mut paths = Vec::new();
    let range_start = first.saturating_sub(1).min(points.len());
    let range_end = (last + 1).min(points.len());
    let visible = &points[range_start..range_end];

    // 1. Subtle vertical diurnal spread connectors (min..max) when spacing allows clarity
    if spacing >= 10. && entrance.progress[0] >= 0.5 {
        let connector_alpha = ((entrance.progress[0] - 0.5) * 2.).clamp(0., 1.);
        for (offset, p) in visible.iter().enumerate() {
            if let (Some(hi), Some(lo)) = (p.max_temperature, p.min_temperature) {
                let top_pt = project(range_start + offset, hi);
                let bot_pt = project(range_start + offset, lo);
                let mut bar = PathBuilder::stroke(px(1.5));
                bar.move_to(top_pt);
                bar.line_to(bot_pt);
                if let Ok(path) = bar.build() {
                    paths.push((path, palette.border_strong.opacity(0.65 * connector_alpha)));
                }
            }
        }
    }

    // 2. High & Low series: solid strokes for consecutive days, dashed bridges across gaps
    let line_width = (spacing * 0.25).clamp(1.35, 2.2);
    let dash_width = (line_width * 0.74).clamp(1.1, 1.6);
    let isolated_radius = (spacing * 0.35).clamp(1.4, 2.3);
    let mut isolated_markers: Vec<(Point<Pixels>, Hsla)> = Vec::new();
    for (series, (high, mut color)) in super::daily_series_colors(palette).into_iter().enumerate() {
        color.a *= entrance.line_opacity(series);
        let dashed_color = color.opacity(color.a * 0.58);
        let reading_of = |p: &DailyTemperaturePoint| {
            if high {
                p.max_temperature
            } else {
                p.min_temperature
            }
        };

        // Expand scan across missing values straddling viewport edges so dashed bridges don't pop
        let mut scan_start = range_start;
        while scan_start > 0 && reading_of(&points[scan_start]).is_none() {
            scan_start -= 1;
        }
        let mut scan_end = range_end.saturating_sub(1);
        while scan_end + 1 < points.len() && reading_of(&points[scan_end]).is_none() {
            scan_end += 1;
        }

        let mut segment: Vec<Point<Pixels>> = Vec::new();
        let mut segment_start = scan_start;
        let mut prev_valid: Option<(usize, Point<Pixels>)> = None;

        let flush_segment =
            |seg: &[Point<Pixels>],
             start: usize,
             out: &mut Vec<(Path<Pixels>, Hsla)>,
             isolated: &mut Vec<(Point<Pixels>, Hsla)>| {
                if seg.len() == 1 && spacing < 18. && !entrance.running {
                    isolated.push((seg[0], color));
                }
                let revealed = entrance.revealed_segment(series, start, seg);
                if revealed.len() >= 2 {
                    let mut stroke = PathBuilder::stroke(px(line_width));
                    stroke.move_to(revealed[0]);
                    for pt in &revealed[1..] {
                        stroke.line_to(*pt);
                    }
                    if let Ok(path) = stroke.build() {
                        out.push((path, color));
                    }
                }
            };

        for (offset, row) in points[scan_start..=scan_end].iter().enumerate() {
            let idx = scan_start + offset;
            let Some(v) = reading_of(row) else {
                continue;
            };
            let pt = project(idx, v);
            if let Some((prev_idx, prev_pt)) = prev_valid {
                let consecutive =
                    idx == prev_idx + 1 && are_dates_consecutive(&points[prev_idx].date, &row.date);
                if consecutive {
                    segment.push(pt);
                } else {
                    flush_segment(&segment, segment_start, &mut paths, &mut isolated_markers);
                    segment.clear();
                    // Dashed bridge across missing calendar dates or missing single-series readings
                    let bridge_pts = [prev_pt, pt];
                    let bridge_end = entrance.revealed_segment(series, prev_idx, &bridge_pts);
                    if bridge_end.len() >= 2 {
                        for dash_path in
                            dashed_line_paths(bridge_end[0], bridge_end[1], 5.0, 4.0, dash_width)
                        {
                            paths.push((dash_path, dashed_color));
                        }
                    }
                    segment_start = idx;
                    segment.push(pt);
                }
            } else {
                segment_start = idx;
                segment.push(pt);
            }
            prev_valid = Some((idx, pt));
        }
        if !segment.is_empty() {
            flush_segment(&segment, segment_start, &mut paths, &mut isolated_markers);
        }
    }

    for (center, color) in isolated_markers {
        if let Some(dot) = circle_path(center, isolated_radius) {
            paths.push((dot, color));
        }
    }

    // 3. Data markers when spacing is wide enough that dots don't crowd into a solid bar
    if spacing >= 18. && !entrance.running {
        for (high, color) in super::daily_series_colors(palette) {
            for (offset, p) in visible.iter().enumerate() {
                let val = if high {
                    p.max_temperature
                } else {
                    p.min_temperature
                };
                if let Some(v) = val {
                    let center = project(range_start + offset, v);
                    if let Some(ring) = circle_path(center, 3.8) {
                        paths.push((ring, palette.card_elevated));
                    }
                    if let Some(dot) = circle_path(center, 2.5) {
                        paths.push((dot, color));
                    }
                }
            }
        }
    }

    paths
}

/// Pure GPU-painted vertical hairline and dual-series halos for the hovered/focused day.
pub(super) fn paint_inspector(
    geometry: &super::PlotGeometry,
    row: &DailyTemperaturePoint,
    index: usize,
    opacity: f32,
    extent: Extent,
    palette: Palette,
    window: &mut Window,
) {
    if opacity <= 0.01 {
        return;
    }
    let x = geometry.x(index as f32);
    let mut guide = PathBuilder::stroke(px(1.));
    guide.move_to(point(x, geometry.bounds.top() + px(10.)));
    guide.line_to(point(x, geometry.bounds.top() + px(BOT_Y + 6.)));
    if let Ok(path) = guide.build() {
        window.paint_path(path, palette.accent.opacity(0.42 * opacity));
    }

    for (high, color) in super::daily_series_colors(palette) {
        let Some(val) = (if high {
            row.max_temperature
        } else {
            row.min_temperature
        }) else {
            continue;
        };
        let center = point(x, geometry.bounds.top() + y(extent, val));
        if let Some(halo) = circle_path(center, 7.5) {
            window.paint_path(halo, color.opacity(0.22 * opacity));
        }
        if let Some(ring) = circle_path(center, 4.4) {
            window.paint_path(ring, palette.card_elevated.opacity(opacity));
        }
        if let Some(dot) = circle_path(center, 3.1) {
            window.paint_path(dot, color.opacity(opacity));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        Entrance, EntranceFrame, Inspector, animated_paths, are_dates_consecutive, axis_date_label,
        date_tick_step, non_overlapping_indices,
    };
    use crate::chart_model::History;
    use crate::style::Palette;
    use gpui_kit::{point, px};
    use weather_gui_core::presentation::{LocalCalendarDay, WeatherAtmosphere};
    use weather_schema::DailyTemperaturePoint;

    #[test]
    fn smart_date_tick_step_prevents_label_collision_at_dense_zoom() {
        assert_eq!(date_tick_step(72.), 1);
        assert_eq!(date_tick_step(52.), 1);
        assert_eq!(date_tick_step(30.), 2);
        assert_eq!(date_tick_step(15.), 4);
        assert_eq!(date_tick_step(8.), 7);
    }

    #[test]
    fn axis_date_summary_and_collision_culling_preserve_today_and_prevent_overlap() {
        let today = LocalCalendarDay::new(2026, 12, 1);
        assert_eq!(
            axis_date_label("2026-12-01", 20., today, Some(2026)),
            ("今天".into(), true)
        );
        assert_eq!(
            axis_date_label("2026-11-24", 20., today, Some(2026)),
            ("11/24".into(), false)
        );
        assert_eq!(
            axis_date_label("2025-12-30", 20., today, Some(2026)),
            ("25/12/30".into(), false)
        );

        // Crowded ticks every 18px (~34px wide each): `今天` (index 3) wins, neighbors cull cleanly
        let candidates = [
            (30., 34., false),
            (48., 34., false),
            (66., 34., false),
            (84., 26., true),
            (102., 34., false),
            (138., 34., false),
        ];
        let kept = non_overlapping_indices(&candidates, 240., 8.);
        assert!(kept.contains(&3), "`今天` must always remain visible");
        for pair in kept.windows(2) {
            let (x1, w1, _) = candidates[pair[0]];
            let (x2, w2, _) = candidates[pair[1]];
            assert!(
                (x2 - w2 * 0.5) - (x1 + w1 * 0.5) >= 8. - 1e-4,
                "overlapping ticks accepted: {kept:?}"
            );
        }
    }

    #[test]
    fn discontinuous_dates_emit_dashed_bridges_instead_of_single_solid_jump() {
        assert!(are_dates_consecutive("2026-11-20", "2026-11-21"));
        assert!(!are_dates_consecutive("2026-11-20", "2026-11-23"));
        assert!(!are_dates_consecutive("2026-11-21", "2026-11-20"));

        let p = Palette::new(false, WeatherAtmosphere::Clear);
        let entrance = EntranceFrame::finished();
        let contiguous = vec![
            DailyTemperaturePoint {
                date: "2026-11-20".into(),
                max_temperature: Some(15.),
                min_temperature: None,
                forecast: false,
            },
            DailyTemperaturePoint {
                date: "2026-11-21".into(),
                max_temperature: Some(5.),
                min_temperature: None,
                forecast: false,
            },
        ];
        let gapped = vec![
            DailyTemperaturePoint {
                date: "2026-11-20".into(),
                max_temperature: Some(15.),
                min_temperature: None,
                forecast: false,
            },
            DailyTemperaturePoint {
                date: "2026-11-25".into(),
                max_temperature: Some(5.),
                min_temperature: None,
                forecast: false,
            },
        ];
        let proj = |i: usize, v: f64| point(px(30. + i as f32 * 80.), px(100. - v as f32));
        let solid_paths = animated_paths(&contiguous, 0, 1, 12., proj, p, &entrance);
        let dashed_paths = animated_paths(&gapped, 0, 1, 12., proj, p, &entrance);
        assert_eq!(solid_paths.len(), 1, "consecutive days use 1 solid path");
        assert!(
            dashed_paths.len() > 4,
            "date gap must render multiple dash segments, got {}",
            dashed_paths.len()
        );
    }

    #[test]
    fn inspector_state_retains_date_across_history_prepends() {
        let initial = vec![
            DailyTemperaturePoint {
                date: "2026-11-20".into(),
                max_temperature: Some(15.),
                min_temperature: Some(5.),
                forecast: false,
            },
            DailyTemperaturePoint {
                date: "2026-11-21".into(),
                max_temperature: Some(16.),
                min_temperature: Some(6.),
                forecast: true,
            },
        ];
        let mut inspector = Inspector::default();
        inspector.sync(&initial);
        assert_eq!(inspector.active_index(&initial), Some(1));
        assert!(inspector.show(&initial, 1));
        assert_eq!(inspector.visible_index(&initial), Some(1));

        let mut prepended = vec![DailyTemperaturePoint {
            date: "2026-11-19".into(),
            max_temperature: Some(14.),
            min_temperature: Some(4.),
            forecast: false,
        }];
        prepended.extend(initial);
        inspector.sync(&prepended);
        assert_eq!(inspector.visible_index(&prepended), Some(2));
    }

    #[test]
    fn entrance_animation_arms_only_for_initial_page_and_not_pagination_prepend() {
        let mut h = History::default();
        h.reset(Some("北京".into()));
        let req1 = h.begin().unwrap();
        assert!(req1.before.is_none());
        let before_first = h.clone();
        h.complete(
            &req1,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: vec![DailyTemperaturePoint {
                    date: "2026-11-20".into(),
                    max_temperature: Some(15.),
                    min_temperature: Some(5.),
                    forecast: false,
                }],
                next_before_date: Some("2026-11-20".into()),
                has_more_history: true,
            }),
        );

        let mut entrance = Entrance::default();
        entrance.sync(&before_first, &h);
        assert!(entrance.armed);

        let req2 = h.begin().unwrap();
        assert_eq!(req2.before.as_deref(), Some("2026-11-20"));
        let before_second = h.clone();
        h.complete(
            &req2,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: vec![DailyTemperaturePoint {
                    date: "2026-11-19".into(),
                    max_temperature: Some(14.),
                    min_temperature: Some(4.),
                    forecast: false,
                }],
                next_before_date: Some("2026-11-19".into()),
                has_more_history: false,
            }),
        );
        entrance.sync(&before_second, &h);
        assert!(!entrance.armed && entrance.started.is_none());
    }
}
