//! Recent-only adapter for Tauri 3e9ba8c: SVG coordinates are logical, not device pixels.
use gpui_kit::{
    base::plot::{Grid, PathCache, PlotLabel, ShapeKey, label::Text},
    prelude::*,
    *,
};
use weather_gui_core::presentation::{TemperaturePlotSample, temperature_history_tick_indices};

use crate::{
    chart_model::{Extent, Observation},
    legacy_style::{Palette, label},
};

pub(super) const HEIGHT: f32 = 112.;

/// One mounted recent plot; timing is sampled by its production prepaint.
#[derive(Default)]
pub(super) struct Effects {
    entrance: Option<std::time::Instant>,
    inspector: InspectorFade,
}
impl Effects {
    pub fn sample(&mut self, now: std::time::Instant, reduced: bool) -> Entrance {
        // animateChartPaths skips only when started under reduced motion; an
        // already-running Web Animation is not cancelled by a preference change.
        if self.entrance.is_none() && reduced {
            self.entrance = now.checked_sub(std::time::Duration::from_secs(1));
            return Entrance::finished();
        }
        let start = *self.entrance.get_or_insert(now);
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let ease = gpui_kit::base::animation::cubic_bezier(0.23, 1., 0.32, 1.);
        Entrance {
            progress: ease((elapsed / 0.380).min(1.)),
            area: ease((elapsed / 0.260).min(1.)),
            running: elapsed < 0.380,
        }
    }
}
#[derive(Clone, Copy)]
pub(super) struct Entrance {
    progress: f32,
    area: f32,
    pub running: bool,
}
impl Entrance {
    fn finished() -> Self {
        Self {
            progress: 1.,
            area: 1.,
            running: false,
        }
    }
}

/// SVG dash lengths are measured before the nonuniform viewBox transform.
fn revealed_line(line: &[Point<Pixels>], scale: f32, progress: f32) -> Vec<Point<Pixels>> {
    if progress >= 1. {
        return line.to_vec();
    }
    if progress <= 0. || scale <= 0. || line.len() < 2 {
        return Vec::new();
    }
    let distance = |a: Point<Pixels>, b: Point<Pixels>| {
        (f32::from(b.x - a.x) / scale).hypot(f32::from(b.y - a.y))
    };
    let total: f32 = line.windows(2).map(|p| distance(p[0], p[1])).sum();
    let mut remaining = total * progress;
    let mut result = vec![line[0]];
    for pair in line.windows(2) {
        let length = distance(pair[0], pair[1]);
        if length > remaining {
            result.push(pair[0] + (pair[1] - pair[0]) * (remaining / length));
            break;
        }
        result.push(pair[1]);
        remaining -= length;
    }
    result
}

// CSS transition reversal shortening, local to the SVG inspector opacity.
#[derive(Default)]
struct InspectorFade {
    started: Option<std::time::Instant>,
    from: f32,
    target: f32,
    reversing_start: f32,
    factor: f32,
    duration: f32,
    selected: Option<usize>,
}
impl InspectorFade {
    fn sample(
        &mut self,
        selected: Option<usize>,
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
        if let Some(i) = selected {
            self.selected = Some(i);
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
            self.duration = (if reduced { 0.00001 } else { 0.100 }) * self.factor;
            return (value, true);
        }
        (value, progress < 1.)
    }
}

