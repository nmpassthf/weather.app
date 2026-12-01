//! Pure GPU vector rendering for the recent temperature observation curve,
//! with Savitzky-Golay smoothing, entrance reveal, and interactive scrub callout.
use gpui_kit::{
    base::plot::{Grid, PathCache, PlotLabel, ShapeKey, label::Text},
    prelude::*,
    *,
};
use std::time::{Duration, Instant};
use weather_gui_core::presentation::{TemperaturePlotSample, temperature_history_tick_indices};

use crate::{
    chart_model::{Extent, Observation},
    style::{Palette, label, tabular},
};

pub(super) const HEIGHT: f32 = 136.;
const LEFT_PAD: f32 = 40.;
const RIGHT_PAD: f32 = 12.;
const TOP_PAD: f32 = 14.;
const PLOT_H: f32 = 90.;
const BOTTOM_Y: f32 = TOP_PAD + PLOT_H;

#[derive(Default)]
pub(super) struct Effects {
    entrance: Option<Instant>,
    pub(super) inspector: InspectorFade,
}

impl Effects {
    pub fn sample(&mut self, now: Instant, reduced: bool) -> Entrance {
        if self.entrance.is_none() && reduced {
            self.entrance = now.checked_sub(Duration::from_secs(1));
            return Entrance::finished();
        }
        let start = *self.entrance.get_or_insert(now);
        let elapsed = now.saturating_duration_since(start).as_secs_f32();
        let ease = gpui_kit::base::animation::cubic_bezier(0.23, 1., 0.32, 1.);
        Entrance {
            progress: ease((elapsed / 0.360).min(1.)),
            area: ease((elapsed / 0.260).min(1.)),
            running: elapsed < 0.360,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Entrance {
    pub progress: f32,
    pub area: f32,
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

#[derive(Default)]
pub(super) struct InspectorFade {
    started: Option<Instant>,
    from: f32,
    target: f32,
    reversing_start: f32,
    factor: f32,
    duration: f32,
    pub(super) selected: Option<usize>,
}

impl InspectorFade {
    pub fn sample(&mut self, selected: Option<usize>, now: Instant, reduced: bool) -> (f32, bool) {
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
            self.duration = (if reduced { 0.0001 } else { 0.120 }) * self.factor;
            return (value, true);
        }
        (value, progress < 1.)
    }
}

pub(super) struct Geometry {
    pub bounds: Bounds<Pixels>,
    pub len: usize,
    pub extent: Extent,
}

impl Geometry {
    fn usable_width(&self) -> f32 {
        (f32::from(self.bounds.size.width) - LEFT_PAD - RIGHT_PAD).max(24.)
    }

    pub fn x(&self, index: f32) -> f32 {
        LEFT_PAD + index / self.len.saturating_sub(1).max(1) as f32 * self.usable_width()
    }

    pub fn y(&self, value: f64) -> f32 {
        if (self.extent.max - self.extent.min).abs() < 1e-6 {
            TOP_PAD + PLOT_H * 0.5
        } else {
            BOTTOM_Y
                - ((value - self.extent.min) / (self.extent.max - self.extent.min).max(1.0)) as f32
                    * PLOT_H
        }
    }

    pub fn hit(&self, position: Point<Pixels>) -> Option<usize> {
        if self.len < 2 || self.bounds.size.width <= px(0.) || !self.bounds.contains(&position) {
            return None;
        }
        let local_x = f32::from(position.x - self.bounds.left());
        let frac = ((local_x - LEFT_PAD) / self.usable_width()).clamp(0., 1.);
        Some((frac * (self.len - 1) as f32).round() as usize)
    }

    fn plot_bounds(&self) -> Bounds<Pixels> {
        Bounds::new(
            self.bounds.origin + point(px(LEFT_PAD), px(TOP_PAD)),
            size(px(self.usable_width()), px(PLOT_H)),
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
        .gap(px(10.))
        .min_w(px(104.))
        .max_w((width - px(8.)).max(px(0.)))
        .px(px(10.))
        .py(px(6.))
        .border_1()
        .border_color(palette.border_strong)
        .rounded(px(9.))
        .bg(palette.card_elevated)
        .shadow(vec![palette.popover_shadow()])
        .text_color(palette.text)
        .child(
            label(time, 11., 450.)
                .min_w_0()
                .truncate()
                .text_color(palette.muted),
        )
        .child(
            tabular(range_label(temperature), 12.5, 650.)
                .flex_shrink_0()
                .text_color(palette.accent),
        )
        .into_any_element()
}

fn revealed_line(line: &[Point<Pixels>], progress: f32) -> Vec<Point<Pixels>> {
    if progress >= 1. {
        return line.to_vec();
    }
    if progress <= 0. || line.len() < 2 {
        return Vec::new();
    }
    let distance =
        |a: Point<Pixels>, b: Point<Pixels>| f32::from(b.x - a.x).hypot(f32::from(b.y - a.y));
    let total: f32 = line.windows(2).map(|p| distance(p[0], p[1])).sum();
    let mut remaining = total * progress;
    let mut result = vec![line[0]];
    for pair in line.windows(2) {
        let length = distance(pair[0], pair[1]);
        if length > remaining && length > 0. {
            result.push(pair[0] + (pair[1] - pair[0]) * (remaining / length));
            break;
        }
        result.push(pair[1]);
        remaining -= length;
    }
    result
}

fn circle_path(center: Point<Pixels>, radius: f32, stroke: Option<f32>) -> Option<Path<Pixels>> {
    let mut b = match stroke {
        Some(w) => PathBuilder::stroke(px(w)),
        None => PathBuilder::fill(),
    };
    let r = point(px(radius), px(radius));
    b.move_to(center + point(px(radius), px(0.)));
    b.arc_to(r, px(0.), false, true, center - point(px(radius), px(0.)));
    b.arc_to(r, px(0.), false, true, center + point(px(radius), px(0.)));
    b.close();
    b.build().ok()
}

pub(super) struct PaintInput<'a> {
    pub geometry: &'a Geometry,
    pub rows: &'a [Observation],
    pub samples: &'a [TemperaturePlotSample],
    pub inspector: Option<(usize, f32)>,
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
        inspector,
    } = input;

    let bounds = geometry.bounds;
    let plot = geometry.plot_bounds();

    // Subtle horizontal reference grid
    Grid::new()
        .y([px(0.), px(PLOT_H * 0.5), px(PLOT_H)])
        .stroke(palette.border)
        .dash_array(&[px(3.), px(3.)])
        .paint(&plot, window);

    let mid = (geometry.extent.min + geometry.extent.max) * 0.5;
    let mut labels = vec![
        Text::new(
            crate::weather_view::value(Some(geometry.extent.max), "°", 0),
            point(px(LEFT_PAD - 8.), px(TOP_PAD - 4.)),
            palette.muted,
        )
        .font_size(px(10.5))
        .align(TextAlign::Right),
        Text::new(
            crate::weather_view::value(Some(mid), "°", 0),
            point(px(LEFT_PAD - 8.), px(TOP_PAD + PLOT_H * 0.5 - 4.)),
            palette.muted.opacity(0.75),
        )
        .font_size(px(10.))
        .align(TextAlign::Right),
        Text::new(
            crate::weather_view::value(Some(geometry.extent.min), "°", 0),
            point(px(LEFT_PAD - 8.), px(BOTTOM_Y - 4.)),
            palette.muted,
        )
        .font_size(px(10.5))
        .align(TextAlign::Right),
    ];

    for i in temperature_history_tick_indices(rows.len() as f64) {
        let i = i as usize;
        if i >= rows.len() {
            continue;
        }
        let x = geometry.x(i as f32);
        labels.push(
            Text::new(
                crate::weather_view::clock_time(rows[i].0.time.as_deref()),
                point(px(x), px(BOTTOM_Y + 12.)),
                palette.muted,
            )
            .font_size(px(10.))
            .align(TextAlign::Center),
        );
    }
    PlotLabel::new(labels).paint(&bounds, window, cx);

    let line: Vec<Point<Pixels>> = samples
        .iter()
        .map(|s| {
            point(
                px(geometry.x(s.position as f32)),
                px(geometry.y(s.temperature)),
            )
        })
        .collect();

    if line.len() >= 2 {
        // Tinted area fill under the smoothed curve
        let mut area = PathBuilder::fill();
        area.move_to(bounds.origin + point(line[0].x, px(BOTTOM_Y)));
        for p in &line {
            area.line_to(bounds.origin + *p);
        }
        if let Some(last) = line.last() {
            area.line_to(bounds.origin + point(last.x, px(BOTTOM_Y)));
        }
        area.close();
        if let Ok(path) = area.build() {
            window.paint_path(path, palette.accent.opacity(0.11 * entrance.area));
        }

        let revealed = revealed_line(&line, entrance.progress);
        if revealed.len() >= 2 {
            let mut key = ShapeKey::new("recent-curve-stroke");
            key.f32(f32::from(bounds.size.width));
            for p in &revealed {
                key.point(*p);
            }
            if let Some(path) = cache.get(key.finish(), bounds.origin, || {
                let mut stroke = PathBuilder::stroke(px(2.2));
                stroke.move_to(revealed[0]);
                for p in &revealed[1..] {
                    stroke.line_to(*p);
                }
                stroke.build().ok()
            }) {
                window.paint_path(
                    path,
                    palette.accent.opacity(0.45 + 0.55 * entrance.progress),
                );
            }
        }
    }

    // Pure GPU-painted interactive crosshair & marker halo
    if let Some((idx, opacity)) = inspector.filter(|(_, a)| *a > 0.01)
        && let Some(temp) = rows.get(idx).and_then(|r| r.0.temperature)
    {
        let center = bounds.origin + point(px(geometry.x(idx as f32)), px(geometry.y(temp)));
        let mut guide = PathBuilder::stroke(px(1.));
        guide.move_to(point(center.x, bounds.top() + px(TOP_PAD)));
        guide.line_to(point(center.x, bounds.top() + px(BOTTOM_Y)));
        if let Ok(path) = guide.build() {
            window.paint_path(path, palette.accent.opacity(0.38 * opacity));
        }
        if let Some(halo) = circle_path(center, 7.5, None) {
            window.paint_path(halo, palette.accent.opacity(0.20 * opacity));
        }
        if let Some(ring) = circle_path(center, 4.2, None) {
            window.paint_path(ring, palette.card_elevated.opacity(opacity));
        }
        if let Some(dot) = circle_path(center, 3.0, None) {
            window.paint_path(dot, palette.accent.opacity(opacity));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Effects, Geometry, HEIGHT, LEFT_PAD, RIGHT_PAD, tooltip_origin};
    use crate::chart_model::Extent;
    use gpui_kit::{Bounds, point, px, size};
    use std::time::{Duration, Instant};

    #[test]
    fn recent_entrance_eases_smoothly_and_respects_reduced_motion() {
        let now = Instant::now();
        let mut effects = Effects::default();
        let first = effects.sample(now, false);
        assert_eq!((first.progress, first.area), (0., 0.));
        assert!(first.running);

        let mid = effects.sample(now + Duration::from_millis(180), false);
        assert!(mid.progress > 0.7 && mid.progress <= 1.0);

        let done = effects.sample(now + Duration::from_millis(380), false);
        assert_eq!((done.progress, done.area, done.running), (1., 1., false));

        let mut reduced = Effects::default();
        assert_eq!(reduced.sample(now, true).progress, 1.);
    }

    #[test]
    fn geometry_hit_testing_and_tooltip_clamping_stay_inside_bounds() {
        let chart = Bounds::new(point(px(10.), px(20.)), size(px(360.), px(HEIGHT)));
        let g = Geometry {
            bounds: chart,
            len: 10,
            extent: Extent { min: 10., max: 20. },
        };
        assert_eq!(g.hit(point(px(10. + LEFT_PAD), px(50.))), Some(0));
        assert_eq!(g.hit(point(px(370. - RIGHT_PAD), px(50.))), Some(9));
        assert_eq!(g.hit(point(px(0.), px(50.))), None);

        let tip = tooltip_origin(point(px(12.), px(24.)), chart, size(px(110.), px(28.)));
        assert!(tip.x >= chart.left() && tip.x + px(110.) <= chart.right());
    }
}
