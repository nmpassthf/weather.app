//! Vertical station page-turn choreography: simultaneous outgoing ghost exit + incoming slide,
//! paired with velocity-driven vertical directional blur bands and feathered speed lines.
use crate::style::{Layout, Palette, display_temp, heading_lg, label, mix, tabular};
use gpui_kit::{prelude::*, *};
use std::f32::consts::PI;
use std::time::Instant;
use weather_gui_core::AnimationSpeed;
use weather_schema::WeatherSnapshot;

#[derive(Clone, Debug)]
pub(crate) struct OutgoingStationGhost {
    pub name: String,
    pub temperature: String,
    pub condition: String,
    pub high_low: String,
}

impl OutgoingStationGhost {
    pub fn capture(station: Option<&str>, snapshot: Option<&WeatherSnapshot>) -> Option<Self> {
        let name = snapshot
            .and_then(|s| s.station.as_ref())
            .map(|s| s.name.as_str())
            .or(station)?
            .to_owned();
        let real = snapshot.and_then(|s| s.real.as_ref());
        let temperature = crate::weather_view::value(real.and_then(|r| r.temperature), "°", 1);
        let condition = crate::weather_view::description(snapshot)
            .unwrap_or("—")
            .to_owned();
        let high_low = crate::weather_view::high_low(snapshot);
        Some(Self {
            name,
            temperature,
            condition,
            high_low,
        })
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PageTurn {
    pub target_station: String,
    pub direction: f32,
    pub started: Instant,
    pub outgoing: Option<OutgoingStationGhost>,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct PageTurnFrame {
    pub incoming_offset_y: f32,
    pub incoming_opacity: f32,
    pub outgoing_offset_y: f32,
    pub outgoing_opacity: f32,
    pub velocity: f32,
    pub progress: f32,
    pub running: bool,
}

impl PageTurnFrame {
    pub const fn settled() -> Self {
        Self {
            incoming_offset_y: 0.0,
            incoming_opacity: 1.0,
            outgoing_offset_y: 0.0,
            outgoing_opacity: 0.0,
            velocity: 0.0,
            progress: 1.0,
            running: false,
        }
    }
}

impl PageTurn {
    pub fn sample(&self, now: Instant, speed: AnimationSpeed, reduced: bool) -> PageTurnFrame {
        if reduced || speed.is_disabled() {
            return PageTurnFrame::settled();
        }
        let duration = speed.scale_secs(0.30);
        if duration <= 0.0 {
            return PageTurnFrame::settled();
        }
        let u =
            (now.saturating_duration_since(self.started).as_secs_f32() / duration).clamp(0., 1.);
        if u >= 1.0 {
            return PageTurnFrame::settled();
        }
        let eased = gpui_kit::base::animation::cubic_bezier(0.16, 1.0, 0.30, 1.0)(u);
        let dir = if self.direction < 0.0 { -1.0 } else { 1.0 };

        // Outgoing page accelerates out in `-dir`; incoming page glides in from `+dir * 78px` -> `0px`.
        let incoming_offset_y = (1.0 - eased) * dir * 78.0;
        let incoming_opacity = (0.24 + 0.76 * eased).clamp(0.0, 1.0);
        let outgoing_offset_y = -dir * eased * 94.0;
        let outgoing_opacity = (1.0 - u * 1.85).clamp(0.0, 1.0) * 0.76;

        // Smooth physical velocity envelope: peaks early (~u=0.18) during fast swipe, decays to 0.
        let bell = (u * PI).sin().clamp(0.0, 1.0);
        let velocity = (bell * (1.0 - u * 0.68) * 1.25).clamp(0.0, 1.0);

        PageTurnFrame {
            incoming_offset_y,
            incoming_opacity,
            outgoing_offset_y,
            outgoing_opacity,
            velocity,
            progress: u,
            running: true,
        }
    }
}

/// Renders the departing station's Hero silhouette + frosted Bento ghost cards sliding out
/// vertically so the eye tracks a continuous vertical page flip instead of an abrupt cut.
pub(crate) fn render_outgoing_ghost(
    ghost: &OutgoingStationGhost,
    offset_y: f32,
    opacity: f32,
    velocity: f32,
    layout: Layout,
    p: Palette,
) -> Div {
    let blur_stretch = velocity * 14.0;
    div()
        .absolute()
        .top(px(offset_y))
        .left_0()
        .right_0()
        .opacity(opacity)
        .flex()
        .flex_col()
        .gap(px(16. + blur_stretch * 0.4))
        .child(
            div()
                .pt(px(8.))
                .pb(px(22.))
                .px(px(4.))
                .flex()
                .flex_col()
                .child(heading_lg(ghost.name.clone(), layout.location_size).text_color(p.text))
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .items_end()
                        .gap(px(18.))
                        .child(
                            display_temp(ghost.temperature.clone(), layout.temperature_size)
                                .text_color(p.text),
                        )
                        .child(
                            div()
                                .pb(px((layout.temperature_size * 0.13).round()))
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(label(ghost.condition.clone(), 20., 600.).text_color(p.text))
                                .child(
                                    tabular(ghost.high_low.clone(), 14.5, 500.)
                                        .text_color(p.text_secondary),
                                ),
                        ),
                ),
        )
        .child(
            div()
                .h(px(156. + blur_stretch))
                .rounded(px(16.))
                .bg(p.card.opacity(p.card.a * 0.65))
                .border_1()
                .border_color(p.border),
        )
}

fn paint_feathered_vertical_line(
    x: Pixels,
    y_top: Pixels,
    length: f32,
    width: f32,
    color: Hsla,
    window: &mut Window,
) {
    if length <= 2.0 || color.a <= 0.004 {
        return;
    }
    // 3-segment feathered vertical streak (soft tips + crisp bright core)
    let segments = [(0.0, 0.24, 0.35), (0.18, 0.82, 1.0), (0.76, 1.0, 0.35)];
    for (s0, s1, alpha_mult) in segments {
        let mut b = PathBuilder::stroke(px(width));
        b.move_to(point(x, y_top + px(length * s0)));
        b.line_to(point(x, y_top + px(length * s1)));
        if let Ok(path) = b.build() {
            window.paint_path(path, color.opacity(color.a * alpha_mult));
        }
    }
}

/// Non-interactive GPU overlay painting vertical directional motion-blur ghost trails
/// and feathered vertical speed lines proportional to instantaneous page-turn velocity.
pub(crate) fn render_motion_blur_and_speed_lines(
    direction: f32,
    velocity: f32,
    progress: f32,
    p: Palette,
) -> impl IntoElement {
    let dir = if direction < 0.0 { -1.0 } else { 1.0 };
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            if velocity <= 0.02 {
                return;
            }
            let w = f32::from(bounds.size.width);
            let h = f32::from(bounds.size.height);
            if w <= 10. || h <= 10. {
                return;
            }

            // 1. Vertical Directional Motion-Blur Smear Bands (simulates vertical shutter blur)
            let smear_base = mix(
                p.card_elevated,
                p.weather_accent,
                if p.dark { 0.22 } else { 0.14 },
            );
            for (i, (x_frac, w_frac, y_base, band_h)) in [
                (0.02_f32, 0.44_f32, 0.10_f32, 130.0_f32),
                (0.52, 0.45, 0.16, 145.0),
                (0.08, 0.84, 0.44, 165.0),
                (0.18, 0.66, 0.72, 120.0),
            ]
            .into_iter()
            .enumerate()
            {
                let travel = -dir * progress * (85.0 + i as f32 * 22.0);
                let cy = (h * y_base + travel).rem_euclid(h.max(180.));
                let stretch = band_h * (0.65 + 0.85 * velocity);
                let rect = Bounds::new(
                    bounds.origin + point(px(w * x_frac), px(cy - stretch * 0.5)),
                    size(px(w * w_frac), px(stretch)),
                );
                let alpha = velocity * if p.dark { 0.065 } else { 0.085 };
                window.paint_quad(
                    fill(rect, smear_base.opacity(alpha)).corner_radii(Corners::all(px(22.))),
                );
            }

            // 2. Crisp Feathered Vertical Speed Lines (`速度线`) streaming opposite page travel
            let streak_tint = mix(
                if p.dark {
                    rgb(0xE2E8F0).into()
                } else {
                    p.accent
                },
                p.weather_accent,
                0.42,
            );
            const SPECS: [(f32, f32, f32, f32); 10] = [
                (0.04, 0.08, 128., 1.6),
                (0.13, 0.34, 86., 1.2),
                (0.24, 0.62, 148., 1.9),
                (0.35, 0.19, 96., 1.3),
                (0.48, 0.51, 136., 1.6),
                (0.59, 0.12, 108., 1.4),
                (0.71, 0.44, 154., 2.0),
                (0.81, 0.73, 92., 1.25),
                (0.90, 0.27, 122., 1.6),
                (0.96, 0.58, 84., 1.2),
            ];
            for (idx, (x_frac, y_seed, base_len, stroke_w)) in SPECS.into_iter().enumerate() {
                let speed_mult = 210.0 + (idx % 3) as f32 * 55.0;
                let raw_y = y_seed * h - dir * progress * speed_mult;
                let wrapped_y = raw_y.rem_euclid((h - 40.).max(80.));
                let len = base_len * (0.45 + 0.75 * velocity);
                let alpha = velocity * (if p.dark { 0.28 } else { 0.22 });
                paint_feathered_vertical_line(
                    bounds.left() + px(w * x_frac),
                    bounds.top() + px(wrapped_y),
                    len,
                    stroke_w,
                    streak_tint.opacity(alpha),
                    window,
                );
            }
        },
    )
    .absolute()
    .inset_0()
    .size_full()
}