#[derive(Clone, Copy, PartialEq)]
struct InspectorKey {
    scale_x: f32,
    scale: f32,
    y: f32,
    palette: Palette,
}
const INSPECTOR_OBJECT_FIT: ObjectFit = ObjectFit::Fill;
impl InspectorKey {
    fn width(self) -> f32 {
        2. * (7. * self.scale_x + 3.5)
    }
    fn image_bounds(self, anchor: Point<Pixels>, image_size: Size<DevicePixels>) -> Bounds<Pixels> {
        // resvg draws at `scale` into ceil-sized backing storage. Keep that
        // storage's extra right/bottom pixels as padding, not a second fit or
        // centering transform. The SVG center remains width()/2, not bitmap/2.
        Bounds::new(
            anchor - point(px(self.width() / 2.), px(0.)),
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
        let image = inspector_raster(key)?;
        self.release(release);
        self.image = Some((key, image.clone()));
        Ok(image)
    }
}
fn inspector_raster(key: InspectorKey) -> anyhow::Result<std::sync::Arc<RenderImage>> {
    let w = key.width();
    let pw = (w * key.scale).ceil() as u32;
    let ph = (HEIGHT * key.scale).ceil() as u32;
    anyhow::ensure!(
        pw > 0
            && ph > 0
            && pw <= 8192
            && ph <= 8192
            && u64::from(pw) * u64::from(ph) <= 1024 * 1024,
        "inspector exceeds pixel budget"
    );
    let color = |c: Hsla| {
        let c: Rgba = c.into();
        format!("rgb({}%,{}%,{}%)", c.r * 100., c.g * 100., c.b * 100.)
    };
    let x = w / 2.;
    let y = key.y;
    let p = key.palette;
    let svg = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="112"><path d="M{x} 12V82" fill="none" stroke="{}" stroke-opacity="{}" stroke-dasharray="3 3"/><ellipse cx="{x}" cy="{y}" rx="{}" ry="7" fill="{}" fill-opacity="{}" stroke="{}" stroke-opacity="{}" stroke-width="5"/><ellipse cx="{x}" cy="{y}" rx="{}" ry="3.5" fill="{}" fill-opacity="{}" stroke="white" stroke-width="1.5"/></svg>"#,
        color(p.accent),
        p.accent.a * 0.58,
        7. * key.scale_x,
        color(p.solid),
        p.solid.a * 0.95,
        color(p.accent),
        p.accent.a * 0.32,
        3.5 * key.scale_x,
        color(p.accent),
        p.accent.a
    );
    let tree = resvg::usvg::Tree::from_str(&svg, &resvg::usvg::Options::default())?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(pw, ph)
        .ok_or_else(|| anyhow::anyhow!("inspector allocation failed"))?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(key.scale, key.scale),
        &mut pixmap.as_mut(),
    );
    let mut data = pixmap.take();
    for pixel in data.as_chunks_mut::<4>().0 {
        if pixel[3] != 0 {
            for c in 0..3 {
                pixel[c] = (u32::from(pixel[c]) * 255 / u32::from(pixel[3])).min(255) as u8;
            }
        }
        pixel.swap(0, 2);
    }
    let image = image::RgbaImage::from_raw(pw, ph, data)
        .ok_or_else(|| anyhow::anyhow!("invalid inspector buffer"))?;
    Ok(std::sync::Arc::new(RenderImage::new(smallvec::smallvec![
        image::Frame::new(image)
    ])))
}
fn release_inspector(window: &mut Window, image: std::sync::Arc<RenderImage>) {
    if let Err(error) = window.drop_image(image) {
        eprintln!("recent inspector atlas release: {error}");
    }
}
pub(super) fn inspector(
    geometry: &Geometry,
    rows: &[Observation],
    selected: Option<usize>,
    effects: &mut Effects,
    palette: Palette,
    window: &mut Window,
    cx: &mut App,
) -> Option<AnyElement> {
    // Keyed state holds the resource for the lifetime of the mounted canvas,
    // including hidden/fading frames. Register release once, never each frame.
    let cache = window.use_keyed_state("recent-inspector-image", cx, |window, cx| {
        cx.on_release_in(window, |cache: &mut InspectorCache, window, _| {
            cache.release(|image| release_inspector(window, image))
        })
        .detach();
        InspectorCache::default()
    });
    let (opacity, running) =
        effects
            .inspector
            .sample(selected, cx.background_executor().now(), cx.reduce_motion());
    if running {
        window.request_animation_frame();
    }
    let i = effects.inspector.selected?;
    let temperature = rows.get(i)?.0.temperature?;
    let marker = geometry.serialized_point(i as f32, temperature);
    let key = InspectorKey {
        scale_x: f32::from(geometry.bounds.size.width) / 320.,
        scale: window.scale_factor(),
        y: f32::from(marker.y),
        palette,
    };
    let image = match cache.update(cx, |cache, _| {
        cache.get(key, |image| release_inspector(window, image))
    }) {
        Ok(image) => image,
        Err(error) => {
            eprintln!("recent inspector raster: {error}");
            return None;
        }
    };
    let image_bounds = key.image_bounds(
        geometry.bounds.origin + point(marker.x, px(0.)),
        image.size(0),
    );
    let mut element = img(image)
        .w(image_bounds.size.width)
        .h(image_bounds.size.height)
        .object_fit(INSPECTOR_OBJECT_FIT)
        .opacity(opacity)
        .into_any_element();
    element.layout_as_root(
        size(AvailableSpace::MaxContent, AvailableSpace::MaxContent),
        window,
        cx,
    );
    element.prepaint_at(image_bounds.origin, window, cx);
    Some(element)
}

