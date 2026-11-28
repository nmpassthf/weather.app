//! Daily-only SVG adapters from Tauri 3e9ba8c; horizontal anchors stay with the caller.
use gpui_kit::{
    AnyElement, App, AvailableSpace, Bounds, ContentMask, DevicePixels, Div, Element, ElementId,
    FillOptions, FillRule, FontFeatures, GlobalElementId, Hsla, InspectorElementId, IntoElement,
    LayoutId, ObjectFit, PaintQuad, Path, PathBuilder, PathStyle, Pixels, Point, RenderImage, Rgba,
    Role, Size, TextAlign, TextRun, Window,
    base::plot::{Grid, label::Text},
    canvas, div, fill, img, point,
    prelude::*,
    px, size,
};
use weather_schema::DailyTemperaturePoint;

use crate::{chart_model::Extent, legacy_style::Palette};
use weather_gui_core::presentation::{LocalCalendarDay, multi_day_date_label};

/// Only an accepted initial History request arms this effect, including when
/// watch coalesces retirement and success. Weather alone never replays old paths.
#[derive(Default)]
pub(super) struct Entrance {
    armed: bool,
    started: Option<std::time::Instant>,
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
            // Accepted pages replace paths even when their values are identical.
            // Loading/error publications retain the Arc and do not cancel.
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
        now: std::time::Instant,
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
        // Legacy checks reduced motion only when animateChartPaths starts.
        if self.started.is_none() && reduced {
            self.cancel();
            return EntranceFrame::finished();
        }
        let coordinates = PaintCoordinates::new(geometry);
        if self
            .metrics
            .as_ref()
            .is_none_or(|m| m.coordinates != coordinates)
        {
            self.metrics = Some(std::rc::Rc::new(EntranceMetrics::new(
                rows,
                coordinates,
                extent,
            )));
        }
        let metrics = self.metrics.as_ref().unwrap().clone();
        let started = *self.started.get_or_insert(now);
        let elapsed = now.saturating_duration_since(started).as_secs_f32();
        let ease = gpui_kit::base::animation::cubic_bezier(0.23, 1., 0.32, 1.);
        let mut progress = [1.; 2];
        let mut running = false;
        for (series, progress) in progress.iter_mut().enumerate() {
            if metrics.total[series] > 0. {
                let delay = series as f32 * 0.035;
                *progress = ease(((elapsed - delay) / 0.380).clamp(0., 1.));
                running |= elapsed < delay + 0.380;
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

/// One length per genuine M/L subpath; dash phase restarts at every M. The
/// dasharray length is the SUM of all subpath lengths, never viewport width.
struct EntranceMetrics {
    coordinates: PaintCoordinates,
    points: Vec<[Option<Point<Pixels>>; 2]>,
    distances: Vec<[Option<f32>; 2]>,
    total: [f32; 2],
}
impl EntranceMetrics {
    fn new(rows: &[DailyTemperaturePoint], coordinates: PaintCoordinates, extent: Extent) -> Self {
        // Cache the full serialized M/L endpoints once, not once per animation frame.
        let points: Vec<_> = rows
            .iter()
            .enumerate()
            .map(|(i, row)| {
                let x = px(coordinates.x(i));
                [row.max_temperature, row.min_temperature]
                    .map(|v| v.map(|v| point(x, px(paint_y(extent, v)))))
            })
            .collect();
        let mut distances = vec![[None; 2]; rows.len()];
        let mut total = [0.; 2];
        for series in 0..2 {
            let mut previous: Option<Point<Pixels>> = None;
            let mut distance = 0.;
            for (i, pair) in points.iter().enumerate() {
                if let Some(next) = pair[series] {
                    if let Some(previous) = previous {
                        let length =
                            f32::from(next.x - previous.x).hypot(f32::from(next.y - previous.y));
                        distance += length;
                        total[series] += length;
                    } else {
                        distance = 0.;
                    }
                    distances[i][series] = Some(distance);
                    previous = Some(next);
                } else {
                    previous = None;
                }
            }
        }
        Self {
            coordinates,
            points,
            distances,
            total,
        }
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
    /// Production lines and ordinary circles share the cached serialized endpoints.
    /// Translation remains raw; revealed partial endpoints are never serialized again.
    pub(super) fn project(
        &self,
        geometry: &super::PlotGeometry,
        rows: &[DailyTemperaturePoint],
        extent: Extent,
        index: usize,
        value: f64,
    ) -> Point<Pixels> {
        let content = if let Some(metrics) = &self.metrics {
            let series = usize::from(rows[index].max_temperature != Some(value));
            metrics.points[index][series].expect("genuine series point")
        } else {
            point(
                px(PaintCoordinates::new(geometry).x(index)),
                px(paint_y(extent, value)),
            )
        };
        paint_screen(geometry, content)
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
        for (offset, &point) in points.iter().enumerate() {
            let distance = metrics.distances[start + offset][series].expect("genuine series point");
            if distance > limit {
                if offset > 0 && !result.is_empty() {
                    let before = metrics.distances[start + offset - 1][series].unwrap();
                    result.push(
                        points[offset - 1]
                            + (point - points[offset - 1])
                                * ((limit - before) / (distance - before)),
                    );
                }
                break;
            }
            result.push(point);
        }
        std::borrow::Cow::Owned(result)
    }
}

/// Legacy activeIndex survives hideInspector; store the real date so prepends
/// cannot silently select another day. The visible gate controls tooltip/accessibility;
/// the isolated SVG group may finish fading after that gate closes.
#[derive(Default)]
pub(super) struct Inspector {
    active_date: Option<String>,
    visible: bool,
    focused: bool,
    pub(super) fade: std::rc::Rc<std::cell::RefCell<InspectorFade>>,
}
impl Inspector {
    // Keep GPUI's physical hover edge across keyboard frames, rather than
    // ignoring a synthetic false after the backend has already stored it.
    pub(super) const HOVER_MODE: gpui_kit::HoverListenerMode =
        gpui_kit::HoverListenerMode::InputModalityIndependent;

    pub(super) fn physical_hover_changed(&mut self, hovered: bool, touch_input: bool) -> bool {
        // The hover listener also receives real MouseExit, which can retain
        // Keyboard modality. Do not require Mouse modality to accept its false.
        // Touch hover changes must not cancel the separate long-press inspector.
        !hovered && !touch_input && self.hide()
    }
    pub(super) fn sync(&mut self, rows: &[DailyTemperaturePoint]) {
        if self.active_index(rows).is_none() {
            self.active_date = rows
                .iter()
                .find(|p| p.forecast)
                .or_else(|| rows.last())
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
        // Unrelated keys elsewhere are not blur; keys while already focused do
        // not resurrect an inspector hidden by resize or pointerleave.
        self.focused != focused && self.focus_changed(rows, focused, true, long_press_active)
    }
    pub(super) fn window_resized(&mut self, before: Size<Pixels>, after: Size<Pixels>) -> bool {
        before != after && self.hide()
    }
}

/// Daily-only CSS opacity state. Reset with Inspector, independently of recent effects.
#[derive(Default)]
pub(super) struct InspectorFade {
    started: Option<std::time::Instant>,
    from: f32,
    target: f32,
    reversing_start: f32,
    factor: f32,
    duration: f32,
    retained: Option<DailyTemperaturePoint>,
}
impl InspectorFade {
    fn sample(
        &mut self,
        selected: Option<&DailyTemperaturePoint>,
        now: std::time::Instant,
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
        let eased = gpui_kit::base::animation::cubic_bezier(0.25, 0.1, 0.25, 1.)(progress);
        let value = self.from + (self.target - self.from) * eased;
        let target = if selected.is_some() { 1. } else { 0. };
        if let Some(row) = selected
            && self.retained.as_ref() != Some(row)
        {
            self.retained = Some(row.clone());
        }
        if self.target != target {
            // CSS reversing-adjusted start value and shortening factor. Moving to
            // another date while visible updates geometry, not this transition.
            self.factor = if progress < 1. && target == self.reversing_start {
                (eased * self.factor + 1. - self.factor).abs().clamp(0., 1.)
            } else {
                1.
            };
            self.reversing_start = self.target;
            self.from = value;
            self.target = target;
            self.started = Some(now);
            self.duration = (if reduced { 0.00001 } else { 0.100 }) * self.factor;
            return (value, self.duration > 0.);
        }
        (value, progress < 1.)
    }
    fn geometry(
        &self,
        geometry: &super::PlotGeometry,
        rows: &[DailyTemperaturePoint],
        extent: Extent,
    ) -> Option<(Point<Pixels>, [Option<f32>; 2])> {
        let row = self.retained.as_ref()?;
        // Never reinterpret a retained index after history is prepended.
        let index = rows.binary_search_by(|p| p.date.cmp(&row.date)).ok()?;
        Some((
            point(paint_x(geometry, index), geometry.bounds.top()),
            [row.max_temperature, row.min_temperature].map(|v| v.map(|v| paint_y(extent, v))),
        ))
    }
}

// A bounded, transparent strip containing the whole SVG group. Compositing this
// once is essential: independently fading overlapping guide/halos/points is wrong.
const INSPECTOR_WIDTH: f32 = 21.; // radius 7 + stroke/2 2.5 + one pixel of padding per side
const INSPECTOR_OBJECT_FIT: ObjectFit = ObjectFit::Fill;
#[derive(Clone, Copy, PartialEq)]
struct InspectorKey {
    ys: [Option<f32>; 2],
    scale: f32,
    palette: Palette,
}
impl InspectorKey {
    fn image_bounds(self, anchor: Point<Pixels>, image_size: Size<DevicePixels>) -> Bounds<Pixels> {
        // Ceil padding belongs on the right/bottom. Do not recenter on the
        // padded bitmap or fit it back into the unpadded SVG dimensions.
        Bounds::new(
            anchor - point(px(INSPECTOR_WIDTH / 2.), px(0.)),
            image_size.map(|v| px(u32::from(v) as f32 / self.scale)),
        )
    }
}
#[derive(Default)]
struct InspectorCache {
    image: Option<(InspectorKey, std::sync::Arc<RenderImage>)>,
}
impl InspectorCache {
    fn release(&mut self, release: impl FnOnce(std::sync::Arc<RenderImage>)) {
        if let Some((_, image)) = self.image.take() {
            release(image);
        }
    }
    fn get(
        &mut self,
        key: InspectorKey,
        release: impl FnOnce(std::sync::Arc<RenderImage>),
    ) -> anyhow::Result<std::sync::Arc<RenderImage>> {
        if let Some((old, image)) = &self.image
            && *old == key
        {
            return Ok(image.clone());
        }
        // Failure leaves the old owner intact, but the caller never displays a
        // stale image at new geometry. Release only after a successful replacement.
        let image = inspector_raster(key)?;
        self.release(release);
        self.image = Some((key, image.clone()));
        Ok(image)
    }
}
fn inspector_raster(key: InspectorKey) -> anyhow::Result<std::sync::Arc<RenderImage>> {
    anyhow::ensure!(
        key.scale.is_finite() && key.scale > 0. && key.ys.iter().flatten().all(|y| y.is_finite()),
        "invalid daily inspector geometry"
    );
    let pw = (INSPECTOR_WIDTH * key.scale).ceil() as u32;
    let ph = (HEIGHT * key.scale).ceil() as u32;
    anyhow::ensure!(
        pw > 0
            && ph > 0
            && pw <= 8192
            && ph <= 8192
            && u64::from(pw) * u64::from(ph) <= 1024 * 1024,
        "daily inspector exceeds pixel budget"
    );
    let color = |c: Hsla| {
        let c: Rgba = c.into();
        format!("rgb({}%,{}%,{}%)", c.r * 100., c.g * 100., c.b * 100.)
    };
    let x = INSPECTOR_WIDTH / 2.;
    // The strip stays at local cx=10.5; image_bounds puts that center at the
    // content-serialized anchor. Key ys are already serialized, before DPI.
    let p = key.palette;
    let mut svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{INSPECTOR_WIDTH}" height="{HEIGHT}"><path d="M{x} 8V116" fill="none" stroke="{}" stroke-opacity="{}" stroke-dasharray="3 3"/>"#,
        color(p.accent),
        p.accent.a * 0.58
    );
    for (y, (_, c)) in key.ys.into_iter().zip(super::daily_series_colors(p)) {
        if let Some(y) = y {
            svg.push_str(&format!(r#"<circle cx="{x}" cy="{y}" r="7" fill="{}" fill-opacity="{}" stroke="{}" stroke-opacity="{}" stroke-width="5"/><circle cx="{x}" cy="{y}" r="3.5" fill="{}" fill-opacity="{}" stroke="white" stroke-width="1.5"/>"#, color(p.solid), p.solid.a * 0.95, color(c), c.a * 0.32, color(c), c.a));
        }
    }
    svg.push_str("</svg>");
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph)
        .ok_or_else(|| anyhow::anyhow!("daily inspector allocation failed"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(key.scale, key.scale),
        &mut pixmap.as_mut(),
    );
    let mut data = pixmap.take();
    // Locked RenderImage consumes straight-alpha BGRA, not tiny-skia premultiplied RGBA.
    for pixel in data.as_chunks_mut::<4>().0 {
        if pixel[3] != 0 {
            for c in 0..3 {
                pixel[c] = (u32::from(pixel[c]) * 255 / u32::from(pixel[3])).min(255) as u8;
            }
        }
        pixel.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(pw, ph, data)
        .ok_or_else(|| anyhow::anyhow!("invalid daily inspector buffer"))?;
    Ok(std::sync::Arc::new(RenderImage::new(smallvec::smallvec![
        image::Frame::new(image)
    ])))
}
fn release_inspector(window: &mut Window, image: std::sync::Arc<RenderImage>) {
    if let Err(error) = window.drop_image(image) {
        eprintln!("daily inspector atlas release: {error}");
    }
}
pub(super) struct InspectorInput<'a> {
    pub geometry: &'a super::PlotGeometry,
    pub rows: &'a [DailyTemperaturePoint],
    pub selected: Option<usize>,
}

pub(super) fn inspector(
    input: InspectorInput<'_>,
    fade: &mut InspectorFade,
    extent: Extent,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    let InspectorInput {
        geometry,
        rows,
        selected,
    } = input;
    // One registration per mounted cache, including hidden frames; no captured
    // strong entity, no per-frame release registration and no full-chart raster.
    let cache = window.use_keyed_state("daily-inspector-image", cx, |window, cx| {
        cx.on_release_in(window, |cache: &mut InspectorCache, window, _| {
            cache.release(|image| release_inspector(window, image));
        })
        .detach();
        InspectorCache::default()
    });
    let (opacity, running) = fade.sample(
        selected.and_then(|i| rows.get(i)),
        cx.background_executor().now(),
        cx.reduce_motion(),
    );
    if running {
        window.request_animation_frame();
    }
    if opacity == 0. {
        return None;
    }
    let (anchor, ys) = fade.geometry(geometry, rows, extent)?;
    let key = InspectorKey {
        ys,
        scale: window.scale_factor(),
        palette,
    };
    let image = match cache.update(cx, |cache, _| {
        cache.get(key, |image| release_inspector(window, image))
    }) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("daily inspector raster: {error}");
            return None;
        }
    };
    let bounds = key.image_bounds(anchor, image.size(0));
    let mut element = inspector_image(image, bounds, opacity).into_any_element();
    element.layout_as_root(
        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
        window,
        cx,
    );
    element.prepaint_at(bounds.origin, window, cx);
    Some(element)
}

fn inspector_image(
    image: std::sync::Arc<RenderImage>,
    bounds: Bounds<Pixels>,
    opacity: f32,
) -> gpui_kit::Img {
    img(image)
        .w(bounds.size.width)
        .h(bounds.size.height)
        .object_fit(INSPECTOR_OBJECT_FIT)
        .opacity(opacity)
}

/// One render's daily plot and deferred tooltip share this capture, not Charts state.
/// Capture before the plot's own overflow mask; Window has already intersected
/// weather-scroll and any other ancestor masks in window coordinates.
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

/// Transparent layout/paint delegation: no extra box, id, mask or hitbox.
/// Only daily uses this wrapper; recent keeps its original element tree.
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
        // defer_draw has copied the mask; do not retain it beyond this traversal.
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

pub(super) const HEIGHT: f32 = 148.;
const GRID_Y: [f32; 3] = [110., 63., 16.];

/// Legacy scaleY: constant data sits on the bottom, not the midpoint.
pub(super) fn y(extent: Extent, value: f64) -> Pixels {
    px((110. - (value - extent.min) / (extent.max - extent.min).max(1.) * 94.) as f32)
}

/// Paint-only legacy binary64 expressions for the current logical width/intervals.
/// Never derive these from rounded f32 spacing, or feed them back into controls.
#[derive(Clone, Copy, PartialEq)]
struct PaintCoordinates {
    spacing: f64,
    width: f64,
    len: usize,
}
impl PaintCoordinates {
    fn new(geometry: &super::PlotGeometry) -> Self {
        let width = f64::from(f32::from(geometry.bounds.size.width))
            .max(1.)
            .max(320.);
        let spacing = (width - 60.).max(1.) / f64::from(geometry.intervals).max(1.);
        Self {
            spacing,
            width: width.max(60. + geometry.len.saturating_sub(1) as f64 * spacing),
            len: geometry.len,
        }
    }
    fn raw_x(self, index: usize) -> f64 {
        if self.len == 1 {
            self.width / 2.
        } else {
            30. + index as f64 * self.spacing
        }
    }
    fn x(self, index: usize) -> f32 {
        paint_decimal(self.raw_x(index))
    }
}
fn paint_decimal(value: f64) -> f32 {
    // Finite temperatures can overflow during projection; keep that classification
    // outside decimal formatting, including when caching offscreen endpoints.
    if !value.is_finite() {
        return value as f32;
    }
    crate::weather_view::value(Some(value), "", 1)
        .parse()
        .expect("finite daily SVG coordinate")
}
fn paint_y(extent: Extent, value: f64) -> f32 {
    paint_decimal(110. - (value - extent.min) / (extent.max - extent.min).max(1.) * 94.)
}
fn paint_screen(geometry: &super::PlotGeometry, content: Point<Pixels>) -> Point<Pixels> {
    geometry.bounds.origin
        + (content - point(px(geometry.metrics().scroll(geometry.start)), px(0.)))
}
fn paint_x(geometry: &super::PlotGeometry, index: usize) -> Pixels {
    paint_screen(
        geometry,
        point(px(PaintCoordinates::new(geometry).x(index)), px(0.)),
    )
    .x
}

/// The old showIndex reads the real selected row, never a projected/interpolated value.
#[derive(Debug, PartialEq)]
pub(super) struct TooltipContent {
    date: String,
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
        Some(Self {
            date: multi_day_date_label(Some(&row.date), today),
            source: if row.forecast { "预测" } else { "历史" },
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

pub(super) const INSPECTION_LABEL: &str = "每日最高和最低气温变化，悬停或长按查看各日期气温";

// Legacy target contains the fixed 36px axis and the scroll viewport. The
// selected point remains in actual plot coordinates, including fractional origin.
pub(super) fn tooltip_bounds(plot: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        plot.origin - point(px(36.), px(0.)),
        size(plot.size.width + px(36.), plot.size.height),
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
        .unwrap_or(px(110.));
    Some(point(geometry.x(index as f32), geometry.bounds.top() + top))
}

/// showIndex's measured offsetWidth/offsetHeight placement, not a text-width guess.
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

/// styles.css .chart-tooltip + .daily-temperature-tooltip: heading, max, min.
/// Passive Divs have no hitbox/listeners/focus handle; deferred painting must not
/// consume the chart's pointer or direct-touch stream.
pub(super) fn tooltip(
    content: TooltipContent,
    palette: Palette,
    width: Pixels,
) -> gpui_kit::Stateful<Div> {
    use crate::legacy_style::label;
    let available = (width - px(8.)).max(px(0.));
    div()
        .id("daily-temperature-tooltip")
        .role(Role::Tooltip)
        .aria_label(content.accessible_name())
        .flex()
        .items_center()
        .gap(px(10.))
        .min_w(px(178.).min(available))
        .max_w(available)
        .px(px(9.))
        .py(px(7.))
        .border_1()
        .border_color(palette.line_strong)
        .rounded(px(9.))
        .bg(palette.solid.opacity(0.97))
        .shadow(vec![palette.small_shadow()])
        .text_color(palette.text)
        .text_size(px(10.))
        .whitespace_nowrap()
        .font_features(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
        .child(
            div()
                .flex()
                .flex_col()
                .flex_1()
                .min_w(px(72.))
                .gap(px(2.))
                .child(label(content.date, 10., 750.).truncate())
                .child(label(content.source, 8., 400.).text_color(palette.muted)),
        )
        .child(tooltip_temperature(
            "最高",
            content.max,
            palette.warning,
            palette,
        ))
        .child(tooltip_temperature(
            "最低",
            content.min,
            palette.accent,
            palette,
        ))
}

fn tooltip_temperature(
    label_text: &'static str,
    value: String,
    color: Hsla,
    palette: Palette,
) -> Div {
    use crate::legacy_style::label;
    div()
        .flex()
        .flex_col()
        .flex_shrink_0()
        .gap(px(2.))
        .child(label(label_text, 10., 400.).text_color(palette.muted))
        .child(label(value, 11., 700.).text_color(color))
}

/// Forecast/inspection annotations stop before the SVG's date baseline (137).
pub(super) fn annotation_bounds(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        bounds.origin + point(px(0.), px(8.)),
        size(bounds.size.width, px(108.)),
    )
}

pub(super) struct AnnotationDash {
    pub path: Path<Pixels>,
    pub color: Hsla,
}

pub(super) struct ForecastAnnotation {
    pub region: PaintQuad,
    pub boundary: Vec<AnnotationDash>,
}

// paint_path preserves fractional edges; paint_quad snaps x±0.5 and can drop
// the entire first boundary at 1x. Keep the original mask and y=8 dash phase.
fn annotation_dashes(
    bounds: Bounds<Pixels>,
    x: Pixels,
    dash: f32,
    color: Hsla,
) -> Vec<AnnotationDash> {
    let mut paths = Vec::new();
    let mut offset = 0.;
    while offset < f32::from(bounds.size.height) {
        let mut path = PathBuilder::stroke(px(1.)); // SVG default butt caps.
        path.move_to(point(x, bounds.top() + px(offset)));
        path.line_to(point(
            x,
            bounds.top() + px((offset + dash).min(f32::from(bounds.size.height))),
        ));
        if let Ok(path) = path.build() {
            paths.push(AnnotationDash { path, color });
        }
        offset += dash * 2.;
    }
    paths
}

/// Legacy region then boundary, below the grid/series; coordinates stay in content space.
pub(super) fn forecast_annotation(
    geometry: &super::PlotGeometry,
    len: usize,
    first_forecast: Option<usize>,
    palette: Palette,
) -> Option<ForecastAnnotation> {
    let index = first_forecast.filter(|&i| i < len)?;
    let coordinates = PaintCoordinates::new(geometry);
    let raw_boundary = if index == 0 {
        0.
    } else {
        (coordinates.raw_x(index - 1) + coordinates.raw_x(index)) / 2.
    };
    let boundary = paint_screen(geometry, point(px(paint_decimal(raw_boundary)), px(0.))).x;
    let annotation = annotation_bounds(geometry.bounds);
    let region = fill(
        Bounds::new(
            point(boundary, annotation.top()),
            size(
                px(paint_decimal(coordinates.width - raw_boundary)),
                annotation.size.height,
            ),
        ),
        palette.accent.opacity(0.06),
    );
    let boundary = annotation_dashes(annotation, boundary, 4., palette.accent.opacity(0.42));
    Some(ForecastAnnotation { region, boundary })
}

/// Reference paths for geometry regression tests; production composites the cached group.
#[cfg(test)]
pub(super) fn guide_paths(
    geometry: &super::PlotGeometry,
    len: usize,
    selected: Option<usize>,
    palette: Palette,
) -> Vec<AnnotationDash> {
    selected
        .filter(|&i| i < len)
        .map(|i| {
            annotation_dashes(
                annotation_bounds(geometry.bounds),
                paint_x(geometry, i),
                3.,
                palette.accent.opacity(0.58),
            )
        })
        .unwrap_or_default()
}

/// Static SVG inspector order: guide, max halo/point, then min halo/point.
/// The halo is a filled circle with a translucent 5px stroke, not a blur filter.
#[cfg(test)]
pub(super) fn inspector_paths(
    geometry: &super::PlotGeometry,
    points: &[DailyTemperaturePoint],
    selected: Option<usize>,
    extent: Extent,
    palette: Palette,
) -> Vec<(Path<Pixels>, Hsla)> {
    let mut paths: Vec<_> = guide_paths(geometry, points.len(), selected, palette)
        .into_iter()
        .map(|dash| (dash.path, dash.color))
        .collect();
    let Some((index, row)) = selected.and_then(|i| points.get(i).map(|row| (i, row))) else {
        return paths;
    };
    for (high, color) in super::daily_series_colors(palette) {
        let Some(value) = (if high {
            row.max_temperature
        } else {
            row.min_temperature
        }) else {
            continue;
        };
        let center = point(
            paint_x(geometry, index),
            geometry.bounds.top() + px(paint_y(extent, value)),
        );
        for (radius, stroke, color) in [
            (7., None, palette.solid.opacity(0.95)),
            (7., Some(5.), color.opacity(0.32)),
            (3.5, None, color),
            (3.5, Some(1.5), gpui_kit::rgb(0xffffff).into()),
        ] {
            let mut builder = match stroke {
                Some(width) => PathBuilder::stroke(px(width)),
                None => PathBuilder::fill(),
            };
            circle(&mut builder, center, radius);
            if let Ok(path) = builder.build() {
                paths.push((path, color));
            }
        }
    }
    paths
}

fn axis_labels(extent: Extent, palette: Palette) -> Vec<Text> {
    let span = (extent.max - extent.min).max(1.);
    [0., 0.5, 1.]
        .into_iter()
        .zip(GRID_Y)
        .map(|(ratio, y)| {
            Text::new(
                crate::weather_view::value(Some(extent.min + ratio * span), "°", 0),
                point(px(2.), px(y + 3.)),
                palette.muted,
            )
            .font_size(px(8.))
        })
        .collect()
}

fn axis_grid_bounds(bounds: Bounds<Pixels>) -> Bounds<Pixels> {
    Bounds::new(
        bounds.origin + point(px(25.), px(0.)),
        size(px(11.), px(HEIGHT)),
    )
}

pub(super) fn axis(extent: Extent, palette: Palette) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            window.paint_quad(fill(bounds, palette.solid.opacity(0.55)));
            Grid::new()
                .y(GRID_Y.map(px))
                .stroke(palette.line)
                .paint(&axis_grid_bounds(bounds), window);
            paint_labels(axis_labels(extent, palette), bounds.origin, window, cx);
        },
    )
    .w(px(36.))
    .flex_shrink_0()
    .h(px(HEIGHT))
}

/// Content-space grid ends scroll with the same spacing as the real points.
fn grid_bounds(geometry: &super::PlotGeometry, len: usize) -> Bounds<Pixels> {
    debug_assert_eq!(geometry.len, len);
    let metrics = geometry.metrics();
    Bounds::new(
        geometry.bounds.origin + point(px(25. - metrics.scroll(geometry.start)), px(0.)),
        size(px(metrics.content_width - 37.), px(HEIGHT)),
    )
}

pub(super) fn paint_grid(
    geometry: &super::PlotGeometry,
    len: usize,
    palette: Palette,
    window: &mut Window,
) {
    Grid::new()
        .y(GRID_Y.map(px))
        .stroke(palette.line)
        .paint(&grid_bounds(geometry, len), window);
}

fn date_labels(
    geometry: &super::PlotGeometry,
    points: &[DailyTemperaturePoint],
    first: usize,
    last: usize,
    today: Option<LocalCalendarDay>,
    palette: Palette,
) -> Vec<Text> {
    points
        .iter()
        .enumerate()
        .take(last.saturating_add(1))
        .skip(first)
        .map(|(i, row)| {
            Text::new(
                multi_day_date_label(Some(&row.date), today),
                point(
                    px(PaintCoordinates::new(geometry).x(i)
                        - geometry.metrics().scroll(geometry.start)),
                    px(137.),
                ),
                palette.muted,
            )
            .font_size(px(8.))
            .align(TextAlign::Center)
        })
        .collect()
}

pub(super) fn paint_dates(
    geometry: &super::PlotGeometry,
    points: &[DailyTemperaturePoint],
    first: usize,
    last: usize,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) {
    paint_labels(
        date_labels(geometry, points, first, last, super::local_day(), palette),
        geometry.bounds.origin,
        window,
        cx,
    );
}

/// Kit PlotLabel uses a top origin, whereas SVG text uses an alphabetic baseline.
/// Keep its Text specs, but use actual gpui-pre shaped metrics, never a guessed offset.
fn label_origin(label: &Text, width: Pixels, ascent: Pixels, descent: Pixels) -> Point<Pixels> {
    let x = match label.align {
        TextAlign::Center => width / 2.,
        TextAlign::Right => width,
        _ => px(0.),
    };
    label.origin - point(x, (label.font_size - ascent - descent) / 2. + ascent)
}

fn paint_labels(labels: Vec<Text>, origin: Point<Pixels>, window: &mut Window, cx: &mut App) {
    for label in labels {
        let mut font = window.text_style().font();
        font.weight = label.font_weight;
        let mut features = font.features.tag_value_list().to_vec();
        features.retain(|(tag, _)| tag != "tnum");
        features.push(("tnum".into(), 1));
        font.features = FontFeatures(std::sync::Arc::new(features));
        let run = TextRun {
            len: label.text.len(),
            font,
            color: label.color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line =
            window
                .text_system()
                .shape_line(label.text.clone(), label.font_size, &[run], None);
        let at = origin + label_origin(&label, line.width(), line.ascent, line.descent);
        let _ = line.paint(at, label.font_size, TextAlign::Left, None, window, cx);
    }
}

/// The painter consumes these paths in SVG order: both lines, then real markers.
/// Forecast is deliberately not a style input: the old SVG uses identical classes.
#[cfg(test)]
pub(super) fn paths(
    points: &[DailyTemperaturePoint],
    first: usize,
    last: usize,
    project: impl Fn(usize, f64) -> Point<Pixels>,
    palette: Palette,
) -> Vec<(Path<Pixels>, Hsla)> {
    animated_paths(
        points,
        first,
        last,
        project,
        palette,
        &EntranceFrame::finished(),
    )
}

pub(super) fn animated_paths(
    points: &[DailyTemperaturePoint],
    first: usize,
    last: usize,
    project: impl Fn(usize, f64) -> Point<Pixels>,
    palette: Palette,
    entrance: &EntranceFrame,
) -> Vec<(Path<Pixels>, Hsla)> {
    let mut paths = Vec::new();
    let range_start = first.saturating_sub(1).min(points.len());
    let range_end = (last + 1).min(points.len());
    let visible = &points[range_start..range_end];
    for (series, (high, mut color)) in super::daily_series_colors(palette).into_iter().enumerate() {
        color.a *= entrance.line_opacity(series);
        let mut segment = Vec::new();
        let mut segment_start = range_start;
        // SVG opacity applies to ONE series path, including disconnected
        // subpaths that can overlap at narrow spacing. Tessellate their union
        // once rather than alpha-compositing each run separately.
        let mut animated_line = (entrance.progress[series] < 1.).then(round_line_builder);
        let mut has_line = false;
        let mut emit = |segment: &[Point<Pixels>], start| {
            let revealed = entrance.revealed_segment(series, start, segment);
            if let Some(path) = &mut animated_line {
                has_line |= append_round_line(path, &revealed);
            } else if let Some(path) = round_line(&revealed) {
                paths.push((path, color));
            }
        };
        for (offset, p) in visible.iter().enumerate() {
            if let Some(value) = if high {
                p.max_temperature
            } else {
                p.min_temperature
            } {
                if segment.is_empty() {
                    segment_start = range_start + offset;
                }
                segment.push(project(range_start + offset, value));
            } else {
                emit(&segment, segment_start);
                segment.clear();
            }
        }
        emit(&segment, segment_start);
        if has_line && let Some(path) = animated_line.and_then(|path| path.build().ok()) {
            paths.push((path, color));
        }
    }
    for (offset, p) in visible.iter().enumerate() {
        let i = range_start + offset;
        if i < first || i > last {
            continue;
        }
        for (high, color) in super::daily_series_colors(palette) {
            if let Some(value) = if high {
                p.max_temperature
            } else {
                p.min_temperature
            } {
                let center = project(i, value);
                let mut fill = PathBuilder::fill();
                circle(&mut fill, center, 2.5);
                if let Ok(path) = fill.build() {
                    paths.push((path, color));
                }
                let mut stroke = PathBuilder::stroke(px(1.));
                circle(&mut stroke, center, 2.5);
                if let Ok(path) = stroke.build() {
                    paths.push((path, palette.solid));
                }
            }
        }
    }
    paths
}

fn circle(path: &mut PathBuilder, center: Point<Pixels>, radius: f32) {
    let radius = px(radius);
    let radii = point(radius, radius);
    path.move_to(center + point(radius, px(0.)));
    path.arc_to(radii, px(0.), false, true, center - point(radius, px(0.)));
    path.arc_to(radii, px(0.), false, true, center + point(radius, px(0.)));
    path.close();
}

fn round_line_builder() -> PathBuilder {
    PathBuilder::fill().with_style(PathStyle::Fill(
        FillOptions::default().with_fill_rule(FillRule::NonZero),
    ))
}
fn round_line(points: &[Point<Pixels>]) -> Option<Path<Pixels>> {
    let mut path = round_line_builder();
    append_round_line(&mut path, points)
        .then(|| path.build().ok())
        .flatten()
}
fn append_round_line(path: &mut PathBuilder, points: &[Point<Pixels>]) -> bool {
    if points.len() < 2 {
        return false;
    }
    // As in the recent adapter, nonzero union of segment rectangles and disks
    // supplies round joins/caps without new dependencies. Here the 2.5px stroke
    // is built AFTER projection, matching daily SVG non-scaling-stroke.
    for pair in points.windows(2) {
        let dx = f32::from(pair[1].x - pair[0].x);
        let dy = f32::from(pair[1].y - pair[0].y);
        let length = dx.hypot(dy);
        if length == 0. {
            continue;
        }
        let normal = point(px(-dy / length * 1.25), px(dx / length * 1.25));
        path.move_to(pair[0] - normal);
        path.line_to(pair[1] - normal);
        path.line_to(pair[1] + normal);
        path.line_to(pair[0] + normal);
        path.close();
    }
    for &p in points {
        circle(path, p, 1.25);
    }
    true
}

#[cfg(all(test, feature = "gui-fixtures"))]
mod fixture_history_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart_view::PlotGeometry;
    use gpui_kit::{Bounds, size};
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    fn entrance_history(
        rows: Vec<DailyTemperaturePoint>,
    ) -> (crate::chart_model::History, crate::chart_model::History) {
        let mut history = crate::chart_model::History::default();
        history.reset(Some("北京".into()));
        let request = history.begin().unwrap();
        let before = history.clone();
        history.complete(
            &request,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: rows
                    .into_iter()
                    .enumerate()
                    .map(|(i, mut r)| {
                        r.date = format!("2026-11-{:02}", i + 10);
                        r
                    })
                    .collect(),
                has_more_history: true,
                next_before_date: Some("2026-11-10".into()),
            }),
        );
        (before, history)
    }
    fn entrance_extent() -> Extent {
        Extent {
            min: -10.,
            max: 30.,
        }
    }

    #[test]
    fn daily_eligible_projection_w640_real_consumers() {
        let palette = Palette::new(false, WeatherAtmosphere::Unknown);
        let today = LocalCalendarDay::new(2026, 11, 24);
        for (input, dates, forecast, boundary, path_count) in [
            (
                vec![
                    (22, Some(12.), Some(-2.), false),
                    (23, None, None, true),
                    (24, Some(0.), Some(-5.), true),
                ],
                vec![22, 24],
                1,
                320.,
                10,
            ),
            (
                vec![
                    (21, None, None, false),
                    (22, Some(12.), Some(-2.), false),
                    (23, Some(0.), None, true),
                    (24, None, Some(-5.), true),
                ],
                vec![22, 23, 24],
                1,
                175.,
                9,
            ),
            (
                vec![
                    (21, Some(12.), Some(-2.), false),
                    (22, None, Some(-3.), false),
                    (23, Some(10.), Some(-4.), true),
                ],
                vec![21, 22, 23],
                2,
                465.,
                11,
            ),
        ] {
            let mut history = crate::chart_model::History::default();
            history.reset(Some("北京".into()));
            let previous = history.clone();
            let request = history.begin().unwrap();
            let raw_len = input.len();
            history.complete(
                &request,
                Ok(weather_schema::GetTemperatureHistoryResponse {
                    points: input
                        .into_iter()
                        .map(|(day, max_temperature, min_temperature, forecast)| {
                            DailyTemperaturePoint {
                                date: format!("2026-11-{day}"),
                                max_temperature,
                                min_temperature,
                                forecast,
                            }
                        })
                        .collect(),
                    ..Default::default()
                }),
            );
            assert_eq!(history.points.len(), raw_len);
            let rows = &crate::chart_model::daily_chart_rows(&history.points);
            let mut viewport = crate::chart_model::Viewport::default();
            viewport.sync_history(&previous, &history, rows, 640.);
            let g = PlotGeometry {
                bounds: Bounds::new(point(px(0.), px(0.)), size(px(640.), px(148.))),
                start: viewport.start(rows),
                intervals: viewport.intervals,
                len: rows.len(),
            };
            let labels = date_labels(&g, rows, 0, rows.len(), today, palette);
            assert_eq!(labels.len(), dates.len());
            assert_eq!(rows.iter().position(|r| r.forecast), Some(forecast));
            assert_eq!(viewport.intervals, (dates.len() - 1) as f32);
            assert_eq!(g.metrics().visible_range(g.start), (0, dates.len() - 1));
            let mut inspector = Inspector::default();
            inspector.sync(rows);
            assert_eq!(inspector.active_index(rows), Some(forecast));
            let projected = std::cell::RefCell::new(Vec::new());
            let extent = Extent::from_values(
                rows.iter()
                    .flat_map(|r| [r.max_temperature, r.min_temperature])
                    .flatten(),
            )
            .unwrap();
            let paths = paths(
                rows,
                0,
                rows.len() - 1,
                |i, v| {
                    projected.borrow_mut().push((rows[i].date.clone(), v));
                    EntranceFrame::finished().project(&g, rows, extent, i, v)
                },
                palette,
            );
            assert_eq!(paths.len(), path_count);
            for (i, day) in dates.iter().enumerate() {
                let date = format!("2026-11-{day}");
                let label = multi_day_date_label(Some(&date), today);
                assert_eq!(rows[i].date, date);
                assert_eq!(labels[i].text.as_ref(), label);
                assert_eq!(
                    g.x(i as f32),
                    px(30. + i as f32 * 580. / (dates.len() - 1) as f32)
                );
                assert_eq!(labels[i].origin.x, g.x(i as f32));
                assert_eq!(
                    super::super::pointer_selection_rows(
                        point(g.x(i as f32), px(50.)),
                        g.bounds,
                        true,
                        &viewport,
                        rows,
                        0
                    ),
                    Some(date.clone())
                );
                inspector.show(rows, i);
                let tooltip =
                    TooltipContent::selected(rows, inspector.visible_index(rows), today).unwrap();
                assert_eq!(tooltip.date, label);
                assert!(tooltip.accessible_name().contains(&label));
                assert!(projected.borrow().iter().any(|(d, _)| d == &date));
                let selected_shapes = inspector_paths(&g, rows, Some(i), extent, palette);
                assert!(!selected_shapes.is_empty());
                let anchor = tooltip_anchor(&g, rows, Some(i), extent).unwrap();
                assert_eq!(anchor.x, g.x(i as f32));
            }
            assert_eq!(
                forecast_annotation(&g, rows.len(), Some(forecast), palette)
                    .unwrap()
                    .region
                    .bounds
                    .left(),
                px(boundary)
            );
            assert!(
                projected
                    .borrow()
                    .iter()
                    .all(|(d, _)| rows.iter().any(|r| &r.date == d))
            );
            if dates == [22, 24] {
                assert!(projected.borrow().contains(&("2026-11-24".into(), 0.)));
            }
        }
    }

    #[test]
    fn daily_eligible_projection_inspector_removal_and_fade_resolve_dates() {
        let raw = vec![
            DailyTemperaturePoint {
                date: "2026-11-22".into(),
                max_temperature: Some(12.),
                min_temperature: Some(-2.),
                forecast: false,
            },
            DailyTemperaturePoint {
                date: "2026-11-23".into(),
                max_temperature: Some(0.),
                min_temperature: None,
                forecast: true,
            },
            DailyTemperaturePoint {
                date: "2026-11-24".into(),
                max_temperature: None,
                min_temperature: Some(-5.),
                forecast: true,
            },
        ];
        let rows = crate::chart_model::daily_chart_rows(&raw);
        let mut inspector = Inspector::default();
        inspector.sync(&rows);
        inspector.show(&rows, 1);
        let now = std::time::Instant::now();
        let mut fade = InspectorFade::default();
        fade.sample(Some(&rows[1]), now, false);
        let mut replaced = raw.clone();
        replaced[1].max_temperature = None;
        let rows = crate::chart_model::daily_chart_rows(&replaced);
        inspector.sync(&rows);
        assert_eq!(inspector.active_date.as_deref(), Some("2026-11-24"));
        assert_eq!(inspector.visible_index(&rows), None);
        let g = geometry(640., rows.len());
        assert!(fade.geometry(&g, &rows, entrance_extent()).is_none());
        assert!(TooltipContent::selected(&rows, inspector.visible_index(&rows), None).is_none());
        inspector.show(&rows, 1);
        fade.sample(Some(&rows[1]), now, false);
        let mut prepended = vec![DailyTemperaturePoint {
            date: "2026-11-21".into(),
            max_temperature: Some(-0.),
            ..Default::default()
        }];
        prepended.extend(rows);
        let rows = crate::chart_model::daily_chart_rows(&prepended);
        inspector.sync(&rows);
        assert_eq!(inspector.visible_index(&rows), Some(2));
        let g = geometry(640., rows.len());
        assert_eq!(
            fade.geometry(&g, &rows, entrance_extent()).unwrap().0.x,
            g.x(2.)
        );
        inspector.sync(&[]);
        assert_eq!(inspector.active_date, None);
        assert!(fade.geometry(&g, &[], entrance_extent()).is_none());
        inspector.sync(&rows[..1]);
        assert_eq!(inspector.active_index(&rows[..1]), Some(0)); // no forecast: last
        assert_eq!(inspector.visible_index(&rows[..1]), None);
    }

    #[test]
    fn daily_entrance_elapsed_stagger_easing_completion_and_cache() {
        use std::time::{Duration, Instant};
        let (before, history) = entrance_history(vec![row(Some(20.), Some(-5.)); 3]);
        let g = geometry(320., 3);
        let now = Instant::now();
        let mut effect = Entrance::default();
        effect.sync(&before, &history);
        let first = effect.sample(&g, &history.points, entrance_extent(), now, false);
        assert_eq!(first.progress, [0., 0.]);
        assert_eq!(first.line_opacity(0), 0.45);
        assert!(first.running);
        effect.sync(&history, &history); // ordinary display redraw, not replacement
        let middle = effect.sample(
            &g,
            &history.points,
            entrance_extent(),
            now + Duration::from_millis(190),
            true,
        );
        assert!((middle.progress[0] - 0.96598256).abs() < 0.00001);
        assert!(middle.progress[1] < middle.progress[0]);
        assert!(std::rc::Rc::ptr_eq(
            first.metrics.as_ref().unwrap(),
            middle.metrics.as_ref().unwrap()
        ));
        // A preference change does not cancel a running Web Animation.
        let high_done = effect.sample(
            &g,
            &history.points,
            entrance_extent(),
            now + Duration::from_millis(380),
            false,
        );
        assert_eq!(high_done.progress[0], 1.);
        assert!(high_done.progress[1] < 1. && high_done.running);
        let done = effect.sample(
            &g,
            &history.points,
            entrance_extent(),
            now + Duration::from_millis(415),
            false,
        );
        assert_eq!(done.progress, [1., 1.]);
        assert!(!done.running && effect.metrics.is_none());
        effect.sync(&history, &history);
        assert!(
            !effect
                .sample(
                    &g,
                    &history.points,
                    entrance_extent(),
                    now + Duration::from_secs(2),
                    false
                )
                .running
        );
    }

    #[test]
    fn daily_entrance_missing_series_preserves_high_low_stagger() {
        use std::time::{Duration, Instant};
        for (max, min, active, completion_ms) in
            [(Some(20.), None, 0, 380), (None, Some(-5.), 1, 415)]
        {
            let (before, history) = entrance_history(vec![row(max, min); 2]);
            let g = geometry(320., 2);
            let now = Instant::now();
            let mut effect = Entrance::default();
            effect.sync(&before, &history);
            let first = effect.sample(&g, &history.points, entrance_extent(), now, false);
            assert_eq!(first.progress[active], 0.);
            assert_eq!(first.progress[1 - active], 1.);
            assert!(first.running);
            let high_done = effect.sample(
                &g,
                &history.points,
                entrance_extent(),
                now + Duration::from_millis(380),
                false,
            );
            assert_eq!(high_done.progress[0], 1.);
            assert_eq!(high_done.running, active == 1);
            if active == 1 {
                assert!(high_done.progress[1] > 0. && high_done.progress[1] < 1.);
            }
            let done = effect.sample(
                &g,
                &history.points,
                entrance_extent(),
                now + Duration::from_millis(completion_ms),
                false,
            );
            assert_eq!(done.progress, [1., 1.]);
            assert!(!done.running && effect.metrics.is_none());
        }
    }

    #[test]
    fn daily_entrance_initial_acceptance_failure_retry_generation_and_stale_result() {
        use std::time::Instant;
        let (before, history) = entrance_history(vec![row(Some(20.), Some(-5.)); 2]);
        let mut effect = Entrance::default();
        effect.sync(&crate::chart_model::History::default(), &before);
        let g = geometry(320., 2);
        let now = Instant::now();
        assert!(
            !effect
                .sample(&g, &before.points, entrance_extent(), now, false)
                .running
        );
        let mut failed = before.clone();
        let old = failed.pending.clone().unwrap();
        failed.complete(&old, Err("offline fixture failure".into()));
        effect.sync(&before, &failed);
        assert!(!effect.armed);
        let retry = failed.begin().unwrap();
        let pending = failed.clone();
        failed.complete(
            &retry,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: history.points.as_ref().clone(),
                ..Default::default()
            }),
        );
        effect.sync(&pending, &failed);
        assert!(
            effect
                .sample(&g, &failed.points, entrance_extent(), now, false)
                .running
        );
        let previous = failed.clone();
        failed.reset(Some("上海".into()));
        effect.sync(&previous, &failed);
        assert!(!effect.armed);
        let reset = failed.clone();
        failed.complete(
            &old,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: history.points.as_ref().clone(),
                ..Default::default()
            }),
        );
        effect.sync(&reset, &failed);
        assert!(!effect.armed && failed.points.is_empty());
        let request = failed.begin().unwrap();
        let pending = failed.clone();
        failed.complete(
            &request,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: history.points.as_ref().clone(),
                ..Default::default()
            }),
        );
        effect.sync(&pending, &failed);
        assert!(
            effect
                .sample(&g, &failed.points, entrance_extent(), now, false)
                .running
        );
    }

    #[test]
    fn daily_entrance_accepted_replacement_and_resize_cancel_without_replay() {
        use std::time::Instant;
        for prepend in [false, true] {
            let (before, mut history) = entrance_history(vec![row(Some(20.), Some(-5.)); 2]);
            let mut effect = Entrance::default();
            let g = geometry(320., 2);
            let now = Instant::now();
            effect.sync(&before, &history);
            assert!(
                effect
                    .sample(&g, &history.points, entrance_extent(), now, false)
                    .running
            );
            let request = history.begin().unwrap();
            let pending = history.clone();
            effect.sync(&pending, &history);
            assert!(effect.armed); // in-flight page does not replace paths
            let mut rows = history.points.as_ref().clone();
            if prepend {
                let mut r = rows[0].clone();
                r.date = "2026-11-09".into();
                rows.insert(0, r);
            }
            history.complete(
                &request,
                Ok(weather_schema::GetTemperatureHistoryResponse {
                    points: rows,
                    ..Default::default()
                }),
            );
            assert!(!std::sync::Arc::ptr_eq(&pending.points, &history.points));
            effect.sync(&pending, &history);
            assert!(
                !effect
                    .sample(&g, &history.points, entrance_extent(), now, false)
                    .running
            );
            effect.sync(&history, &history);
            assert!(!effect.armed);
        }
        let (before, history) = entrance_history(vec![row(Some(20.), Some(-5.)); 2]);
        let mut effect = Entrance::default();
        let now = Instant::now();
        effect.sync(&before, &history);
        assert!(
            effect
                .sample(
                    &geometry(320., 2),
                    &history.points,
                    entrance_extent(),
                    now,
                    false
                )
                .running
        );
        assert!(
            effect
                .sample(
                    &geometry(320.5, 2),
                    &history.points,
                    entrance_extent(),
                    now,
                    false
                )
                .running
        );
        assert!(
            !effect
                .sample(
                    &geometry(321., 2),
                    &history.points,
                    entrance_extent(),
                    now,
                    false
                )
                .running
        );
        effect.sync(&history, &history);
        assert!(
            !effect
                .sample(
                    &geometry(320., 2),
                    &history.points,
                    entrance_extent(),
                    now,
                    false
                )
                .running
        );
    }

    #[test]
    fn daily_entrance_reduced_motion_and_zero_length_do_not_schedule() {
        use std::time::Instant;
        for rows in [
            vec![],
            vec![row(Some(20.), None)],
            vec![row(Some(20.), Some(-5.)); 2],
        ] {
            let (before, history) = entrance_history(rows);
            let mut effect = Entrance::default();
            effect.sync(&before, &history);
            let g = geometry(320., history.points.len());
            assert!(
                !effect
                    .sample(&g, &history.points, entrance_extent(), Instant::now(), true)
                    .running
            );
            assert!(
                !effect
                    .sample(
                        &g,
                        &history.points,
                        entrance_extent(),
                        Instant::now(),
                        false
                    )
                    .running
            );
        }
        let (before, history) = entrance_history(vec![row(Some(20.), None)]);
        let mut effect = Entrance::default();
        effect.sync(&before, &history);
        assert!(
            !effect
                .sample(
                    &geometry(320., 1),
                    &history.points,
                    entrance_extent(),
                    Instant::now(),
                    false
                )
                .running
        );
    }

    #[test]
    fn daily_entrance_real_lengths_subpath_dash_reset_and_markers() {
        let rows = vec![
            row(Some(20.), Some(-5.)),
            row(Some(30.), Some(-5.)),
            row(None, Some(-5.)),
            row(Some(20.), None),
            row(Some(30.), None),
        ];
        let g = geometry(320., rows.len());
        let spacing: f32 = 65.;
        let metrics = std::rc::Rc::new(EntranceMetrics::new(
            &rows,
            PaintCoordinates::new(&g),
            entrance_extent(),
        ));
        let segment_length = spacing.hypot(23.5);
        assert!((metrics.total[0] - segment_length * 2.).abs() < 0.001);
        assert_eq!(metrics.total[1], 130.);
        assert_eq!(metrics.distances[2][0], None);
        assert_eq!(metrics.distances[3][0], Some(0.));
        let frame = EntranceFrame {
            progress: [0.25, 0.5],
            metrics: Some(metrics),
            running: true,
        };
        for start in [0, 3] {
            let line = vec![project(&g, start, 20.), project(&g, start + 1, 30.)];
            let revealed = frame.revealed_segment(0, start, &line);
            assert_eq!(revealed.len(), 2);
            close(revealed[1].x, f32::from((line[0].x + line[1].x) / 2.));
            close(revealed[1].y, f32::from((line[0].y + line[1].y) / 2.));
        }
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let output = animated_paths(&rows, 0, 4, |i, v| project(&g, i, v), p, &frame);
        let finished = animated_paths(
            &rows,
            0,
            4,
            |i, v| project(&g, i, v),
            p,
            &EntranceFrame::finished(),
        );
        assert_eq!(finished.len(), 17); // three static runs, fourteen marker primitives
        assert_eq!(output.len(), 16); // one compound path per animated series
        assert!((output[0].1.a - 0.5875).abs() < 0.00001);
        assert!((output[1].1.a - 0.725).abs() < 0.00001);
        for (animated, ordinary) in output[2..].iter().zip(&finished[3..]) {
            assert_eq!(animated.0.bounds, ordinary.0.bounds);
            assert_eq!(animated.1, ordinary.1);
            assert_eq!(animated.1.a, 1.);
        }
        // Offscreen predecessors still count: slicing visible geometry cannot restart a dash.
        let line = vec![project(&g, 1, -5.), project(&g, 2, -5.)];
        let clipped = frame.revealed_segment(1, 1, &line);
        assert!(clipped.iter().all(|p| p.x == line[0].x));
    }

    #[test]
    fn daily_entrance_compound_subpaths_apply_series_opacity_once() {
        let rows = vec![
            row(Some(20.), None),
            row(Some(20.), None),
            row(None, None),
            row(Some(20.), None),
            row(Some(20.), None),
        ];
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        for width in [61., 320.] {
            let mut g = geometry(width, rows.len());
            if width == 61. {
                g.intervals = 1040.;
            } // actual 0.25px spacing below the design floor
            let metrics = std::rc::Rc::new(EntranceMetrics::new(
                &rows,
                PaintCoordinates::new(&g),
                entrance_extent(),
            ));
            let frame = EntranceFrame {
                progress: [0.9, 1.],
                metrics: Some(metrics),
                running: true,
            };
            let output = animated_paths(&rows, 0, 4, |i, v| project(&g, i, v), p, &frame);
            let ordinary = animated_paths(
                &rows,
                0,
                4,
                |i, v| project(&g, i, v),
                p,
                &EntranceFrame::finished(),
            );
            assert_eq!(output.len(), 9); // one series path, eight real marker primitives
            assert_eq!(ordinary.len(), 10);
            let separate_area = area(&ordinary[0].0) + area(&ordinary[1].0);
            if width == 61. {
                assert!(area(&output[0].0) < separate_area - 1.); // union, not two alpha layers
            } else {
                assert!((area(&output[0].0) - separate_area).abs() < 0.1); // no false gap connector
            }
        }
    }

    #[test]
    fn daily_entrance_weather_reload_waits_for_fresh_initial_even_when_coalesced() {
        use crate::runtime_bridge::{DisplayState, apply_engine_event};
        use weather_gui_core::GuiEngineEvent;
        use weather_schema::{StationRef, WeatherSnapshot};
        for coalesced in [false, true] {
            let (before, history) = entrance_history(vec![row(Some(20.), Some(-5.)); 2]);
            let mut effect = Entrance::default();
            effect.sync(&before, &history);
            let now = std::time::Instant::now();
            let g = geometry(320., 2);
            effect.sample(&g, &history.points, entrance_extent(), now, false);
            effect.sample(
                &g,
                &history.points,
                entrance_extent(),
                now + std::time::Duration::from_secs(1),
                false,
            );
            let snapshot = WeatherSnapshot {
                station: Some(StationRef {
                    name: "北京".into(),
                    ..Default::default()
                }),
                ..Default::default()
            };
            let mut display = DisplayState {
                station: Some("北京".into()),
                history: history.clone(),
                weather: Some(snapshot.clone()),
                ..Default::default()
            };
            for revision in 1..=2 {
                let previous = display.history.clone();
                assert!(apply_engine_event(
                    &mut display,
                    GuiEngineEvent::Weather {
                        snapshot: Box::new(snapshot.clone()),
                    }
                ));
                assert_eq!(display.weather_event_revision, revision);
                assert!(display.history.points.is_empty());
                assert!(!display.history.initialized);
                assert!(display.history.accepted_request.is_none());
                let request = display.history.begin().unwrap();
                let pending = display.history.clone();
                if !coalesced {
                    effect.sync(&previous, &pending);
                    assert!(
                        !effect
                            .sample(&g, &pending.points, entrance_extent(), now, false)
                            .running
                    );
                }
                // Identical data, but a genuinely new accepted initial request.
                display.history.complete(
                    &request,
                    Ok(weather_schema::GetTemperatureHistoryResponse {
                        points: history.points.as_ref().clone(),
                        has_more_history: true,
                        next_before_date: Some("2026-11-10".into()),
                    }),
                );
                effect.sync(
                    if coalesced { &previous } else { &pending },
                    &display.history,
                );
                let first =
                    effect.sample(&g, &display.history.points, entrance_extent(), now, false);
                assert!(first.running);
                assert_eq!(first.progress, [0., 0.]);
                effect.sync(&display.history, &display.history);
                assert!(effect.armed);
            }
            // A later accepted pagination response retires, never re-arms.
            let previous = display.history.clone();
            let page = display.history.begin().unwrap();
            assert!(page.before.is_some());
            display.history.complete(
                &page,
                Ok(weather_schema::GetTemperatureHistoryResponse {
                    points: history.points.as_ref().clone(),
                    ..Default::default()
                }),
            );
            effect.sync(&previous, &display.history);
            assert!(
                !effect
                    .sample(&g, &display.history.points, entrance_extent(), now, false)
                    .running
            );
        }
    }

    #[test]
    fn daily_entrance_coalesced_pagination_and_unrelated_arc_never_arm() {
        let (_, old) = entrance_history(vec![row(Some(20.), Some(-5.)); 2]);
        let mut history = old.clone();
        history.reset(history.station.clone());
        let initial = history.begin().unwrap();
        history.complete(
            &initial,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: old.points.as_ref().clone(),
                has_more_history: true,
                next_before_date: Some("2026-11-10".into()),
            }),
        );
        let next = history.begin().unwrap();
        history.complete(
            &next,
            Ok(weather_schema::GetTemperatureHistoryResponse {
                points: old.points.as_ref().clone(),
                ..Default::default()
            }),
        );
        let mut effect = Entrance::default();
        effect.sync(&old, &history); // reset, initial and page all coalesced
        assert!(!effect.armed);
        let previous = history.clone();
        history.points = std::sync::Arc::new(history.points.as_ref().clone());
        effect.sync(&previous, &history);
        assert!(!effect.armed);
    }

    fn row(high: Option<f64>, low: Option<f64>) -> DailyTemperaturePoint {
        DailyTemperaturePoint {
            max_temperature: high,
            min_temperature: low,
            ..Default::default()
        }
    }

    fn inspection_rows() -> Vec<DailyTemperaturePoint> {
        (1..=5)
            .map(|day| DailyTemperaturePoint {
                date: format!("2026-11-{day:02}"),
                forecast: day >= 3,
                ..row(Some(day as f64), Some(-(day as f64)))
            })
            .collect()
    }

    #[test]
    fn daily_inspector_fade_css_ease_reversal_reselection_and_reduced_motion() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let rows = inspection_rows();
        let mut fade = InspectorFade::default();
        assert_eq!(fade.sample(None, now, false), (0., false));
        assert_eq!(fade.sample(Some(&rows[0]), now, false), (0., true));
        let half = fade
            .sample(Some(&rows[1]), now + Duration::from_millis(50), false)
            .0;
        assert!((half - 0.8024).abs() < 0.0001);
        assert_eq!(fade.started, Some(now)); // moving selection does not restart opacity
        assert_eq!(
            fade.sample(None, now + Duration::from_millis(50), false).0,
            half
        );
        assert!((fade.duration - half * 0.100).abs() < 0.00001);
        assert_eq!(fade.retained.as_ref().unwrap().date, rows[1].date);
        let t = now + Duration::from_millis(70);
        let before = fade.sample(None, t, false).0;
        assert_eq!(fade.sample(Some(&rows[2]), t, false).0, before);
        assert_eq!(
            fade.sample(Some(&rows[2]), now + Duration::from_secs(1), false),
            (1., false)
        );
        fade.sample(None, now + Duration::from_secs(1), false);
        assert_eq!(
            fade.sample(None, now + Duration::from_millis(1100), false),
            (0., false)
        );
        let mut reduced = InspectorFade::default();
        reduced.sample(Some(&rows[0]), now, true);
        assert_eq!(reduced.duration, 0.00001);
        assert_eq!(
            reduced.sample(Some(&rows[0]), now + Duration::from_micros(10), true),
            (1., false)
        );
        reduced.sample(None, now + Duration::from_micros(10), true);
        assert_eq!(
            reduced.sample(None, now + Duration::from_micros(20), true),
            (0., false)
        );
        // A preference change alone does not restart an already running transition.
        let mut changing = InspectorFade::default();
        changing.sample(Some(&rows[0]), now, false);
        assert!(
            (changing
                .sample(Some(&rows[0]), now + Duration::from_millis(50), true)
                .0
                - half)
                .abs()
                < 0.0001
        );
    }

    #[test]
    fn daily_inspector_fade_retains_real_date_not_tooltip_gate_or_prepend_index() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut rows = inspection_rows();
        rows[1].min_temperature = None;
        let mut state = Inspector::default();
        state.show(&rows, 1);
        state
            .fade
            .borrow_mut()
            .sample(state.visible_index(&rows).map(|i| &rows[i]), now, false);
        state.hide();
        assert!(TooltipContent::selected(&rows, state.visible_index(&rows), None).is_none());
        assert!(
            state
                .fade
                .borrow_mut()
                .sample(None, now + Duration::from_millis(50), false)
                .0
                > 0.
        );
        let extent = Extent { min: -5., max: 5. };
        let mut g = geometry(320., rows.len());
        g.start = 0.25;
        let before = state.fade.borrow().geometry(&g, &rows, extent).unwrap();
        rows.insert(
            0,
            DailyTemperaturePoint {
                date: "2026-10-31".into(),
                ..row(Some(99.), Some(-99.))
            },
        );
        g.start += 1.;
        state.sync(&rows);
        let after = state.fade.borrow().geometry(&g, &rows, extent).unwrap();
        assert_eq!(before, after);
        assert_eq!(after.1, [Some(f32::from(y(extent, 2.))), None]);
        assert_eq!(state.active_index(&rows), Some(2));
        assert!(state.visible_index(&rows).is_none());
        rows.remove(2);
        assert!(state.fade.borrow().geometry(&g, &rows, extent).is_none());
        // Station/generation reset uses Inspector::default, dropping retained geometry.
        assert!(Inspector::default().fade.borrow().retained.is_none());
    }

    #[test]
    fn daily_inspector_fade_bitmap_mapping_padding_and_missing_series() {
        for dark in [false, true] {
            let palette = Palette::new(dark, WeatherAtmosphere::Snow);
            for dpi in [1., 1.3, 1.999, 2., 2.001] {
                for ys in [
                    [Some(16.25), Some(110.)],
                    [Some(63.), None],
                    [None, Some(63.)],
                    [None, None],
                ] {
                    let key = InspectorKey {
                        ys,
                        scale: dpi,
                        palette,
                    };
                    let image = inspector_raster(key).unwrap();
                    assert_eq!(
                        u32::from(image.size(0).width),
                        (INSPECTOR_WIDTH * dpi).ceil() as u32
                    );
                    assert_eq!(
                        u32::from(image.size(0).height),
                        (HEIGHT * dpi).ceil() as u32
                    );
                    for anchor_x in [-10.25, 30., 123.45, 340.75] {
                        let anchor = point(px(anchor_x), px(19.5));
                        let layout = key.image_bounds(anchor, image.size(0));
                        let displayed = INSPECTOR_OBJECT_FIT.get_bounds(layout, image.size(0));
                        let sx =
                            f32::from(displayed.size.width) / u32::from(image.size(0).width) as f32;
                        let sy = f32::from(displayed.size.height)
                            / u32::from(image.size(0).height) as f32;
                        for y in [8., 16.25, 63., 110., 116.] {
                            let actual = displayed.origin
                                + point(px(INSPECTOR_WIDTH / 2. * dpi * sx), px(y * dpi * sy));
                            assert!(f32::from(actual.x - anchor.x).abs() < 0.00005);
                            assert!(f32::from(actual.y - anchor.y - px(y)).abs() < 0.00005);
                        }
                        for stroke in [1., 1.5, 5.] {
                            assert!((stroke * dpi * sx - stroke).abs() < 0.00001);
                            assert!((stroke * dpi * sy - stroke).abs() < 0.00001);
                        }
                    }
                    let bytes = image.as_bytes(0).unwrap();
                    let width = u32::from(image.size(0).width) as usize;
                    for row in bytes.chunks_exact(width * 4) {
                        assert_eq!(row[3], 0);
                        assert_eq!(row[(width - 1) * 4 + 3], 0);
                    }
                    let (pixels, remainder) = bytes.as_chunks::<4>();
                    assert!(remainder.is_empty());
                    assert!(pixels.iter().any(|p| p[3] > 0)); // guide even with both series absent
                }
            }
        }
    }

    #[test]
    fn daily_inspector_fade_group_composites_min_last_and_only_then_fades() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            let key = InspectorKey {
                ys: [Some(63.), Some(63.)],
                scale: 2.,
                palette: p,
            };
            let image = inspector_raster(key).unwrap();
            let width = u32::from(image.size(0).width) as usize;
            let center = (126 * width + 21) * 4;
            let bytes = image.as_bytes(0).unwrap();
            let accent: Rgba = p.accent.into();
            let expected = [accent.b, accent.g, accent.r, 1.];
            for (actual, expected) in bytes[center..center + 4].iter().zip(expected) {
                assert!((*actual as f32 / 255. - expected).abs() < 0.01);
            }
            // The opaque overlap has ONE 0.5 opacity at paint, not the 0.75+
            // coverage that independent half-alpha max/min primitives would yield.
            let bounds = key.image_bounds(point(px(30.), px(0.)), image.size(0));
            let mut consumer = inspector_image(image.clone(), bounds, 0.5);
            let style = consumer.style();
            assert_eq!(style.opacity, Some(0.5));
            assert_eq!(style.size.width, Some(bounds.size.width.into()));
            assert_eq!(style.size.height, Some(bounds.size.height.into()));
            assert_eq!(
                bytes[center + 3] as f32 / 255. * style.opacity.unwrap(),
                0.5
            );
            let high_only = inspector_raster(InspectorKey {
                ys: [Some(63.), None],
                ..key
            })
            .unwrap();
            let warning: Rgba = p.warning.into();
            let high = high_only.as_bytes(0).unwrap();
            assert!((high[center] as f32 / 255. - warning.b).abs() < 0.01);
            let missing = inspector_raster(InspectorKey {
                ys: [None, None],
                ..key
            })
            .unwrap();
            // Away from the guide there can be no fabricated missing-series marker.
            assert_eq!(missing.as_bytes(0).unwrap()[(126 * width + 25) * 4 + 3], 0);
        }
    }

    #[test]
    fn daily_inspector_fade_cache_reuses_invalidates_and_releases_owned_images() {
        use std::sync::Arc;
        let mut key = InspectorKey {
            ys: [Some(16.), Some(110.)],
            scale: 1.,
            palette: Palette::new(false, WeatherAtmosphere::Unknown),
        };
        let mut cache = InspectorCache::default();
        let first = cache.get(key, |_| panic!("empty cache")).unwrap();
        for _ in 0..10 {
            assert!(Arc::ptr_eq(
                &first,
                &cache.get(key, |_| panic!("fade frames reuse")).unwrap()
            ));
        }
        let mut released = 0;
        key.ys[0] = Some(17.25);
        cache.get(key, |_| released += 1).unwrap();
        key.ys[1] = None;
        cache.get(key, |_| released += 1).unwrap();
        key.palette = Palette::new(true, WeatherAtmosphere::Snow);
        cache.get(key, |_| released += 1).unwrap();
        key.scale = 1.3;
        let last = cache.get(key, |_| released += 1).unwrap();
        assert_eq!(released, 4);
        for bad in [
            InspectorKey {
                scale: 10000.,
                ..key
            },
            InspectorKey {
                scale: f32::NAN,
                ..key
            },
            InspectorKey {
                ys: [Some(f32::INFINITY), None],
                ..key
            },
        ] {
            assert!(
                cache
                    .get(bad, |_| panic!("failed replacement retains owner"))
                    .is_err()
            );
            assert!(Arc::ptr_eq(&last, &cache.image.as_ref().unwrap().1));
        }
        cache.release(|_| released += 1);
        cache.release(|_| panic!("already released"));
        assert_eq!(released, 5);
        assert!(cache.image.is_none());
        assert!(!Arc::ptr_eq(
            &last,
            &cache.get(key, |_| panic!("new mount")).unwrap()
        ));
    }

    #[test]
    fn daily_physical_hover_preserves_keyboard_entry_then_hides_on_first_outside_move() {
        // This is the exact mode supplied to the production daily Div. Its
        // private backend hit-testing needs Window and is verified statically,
        // not reimplemented here or claimed as native event dispatch coverage.
        assert_eq!(
            Inspector::HOVER_MODE,
            gpui_kit::HoverListenerMode::InputModalityIndependent
        );
        let rows = inspection_rows();
        let mut state = Inspector::default();
        let mut viewport = crate::chart_model::Viewport {
            intervals: 2.,
            ..Default::default()
        };
        viewport.set(&rows, 1.25, 320.);
        let anchor = viewport.clone();
        state.sync(&rows);
        state.show(&rows, 3);
        assert!(!state.physical_hover_changed(true, false)); // mouse inside
        assert!(state.keyboard_dispatched(&rows, true, false));
        // Independent mode keeps the same physical true through the keyboard
        // render; there is no synthetic false for the application to swallow.
        assert!(!state.physical_hover_changed(true, false));
        assert_eq!(state.visible_index(&rows), Some(3));
        assert!(state.physical_hover_changed(false, false)); // first outside move
        let selected = state.visible_index(&rows);
        assert_eq!(selected, None);
        assert_eq!(state.active_date.as_deref(), Some("2026-11-04"));
        assert_eq!(viewport, anchor);
        let g = geometry(320., rows.len());
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        assert!(inspector_paths(&g, &rows, selected, Extent::default(), p).is_empty());
        assert!(TooltipContent::selected(&rows, selected, None).is_none());
    }

    #[test]
    fn daily_physical_hover_accepts_mouse_exit_with_keyboard_modality_not_touch_hover() {
        let rows = inspection_rows();
        let mut state = Inspector::default();
        state.sync(&rows);
        state.physical_hover_changed(true, false);
        state.keyboard_dispatched(&rows, true, false);
        // Locked GPUI's hover MouseExit listener calls update_hover(false)
        // even while last_input_was_keyboard remains true. The production
        // handler only asks last_input_was_touch, which is false for Keyboard.
        assert!(state.physical_hover_changed(false, false));
        assert_eq!(state.visible_index(&rows), None);
        assert_eq!(state.active_index(&rows), Some(2));
        let mut touch = super::super::ChartTouch::default();
        let serial = touch.start(true, 20., 30.);
        assert!(touch.activate(true, serial).is_some());
        state.show(&rows, 3);
        assert!(!state.physical_hover_changed(false, true));
        assert_eq!(state.visible_index(&rows), Some(3));
        assert!(touch.active(true));
        assert!(!state.focus_changed(&rows, false, false, touch.active(true)));
        assert_eq!(state.visible_index(&rows), Some(3));
    }

    #[test]
    fn daily_visibility_initial_focus_and_keys_remember_real_selection() {
        let rows = inspection_rows();
        let mut state = Inspector::default();
        state.sync(&rows);
        assert_eq!(state.active_index(&rows), Some(2));
        assert_eq!(state.visible_index(&rows), None);
        assert!(!state.focus_changed(&rows, true, false, false)); // mouse focus alone
        assert_eq!(state.visible_index(&rows), None);
        state.focus_changed(&rows, false, false, false);
        assert!(state.keyboard_dispatched(&rows, true, false)); // Tab dispatch
        assert_eq!(state.visible_index(&rows), Some(2));
        assert!(!state.focus_changed(&rows, true, false, false)); // delayed focus + MouseMove
        assert_eq!(state.visible_index(&rows), Some(2));
        let g = geometry(320., rows.len());
        let mut history = crate::chart_model::History::default();
        history.points = std::sync::Arc::new(rows.clone());
        let viewport = crate::chart_model::Viewport {
            intervals: 4.,
            ..Default::default()
        };
        let date = super::super::pointer_selection_rows(
            point(g.x(0.), g.bounds.top() + px(30.)),
            g.bounds,
            true,
            &viewport,
            &history.points,
            0,
        )
        .unwrap();
        let index = rows.binary_search_by(|p| p.date.cmp(&date)).unwrap();
        assert!(state.show(&rows, index));
        assert_eq!(state.active_date.as_deref(), Some("2026-11-01"));
        state.hide();
        let next = crate::chart_model::key_index("right", state.active_index(&rows), rows.len());
        assert_eq!(next, Some(1));
        state.show(&rows, next.unwrap());
        assert_eq!(state.active_date.as_deref(), Some("2026-11-02"));
        state.focus_changed(&rows, false, false, false);
        state.focus_changed(&rows, true, true, false);
        assert_eq!(state.visible_index(&rows), Some(1));
    }

    #[test]
    fn daily_visibility_blur_respects_only_active_daily_hold_and_serial() {
        let rows = inspection_rows();
        let mut state = Inspector::default();
        let mut touch = super::super::ChartTouch::default();
        for (daily, activated, stays_visible) in [
            (true, false, false),
            (true, true, true),
            (false, true, false),
        ] {
            state.sync(&rows);
            state.show(&rows, 3);
            state.focus_changed(&rows, true, false, false);
            let serial = touch.start(daily, 20., 30.);
            if activated {
                assert_eq!(touch.activate(daily, serial), Some((20., 30.)));
            }
            state.focus_changed(&rows, false, false, touch.active(true));
            assert_eq!(state.visible_index(&rows), stays_visible.then_some(3));
            assert_eq!(state.active_index(&rows), Some(3));
            let next = touch.start(!daily, 10., 10.);
            assert_ne!(serial, next);
            assert!(touch.activate(daily, serial).is_none());
            touch.clear();
            assert!(touch.activate(!daily, next).is_none());
        }
        assert_eq!(crate::chart_model::LONG_PRESS_MS, 420);
    }

    #[test]
    fn daily_visibility_resize_hides_all_layers_without_changing_date_or_anchor() {
        let rows = inspection_rows();
        let mut viewport = crate::chart_model::Viewport {
            intervals: 2.,
            ..Default::default()
        };
        viewport.set(&rows, 1.25, 320.);
        let saved = viewport.clone();
        let mut state = Inspector::default();
        state.sync(&rows);
        state.focus_changed(&rows, true, true, false);
        state.show(&rows, 2);
        let before = size(px(800.), px(600.));
        assert!(!state.window_resized(before, before)); // ordinary redraw / unchanged bounds
        assert_eq!(state.visible_index(&rows), Some(2));
        assert!(state.window_resized(before, size(px(800.), px(640.))));
        let selected = state.visible_index(&rows);
        assert_eq!(selected, None);
        assert_eq!(state.active_date.as_deref(), Some("2026-11-03"));
        assert_eq!(viewport, saved);
        let g = geometry(320., rows.len());
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        assert!(inspector_paths(&g, &rows, selected, Extent::default(), p).is_empty());
        assert!(TooltipContent::selected(&rows, selected, None).is_none());
        assert!(!state.keyboard_dispatched(&rows, true, false)); // not a new focus
        assert!(!state.focus_changed(&rows, true, true, false)); // no delayed resurrection
        state.focus_changed(&rows, false, false, false);
        state.keyboard_dispatched(&rows, true, false);
        assert_eq!(state.visible_index(&rows), Some(2));
        assert_eq!(viewport, saved);
    }

    #[test]
    fn daily_visibility_prepend_and_data_update_preserve_real_date_or_reinitialize() {
        let mut rows = inspection_rows();
        let mut state = Inspector::default();
        state.sync(&rows);
        state.show(&rows, 3);
        state.hide();
        let mut viewport = crate::chart_model::Viewport {
            intervals: 2.,
            ..Default::default()
        };
        viewport.set(&rows, 1.25, 320.);
        let anchor = viewport.clone();
        rows.insert(
            0,
            DailyTemperaturePoint {
                date: "2026-10-31".into(),
                ..row(Some(10.), None)
            },
        );
        state.sync(&rows);
        assert_eq!(state.active_index(&rows), Some(4));
        assert_eq!(state.visible_index(&rows), None);
        assert_eq!(viewport, anchor);
        assert_eq!(viewport.start(&rows), 2.25);
        rows[4].max_temperature = None;
        rows[4].min_temperature = None;
        state.sync(&rows);
        state.focus_changed(&rows, true, true, false);
        assert_eq!(state.visible_index(&rows), Some(4));
        let content = TooltipContent::selected(&rows, state.visible_index(&rows), None).unwrap();
        assert_eq!(content.max, "—");
        assert_eq!(content.min, "—");
        rows.remove(4);
        state.sync(&rows);
        assert_eq!(state.active_index(&rows), Some(3)); // first remaining forecast
        assert_eq!(state.visible_index(&rows), None);
        for row in &mut rows {
            row.forecast = false;
        }
        let mut history_only = Inspector::default();
        history_only.sync(&rows);
        assert_eq!(history_only.active_index(&rows), Some(rows.len() - 1));
        state.sync(&[]);
        assert_eq!(state.active_date, None);
        assert_eq!(state.visible_index(&[]), None);
    }

    #[test]
    fn daily_visibility_empty_single_missing_and_invalid_selection_are_safe() {
        let mut state = Inspector::default();
        state.sync(&[]);
        assert!(!state.show(&[], 0));
        assert!(!state.focus_changed(&[], true, true, false));
        let rows = vec![DailyTemperaturePoint {
            date: "2026-11-01".into(),
            ..row(None, None)
        }];
        state.sync(&rows);
        assert_eq!(state.active_index(&rows), Some(0));
        assert!(state.show(&rows, 0));
        assert!(!state.show(&rows, usize::MAX));
        assert_eq!(state.visible_index(&rows), Some(0));
        let g = geometry(320., 1);
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        assert_eq!(
            inspector_paths(&g, &rows, state.visible_index(&rows), Extent::default(), p).len(),
            18
        );
        assert!(TooltipContent::selected(&rows, state.visible_index(&rows), None).is_some());
        assert!(state.focus_changed(&rows, false, false, false));
        // A key elsewhere is not a blur and cannot hide a pointer inspector.
        state.show(&rows, 0);
        assert!(!state.keyboard_dispatched(&rows, false, false));
        assert_eq!(state.visible_index(&rows), Some(0));
    }

    #[test]
    fn daily_coordinate_precision_real_consumers() {
        let rows: Vec<_> = [3., 1., 2., 3.]
            .into_iter()
            .enumerate()
            .map(|(i, high)| DailyTemperaturePoint {
                date: format!("2026-11-{:02}", i + 1),
                max_temperature: Some(high),
                min_temperature: Some(0.),
                forecast: i > 0,
            })
            .collect();
        let mut g = geometry(640., rows.len());
        g.bounds.origin = point(px(0.), px(0.));
        let extent = Extent { min: 0., max: 3. };
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let mut fade = InspectorFade::default();
        fade.sample(Some(&rows[1]), std::time::Instant::now(), false);
        let (anchor, ys) = fade.geometry(&g, &rows, extent).unwrap();
        assert_eq!(anchor.x, px("223.3".parse().unwrap()));
        assert_eq!(ys, [Some("78.7".parse().unwrap()), Some(110.)]);
        let labels = date_labels(&g, &rows, 0, 3, None, p);
        assert_eq!(labels[1].origin, point(px(223.3), px(137.)));
        let forecast = forecast_annotation(&g, rows.len(), Some(1), p).unwrap();
        assert_eq!(forecast.region.bounds.left(), px(126.7));
        assert_eq!(forecast.region.bounds.size.width, px(513.3));
        let frame = EntranceFrame::finished();
        let painted = frame.project(&g, &rows, extent, 1, 1.);
        assert_eq!(painted, point(px(223.3), px(78.7)));
        let recorded = std::cell::RefCell::new(Vec::new());
        let output = animated_paths(
            &rows,
            0,
            3,
            |i, v| {
                let at = frame.project(&g, &rows, extent, i, v);
                recorded.borrow_mut().push(at);
                at
            },
            p,
            &frame,
        );
        assert_eq!(
            recorded
                .borrow()
                .iter()
                .filter(|&&at| at == painted)
                .count(),
            2
        );
        assert_eq!(output.len(), 18); // two lines, sixteen ordinary marker primitives
        assert_eq!(output[6].0.bounds.center(), painted); // row1 high fill
        for scale in [1., 2.] {
            assert_eq!(
                output[6].0.scale(scale).bounds.center(),
                painted.scale(scale)
            );
            let key = InspectorKey {
                ys,
                scale,
                palette: p,
            };
            let image = inspector_raster(key).unwrap();
            let bounds = key.image_bounds(anchor, image.size(0));
            assert_eq!(bounds.left() + px(INSPECTOR_WIDTH / 2.), anchor.x);
            assert_eq!(ys[0].unwrap() * scale / scale, 78.7);
            let _consumer = inspector_image(image, bounds, 0.5);
        }
    }

    #[test]
    fn daily_coordinate_precision_translation_raw_controls_and_forecast_width() {
        let rows: Vec<_> = [3., 1., 2., 3.]
            .into_iter()
            .enumerate()
            .map(|(i, high)| DailyTemperaturePoint {
                date: format!("2026-11-{:02}", i + 1),
                max_temperature: Some(high),
                min_temperature: Some(0.),
                forecast: i > 0,
            })
            .collect();
        let mut g = geometry(640., rows.len());
        g.bounds.origin = point(px(10.257), px(20.513));
        g.start = 0.0017;
        let metrics = g.metrics();
        let extent = Extent { min: 0., max: 3. };
        let frame = EntranceFrame::finished();
        let at = frame.project(&g, &rows, extent, 1, 1.);
        let expected = g.bounds.origin + point(px(223.3 - metrics.scroll(g.start)), px(78.7));
        assert_eq!(at, expected);
        assert_ne!(at.x, px(paint_decimal(f64::from(f32::from(g.x(1.))))));
        let raw = tooltip_anchor(&g, &rows, Some(1), extent).unwrap();
        assert_eq!(raw, point(g.x(1.), g.bounds.top() + y(extent, 1.)));
        assert_ne!(raw, at);
        assert_eq!(
            metrics.hit(f32::from(raw.x - g.bounds.left()), g.start),
            Some(1)
        );
        assert_eq!(metrics.reveal(0., 1), 0.);
        assert_eq!(metrics.spacing, 580_f32 / 3.);
        assert_eq!(metrics.content_width, 640.);
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let labels = date_labels(&g, &rows, 0, 3, None, p);
        assert_eq!(labels[1].origin.x + g.bounds.left(), at.x);
        assert_eq!(
            label_origin(&labels[1], px(23.417), px(6.137), px(1.829)),
            labels[1].origin - point(px(23.417 / 2.), px((8. - 6.137 - 1.829) / 2. + 6.137))
        );
        let mut fade = InspectorFade::default();
        fade.sample(Some(&rows[1]), std::time::Instant::now(), false);
        let (anchor, ys) = fade.geometry(&g, &rows, extent).unwrap();
        assert_eq!(anchor.x, at.x);
        assert_eq!(ys[0], Some(78.7));
        let mut cache = InspectorCache::default();
        for scale in [1., 2.] {
            let key = InspectorKey {
                ys,
                scale,
                palette: p,
            };
            let image = cache.get(key, |_| {}).unwrap();
            assert!(std::sync::Arc::ptr_eq(
                &image,
                &cache.get(key, |_| panic!("same paint key")).unwrap()
            ));
            let layout = key.image_bounds(anchor, image.size(0));
            let shown = INSPECTOR_OBJECT_FIT.get_bounds(layout, image.size(0));
            assert_eq!(shown.left() + px(10.5), at.x);
            assert_eq!(shown.top() + px(ys[0].unwrap()), at.y);
        }
        g.bounds.size.width = px(640.25);
        g.bounds.origin = point(px(0.), px(0.));
        g.start = 0.;
        let forecast = forecast_annotation(&g, 4, Some(1), p).unwrap();
        assert_eq!(forecast.region.bounds.left(), px(126.7));
        assert_eq!(forecast.region.bounds.size.width, px(513.5));
        assert_ne!(forecast.region.bounds.right(), px(640.3));
        assert_eq!(forecast.boundary[0].path.bounds.left() + px(0.5), px(126.7));
        g.len = 1;
        let single = frame.project(&g, &rows[..1], extent, 0, 3.);
        assert_eq!(single.x, px(320.1)); // 640.25 / 2, then serialize
    }

    #[test]
    fn daily_coordinate_precision_offscreen_finite_overflow_does_not_panic() {
        let mut input = vec![row(Some(0.), Some(0.)); 12];
        input[0].min_temperature = Some(-1e308);
        input[1].max_temperature = Some(1e308);
        input[10].forecast = true;
        input[11].forecast = true;
        let (before, history) = entrance_history(input);
        assert!(history.accepted_request.as_ref().unwrap().before.is_none());
        assert_eq!(history.points.len(), 12);
        assert!(history.points.iter().all(|row| {
            crate::chart_model::valid_date(&row.date)
                && [row.max_temperature, row.min_temperature]
                    .into_iter()
                    .all(|value| value.is_some_and(f64::is_finite))
        }));
        let rows = crate::chart_model::daily_chart_rows(&history.points);
        assert_eq!(rows, *history.points);
        assert_eq!(rows[0].min_temperature, Some(-1e308));
        assert_eq!(rows[1].max_temperature, Some(1e308));
        let extent = Extent::from_values(
            rows.iter()
                .flat_map(|row| [row.max_temperature, row.min_temperature])
                .flatten(),
        )
        .unwrap();
        assert_eq!((extent.min, extent.max), (-1e308, 1e308));
        let mut viewport = crate::chart_model::Viewport::default();
        viewport.sync_history(&before, &history, &rows, 640.);
        let mut g = geometry(640., rows.len());
        g.start = viewport.start(&rows);
        g.intervals = viewport.intervals;
        // The default start is 8; its physical-extent clamp rounds down one f32 ULP.
        assert_eq!((g.start, g.intervals), (8_f32.next_down(), 3.));
        let (first, last) = g.metrics().visible_range(g.start);
        assert_eq!((first, last), (7, 11));
        assert!(f32::from(y(extent, rows[1].max_temperature.unwrap())).is_nan());

        let mut entrance = Entrance::default();
        entrance.sync(&before, &history);
        let frame = entrance.sample(&g, &rows, extent, std::time::Instant::now(), false);
        assert!(frame.running); // The finite low series still animates.
        assert_eq!(frame.progress, [1., 0.]);
        let metrics = frame.metrics.as_ref().unwrap();
        assert_eq!(metrics.points.len(), rows.len());
        assert!(metrics.points.iter().flatten().all(Option::is_some));
        assert!(metrics.distances.iter().flatten().all(Option::is_some));
        assert!(f32::from(metrics.points[1][0].unwrap().y).is_nan());
        assert!(metrics.distances[1][0].unwrap().is_nan());
        assert!(metrics.total[0].is_nan());
        assert!(metrics.total[1].is_finite() && metrics.total[1] > 0.);
        assert!(f32::from(frame.project(&g, &rows, extent, 1, 1e308).y).is_nan());
        for i in first.saturating_sub(1)..=last {
            for value in [rows[i].max_temperature, rows[i].min_temperature] {
                let projected = frame.project(&g, &rows, extent, i, value.unwrap());
                assert!(f32::from(projected.x).is_finite());
                assert_eq!(projected.y, g.bounds.top() + px(110.));
            }
        }
        assert_eq!(
            frame.project(&g, &rows, extent, 10, 0.).y,
            g.bounds.top() + px(110.)
        );
        // Adapter classification only, not nonfinite payload/rendering acceptance.
        assert!(paint_decimal(f64::NAN).is_nan());
        assert_eq!(paint_decimal(f64::INFINITY), f32::INFINITY);
        assert_eq!(paint_decimal(f64::NEG_INFINITY), f32::NEG_INFINITY);
    }

    #[test]
    fn daily_coordinate_precision_binary64_and_entrance_endpoints() {
        for (raw, expected) in [
            (1.25_f64.next_down(), 1.2_f32),
            (1.25, 1.3),
            (1.25_f64.next_up(), 1.3),
            (-1.25, -1.3),
            (2.55, 2.5),
            (f64::from_bits(1), 0.),
            (-f64::from_bits(1), -0.),
            (-0., 0.),
        ] {
            assert_eq!(paint_decimal(raw).to_bits(), expected.to_bits());
        }
        let extent = Extent { min: 0., max: 3. };
        let value = 1.000531914893617_f64.next_up().next_up();
        assert_eq!(paint_y(extent, value), 78.6);
        assert_eq!(paint_decimal(f64::from(f32::from(y(extent, value)))), 78.7);
        let mut g = geometry(640.25, 6);
        assert_eq!(PaintCoordinates::new(&g).x(3), 378.1);
        assert_eq!(paint_decimal(f64::from(g.metrics().content_x(3.))), 378.2);
        g = geometry(640., 4);
        g.bounds.origin = point(px(0.), px(0.));
        let rows = [
            row(Some(3.), Some(0.)),
            row(Some(1.), Some(0.)),
            row(None, Some(0.)),
            row(Some(3.), Some(0.)),
        ];
        let metrics = std::rc::Rc::new(EntranceMetrics::new(
            &rows,
            PaintCoordinates::new(&g),
            extent,
        ));
        assert_eq!(metrics.points[1][0], Some(point(px(223.3), px(78.7))));
        assert_eq!(metrics.distances[2][0], None);
        assert_eq!(metrics.distances[3][0], Some(0.));
        let length = (223.3_f32 - 30.).hypot(78.7 - 16.);
        assert_eq!(metrics.total[0], length);
        assert_eq!(
            metrics.total[1],
            (223.3_f32 - 30.) + (416.7_f32 - 223.3) + (610. - 416.7_f32)
        );
        assert_ne!(
            metrics.points[1][1].unwrap().x - metrics.points[0][1].unwrap().x,
            metrics.points[2][1].unwrap().x - metrics.points[1][1].unwrap().x
        );
        let frame = EntranceFrame {
            progress: [0.137, 0.137],
            metrics: Some(metrics.clone()),
            running: true,
        };
        let line = [
            frame.project(&g, &rows, extent, 0, 3.),
            frame.project(&g, &rows, extent, 1, 1.),
        ];
        let partial = frame.revealed_segment(0, 0, &line);
        let fraction = (length * 0.137) / length;
        assert_eq!(partial[1], line[0] + (line[1] - line[0]) * fraction);
        assert_ne!(
            partial[1].x,
            px(paint_decimal(f64::from(f32::from(partial[1].x))))
        );
        let finished = EntranceFrame::finished();
        for (i, row) in rows.iter().enumerate() {
            for v in [row.max_temperature, row.min_temperature]
                .into_iter()
                .flatten()
            {
                assert_eq!(
                    frame.project(&g, &rows, extent, i, v),
                    finished.project(&g, &rows, extent, i, v)
                );
            }
        }
    }

    fn geometry(width: f32, len: usize) -> PlotGeometry {
        PlotGeometry {
            bounds: Bounds::new(point(px(10.), px(20.)), size(px(width), px(HEIGHT))),
            start: 0.,
            intervals: len.saturating_sub(1).max(1) as f32,
            len,
        }
    }

    fn project(g: &PlotGeometry, i: usize, value: f64) -> Point<Pixels> {
        // Same production projection, with a fixed [-10, 30] extent.
        EntranceFrame::finished().project(g, &[], entrance_extent(), i, value)
    }

    fn close(actual: Pixels, expected: f32) {
        assert!(
            (f32::from(actual) - expected).abs() < 0.12,
            "{actual:?} != {expected}"
        );
    }

    fn area(path: &Path<Pixels>) -> f32 {
        let (triangles, remainder) = path.vertices.as_chunks::<3>();
        assert!(remainder.is_empty());
        triangles
            .iter()
            .map(|t| {
                let [a, b, c] = [t[0].xy_position, t[1].xy_position, t[2].xy_position];
                (f32::from(b.x - a.x) * f32::from(c.y - a.y)
                    - f32::from(b.y - a.y) * f32::from(c.x - a.x))
                .abs()
                    / 2.
            })
            .sum()
    }

    // This is the locked Window::paint_path CPU tail: original mask, scale, scene insert.
    // No App/Window is initialized. Scene performs the actual empty-intersection cull.
    fn assert_dash_consumer(
        dashes: Vec<AnnotationDash>,
        g: &PlotGeometry,
        scale: f32,
        visible: f32,
    ) {
        let count = dashes.len();
        let mut scene = gpui_kit::Scene::default();
        for dash in dashes {
            let mut path = dash.path;
            path.content_mask = g.mask();
            path.color = dash.color.into();
            let scaled = path.scale(scale);
            assert_eq!(scaled.content_mask.bounds, g.mask().bounds.scale(scale));
            for (logical, device) in path.vertices.iter().zip(&scaled.vertices) {
                assert_eq!(device.xy_position, logical.xy_position.scale(scale));
            }
            let clipped = scaled.bounds.intersect(&scaled.content_mask.bounds);
            assert!((clipped.size.width.0.max(0.) / scale - visible).abs() < 0.001);
            scene.insert_primitive(scaled);
        }
        assert_eq!(scene.paths.len(), if visible > 0. { count } else { 0 });
    }

    // Locked gpui-pre Window::paint_quad/paint_drop_shadows CPU tail for integer
    // logical coordinates at 1x: both primitives receive snapped_content_mask.
    // Scene does the real empty-intersection cull; no Window or renderer is run.
    fn tooltip_clip_scene(bounds: Bounds<Pixels>, clip: &TooltipAncestorClip) -> gpui_kit::Scene {
        use gpui_kit::{Quad, Scene, Shadow};
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let shadow = p.small_shadow();
        let content_mask = clip.get().scale(1.);
        let mut scene = Scene::default();
        scene.insert_primitive(Quad {
            bounds: bounds.scale(1.),
            content_mask,
            background: p.solid.opacity(0.97).into(),
            ..Default::default()
        });
        scene.insert_primitive(Shadow {
            order: 0,
            blur_radius: shadow.blur_radius.scale(1.),
            bounds: (bounds + shadow.offset)
                .dilate(shadow.spread_radius)
                .scale(1.),
            content_mask,
            corner_radii: Default::default(),
            color: shadow.color,
            element_bounds: bounds.scale(1.),
            element_corner_radii: Default::default(),
            inset: 0,
            pad: 0,
        });
        scene
    }

    #[test]
    fn daily_tooltip_ancestor_clip_culls_body_and_shadow_at_scroll_edges() {
        let ancestor = ContentMask {
            bounds: Bounds::new(point(px(0.), px(100.)), size(px(800.), px(200.))),
        };
        let clip = TooltipAncestorClip::default();
        let consumer = clip.clone();
        clip.capture(ancestor);
        let rows = [row(Some(30.), None)];
        let extent = Extent {
            min: -10.,
            max: 30.,
        };
        for (plot_top, expected_body, expected_shadow) in [
            (60., Some((100., 126.)), Some((100., 136.))), // R1: unmasked origin=86.
            (100., Some((126., 166.)), Some((136., 176.))),
            (260., Some((286., 300.)), Some((296., 300.))),
            (-100., None, None),
            (400., None, None),
        ] {
            let g = PlotGeometry {
                bounds: Bounds::new(point(px(80.), px(plot_top)), size(px(360.), px(HEIGHT))),
                start: 0.,
                intervals: 1.,
                len: 1,
            };
            let anchor = tooltip_anchor(&g, &rows, Some(0), extent).unwrap();
            let measured = size(px(178.), px(40.));
            let origin = tooltip_origin(anchor, tooltip_bounds(g.bounds), measured);
            let bounds = Bounds::new(origin, measured);
            if plot_top == 60. {
                assert_eq!(origin.y, px(86.));
                assert_eq!(bounds.bottom(), px(126.));
            }
            let scene = tooltip_clip_scene(bounds, &consumer);
            assert_eq!(scene.quads.len(), usize::from(expected_body.is_some()));
            assert_eq!(scene.shadows.len(), usize::from(expected_shadow.is_some()));
            if let Some((top, bottom)) = expected_body {
                let quad = &scene.quads[0];
                assert_eq!(quad.content_mask, ancestor.scale(1.));
                let visible = quad.bounds.intersect(&quad.content_mask.bounds);
                assert_eq!((visible.top().0, visible.bottom().0), (top, bottom));
            }
            if let Some((top, bottom)) = expected_shadow {
                let shadow = &scene.shadows[0];
                assert_eq!(shadow.content_mask, ancestor.scale(1.));
                let visible = shadow.bounds.intersect(&shadow.content_mask.bounds);
                assert_eq!((visible.top().0, visible.bottom().0), (top, bottom));
            }
        }
    }

    #[test]
    fn daily_tooltip_ancestor_clip_preserves_nested_current_frame_not_local_plot_mask() {
        let viewport = ContentMask {
            bounds: Bounds::new(point(px(0.), px(0.)), size(px(800.), px(700.))),
        };
        let scroll = ContentMask {
            bounds: Bounds::new(point(px(30.), px(100.)), size(px(700.), px(400.))),
        };
        let nested = ContentMask {
            bounds: Bounds::new(point(px(50.), px(90.)), size(px(600.), px(380.))),
        };
        // Window::with_content_mask uses this exact locked ContentMask intersection.
        let effective = viewport.intersect(&scroll).intersect(&nested);
        let clip = TooltipAncestorClip::default();
        let canvas_consumer = clip.clone();
        clip.capture(effective);
        assert_eq!(
            canvas_consumer.get().bounds,
            Bounds::new(point(px(50.), px(100.)), size(px(600.), px(370.)))
        );
        let g = PlotGeometry {
            bounds: Bounds::new(point(px(100.), px(150.)), size(px(360.), px(HEIGHT))),
            start: 0.,
            intervals: 1.,
            len: 3,
        };
        let local_mask = effective.intersect(&g.mask());
        assert_ne!(canvas_consumer.get(), local_mask);
        let anchor = tooltip_anchor(
            &g,
            &[row(Some(30.), None)],
            Some(0),
            Extent {
                min: -10.,
                max: 30.,
            },
        )
        .unwrap();
        // A measured tall tooltip may exceed the local plot; ancestor alone clips it.
        let measured = size(px(178.), px(200.));
        let origin = tooltip_origin(anchor, tooltip_bounds(g.bounds), measured);
        let bounds = Bounds::new(origin, measured);
        assert_eq!(origin.x, px(68.)); // visible across the fixed 36px axis.
        assert!(bounds.left() < g.bounds.left());
        assert!(bounds.bottom() > g.bounds.bottom());
        let scene = tooltip_clip_scene(bounds, &canvas_consumer);
        assert_eq!(scene.quads.len(), 1);
        assert_eq!(
            scene.quads[0]
                .bounds
                .intersect(&scene.quads[0].content_mask.bounds),
            bounds.scale(1.)
        );
        let copied_for_deferred = canvas_consumer.get();
        clip.0.set(None); // same end-of-prepaint clearing as TooltipPlot.
        assert!(canvas_consumer.0.get().is_none());
        assert_eq!(copied_for_deferred, effective); // queued draw owns a value, not the cell.
        // A following traversal takes current moved/resized, nested/fractional bounds.
        let moved = ContentMask {
            bounds: Bounds::new(point(px(72.25), px(120.5)), size(px(320.5), px(210.25))),
        };
        clip.capture(viewport.intersect(&scroll).intersect(&moved));
        assert_eq!(canvas_consumer.get(), moved);
        let next_render = TooltipAncestorClip::default();
        assert!(next_render.0.get().is_none());
        assert_eq!(canvas_consumer.get(), moved); // separate plot/render cannot overwrite it.
    }

    // Ordinary CPU entrypoints only: no App, Window, platform or graphical harness.
    // layout_as_root/defer_draw are production wiring, NOT executed by these tests.
    #[test]
    fn daily_tooltip_selected_history_preserves_real_roles_missing_and_js_rounding() {
        use crate::chart_model::History;
        use weather_schema::GetTemperatureHistoryResponse;
        let mut history = History::default();
        history.reset(Some("北京".into()));
        let request = history.begin().unwrap();
        history.complete(
            &request,
            Ok(GetTemperatureHistoryResponse {
                points: vec![
                    DailyTemperaturePoint {
                        date: "2026-11-23".into(),
                        max_temperature: Some(-1.25),
                        min_temperature: None,
                        forecast: false,
                    },
                    DailyTemperaturePoint {
                        date: "2026-11-24".into(),
                        max_temperature: None,
                        min_temperature: Some(-0.01),
                        forecast: true,
                    },
                    DailyTemperaturePoint {
                        date: "2026-11-25".into(),
                        max_temperature: Some(1.25),
                        min_temperature: Some(-2.55),
                        forecast: true,
                    },
                ],
                ..Default::default()
            }),
        );
        let today = LocalCalendarDay::new(2026, 11, 24);
        for (index, date, source, max, min) in [
            (0, "昨天", "历史", "-1.3°", "—"),
            (1, "今天", "预测", "—", "-0.0°"),
            (2, "明天", "预测", "1.3°", "-2.5°"),
        ] {
            let content = TooltipContent::selected(&history.points, Some(index), today).unwrap();
            assert_eq!(
                content,
                TooltipContent {
                    date: date.into(),
                    source,
                    max: max.into(),
                    min: min.into()
                }
            );
            assert_eq!(
                content.accessible_name(),
                format!("{date} {source}，最高温 {max}，最低温 {min}")
            );
        }
        assert!(TooltipContent::selected(&history.points, None, today).is_none());
        assert!(TooltipContent::selected(&history.points, Some(3), today).is_none());
        let invalid = [row(Some(f64::NAN), Some(f64::INFINITY))];
        let content = TooltipContent::selected(&invalid, Some(0), today).unwrap();
        assert_eq!((content.max.as_str(), content.min.as_str()), ("—", "—"));
    }

    #[test]
    fn daily_tooltip_builder_keeps_legacy_theme_border_spacing_and_measured_width_constraints() {
        use gpui_kit::Styled;
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            for width in [160., 360., 700.] {
                let content = TooltipContent::selected(
                    &[row(Some(12.5), Some(-1.25))],
                    Some(0),
                    LocalCalendarDay::new(2026, 11, 24),
                )
                .unwrap();
                let mut element = tooltip(content, p, px(width));
                let style = element.style();
                assert_eq!(
                    style.min_size.width,
                    Some(px(178_f32.min(width - 8.)).into())
                );
                assert_eq!(style.max_size.width, Some(px(width - 8.).into()));
                assert_eq!(style.gap.width, Some(px(10.).into()));
                assert_eq!(style.padding.top, Some(px(7.).into()));
                assert_eq!(style.padding.right, Some(px(9.).into()));
                assert_eq!(style.border_widths.top, Some(px(1.).into()));
                assert_eq!(style.border_color, Some(p.line_strong));
                assert_eq!(style.corner_radii.top_left, Some(px(9.).into()));
                assert_eq!(style.background, Some(p.solid.opacity(0.97).into()));
                assert_eq!(style.text.color, Some(p.text));
                assert_eq!(style.box_shadow.as_ref().unwrap()[0], p.small_shadow());
                assert_eq!(
                    style.text.font_features,
                    Some(FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)])))
                );
            }
        }
    }

    #[test]
    fn daily_tooltip_position_consumes_real_point_and_variable_layout_size_across_resize() {
        let rows = [
            row(Some(30.), Some(-10.)),
            row(None, Some(-10.)),
            row(Some(0.), Some(-5.)),
        ];
        let extent = Extent {
            min: -10.,
            max: 30.,
        };
        // These are supplied measured-size fixtures, not estimates used in production.
        // Production passes layout_as_root's result directly into tooltip_origin.
        for width in [180.25, 360.5, 720.75] {
            let g = PlotGeometry {
                bounds: Bounds::new(point(px(81.25), px(42.75)), size(px(width), px(HEIGHT))),
                start: 0.375,
                intervals: 2.,
                len: 3,
            };
            let target = tooltip_bounds(g.bounds);
            assert_eq!(target.left(), g.bounds.left() - px(36.));
            assert_eq!(target.right(), g.bounds.right());
            for index in 0..rows.len() {
                let anchor = tooltip_anchor(&g, &rows, Some(index), extent).unwrap();
                assert_eq!(anchor.x, g.x(index as f32));
                let expected_y = [16., 110., 86.5][index];
                assert_eq!(anchor.y, g.bounds.top() + px(expected_y));
                for measured in [
                    size(px(178.), px(40.)),
                    size((target.size.width - px(8.)).min(px(253.5)), px(61.25)),
                ] {
                    let origin = tooltip_origin(anchor, target, measured);
                    assert!(origin.x >= target.left() + px(4.));
                    assert!(origin.x + measured.width <= target.right() - px(4.));
                    let above = anchor.y - measured.height - px(10.);
                    assert_eq!(
                        origin.y,
                        if above < target.top() + px(2.) {
                            anchor.y + px(10.)
                        } else {
                            above
                        }
                    );
                    if index == 0 {
                        assert_eq!(origin.x, target.left() + px(4.));
                    }
                    if anchor.x - measured.width / 2. >= target.left() + px(4.)
                        && anchor.x + measured.width / 2. <= target.right() - px(4.)
                    {
                        assert_eq!(origin.x + measured.width / 2., anchor.x);
                    }
                }
            }
            for (x, left_edge) in [
                (target.left() - px(90.), true),
                (target.right() + px(90.), false),
            ] {
                let measured = size(px(178.), px(40.));
                let origin = tooltip_origin(point(x, target.top() + px(110.)), target, measured);
                assert_eq!(
                    origin.x,
                    if left_edge {
                        target.left() + px(4.)
                    } else {
                        target.right() - px(4.) - measured.width
                    }
                );
            }
        }
        let singleton = geometry(400.5, 1);
        assert_eq!(
            tooltip_anchor(&singleton, &rows[..1], Some(0), extent)
                .unwrap()
                .x,
            singleton.bounds.left() + singleton.bounds.size.width / 2.
        );
        let missing = [row(None, None)];
        assert_eq!(
            tooltip_anchor(&singleton, &missing, Some(0), extent)
                .unwrap()
                .y,
            singleton.bounds.top() + px(110.)
        );
        assert!(tooltip_anchor(&singleton, &rows, None, extent).is_none());
        assert!(tooltip_anchor(&singleton, &rows, Some(3), extent).is_none());
        // Exact legacy flip threshold: above==target.top()+2 remains above.
        let target = tooltip_bounds(singleton.bounds);
        let measured = size(px(178.), px(40.));
        let anchor = point(singleton.x(0.), target.top() + px(52.));
        assert_eq!(
            tooltip_origin(anchor, target, measured).y,
            target.top() + px(2.)
        );
        assert_eq!(
            tooltip_origin(anchor - point(px(0.), px(0.25)), target, measured).y,
            anchor.y + px(9.75)
        );
    }

    #[test]
    fn daily_selected_inspector_has_both_real_markers_above_guide() {
        let rows = [row(Some(20.), Some(-5.)), row(Some(20.), Some(-5.))];
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            let g = geometry(320., rows.len());
            let output = inspector_paths(
                &g,
                &rows,
                Some(1),
                Extent {
                    min: -10.,
                    max: 30.,
                },
                p,
            );
            // Eighteen unchanged guide dashes, then each halo and point, max before min.
            assert_eq!(output.len(), 18 + 8);
            for ((path, color), dash) in output.iter().zip(guide_paths(&g, 2, Some(1), p)) {
                assert_eq!(path.bounds, dash.path.bounds);
                assert_eq!(path.vertices.len(), dash.path.vertices.len());
                for (actual, expected) in path.vertices.iter().zip(&dash.path.vertices) {
                    assert_eq!(actual.xy_position, expected.xy_position);
                    assert_eq!(actual.st_position, expected.st_position);
                }
                assert_eq!(*color, dash.color);
            }
            for (series, value, color) in [(0, 20., p.warning), (1, -5., p.accent)] {
                let center = project(&g, 1, value);
                for (layer, radius, expected_color, expected_area) in [
                    (0, 7., p.solid.opacity(0.95), std::f32::consts::PI * 49.),
                    (
                        1,
                        9.5,
                        color.opacity(0.32),
                        std::f32::consts::PI * (9.5 * 9.5 - 4.5 * 4.5),
                    ),
                    (2, 3.5, color, std::f32::consts::PI * 3.5 * 3.5),
                    (
                        3,
                        4.25,
                        gpui_kit::rgb(0xffffff).into(),
                        std::f32::consts::PI * (4.25 * 4.25 - 2.75 * 2.75),
                    ),
                ] {
                    let (path, actual_color) = &output[18 + series * 4 + layer];
                    assert_eq!(*actual_color, expected_color);
                    close(path.bounds.left(), f32::from(center.x) - radius);
                    close(path.bounds.right(), f32::from(center.x) + radius);
                    close(path.bounds.top(), f32::from(center.y) - radius);
                    close(path.bounds.bottom(), f32::from(center.y) + radius);
                    assert!((area(path) - expected_area).abs() < 2.0);
                }
            }
        }
    }

    #[test]
    fn daily_selected_inspector_hides_missing_series_and_invalid_selection() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let g = geometry(320., 1);
        let extent = Extent { min: 5., max: 5. };
        for (high, low, expected_color) in [
            (Some(5.), None, Some(p.warning)),
            (None, Some(5.), Some(p.accent)),
            (None, None, None),
        ] {
            let rows = [row(high, low)];
            let output = inspector_paths(&g, &rows, Some(0), extent, p);
            assert_eq!(
                output.len(),
                18 + if expected_color.is_some() { 4 } else { 0 }
            );
            if let Some(color) = expected_color {
                assert_eq!(output[20].1, color);
                close(output[20].0.bounds.left(), f32::from(g.x(0.)) - 3.5);
                close(
                    output[20].0.bounds.top(),
                    f32::from(g.bounds.top()) + 110. - 3.5,
                );
            }
            for selected in [None, Some(1), Some(usize::MAX)] {
                assert!(inspector_paths(&g, &rows, selected, extent, p).is_empty());
            }
        }
        assert!(inspector_paths(&g, &[], Some(0), extent, p).is_empty());
    }

    #[test]
    fn daily_selected_inspector_consumer_keeps_fractional_centers_mask_and_layering() {
        let p = Palette::new(true, WeatherAtmosphere::Snow);
        let rows = [row(Some(20.), Some(20.)), row(Some(20.), Some(20.))];
        let extent = Extent {
            min: -10.,
            max: 30.,
        };
        for scale in [1., 2.] {
            for intervals in [2., 4.5] {
                for left_offset in [-20., -5., 0., 5., 160., 325., 340.] {
                    let mut g = geometry(320., rows.len());
                    g.bounds.origin = point(px(10.25), px(20.5));
                    g.intervals = intervals;
                    g.start = (30. - left_offset) * intervals / 260.;
                    let center = project(&g, 0, 20.);
                    close(center.x, 10.25 + left_offset);
                    // Reference path ordering: production paints ordinary geometry before
                    // the isolated inspector image, whose raster is tested separately.
                    let ordinary = paths(&rows, 0, 1, |i, v| project(&g, i, v), p);
                    let ordinary_count = ordinary.len();
                    let output =
                        ordinary
                            .into_iter()
                            .chain(inspector_paths(&g, &rows, Some(0), extent, p));
                    let mut scene = gpui_kit::Scene::default();
                    let mut expected_colors = Vec::new();
                    for (index, (mut path, color)) in output.enumerate() {
                        if index >= ordinary_count + 18 {
                            let radius = [7., 9.5, 3.5, 4.25][(index - ordinary_count - 18) % 4];
                            close(path.bounds.left(), f32::from(center.x) - radius);
                            close(path.bounds.right(), f32::from(center.x) + radius);
                        }
                        path.content_mask = g.mask();
                        path.color = color.into();
                        let scaled = path.scale(scale);
                        assert_eq!(scaled.color, path.color);
                        assert_eq!(scaled.content_mask.bounds, g.mask().bounds.scale(scale));
                        assert_eq!(scaled.bounds, path.bounds.scale(scale));
                        for (logical, device) in path.vertices.iter().zip(&scaled.vertices) {
                            assert_eq!(device.xy_position, logical.xy_position.scale(scale));
                        }
                        if !scaled
                            .bounds
                            .intersect(&scaled.content_mask.bounds)
                            .is_empty()
                        {
                            expected_colors.push(scaled.color);
                        }
                        scene.insert_primitive(scaled);
                    }
                    assert_eq!(scene.paths.len(), expected_colors.len());
                    for (path, color) in scene.paths.iter().zip(expected_colors) {
                        assert_eq!(path.color, color);
                    }
                    if left_offset == 160. {
                        assert_eq!(scene.paths.len(), ordinary_count + 26);
                        let markers = &scene.paths[ordinary_count + 18..];
                        // Scene may reorder disjoint dashes; these coincident circles overlap.
                        assert!(markers.windows(2).all(|pair| pair[0].order < pair[1].order));
                        assert!(markers[0].order > scene.paths[2].order);
                        assert!(markers[0].order > scene.paths[ordinary_count + 5].order);
                    }
                    if left_offset == -20. || left_offset == 340. {
                        // All selected circles are wholly outside, never clamped to an edge.
                        assert!(scene.paths.len() <= ordinary_count);
                    }
                }
            }
        }
    }

    #[test]
    fn daily_annotation_consumer_keeps_first_boundary_at_one_and_two_x() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        for scale in [1., 2.] {
            for origin in [10., 10.25] {
                let mut g = geometry(320., 1);
                g.bounds.origin.x = px(origin);
                let forecast = forecast_annotation(&g, 1, Some(0), p).unwrap();
                assert_eq!(forecast.boundary.len(), 14);
                assert_dash_consumer(forecast.boundary, &g, scale, 0.5);
                assert_dash_consumer(guide_paths(&g, 1, Some(0), p), &g, scale, 1.);
                // Reproduce the replaced quad consumer's exact integer-origin defect.
                let snap = |x: f32| {
                    let x = x * scale;
                    (x.abs() - 0.5).ceil().copysign(x)
                };
                let old_visible = (snap(10.5) - (10. * scale)).max(0.) / scale;
                assert_eq!(old_visible, if scale == 1. { 0. } else { 0.5 });
            }
        }
    }

    #[test]
    fn daily_annotation_consumer_preserves_fractional_and_offscreen_guides() {
        let p = Palette::new(true, WeatherAtmosphere::Unknown);
        for scale in [1., 2.] {
            for origin in [10., 10.25] {
                for (start, first_width, next_width) in [
                    (29.75, 0.75, 1.),
                    (30., 0.5, 1.),
                    (30.25, 0.25, 1.),
                    (31., 0., 0.5),
                ] {
                    let mut g = geometry(320., 400);
                    g.bounds.origin.x = px(origin);
                    g.intervals = 260.; // real X spacing = 1, no projection substitution
                    g.start = start;
                    assert_dash_consumer(guide_paths(&g, 400, Some(0), p), &g, scale, first_width);
                    assert_dash_consumer(guide_paths(&g, 400, Some(1), p), &g, scale, next_width);
                    let forecast = forecast_annotation(&g, 400, Some(0), p).unwrap();
                    assert_dash_consumer(forecast.boundary, &g, scale, 0.);
                }
            }
        }
    }

    #[test]
    fn daily_annotation_paths_match_legacy_theme_alpha_width_and_dash_phase() {
        let g = geometry(320., 5);
        for (dark, accent) in [(false, 0x087f86), (true, 0x72d1d0)] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            let forecast = forecast_annotation(&g, 5, Some(2), p).unwrap();
            // CSS transparent 94%/58%/42% leaves 6%/42%/58% accent.
            assert_eq!(forecast.boundary.len(), 14); // fourteen 4px dashes
            assert_eq!(
                forecast.region.background,
                gpui_kit::rgb(accent).opacity(0.06).into()
            );
            assert_eq!(
                forecast.region.bounds,
                Bounds::new(point(px(137.5), px(28.)), size(px(192.5), px(108.)))
            );
            let guide = guide_paths(&g, 5, Some(2), p);
            assert_eq!(guide.len(), 18);
            for (paths, x, dash, alpha) in [
                (&forecast.boundary[..], 137.5, 4., 0.42),
                (&guide[..], 170., 3., 0.58),
            ] {
                for (i, dash_path) in paths.iter().enumerate() {
                    assert_eq!(
                        dash_path.color,
                        Hsla::from(gpui_kit::rgb(accent)).opacity(alpha)
                    );
                    assert_eq!(
                        dash_path.path.bounds,
                        Bounds::new(
                            point(px(x - 0.5), px(28. + i as f32 * dash * 2.)),
                            size(px(1.), px(dash))
                        )
                    );
                    assert!(dash_path.path.bounds.bottom() <= px(136.));
                    assert!((area(&dash_path.path) - dash).abs() < 0.001);
                }
            }
        }
    }

    #[test]
    fn daily_forecast_annotation_use_content_origin_midpoint_and_unclamped_mask() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        for width in [80., 320., 640.] {
            for start in [0., 5.25] {
                let mut g = geometry(width, 20);
                g.intervals = 4.;
                g.start = start;
                let spacing = (width.max(320.) - 60.) / 4.;
                let all = forecast_annotation(&g, 20, Some(0), p).unwrap();
                assert_eq!(
                    all.region.bounds.left(),
                    g.bounds.left() - px(start * spacing)
                );
                assert_eq!(all.region.bounds.right(), g.x(19.) + px(30.));
                let middle = forecast_annotation(&g, 20, Some(6), p).unwrap();
                assert_eq!(middle.region.bounds.left(), (g.x(5.) + g.x(6.)) / 2.);
                assert_eq!(middle.region.bounds.right(), all.region.bounds.right());
                let clipped = all.region.bounds.intersect(&g.mask().bounds);
                assert_eq!(clipped.left(), g.bounds.left());
                assert_eq!(clipped.right(), g.bounds.right());
                if start > 0. {
                    // Scrolled-away boundaries remain outside: no artificial edge stripe.
                    assert!(all.boundary[0].path.bounds.right() < g.mask().bounds.left());
                    let guide = guide_paths(&g, 20, Some(0), p);
                    assert_eq!(guide[0].path.bounds.left(), g.x(0.) - px(0.5));
                    if width >= 320. {
                        assert!(guide[0].path.bounds.right() < g.mask().bounds.left());
                    }
                }
                if start == 0. {
                    let future = forecast_annotation(&g, 20, Some(19), p).unwrap();
                    assert!(future.region.bounds.left() > g.mask().bounds.right());
                    assert!(future.boundary[0].path.bounds.left() > g.mask().bounds.right());
                }
            }
        }
    }

    #[test]
    fn daily_annotation_paths_handle_no_forecast_hidden_selection_and_singleton() {
        let p = Palette::new(true, WeatherAtmosphere::Snow);
        let g = geometry(320., 1);
        assert!(forecast_annotation(&g, 1, None, p).is_none());
        assert!(guide_paths(&g, 1, None, p).is_empty());
        assert!(forecast_annotation(&g, 0, Some(0), p).is_none());
        assert!(guide_paths(&g, 0, Some(0), p).is_empty());
        assert!(forecast_annotation(&g, 1, Some(1), p).is_none());
        assert!(guide_paths(&g, 1, Some(1), p).is_empty());
        let forecast = forecast_annotation(&g, 1, Some(0), p).unwrap();
        assert_eq!(forecast.region.bounds, annotation_bounds(g.bounds));
        assert_eq!(
            forecast.boundary[0].path.bounds.left(),
            g.bounds.left() - px(0.5)
        );
        // Content x=0 boundary is half clipped, while selection stays at the real center.
        assert_eq!(
            forecast.boundary[0]
                .path
                .bounds
                .intersect(&g.mask().bounds)
                .size
                .width,
            px(0.5)
        );
        let guide = guide_paths(&g, 1, Some(0), p);
        assert_eq!(guide[0].path.bounds.left(), g.x(0.) - px(0.5));
        assert_eq!(guide[0].path.bounds.top(), g.bounds.top() + px(8.));
        assert_eq!(
            guide.last().unwrap().path.bounds.bottom(),
            g.bounds.top() + px(113.)
        );
    }

    #[test]
    fn daily_axes_match_legacy_ticks_baselines_and_exact_number_formatting() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            for (extent, expected) in [
                (Extent { min: -5., max: 20. }, ["-5°", "8°", "20°"]),
                (
                    Extent {
                        min: -2.5,
                        max: -0.5,
                    },
                    ["-3°", "-2°", "-1°"],
                ),
                (
                    Extent {
                        min: -0.0,
                        max: -0.0,
                    },
                    ["0°", "1°", "1°"],
                ),
                (Extent { min: 5., max: 5. }, ["5°", "6°", "6°"]),
                (
                    Extent {
                        min: -0.1,
                        max: 0.1,
                    },
                    ["-0°", "0°", "1°"],
                ),
            ] {
                let labels = axis_labels(extent, p);
                for (i, label) in labels.iter().enumerate() {
                    assert_eq!(label.text.as_ref(), expected[i]);
                    assert_eq!(label.origin, point(px(2.), px([113., 66., 19.][i])));
                    assert_eq!(label.font_size, px(8.));
                    assert_eq!(label.color, p.muted);
                    assert_eq!(label.align, TextAlign::Left);
                    let v = extent.min + [0., 0.5, 1.][i] * (extent.max - extent.min).max(1.);
                    assert_eq!(y(extent, v), px(GRID_Y[i]));
                    // gpui-pre's line-height centering is cancelled exactly.
                    for (ascent, descent) in [(6., 2.), (7.5, 2.5)] {
                        let origin = label_origin(label, px(14.), px(ascent), px(descent));
                        assert_eq!(origin.x, px(2.));
                        assert_eq!(
                            origin.y + px((8. - ascent - descent) / 2. + ascent),
                            label.origin.y
                        );
                    }
                }
                assert_eq!(y(extent, extent.min), px(110.));
            }
        }
    }

    #[test]
    fn daily_narrow_metrics_consumers_share_content_x_and_physical_clip() {
        use crate::chart_model::Viewport;
        use crate::chart_view::pointer_selection_rows;
        let (_, history) = entrance_history(vec![row(Some(20.), Some(-5.)); 19]);
        let rows = &history.points;
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let extent = entrance_extent();
        let mut v = Viewport {
            intervals: 9.,
            ..Default::default()
        };
        v.set(rows, 5.25, 200.);
        let saved = v.clone();
        let g = PlotGeometry {
            start: v.start(rows),
            intervals: v.intervals,
            ..geometry(200., rows.len())
        };
        let (first, last) = g.metrics().visible_range(g.start);
        assert_eq!((first, last), (4, 12));
        let labels = date_labels(&g, rows, first, last, None, p);
        let mut fade = InspectorFade::default();
        fade.sample(Some(&rows[6]), std::time::Instant::now(), true);
        let center = paint_x(&g, 6);
        assert_eq!(
            center,
            g.bounds.left() + px(203.3 - g.metrics().scroll(g.start))
        );
        assert_eq!(labels[6 - first].origin.x + g.bounds.left(), center);
        assert_eq!(fade.geometry(&g, rows, extent).unwrap().0.x, center);
        assert_eq!(
            tooltip_anchor(&g, rows, Some(6), extent).unwrap().x,
            g.x(6.)
        );
        assert_ne!(center, g.x(6.));
        let series = paths(rows, first, last, |i, v| project(&g, i, v), p);
        assert!(!series.is_empty());
        let markers = paths(&rows[6..7], 0, 0, |_, v| project(&g, 6, v), p);
        close(markers[0].0.bounds.left(), f32::from(center) - 2.5);
        let grid = grid_bounds(&g, rows.len());
        close(grid.left() - g.bounds.left(), 25. - 5.25 * 260. / 9.);
        close(
            grid.right() - g.bounds.left(),
            580. - 12. - 5.25 * 260. / 9.,
        );
        let forecast = forecast_annotation(&g, rows.len(), Some(11), p).unwrap();
        assert_eq!(
            forecast.region.bounds.left(),
            g.bounds.left() + px(333.3 - g.metrics().scroll(g.start))
        );
        assert_eq!(forecast.region.bounds.size.width, px(246.7));
        assert_eq!(g.mask().bounds.size.width, px(200.));
        assert_eq!(tooltip_bounds(g.bounds).size.width, px(236.));
        for scale in [1., 2.] {
            let at = point(
                px(f32::from(center) * scale / scale),
                g.bounds.top() + px(50.),
            );
            assert_eq!(
                pointer_selection_rows(at, g.bounds, true, &v, &history.points, 0),
                Some(rows[6].date.clone())
            );
            for x in [
                g.bounds.left() - px(1.),
                g.bounds.right() + px(1.),
                g.bounds.left(),
            ] {
                assert_eq!(
                    pointer_selection_rows(point(x, at.y), g.bounds, true, &v, &history.points, 0),
                    None
                );
            }
            assert_eq!(v, saved);
            assert!(history.pending.is_none());
        }
    }

    #[test]
    fn daily_narrow_metrics_singleton_pointer_resize_and_reveal_adapter() {
        use crate::chart_model::Viewport;
        use crate::chart_view::pointer_selection_rows;
        let (_, history) = entrance_history(vec![row(Some(20.), Some(-5.))]);
        let mut v = Viewport::default();
        v.initialize(&history.points, 60.);
        v.pan(&history.points, -260., 60.);
        let mut g = geometry(60., 1);
        g.start = v.start(&history.points);
        assert_eq!(g.start, 1.);
        assert_eq!(
            pointer_selection_rows(g.bounds.center(), g.bounds, true, &v, &history.points, 0),
            None
        );
        let grid = grid_bounds(&g, 1);
        close(grid.left() - g.bounds.left(), -235.);
        assert_eq!(
            date_labels(
                &g,
                &history.points,
                0,
                0,
                None,
                Palette::new(false, WeatherAtmosphere::Unknown)
            )
            .len(),
            1
        );
        v.reveal(&history.points, 0, 60.);
        assert_eq!(
            pointer_selection_rows(g.bounds.center(), g.bounds, true, &v, &history.points, 0),
            Some(history.points[0].date.clone())
        );
        v.pan(&history.points, -1000., 60.);
        v.clamp(&history.points, 640.);
        g = geometry(640., 1);
        g.start = v.start(&history.points);
        assert_eq!(g.start, 0.);
        assert_eq!(g.x(0.), g.bounds.center().x);
        assert_eq!(
            pointer_selection_rows(g.bounds.center(), g.bounds, true, &v, &history.points, 0),
            Some(history.points[0].date.clone())
        );
    }

    #[test]
    fn daily_narrow_metrics_entrance_cancels_on_real_width_not_design_floor() {
        let (before, history) = entrance_history(vec![row(Some(20.), Some(-5.)); 3]);
        let mut effect = Entrance::default();
        let now = std::time::Instant::now();
        effect.sync(&before, &history);
        let first = effect.sample(
            &geometry(200., 3),
            &history.points,
            entrance_extent(),
            now,
            false,
        );
        assert!(first.running);
        assert_eq!(first.metrics.as_ref().unwrap().coordinates.spacing, 130.);
        let next = effect.sample(
            &geometry(200.5, 3),
            &history.points,
            entrance_extent(),
            now,
            false,
        );
        assert!(next.running);
        assert!(std::rc::Rc::ptr_eq(
            first.metrics.as_ref().unwrap(),
            next.metrics.as_ref().unwrap()
        ));
        assert!(
            !effect
                .sample(
                    &geometry(201., 3),
                    &history.points,
                    entrance_extent(),
                    now,
                    false
                )
                .running
        );
        effect.sync(&history, &history);
        assert!(
            !effect
                .sample(
                    &geometry(200., 3),
                    &history.points,
                    entrance_extent(),
                    now,
                    false
                )
                .running
        );
    }

    #[test]
    fn daily_narrow_metrics_projection_matches_physical_content_contract() {
        for (len, intervals, width, spacing, content, max_start) in [
            (1, 1., 200., 260., 320., 120. / 260.),
            (3, 2., 200., 130., 320., 120. / 130.),
            (19, 9., 200., 260. / 9., 580., 380. / (260. / 9.)),
            (19, 9., 320., 260. / 9., 580., 9.),
            (19, 9., 640., 580. / 9., 1220., 9.),
        ] {
            let mut g = geometry(width, len);
            g.intervals = intervals;
            let first_x = if len == 1 { content / 2. } else { 30. };
            close(g.x(0.) - g.bounds.left(), first_x);
            if len > 1 {
                close(g.x(1.) - g.x(0.), spacing);
            }
            let grid = grid_bounds(&g, len);
            close(grid.right() - g.bounds.left(), content - 12.);
            g.start = max_start;
            close(
                g.x((len - 1) as f32) - g.bounds.left(),
                if len == 1 { 40. } else { width - 30. },
            );
        }
    }

    #[test]
    fn daily_grid_keeps_fixed_axis_and_scroll_content_endpoints() {
        for width in [59., 60., 61., 319., 320., 321., 640.] {
            let mut g = geometry(width, 28);
            g.intervals = 9.;
            for start in [0., 5.25, 18.] {
                g.start = start;
                let grid = grid_bounds(&g, 28);
                close(grid.left(), f32::from(g.x(0.)) - 5.);
                close(grid.right(), f32::from(g.x(27.)) + 18.);
                let fixed = axis_grid_bounds(Bounds::new(
                    point(g.bounds.left() - px(36.), g.bounds.top()),
                    size(px(36.), px(HEIGHT)),
                ));
                assert_eq!(fixed.left(), g.bounds.left() - px(11.));
                assert_eq!(fixed.right(), g.bounds.left());
                assert_eq!(fixed.top(), grid.top());
                assert_eq!(fixed.size.height, px(148.));
            }
        }
        let g = geometry(320., 1);
        assert_eq!(grid_bounds(&g, 1).left(), g.bounds.left() + px(25.));
        assert_eq!(grid_bounds(&g, 1).right(), g.bounds.right() - px(12.));
    }

    #[test]
    fn daily_date_labels_share_real_point_centers_and_svg_baseline() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let today = LocalCalendarDay::new(2026, 11, 24);
        let rows: Vec<_> = (1..=28)
            .map(|d| DailyTemperaturePoint {
                date: format!("2026-11-{d:02}"),
                max_temperature: if d == 8 { None } else { Some(-2.5) },
                min_temperature: Some(-5.),
                ..Default::default()
            })
            .collect();
        for width in [59., 60., 61., 319., 320., 321., 640.] {
            let mut g = geometry(width, rows.len());
            g.start = 5.25;
            g.intervals = 9.;
            let labels = date_labels(&g, &rows, 5, 16, today, p);
            assert_eq!(labels.len(), 12, "no every-other-date subsampling");
            for (offset, label) in labels.iter().enumerate() {
                let i = 5 + offset;
                assert_eq!(
                    label.text.as_ref(),
                    multi_day_date_label(Some(&rows[i].date), today)
                );
                assert_eq!(label.origin.x + g.bounds.left(), paint_x(&g, i));
                assert_eq!(label.origin.y, px(137.));
                assert_eq!(label.font_size, px(8.));
                assert_eq!(label.color, p.muted);
                assert_eq!(label.align, TextAlign::Center);
                let at = label_origin(label, px(24.), px(6.), px(2.));
                assert_eq!(at.x + px(12.), label.origin.x);
                assert_eq!(at.y + px(6.), px(137.));
            }
            let markers = paths(&rows, 5, 16, |i, v| project(&g, i, v), p);
            assert!(!markers.is_empty());
        }
        let g = geometry(320., 1);
        let relative_dates = date_labels(&g, &rows, 22, 27, today, p);
        assert_eq!(
            relative_dates
                .iter()
                .map(|l| l.text.as_ref())
                .collect::<Vec<_>>(),
            ["昨天", "今天", "明天", "星期四", "星期五", "星期六"]
        );
        let band = annotation_bounds(g.bounds);
        assert_eq!(band.top(), g.bounds.top() + px(8.));
        assert_eq!(band.bottom(), g.bounds.top() + px(116.));
        assert!(band.bottom() < g.bounds.top() + px(137.));
        let labels = date_labels(&g, &rows[..1], 0, 1, today, p);
        assert_eq!(labels.len(), 1);
        assert_eq!(labels[0].origin.x, px(160.));
        assert!(date_labels(&g, &[], 0, 1, today, p).is_empty());
        let empty = [row(None, None)];
        assert!(
            Extent::from_values(
                empty
                    .iter()
                    .flat_map(|r| [r.max_temperature, r.min_temperature])
                    .flatten()
            )
            .is_none()
        );
        assert!(paths(&empty, 0, 0, |i, v| project(&g, i, v), p).is_empty());
    }

    #[test]
    fn daily_projection_labels_and_pointer_hits_preserve_resize_anchors() {
        use crate::chart_model::{History, Viewport};
        use crate::chart_view::pointer_selection_rows;
        use std::sync::Arc;

        let p = Palette::new(false, WeatherAtmosphere::Rain);
        let rows: Vec<_> = (1..=28)
            .map(|d| DailyTemperaturePoint {
                date: format!("2026-11-{d:02}"),
                max_temperature: Some(-2.5),
                min_temperature: Some(-5.),
                ..Default::default()
            })
            .collect();
        let mut history = History::default();
        history.points = Arc::new(rows);
        let mut viewport = Viewport {
            intervals: 9.,
            ..Default::default()
        };
        viewport.set(&history.points, 5.25, 320.);
        let anchor = viewport.clone();
        let extent = Extent {
            min: -5.,
            max: -2.5,
        };
        for width in [319., 320., 321., 640.] {
            let g = PlotGeometry {
                bounds: Bounds::new(point(px(46.), px(20.)), size(px(width), px(HEIGHT))),
                start: viewport.start(&history.points),
                intervals: viewport.intervals,
                len: history.points.len(),
            };
            let labels = date_labels(&g, &history.points, 5, 16, None, p);
            for (offset, label) in labels.iter().enumerate() {
                let i = 5 + offset;
                for value in [-5., -2.5] {
                    let at = point(g.x(i as f32), g.bounds.top() + y(extent, value));
                    assert_eq!(label.origin.x + g.bounds.left(), paint_x(&g, i));
                    if g.bounds.contains(&at) {
                        let selected = pointer_selection_rows(
                            at,
                            g.bounds,
                            true,
                            &viewport,
                            &history.points,
                            0,
                        );
                        assert_eq!(selected.as_deref(), Some(history.points[i].date.as_str()));
                        assert_eq!(viewport, anchor);
                        assert!(history.pending.is_none());
                    }
                }
            }
        }
        // Constant/singleton markers use that same scale, not a centered fallback.
        let rows = [row(Some(5.), None)];
        let g = geometry(320., 1);
        let output = paths(
            &rows,
            0,
            0,
            |i, v| {
                point(
                    g.x(i as f32),
                    g.bounds.top() + y(Extent { min: 5., max: 5. }, v),
                )
            },
            p,
        );
        assert_eq!(output.len(), 2);
        close(output[0].0.bounds.top(), f32::from(g.bounds.top()) + 107.5);
        close(output[0].0.bounds.left(), f32::from(g.x(0.)) - 2.5);
    }

    #[test]
    fn daily_static_paths_use_round_non_scaling_lines_then_bordered_real_markers() {
        let rows = [row(Some(20.), Some(-5.)), row(Some(20.), Some(-5.))];
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            for width in [80., 320., 640.] {
                let g = geometry(width, rows.len());
                let output = paths(&rows, 0, 1, |i, v| project(&g, i, v), p);
                assert_eq!(output.len(), 10);
                for (series, value, color) in [(0, 20., p.warning), (1, -5., p.accent)] {
                    let (line, line_color) = &output[series];
                    let a = project(&g, 0, value);
                    let b = project(&g, 1, value);
                    assert_eq!(*line_color, color);
                    assert_eq!(line_color.a, 1.);
                    close(line.bounds.left(), f32::from(a.x) - 1.25);
                    close(line.bounds.right(), f32::from(b.x) + 1.25);
                    close(line.bounds.top(), f32::from(a.y) - 1.25);
                    close(line.bounds.bottom(), f32::from(a.y) + 1.25);
                    let expected_area =
                        f32::from(b.x - a.x) * 2.5 + std::f32::consts::PI * 1.25 * 1.25;
                    assert!((area(line) - expected_area).abs() < 0.6);
                    for index in 0..2 {
                        let center = project(&g, index, value);
                        let (fill, fill_color) = &output[2 + index * 4 + series * 2];
                        let (border, border_color) = &output[3 + index * 4 + series * 2];
                        assert_eq!(*fill_color, color);
                        assert_eq!(*border_color, p.solid);
                        assert_eq!(border_color.a, 1.);
                        close(fill.bounds.left(), f32::from(center.x) - 2.5);
                        close(fill.bounds.right(), f32::from(center.x) + 2.5);
                        close(fill.bounds.top(), f32::from(center.y) - 2.5);
                        close(fill.bounds.bottom(), f32::from(center.y) + 2.5);
                        close(border.bounds.left(), f32::from(center.x) - 3.);
                        close(border.bounds.right(), f32::from(center.x) + 3.);
                        assert!((area(fill) - std::f32::consts::PI * 6.25).abs() < 0.8);
                        assert!((area(border) - std::f32::consts::PI * (9. - 4.)).abs() < 0.8);
                    }
                }
            }
        }
    }

    #[test]
    fn daily_static_paths_keep_gaps_and_do_not_style_forecasts_differently() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let mut rows = [
            row(Some(20.), Some(-5.)),
            row(None, Some(-5.)),
            row(Some(20.), None),
            row(Some(25.), Some(-5.)),
            row(Some(20.), Some(-5.)),
        ];
        let g = geometry(320., rows.len());
        let output = paths(&rows, 0, 4, |i, v| project(&g, i, v), p);
        assert_eq!(output.len(), 19); // Three connected lines + eight real bordered markers.
        for (index, first, last, color) in [
            (0, 2, 4, p.warning),
            (1, 0, 1, p.accent),
            (2, 3, 4, p.accent),
        ] {
            assert_eq!(output[index].1, color);
            close(
                output[index].0.bounds.left(),
                f32::from(g.x(first as f32)) - 1.25,
            );
            close(
                output[index].0.bounds.right(),
                f32::from(g.x(last as f32)) + 1.25,
            );
        }
        for r in &mut rows[2..] {
            r.forecast = true;
        }
        let forecast = paths(&rows, 0, 4, |i, v| project(&g, i, v), p);
        assert_eq!(output.len(), forecast.len());
        for ((a, ac), (b, bc)) in output.iter().zip(&forecast) {
            assert_eq!(ac, bc);
            assert_eq!(a.bounds, b.bounds);
            assert_eq!(
                a.vertices.iter().map(|v| v.xy_position).collect::<Vec<_>>(),
                b.vertices.iter().map(|v| v.xy_position).collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn daily_static_paths_cover_singletons_empty_and_viewport_neighbors() {
        let p = Palette::new(true, WeatherAtmosphere::Unknown);
        let g = geometry(320., 1);
        assert!(paths(&[], 0, 1, |i, v| project(&g, i, v), p).is_empty());
        for (row, count) in [
            (row(Some(-5.), Some(-10.)), 4),
            (row(Some(-5.), None), 2),
            (row(None, None), 0),
        ] {
            let output = paths(&[row], 0, 1, |i, v| project(&g, i, v), p);
            assert_eq!(output.len(), count); // No phantom connecting path for an isolated point.
            for (index, (path, _)) in output.iter().enumerate() {
                close(
                    path.bounds.left(),
                    f32::from(g.x(0.)) - if index % 2 == 0 { 2.5 } else { 3. },
                );
            }
        }
        let rows = vec![row(Some(20.), Some(-5.)); 6];
        let mut g = geometry(320., rows.len());
        g.start = 2.25;
        g.intervals = 1.;
        let output = paths(&rows, 2, 3, |i, v| project(&g, i, v), p);
        assert_eq!(output.len(), 10); // Neighbor geometry retained, markers only in original range.
        close(output[0].0.bounds.left(), f32::from(g.x(1.)) - 1.25);
        close(output[0].0.bounds.right(), f32::from(g.x(3.)) + 1.25);
        close(output[2].0.bounds.left(), f32::from(g.x(2.)) - 2.5);
        close(output[6].0.bounds.right(), f32::from(g.x(3.)) + 2.5);
        assert_eq!(g.mask().bounds, g.bounds);
        assert!(paths(&rows, 9, 10, |i, v| project(&g, i, v), p).is_empty());
    }

    #[test]
    fn daily_static_paths_round_acute_joins_and_coincident_endpoints() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let rows = [
            row(Some(-10.), None),
            row(Some(30.), None),
            row(Some(-10.), None),
        ];
        let g = geometry(80., rows.len());
        let output = paths(&rows, 0, 2, |i, v| project(&g, i, v), p);
        assert_eq!(output.len(), 7);
        let tip = project(&g, 1, 30.);
        close(output[0].0.bounds.top(), f32::from(tip.y) - 1.25); // No protruding miter.
        assert!(
            output[0]
                .0
                .vertices
                .iter()
                .all(|v| v.xy_position.y >= tip.y - px(1.26))
        );
        let coincident = paths(&rows[..2], 0, 1, |_, _| tip, p);
        close(coincident[0].0.bounds.size.width, 2.5);
        close(coincident[0].0.bounds.size.height, 2.5);
        assert!((area(&coincident[0].0) - std::f32::consts::PI * 1.25 * 1.25).abs() < 0.6);
    }
}