#[cfg(test)]
mod tests {
    use super::PageTurn;
    use std::time::{Duration, Instant};
    use weather_gui_core::AnimationSpeed;

    #[test]
    fn page_turn_respects_direction_velocity_and_animation_speed_factor() {
        let start = Instant::now();
        let down = PageTurn {
            target_station: "上海".into(),
            direction: 1.0,
            started: start,
            outgoing: None,
        };
        let up = PageTurn {
            target_station: "北京".into(),
            direction: -1.0,
            started: start,
            outgoing: None,
        };

        // Disabled / reduced motion settles immediately at 0 offset & 0 velocity
        let off = down.sample(
            start + Duration::from_millis(40),
            AnimationSpeed::None,
            false,
        );
        assert!(!off.running && off.incoming_offset_y == 0.0 && off.velocity == 0.0);
        let red = down.sample(
            start + Duration::from_millis(40),
            AnimationSpeed::Standard,
            true,
        );
        assert!(!red.running && red.incoming_offset_y == 0.0 && red.velocity == 0.0);

        // Mid-flight: opposite signs for up vs down, non-zero velocity
        let mid_down = down.sample(
            start + Duration::from_millis(60),
            AnimationSpeed::Standard,
            false,
        );
        let mid_up = up.sample(
            start + Duration::from_millis(60),
            AnimationSpeed::Standard,
            false,
        );
        assert!(mid_down.running && mid_up.running);
        assert!(mid_down.incoming_offset_y > 0.0);
        assert!(mid_down.outgoing_offset_y < 0.0);
        assert!(mid_up.incoming_offset_y < 0.0);
        assert!(mid_up.outgoing_offset_y > 0.0);
        assert!(mid_down.velocity > 0.15);

        // Fast finishes before Standard, which finishes before Elegant
        let at_220ms_fast = down.sample(
            start + Duration::from_millis(220),
            AnimationSpeed::Fast,
            false,
        );
        let at_220ms_elegant = down.sample(
            start + Duration::from_millis(220),
            AnimationSpeed::Elegant,
            false,
        );
        assert!(!at_220ms_fast.running);
        assert!(at_220ms_elegant.running);
    }
}
