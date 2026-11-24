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

pub(super) fn paint(
    geometry: &Geometry,
    rows: &[Observation],
    samples: &[TemperaturePlotSample],
    selected: Option<usize>,
    palette: Palette,
    cache: &mut PathCache,
    window: &mut Window,
    cx: &mut App,
) {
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
        window.paint_path(path, palette.weather_accent.opacity(0.12));
    }
    // Kit Line fixes joins/caps and applies stroke AFTER projection. The legacy
    // SVG scales its round 3-unit stroke with viewBox X; keep this tiny recent-only
    // path adapter and reuse Kit's cache/grid/labels instead of changing samples.
    let mut key = ShapeKey::new("recent-round-svg-stroke");
    key.f32(f32::from(bounds.size.width));
    for p in &line {
        key.point(*p);
    }
    if let Some(path) = cache.get(key.finish(), bounds.origin, || {
        round_line(&line, f32::from(bounds.size.width) / 320.)
    }) {
        window.paint_path(path, palette.weather_accent);
    }
    // The old recent chart has no persistent dots; only the inspected real observation.
    if let Some(i) = selected.filter(|i| *i < rows.len()) {
        if let Some(value) = rows[i].0.temperature {
            let marker = geometry.serialized_point(i as f32, value);
            let x = f32::from(marker.x);
            Grid::new()
                .x([px(x) - (plot.left() - bounds.left())])
                .stroke(palette.accent.opacity(0.58))
                .dash_array(&[px(3.), px(3.)])
                .paint(&plot, window);
            let center = bounds.origin + marker;
            // SVG circles stretch in X, while vector-effect keeps border widths logical.
            let scale = f32::from(bounds.size.width) / 320.;
            for (radius, border, fill_color, border_color) in [
                (
                    7.,
                    5.,
                    palette.solid.opacity(0.95),
                    palette.accent.opacity(0.32),
                ),
                (3.5, 1.5, palette.accent, rgb(0xffffff).into()),
            ] {
                let radii = point(px(radius * scale), px(radius));
                let mut fill = PathBuilder::fill();
                ellipse(&mut fill, center, radii);
                if let Ok(path) = fill.build() {
                    window.paint_path(path, fill_color);
                }
                let mut stroke = PathBuilder::stroke(px(border));
                ellipse(&mut stroke, center, radii);
                if let Ok(path) = stroke.build() {
                    window.paint_path(path, border_color);
                }
            }
        }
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
            let area: f32 = path
                .vertices
                .chunks_exact(3)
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
