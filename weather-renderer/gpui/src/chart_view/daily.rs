//! Daily-only static SVG stroke/markers from Tauri 3e9ba8c; projection stays with the caller.
use gpui_kit::{
    FillOptions, FillRule, Hsla, Path, PathBuilder, PathStyle, Pixels, Point, point, px,
};
use weather_schema::DailyTemperaturePoint;

use crate::legacy_style::Palette;

/// The painter consumes these paths in SVG order: both lines, then real markers.
/// Forecast is deliberately not a style input: the old SVG uses identical classes.
pub(super) fn paths(
    points: &[DailyTemperaturePoint],
    first: usize,
    last: usize,
    project: impl Fn(usize, f64) -> Point<Pixels>,
    palette: Palette,
) -> Vec<(Path<Pixels>, Hsla)> {
    let mut paths = Vec::new();
    let range_start = first.saturating_sub(1).min(points.len());
    let range_end = (last + 1).min(points.len());
    let visible = &points[range_start..range_end];
    for (high, color) in super::daily_series_colors(palette) {
        let mut segment = Vec::new();
        for (offset, p) in visible.iter().enumerate() {
            if let Some(value) = if high {
                p.max_temperature
            } else {
                p.min_temperature
            } {
                segment.push(project(range_start + offset, value));
            } else {
                if let Some(path) = round_line(&segment) {
                    paths.push((path, color));
                }
                segment.clear();
            }
        }
        if let Some(path) = round_line(&segment) {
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

fn round_line(points: &[Point<Pixels>]) -> Option<Path<Pixels>> {
    if points.len() < 2 {
        return None;
    }
    // As in the recent adapter, nonzero union of segment rectangles and disks
    // supplies round joins/caps without new dependencies. Here the 2.5px stroke
    // is built AFTER projection, matching daily SVG non-scaling-stroke.
    let mut path = PathBuilder::fill().with_style(PathStyle::Fill(
        FillOptions::default().with_fill_rule(FillRule::NonZero),
    ));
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
        circle(&mut path, p, 1.25);
    }
    path.build().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::chart_view::PlotGeometry;
    use gpui_kit::{Bounds, size};
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    fn row(high: Option<f64>, low: Option<f64>) -> DailyTemperaturePoint {
        DailyTemperaturePoint {
            max_temperature: high,
            min_temperature: low,
            ..Default::default()
        }
    }

    fn geometry(width: f32, len: usize) -> PlotGeometry {
        PlotGeometry {
            bounds: Bounds::new(point(px(10.), px(20.)), size(px(width), px(180.))),
            start: 0.,
            intervals: len.saturating_sub(1).max(1) as f32,
            singleton: len == 1,
        }
    }

    fn project(g: &PlotGeometry, i: usize, value: f64) -> Point<Pixels> {
        // Same existing production projection, with a fixed [-10, 30] extent.
        point(
            g.x(i as f32),
            g.bounds.top() + px(16. + ((30. - value) / 40.) as f32 * 134.),
        )
    }

    fn close(actual: Pixels, expected: f32) {
        assert!(
            (f32::from(actual) - expected).abs() < 0.12,
            "{actual:?} != {expected}"
        );
    }

    fn area(path: &Path<Pixels>) -> f32 {
        path.vertices
            .chunks_exact(3)
            .map(|t| {
                let [a, b, c] = [t[0].xy_position, t[1].xy_position, t[2].xy_position];
                (f32::from(b.x - a.x) * f32::from(c.y - a.y)
                    - f32::from(b.y - a.y) * f32::from(c.x - a.x))
                .abs()
                    / 2.
            })
            .sum()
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