pub(super) struct Geometry {
    pub bounds: Bounds<Pixels>,
    pub len: usize,
    pub extent: Extent,
}
impl Geometry {
    pub fn x(&self, index: f32) -> f32 {
        (28. + index / self.len.saturating_sub(1).max(1) as f32 * 291.)
            * f32::from(self.bounds.size.width)
            / 320.
    }
    pub fn y(&self, value: f64) -> f32 {
        if self.extent.min == self.extent.max {
            47.
        } else {
            82. - ((value - self.extent.min) / (self.extent.max - self.extent.min).max(1.)) as f32
                * 70.
        }
    }
    fn serialized_point(&self, index: f32, temperature: f64) -> Point<Pixels> {
        let user_x = 28. + index / self.len.saturating_sub(1).max(1) as f32 * 291.;
        point(
            px((user_x * 10.).round() / 10. * f32::from(self.bounds.size.width) / 320.),
            px((self.y(temperature) * 10.).round() / 10.),
        )
    }
    pub fn hit(&self, position: Point<Pixels>) -> Option<usize> {
        if self.len < 2 || self.bounds.size.width <= px(0.) || !self.bounds.contains(&position) {
            return None;
        }
        let user_x =
            f32::from(position.x - self.bounds.left()) * 320. / f32::from(self.bounds.size.width);
        Some(
            ((user_x - 28.) / 291. * (self.len - 1) as f32)
                .round()
                .clamp(0., (self.len - 1) as f32) as usize,
        )
    }
    fn plot_bounds(&self) -> Bounds<Pixels> {
        Bounds::new(
            self.bounds.origin + point(px(self.x(0.)), px(12.)),
            size(px(self.x((self.len - 1) as f32) - self.x(0.)), px(70.)),
        )
    }
}

pub(super) fn range_label(value: f64) -> String {
    crate::weather_view::value(Some(value), "°", 1)
}

pub(super) fn tooltip_origin(
    anchor: Point<Pixels>,
    chart: Bounds<Pixels>,
    tooltip: Size<Pixels>,
) -> Point<Pixels> {
    let half = (tooltip.width / 2.).min((chart.size.width / 2. - px(4.)).max(px(0.)));
    let left = anchor
        .x
        .max(chart.left() + half + px(4.))
        .min(chart.right() - half - px(4.));
    let above = anchor.y - tooltip.height - px(10.);
    point(
        left - tooltip.width / 2.,
        if above < chart.top() + px(2.) {
            anchor.y + px(10.)
        } else {
            above
        },
    )
}

pub(super) fn tooltip(
    time: String,
    temperature: f64,
    palette: Palette,
    width: Pixels,
) -> AnyElement {
    div()
        .id("history-chart-tooltip")
        .role(Role::Tooltip)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(8.))
        .min_w(px(92.))
        .max_w((width - px(8.)).max(px(0.)))
        .px(px(9.))
        .py(px(7.))
        .border_1()
        .border_color(palette.line_strong)
        .rounded(px(9.))
        .bg(palette.solid.opacity(0.97))
        .shadow(vec![palette.small_shadow()])
        .text_color(palette.text)
        .text_size(px(10.))
        .child(
            label(time, 10., 400.)
                .min_w_0()
                .truncate()
                .text_color(palette.muted),
        )
        .child(
            label(range_label(temperature), 11., 700.)
                .flex_shrink_0()
                .text_color(palette.accent),
        )
        .into_any_element()
}

pub(super) struct PaintInput<'a> {
    pub geometry: &'a Geometry,
    pub rows: &'a [Observation],
    pub samples: &'a [TemperaturePlotSample],
}

pub(super) fn paint(
    input: PaintInput<'_>,
    entrance: Entrance,
    palette: Palette,
    cache: &mut PathCache,
    window: &mut Window,
    cx: &mut App,
) {
    let PaintInput {
        geometry,
        rows,
        samples,
    } = input;
    let bounds = geometry.bounds;
    let plot = geometry.plot_bounds();
    Grid::new()
        .y([px(0.), px(70.)])
        .stroke(palette.muted.opacity(0.34))
        .dash_array(&[px(4.), px(4.)])
        .paint(&plot, window);
    let mut labels = vec![
        Text::new(
            range_label(geometry.extent.max),
            point(px(f32::from(bounds.size.width) * 24. / 320.), px(8.)),
            palette.muted,
        )
        .font_size(px(8.))
        .align(TextAlign::Right),
        Text::new(
            range_label(geometry.extent.min),
            point(px(f32::from(bounds.size.width) * 24. / 320.), px(78.)),
            palette.muted,
        )
        .font_size(px(8.))
        .align(TextAlign::Right),
    ];
    for i in temperature_history_tick_indices(rows.len() as f64) {
        let i = i as usize;
        let x = geometry.x(i as f32);
        Grid::new()
            .x([px(0.)])
            .stroke(palette.muted.opacity(0.54))
            .paint(
                &Bounds::new(bounds.origin + point(px(x), px(82.)), size(px(0.), px(5.))),
                window,
            );
        labels.push(
            Text::new(
                crate::weather_view::clock_time(rows[i].0.time.as_deref()),
                point(px(x), px(98.)),
                palette.muted,
            )
            .font_size(px(8.))
            .align(TextAlign::Center),
        );
    }
    PlotLabel::new(labels).paint(&bounds, window, cx);
    let line = projected_samples(geometry, samples);
    let mut area = PathBuilder::fill();
    area.move_to(bounds.origin + point(px(geometry.x(0.)), px(82.)));
    for p in &line {
        area.line_to(bounds.origin + *p);
    }
    area.line_to(bounds.origin + point(px(geometry.x((rows.len() - 1) as f32)), px(82.)));
    area.close();
    if let Ok(path) = area.build() {
        window.paint_path(path, palette.weather_accent.opacity(0.12 * entrance.area));
    }
    // Kit Line fixes joins/caps and applies stroke AFTER projection. The legacy
    // SVG scales its round 3-unit stroke with viewBox X; keep this tiny recent-only
    // path adapter and reuse Kit's cache/grid/labels instead of changing samples.
    let line = revealed_line(
        &line,
        f32::from(bounds.size.width) / 320.,
        entrance.progress,
    );
    let mut key = ShapeKey::new("recent-round-svg-stroke");
    key.f32(f32::from(bounds.size.width));
    for p in &line {
        key.point(*p);
    }
    if let Some(path) = cache.get(key.finish(), bounds.origin, || {
        round_line(&line, f32::from(bounds.size.width) / 320.)
    }) {
        window.paint_path(
            path,
            palette
                .weather_accent
                .opacity(0.45 + 0.55 * entrance.progress),
        );
    }
}

fn ellipse(path: &mut PathBuilder, center: Point<Pixels>, radii: Point<Pixels>) {
    path.move_to(center + point(radii.x, px(0.)));
    path.arc_to(radii, px(0.), false, true, center - point(radii.x, px(0.)));
    path.arc_to(radii, px(0.), false, true, center + point(radii.x, px(0.)));
    path.close();
}

fn projected_samples(geometry: &Geometry, samples: &[TemperaturePlotSample]) -> Vec<Point<Pixels>> {
    // Match toFixed(1) serialization BEFORE SVG viewBox scaling; inspector
    // markers use the same serialization, while tooltip anchors stay unrounded.
    samples
        .iter()
        .map(|sample| geometry.serialized_point(sample.position as f32, sample.temperature))
        .collect()
}

fn round_line(points: &[Point<Pixels>], scale: f32) -> Option<Path<Pixels>> {
    if scale <= 0. || points.len() < 2 {
        return None;
    }
    let points: Vec<_> = points.iter().map(|p| point(p.x / scale, p.y)).collect();
    let mut path = PathBuilder::fill().with_style(PathStyle::Fill(
        FillOptions::default().with_fill_rule(FillRule::NonZero),
    ));
    // Union of segment rectangles and radius-1.5 disks is a round SVG stroke.
    for pair in points.windows(2) {
        let dx = f32::from(pair[1].x - pair[0].x);
        let dy = f32::from(pair[1].y - pair[0].y);
        let length = dx.hypot(dy);
        if length == 0. {
            continue;
        }
        let normal = point(px(-dy / length * 1.5), px(dx / length * 1.5));
        path.move_to(pair[0] - normal);
        path.line_to(pair[1] - normal);
        path.line_to(pair[1] + normal);
        path.line_to(pair[0] + normal);
        path.close();
    }
    for p in points {
        ellipse(&mut path, p, point(px(1.5), px(1.5)));
    }
    path.transform(Transform::scale(scale, 1.));
    path.build().ok()
}

#[cfg(test)]
mod tests {
    use super::{Geometry, HEIGHT, projected_samples, range_label, round_line, tooltip_origin};
    use crate::chart_model::Extent;
    use gpui_kit::{Bounds, point, px, size};
    #[test]
    fn recent_entrance_uses_legacy_duration_easing_and_never_restarts_on_sample() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut effects = super::Effects::default();
        let first = effects.sample(now, false);
        assert_eq!((first.progress, first.area), (0., 0.));
        assert!(first.running);
        let middle = effects.sample(now + Duration::from_millis(130), false);
        assert!(middle.progress > 0.85 && middle.progress < 0.95);
        assert!(middle.area > middle.progress);
        let area_done = effects.sample(now + Duration::from_millis(260), false);
        assert_eq!(area_done.area, 1.);
        assert!(area_done.running);
        assert!(
            effects
                .sample(now + Duration::from_millis(379), false)
                .running
        );
        let done = effects.sample(now + Duration::from_millis(380), false);
        assert_eq!((done.progress, done.area, done.running), (1., 1., false));
        assert!(!effects.sample(now + Duration::from_secs(2), false).running);
        // A new data/station generation or remount gets a fresh Effects, not a
        // reset on every render/resize. This is the production keyed initializer.
        assert_eq!(super::Effects::default().sample(now, false).progress, 0.);
        let mut reduced = super::Effects::default();
        assert_eq!(reduced.sample(now, true).progress, 1.);
        assert!(
            !reduced
                .sample(now + Duration::from_millis(1), false)
                .running
        );
        let mut changing = super::Effects::default();
        changing.sample(now, false);
        assert!(
            changing
                .sample(now + Duration::from_millis(10), true)
                .running
        );
    }

    #[test]
    fn recent_reveal_uses_svg_arc_length_before_resize_projection() {
        let line = [
            point(px(0.), px(0.)),
            point(px(60.), px(40.)),
            point(px(120.), px(40.)),
        ];
        let partial = super::revealed_line(&line, 2., 0.5);
        assert_eq!(partial.last(), Some(&point(px(48.), px(32.))));
        let wider: Vec<_> = line.iter().map(|p| point(p.x * 2., p.y)).collect();
        let resized = super::revealed_line(&wider, 4., 0.5);
        assert_eq!(resized.last(), Some(&point(px(96.), px(32.))));
        assert!(super::revealed_line(&line, 2., 0.).is_empty());
        assert_eq!(super::revealed_line(&line, 2., 1.), line);
    }

    #[test]
    fn recent_inspector_css_ease_reverses_without_jumps_and_retains_fading_point() {
        use std::time::{Duration, Instant};
        let now = Instant::now();
        let mut fade = super::InspectorFade::default();
        assert_eq!(fade.sample(None, now, false), (0., false));
        assert_eq!(fade.sample(Some(1), now, false), (0., true));
        let halfway = fade
            .sample(Some(2), now + Duration::from_millis(50), false)
            .0;
        assert!((halfway - 0.8024).abs() < 0.0001); // CSS ease, not linear/ease-out-cubic.
        assert_eq!(fade.selected, Some(2));
        let reversed = fade.sample(None, now + Duration::from_millis(50), false);
        assert_eq!(reversed.0, halfway);
        assert!((fade.duration - halfway * 0.1).abs() < 0.00001);
        assert_eq!(fade.selected, Some(2)); // tooltip uses live selection, not this retained point.
        let reverse_again_time = now + Duration::from_millis(70);
        let before = fade.sample(None, reverse_again_time, false).0;
        assert_eq!(fade.sample(Some(0), reverse_again_time, false).0, before);
        assert_eq!(
            fade.sample(Some(0), now + Duration::from_secs(1), false),
            (1., false)
        );
        fade.sample(None, now + Duration::from_secs(1), false);
        assert_eq!(
            fade.sample(None, now + Duration::from_millis(1100), false),
            (0., false)
        );
        let mut reduced = super::InspectorFade::default();
        reduced.sample(Some(0), now, true);
        assert_eq!(reduced.duration, 0.00001); // CSS reduced motion uses 0.01ms, not 100ms.
        assert_eq!(
            reduced.sample(Some(0), now + Duration::from_micros(10), true),
            (1., false)
        );
    }

    #[test]
    fn recent_inspector_bitmap_display_preserves_serialized_marker_and_guide() {
        use crate::legacy_style::Palette;
        use weather_gui_core::presentation::WeatherAtmosphere;
        // Includes the review's 400/1 and 380/2 counterexamples, adjacent widths
        // straddling ceil boundaries, and fractional DPI with vertical padding.
        for (width, dpi) in [
            (400., 1.),
            (380., 2.),
            (411.42, 1.),
            (411.44, 1.),
            (388.57, 2.),
            (388.58, 2.),
            (380., 1.3),
        ] {
            let geometry = Geometry {
                bounds: Bounds::new(point(px(37.25), px(19.5)), size(px(width), px(HEIGHT))),
                len: 2,
                extent: Extent { min: 10., max: 30. },
            };
            for (index, temperature) in [(0, 30.), (1, 10.)] {
                let marker = geometry.serialized_point(index as f32, temperature);
                let key = super::InspectorKey {
                    scale_x: width / 320.,
                    scale: dpi,
                    y: f32::from(marker.y),
                    palette: Palette::new(false, WeatherAtmosphere::Unknown),
                };
                let image = super::inspector_raster(key).unwrap();
                let physical = image.size(0);
                let layout =
                    key.image_bounds(geometry.bounds.origin + point(marker.x, px(0.)), physical);
                // Use the production fit policy and the locked backend's actual
                // CPU get_bounds implementation, not a second fit algorithm.
                let displayed = super::INSPECTOR_OBJECT_FIT.get_bounds(layout, physical);
                let scale_x = f32::from(displayed.size.width) / u32::from(physical.width) as f32;
                let scale_y = f32::from(displayed.size.height) / u32::from(physical.height) as f32;
                let project = |x: f32, y: f32| {
                    displayed.origin + point(px(x * dpi * scale_x), px(y * dpi * scale_y))
                };
                for y in [key.y, 12., 82.] {
                    let actual = project(key.width() / 2., y);
                    let expected = geometry.bounds.origin + point(marker.x, px(y));
                    assert!(
                        f32::from(actual.x - expected.x).abs() < 0.00005
                            && f32::from(actual.y - expected.y).abs() < 0.00005,
                        "width={width}, dpi={dpi}, y={y}: actual={actual:?}, expected={expected:?}"
                    );
                }
                // Both axes preserve the logical non-scaling border widths.
                for border in [1., 1.5, 5.] {
                    assert!((border * dpi * scale_x - border).abs() < 0.00001);
                    assert!((border * dpi * scale_y - border).abs() < 0.00001);
                }
            }
        }
    }

    #[test]
    fn recent_inspector_cached_group_invalidates_and_releases_without_frame_rasters() {
        use crate::legacy_style::Palette;
        use std::sync::Arc;
        use weather_gui_core::presentation::WeatherAtmosphere;
        let mut key = super::InspectorKey {
            scale_x: 1.,
            scale: 1.,
            y: 12.,
            palette: Palette::new(false, WeatherAtmosphere::Unknown),
        };
        let mut cache = super::InspectorCache::default();
        let first = cache.get(key, |_| panic!("nothing to release")).unwrap();
        for _ in 0..10 {
            assert!(Arc::ptr_eq(
                &first,
                &cache
                    .get(key, |_| panic!("must reuse during fades"))
                    .unwrap()
            ));
        }
        let mut released = 0;
        for (scale_x, scale, y, dark) in [(2., 2., 82., true), (0.5, 1.5, 47., false)] {
            key = super::InspectorKey {
                scale_x,
                scale,
                y,
                palette: Palette::new(dark, WeatherAtmosphere::Unknown),
            };
            let image = cache.get(key, |_| released += 1).unwrap();
            assert_eq!(
                u32::from(image.size(0).height),
                (HEIGHT * scale).ceil() as u32
            );
            let (pixels, remainder) = image.as_bytes(0).unwrap().as_chunks::<4>();
            assert!(remainder.is_empty());
            assert!(pixels.iter().any(|p| p[3] > 0));
            // Transparent padding keeps ellipse/stroke edges inside the backing image.
            let bytes = image.as_bytes(0).unwrap();
            let width = u32::from(image.size(0).width) as usize;
            for row in bytes.chunks_exact(width * 4) {
                assert_eq!(row[3], 0);
                assert_eq!(row[(width - 1) * 4 + 3], 0);
            }
        }
        let valid = cache.image.as_ref().unwrap().1.clone();
        let bad = super::InspectorKey {
            scale: 10000.,
            ..key
        };
        assert!(
            cache
                .get(bad, |_| panic!("failed replacement must retain ownership"))
                .is_err()
        );
        assert!(Arc::ptr_eq(&valid, &cache.image.as_ref().unwrap().1));
        cache.release(|_| released += 1);
        cache.release(|_| panic!("release once"));
        assert_eq!(released, 3);
        assert!(cache.image.is_none());
        assert!(!Arc::ptr_eq(
            &valid,
            &cache.get(key, |_| panic!("fresh mount")).unwrap()
        ));
    }

    #[test]
    fn recent_labels_match_legacy_to_fixed_for_real_observations() {
        // Fixed old main.ts uses toFixed(1) for both range labels and tooltip.
        // Keep binary64 boundary cases: multiplying by ten before rounding is not equivalent.
        for (temperature, expected) in [
            (2.25, "2.3°"),
            (-2.25, "-2.3°"),
            (-0.0, "0.0°"),
            (-0.001, "-0.0°"),
            (2.55, "2.5°"),
            (-2.55, "-2.5°"),
            (f64::from_bits(2.25_f64.to_bits() - 1), "2.2°"),
            (f64::from_bits(2.25_f64.to_bits() + 1), "2.3°"),
        ] {
            // The review's minimum example [2.25, 3.0] enters the actual recent
            // model unchanged; no window or graphics test context is needed.
            let rows = [(temperature, "2026-11-23 09:00"), (3.0, "2026-11-23 10:00")].map(
                |(temperature, time)| weather_schema::PassedWeatherChart {
                    temperature: Some(temperature),
                    time: Some(time.into()),
                    ..Default::default()
                },
            );
            let (real, _) = crate::chart_model::recent(&rows);
            let actual = real[0].0.temperature.unwrap();
            assert_eq!(actual.to_bits(), temperature.to_bits());
            let extent =
                Extent::from_values(real.iter().filter_map(|row| row.0.temperature)).unwrap();
            assert_eq!(range_label(actual), expected, "tooltip {temperature:?}");
            assert_eq!(
                range_label(extent.min),
                expected,
                "minimum axis {temperature:?}"
            );
            assert_eq!(range_label(extent.max), "3.0°");
        }
    }
    #[test]
    fn recent_projection_and_hits_share_svg_coordinates_after_resize() {
        for width in [240., 320., 640., 1000.] {
            let geometry = Geometry {
                bounds: Bounds::new(point(px(36.), px(20.)), size(px(width), px(HEIGHT))),
                len: 18,
                extent: Extent { min: -4., max: 8. },
            };
            assert!((geometry.x(0.) - width * 28. / 320.).abs() < 0.001);
            assert!((geometry.x(17.) - width * 319. / 320.).abs() < 0.001);
            assert_eq!(geometry.y(-4.), 82.);
            assert_eq!(geometry.y(8.), 12.);
            for i in 0..18 {
                assert_eq!(
                    geometry.hit(geometry.bounds.origin + point(px(geometry.x(i as f32)), px(47.))),
                    Some(i)
                );
            }
            assert_eq!(geometry.hit(point(px(0.), px(30.))), None);
        }
    }
    #[test]
    fn recent_empty_singleton_and_unlaid_out_bounds_cannot_be_inspected() {
        for (len, width) in [(0, 320.), (1, 320.), (2, 0.)] {
            let geometry = Geometry {
                bounds: Bounds::new(point(px(0.), px(0.)), size(px(width), px(HEIGHT))),
                len,
                extent: Extent::default(),
            };
            assert_eq!(geometry.hit(point(px(0.), px(40.))), None);
        }
    }
    #[test]
    fn recent_constant_and_subdegree_ranges_keep_legacy_projection() {
        let mut g = Geometry {
            bounds: Bounds::default(),
            len: 2,
            extent: Extent { min: -2., max: -2. },
        };
        assert_eq!(g.y(-2.), 47.);
        assert_eq!(range_label(-2.), "-2.0°");
        g.extent.max = -1.5;
        assert_eq!(g.y(-1.5), 47.);
        assert_eq!(g.y(-2.), 82.);
        assert_eq!(range_label(-1.5), "-1.5°");
    }
    #[test]
    fn recent_real_rows_drive_tooltip_hits_not_interpolated_samples() {
        let rows = [
            (-4., "2026-11-23 09:00"),
            (3., "2026-11-23 10:00"),
            (-1., "2026-11-23 11:00"),
        ]
        .map(|(temperature, time)| weather_schema::PassedWeatherChart {
            temperature: Some(temperature),
            time: Some(time.into()),
            ..Default::default()
        });
        let (real, samples) = crate::chart_model::recent(&rows);
        let history = crate::chart_model::History::default();
        let viewport = crate::chart_model::Viewport::default();
        for width in [240., 640.] {
            let g = Geometry {
                bounds: Bounds::new(point(px(40.), px(30.)), size(px(width), px(HEIGHT))),
                len: real.len(),
                extent: Extent { min: -4., max: 3. },
            };
            let projected = projected_samples(&g, &samples);
            assert!(projected.len() > real.len());
            for (sample, p) in samples.iter().zip(&projected) {
                let selected = super::super::pointer_selection(
                    g.bounds.origin + *p,
                    g.bounds,
                    false,
                    &viewport,
                    &history,
                    real.len(),
                )
                .unwrap()
                .parse::<usize>()
                .unwrap();
                assert!(selected < real.len());
                if !sample.virtual_point {
                    assert_eq!(real[selected].0.temperature, Some(sample.temperature));
                }
            }
            assert_eq!(
                crate::weather_view::clock_time(real[0].0.time.as_deref()),
                "09:00"
            );
            assert_eq!(crate::weather_view::clock_time(Some("9:02")), "09:02");
            assert_eq!(crate::weather_view::clock_time(Some("bad")), "—");
        }
        assert_eq!(viewport, crate::chart_model::Viewport::default());
        assert!(history.pending.is_none());
    }
    #[test]
    fn recent_round_stroke_scales_viewbox_width_without_scaling_layout_height() {
        for scale in [0.75, 1., 2.] {
            let points = [
                point(px(28. * scale), px(47.)),
                point(px(319. * scale), px(47.)),
            ];
            let path = round_line(&points, scale).unwrap();
            assert!((f32::from(path.bounds.left()) - 26.5 * scale).abs() < 0.1);
            assert!((f32::from(path.bounds.right()) - 320.5 * scale).abs() < 0.1);
            assert!((f32::from(path.bounds.top()) - 45.5).abs() < 0.1);
            assert!((f32::from(path.bounds.bottom()) - 48.5).abs() < 0.1);
            // A horizontal round 3-unit stroke has area 291*3 + pi*1.5²;
            // an even-odd fill would wrongly punch holes at every disk overlap.
            let (triangles, remainder) = path.vertices.as_chunks::<3>();
            assert!(remainder.is_empty());
            let area: f32 = triangles
                .iter()
                .map(|t| {
                    let a = t[0].xy_position;
                    let b = t[1].xy_position;
                    let c = t[2].xy_position;
                    (f32::from(b.x - a.x) * f32::from(c.y - a.y)
                        - f32::from(b.y - a.y) * f32::from(c.x - a.x))
                    .abs()
                        / 2.
                })
                .sum();
            assert!(
                (area / scale - (291. * 3. + std::f32::consts::PI * 2.25)).abs() < 0.8,
                "{area}"
            );
        }
    }
    #[test]
    fn recent_tooltip_clamps_edges_and_flips_below_high_points() {
        let chart = Bounds::new(point(px(20.), px(40.)), size(px(320.), px(112.)));
        let tooltip = size(px(120.), px(30.));
        assert_eq!(
            tooltip_origin(point(px(48.), px(52.)), chart, tooltip),
            point(px(24.), px(62.))
        );
        assert_eq!(
            tooltip_origin(point(px(339.), px(122.)), chart, tooltip),
            point(px(216.), px(82.))
        );
    }
}
