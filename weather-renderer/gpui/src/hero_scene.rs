//! Living, GPU-accelerated vector Hero weather artwork with calm ambient motion and
//! tactile hover/pointer/touch micro-interactions across all 7 weather atmospheres.
use crate::style::{Palette, mix};
use gpui_kit::{prelude::*, *};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};
use weather_gui_core::{
    AnimationSpeed,
    presentation::weather::{WeatherAtmosphere, weather_atmosphere},
};

struct SceneState {
    origin: Instant,
    last_frame: Instant,
    precip_phase: f32,
    hovered: bool,
    pressed: bool,
    impulse_at: Option<Instant>,
    last_atmosphere: WeatherAtmosphere,
}

impl SceneState {
    fn new(atmosphere: WeatherAtmosphere) -> Self {
        let now = Instant::now();
        Self {
            origin: now,
            last_frame: now,
            precip_phase: 0.0,
            hovered: false,
            pressed: false,
            impulse_at: Some(now),
            last_atmosphere: atmosphere,
        }
    }

    fn trigger_impulse(&mut self) {
        self.impulse_at = Some(Instant::now());
    }

    fn impulse(&self, now: Instant, speed: AnimationSpeed) -> (f32, bool) {
        let Some(at) = self.impulse_at else {
            return (0., false);
        };
        let dur = speed.scale_secs(0.72);
        if dur <= 0. {
            return (0., false);
        }
        let elapsed = now.saturating_duration_since(at).as_secs_f32();
        if elapsed >= dur {
            (0., false)
        } else {
            let p = elapsed / dur;
            // Smooth bell impulse: rises swiftly over first 25%, settles gently
            let bell = (p * PI).sin() * (1. - p * 0.45);
            (bell.clamp(0., 1.), true)
        }
    }
}

pub(crate) fn render(
    description: Option<&str>,
    side: f32,
    palette: Palette,
    speed: AnimationSpeed,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let atmosphere = weather_atmosphere(description);
    let state = window.use_keyed_state("hero-weather-scene-state", cx, |_, _| {
        SceneState::new(atmosphere)
    });

    let now = Instant::now();
    let reduced = cx.reduce_motion() || speed.is_disabled();
    let speed_factor = speed.speed_factor();
    let (hovered_flag, pressed_flag) = state.update(cx, |s, _| (s.hovered, s.pressed));

    let spring_cfg =
        gpui_kit::base::motion::Spring::new(speed.scale_duration(Duration::from_millis(260)))
            .with_damping(0.78)
            .with_epsilon(0.002)
            .with_travel(!reduced);
    let hover_t = gpui_kit::base::motion::spring(
        "hero-weather-hover",
        if hovered_flag { 1.0_f32 } else { 0.0_f32 },
        spring_cfg,
        window,
        cx,
    );
    let press_t = gpui_kit::base::motion::spring(
        "hero-weather-press",
        if pressed_flag { 1.0_f32 } else { 0.0_f32 },
        gpui_kit::base::motion::Spring::new(speed.scale_duration(Duration::from_millis(160)))
            .with_epsilon(0.002)
            .with_travel(!reduced),
        window,
        cx,
    );

    let hover_clamped = hover_t.clamp(0., 1.25);
    let (elapsed, precip_phase, hovered, impulse, impulse_running) = state.update(cx, |s, _| {
        if s.last_atmosphere != atmosphere {
            s.last_atmosphere = atmosphere;
            if !reduced {
                s.trigger_impulse();
            }
        }
        let (imp, running) = if reduced {
            (0., false)
        } else {
            s.impulse(now, speed)
        };
        let dt = if reduced {
            0.
        } else {
            now.saturating_duration_since(s.last_frame)
                .as_secs_f32()
                .min(0.05)
                * speed_factor
        };
        s.last_frame = now;
        // Integrate precipitation phase incrementally (`+= dt * rate`) instead of `t * rate(hover)`,
        // eliminating supersonic phase jumps during hover or station-switch impulses!
        let base_rate = match atmosphere {
            WeatherAtmosphere::Rain => 1.05 + 0.18 * hover_clamped + 0.10 * imp,
            WeatherAtmosphere::Storm => 1.18 + 0.20 * hover_clamped + 0.12 * imp,
            WeatherAtmosphere::Snow => 0.46 + 0.14 * hover_clamped + 0.08 * imp,
            _ => 0.80,
        };
        s.precip_phase = (s.precip_phase + dt * base_rate).rem_euclid(1000.0);
        (
            if reduced {
                0.
            } else {
                now.saturating_duration_since(s.origin).as_secs_f32() * speed_factor
            },
            s.precip_phase,
            s.hovered,
            imp,
            running,
        )
    });

    let hover_state = state.clone();
    let down_state = state.clone();
    let up_state = state.clone();

    div()
        .id("hero-weather-interactive")
        .relative()
        .size(px(side))
        .cursor_pointer()
        .on_hover(move |is_hovered, _, cx| {
            hover_state.update(cx, |s, cx| {
                if *is_hovered && !s.hovered {
                    s.trigger_impulse();
                }
                s.hovered = *is_hovered;
                if !*is_hovered {
                    s.pressed = false;
                }
                cx.notify();
            });
        })
        .on_mouse_down(MouseButton::Left, move |_, window, cx| {
            window.prevent_default();
            down_state.update(cx, |s, cx| {
                s.pressed = true;
                s.trigger_impulse();
                cx.notify();
            });
        })
        .on_mouse_up(MouseButton::Left, move |_, _, cx| {
            up_state.update(cx, |s, cx| {
                s.pressed = false;
                cx.notify();
            });
        })
        .child(
            canvas(
                move |_, window, _| {
                    if !reduced && (window.is_window_active() || impulse_running || hovered) {
                        window.request_animation_frame();
                    }
                },
                move |bounds, _, window, _| {
                    let params = PaintParams {
                        bounds,
                        scale: side / 140.,
                        t: elapsed,
                        precip_phase,
                        hover: hover_clamped,
                        press: press_t.clamp(0., 1.2),
                        impulse,
                        palette,
                    };
                    paint_atmosphere_scene(atmosphere, &params, window);
                },
            )
            .size_full(),
        )
}

struct PaintParams {
    bounds: Bounds<Pixels>,
    scale: f32,
    t: f32,
    precip_phase: f32,
    hover: f32,
    press: f32,
    impulse: f32,
    palette: Palette,
}

impl PaintParams {
    fn pt(&self, x: f32, y: f32) -> Point<Pixels> {
        let zoom = 1.0 + 0.055 * self.hover - 0.045 * self.press;
        let cx = 70.0;
        let cy = 70.0;
        let sx = (cx + (x - cx) * zoom) * self.scale;
        let sy = (cy + (y - cy) * zoom - 2.5 * self.hover + 1.5 * self.press) * self.scale;
        self.bounds.origin + point(px(sx), px(sy))
    }

    fn r(&self, radius: f32) -> f32 {
        let zoom = 1.0 + 0.055 * self.hover - 0.045 * self.press;
        (radius * zoom * self.scale).max(0.5)
    }
}

fn fill_circle(center: Point<Pixels>, radius: f32, color: Hsla, window: &mut Window) {
    if radius <= 0.2 || color.a <= 0.004 {
        return;
    }
    let mut b = PathBuilder::fill();
    let r = point(px(radius), px(radius));
    b.move_to(center + point(px(radius), px(0.)));
    b.arc_to(r, px(0.), false, true, center - point(px(radius), px(0.)));
    b.arc_to(r, px(0.), false, true, center + point(px(radius), px(0.)));
    b.close();
    if let Ok(path) = b.build() {
        window.paint_path(path, color);
    }
}

fn stroke_capsule(
    a: Point<Pixels>,
    b_pt: Point<Pixels>,
    width: f32,
    color: Hsla,
    window: &mut Window,
) {
    if width <= 0.2 || color.a <= 0.004 {
        return;
    }
    let mut path = PathBuilder::stroke(px(width));
    path.move_to(a);
    path.line_to(b_pt);
    if let Ok(built) = path.build() {
        window.paint_path(built, color);
    }
    let cap_r = width * 0.5;
    fill_circle(a, cap_r, color, window);
    fill_circle(b_pt, cap_r, color, window);
}

fn paint_ambient_halo(center: Point<Pixels>, base_radius: f32, color: Hsla, window: &mut Window) {
    for (mult, alpha) in [(1.55, 0.055), (1.22, 0.095), (0.92, 0.14)] {
        fill_circle(
            center,
            base_radius * mult,
            color.opacity(color.a * alpha),
            window,
        );
    }
}

#[derive(Clone, Copy)]
struct CloudMaterial {
    body: Hsla,
    rim: Hsla,
    shadow: Hsla,
}

/// Paints a sculpted, soft multi-puff cloud centered around `(cx, cy)` in 140x140 design space.
fn paint_cloud(
    p: &PaintParams,
    cx: f32,
    cy: f32,
    size_scale: f32,
    mat: CloudMaterial,
    window: &mut Window,
) {
    let s = size_scale;
    // Subtle lower shadow cushion
    let puffs = [
        (-24. * s, 7. * s, 18.5 * s),
        (-7. * s, -6. * s, 24.5 * s),
        (15. * s, -2. * s, 20.5 * s),
        (28. * s, 9. * s, 15.5 * s),
        (3. * s, 9. * s, 20.0 * s),
    ];
    for (dx, dy, rad) in puffs {
        fill_circle(
            p.pt(cx + dx, cy + dy + 4.0 * s),
            p.r(rad),
            mat.shadow,
            window,
        );
    }
    // Top specular rim highlights
    for (dx, dy, rad) in [
        (-7. * s, -7.2 * s, 24.5 * s),
        (15. * s, -3.2 * s, 20.5 * s),
        (-24. * s, 5.8 * s, 18.5 * s),
    ] {
        fill_circle(p.pt(cx + dx, cy + dy), p.r(rad), mat.rim, window);
    }
    // Main cloud puffs + flat base bridge
    stroke_capsule(
        p.pt(cx - 24. * s, cy + 10.5 * s),
        p.pt(cx + 28. * s, cy + 10.5 * s),
        p.r(30. * s),
        mat.body,
        window,
    );
    for (dx, dy, rad) in puffs {
        fill_circle(p.pt(cx + dx, cy + dy), p.r(rad), mat.body, window);
    }
}

fn paint_sun_orb(
    p: &PaintParams,
    cx: f32,
    cy: f32,
    radius: f32,
    ray_count: usize,
    ray_rotation: f32,
    window: &mut Window,
) {
    let core_gold: Hsla = rgb(0xFBBF24).into();
    let warm_amber: Hsla = rgb(0xF59E0B).into();
    let cream_spec: Hsla = rgb(0xFEF3C7).into();

    paint_ambient_halo(
        p.pt(cx, cy),
        p.r(radius * (1.28 + 0.14 * p.hover + 0.10 * p.impulse)),
        core_gold,
        window,
    );

    // Sculpted rays with alternating gentle breathing
    for i in 0..ray_count {
        let angle = ray_rotation + (i as f32 / ray_count as f32) * TAU;
        let alt = if i % 2 == 0 { 1.0 } else { 0.72 };
        let pulse =
            1.0 + 0.10 * (p.t * 2.1 + i as f32 * 0.8).sin() + 0.18 * p.hover + 0.16 * p.impulse;
        let inner = radius + 7.5;
        let outer = inner + (10.5 * alt) * pulse;
        let (sin_a, cos_a) = angle.sin_cos();
        let ray_color =
            mix(warm_amber, cream_spec, if i % 2 == 0 { 0.35 } else { 0.10 }).opacity(0.88);
        stroke_capsule(
            p.pt(cx + cos_a * inner, cy + sin_a * inner),
            p.pt(cx + cos_a * outer, cy + sin_a * outer),
            p.r(4.4),
            ray_color,
            window,
        );
    }

    // Warm shadow base + bright gold body + upper-left specular highlight
    fill_circle(p.pt(cx, cy + 1.5), p.r(radius), warm_amber, window);
    fill_circle(p.pt(cx, cy), p.r(radius * 0.96), core_gold, window);
    fill_circle(
        p.pt(cx - radius * 0.24, cy - radius * 0.26),
        p.r(radius * 0.56),
        cream_spec.opacity(0.68 + 0.18 * p.hover),
        window,
    );
}

fn paint_atmosphere_scene(atmosphere: WeatherAtmosphere, p: &PaintParams, window: &mut Window) {
    let dark = p.palette.dark;
    let cloud_white: Hsla = rgb(if dark { 0xE8F1FA } else { 0xFFFFFF })
        .opacity(0.96)
        .into();
    let cloud_rim: Hsla = rgb(0xFFFFFF).opacity(if dark { 0.55 } else { 0.95 }).into();
    let cloud_shadow: Hsla = rgb(if dark { 0x091322 } else { 0x94B4D1 })
        .opacity(if dark { 0.38 } else { 0.24 })
        .into();

    let base_cloud = CloudMaterial {
        body: cloud_white,
        rim: cloud_rim,
        shadow: cloud_shadow,
    };

    match atmosphere {
        WeatherAtmosphere::Clear => {
            let breathe_y = (p.t * 1.35).sin() * 2.2;
            let rot = p.t * 0.22 + p.hover * 0.46 + p.impulse * 0.38;
            paint_sun_orb(p, 70., 70. + breathe_y, 29., 10, rot, window);
        }
        WeatherAtmosphere::Cloudy => {
            // Peekaboo sun rises and brightens on hover/tap
            let sun_dx = (p.t * 0.95).sin() * 2.4 + p.hover * 6.5 + p.impulse * 3.5;
            let sun_dy = (p.t * 1.15).cos() * 1.8 - p.hover * 6.0 - p.impulse * 3.0;
            paint_sun_orb(
                p,
                88. + sun_dx,
                50. + sun_dy,
                20.5,
                8,
                p.t * 0.18 + p.hover * 0.4,
                window,
            );

            // Distant parallax cloud puff
            let back_x = 48. - (p.t * 0.8).sin() * 3.2 - p.hover * 4.0;
            let back_body: Hsla = rgb(if dark { 0x9BB2CA } else { 0xDCE8F5 })
                .opacity(if dark { 0.48 } else { 0.78 })
                .into();
            paint_cloud(
                p,
                back_x,
                64.,
                0.72,
                CloudMaterial {
                    body: back_body,
                    rim: cloud_rim.opacity(0.35),
                    shadow: transparent_black(),
                },
                window,
            );

            // Foreground sculpted cloud
            let fg_x = 66. + (p.t * 1.05).sin() * 2.5;
            let fg_y = 80. + (p.t * 1.3).cos() * 1.8;
            paint_cloud(p, fg_x, fg_y, 0.96, base_cloud, window);
        }
        WeatherAtmosphere::Rain => {
            let rain_blue: Hsla = rgb(if dark { 0x38BDF8 } else { 0x0EA5E9 }).into();
            paint_ambient_halo(p.pt(70., 68.), p.r(44.), rain_blue, window);

            // Falling angled raindrops with splash ripples at bottom
            let slant = 6.5 + 2.2 * p.hover;
            for (i, base_x) in [44.0_f32, 58., 72., 86., 99.].into_iter().enumerate() {
                let phase = (p.precip_phase + i as f32 * 0.21).rem_euclid(1.0);
                let y_top = 86. + phase * 34.;
                let alpha = (phase * PI).sin().clamp(0., 1.) * 0.92;
                let dx = phase * slant;
                stroke_capsule(
                    p.pt(base_x - dx, y_top),
                    p.pt(base_x - dx - 3.6, y_top + 10.5),
                    p.r(3.6),
                    rain_blue.opacity(alpha),
                    window,
                );
                if phase > 0.78 {
                    let ripple = (phase - 0.78) / 0.22;
                    let r_alpha = (1. - ripple) * (0.42 + 0.25 * p.hover);
                    stroke_capsule(
                        p.pt(base_x - slant - 5. * ripple, 124.),
                        p.pt(base_x - slant + 5. * ripple, 124.),
                        p.r(1.8),
                        rain_blue.opacity(r_alpha),
                        window,
                    );
                }
            }

            let cloud_y = 60. + (p.t * 1.4).sin() * 2.0;
            let rain_cloud: Hsla = rgb(if dark { 0xD5E4F2 } else { 0xF4F9FE })
                .opacity(0.96)
                .into();
            paint_cloud(
                p,
                70.,
                cloud_y,
                0.98,
                CloudMaterial {
                    body: rain_cloud,
                    ..base_cloud
                },
                window,
            );
        }
        WeatherAtmosphere::Storm => {
            let bolt_gold: Hsla = rgb(0xFACC15).into();
            let bolt_edge: Hsla = rgb(0xF59E0B).into();
            let storm_glow: Hsla = rgb(0x818CF8).into();

            // Periodic subtle sheet lightning + immediate bright flash on hover/tap!
            let ambient_flash = ((p.t * 1.35).sin().max(0.)).powi(10) * 0.55;
            let flash = (ambient_flash + p.impulse * 0.95 + p.hover * 0.35).clamp(0., 1.);

            paint_ambient_halo(
                p.pt(70., 68.),
                p.r(46. + 8. * flash),
                mix(storm_glow, bolt_gold, flash * 0.65),
                window,
            );

            // Background rain streaks
            let rain_col: Hsla = rgb(0x60A5FA).opacity(0.72).into();
            for (i, bx) in [46.0_f32, 96.].into_iter().enumerate() {
                let ph = (p.precip_phase + i as f32 * 0.47).rem_euclid(1.0);
                let y = 86. + ph * 32.;
                stroke_capsule(
                    p.pt(bx - ph * 6., y),
                    p.pt(bx - ph * 6. - 3.5, y + 9.5),
                    p.r(3.2),
                    rain_col.opacity((ph * PI).sin()),
                    window,
                );
            }

            let cloud_y = 58. + (p.t * 1.5).sin() * 1.8;
            let storm_body = mix(
                rgb(if dark { 0x94A8C4 } else { 0xCFDCEB }).into(),
                bolt_gold,
                flash * 0.22,
            );
            paint_cloud(
                p,
                70.,
                cloud_y,
                0.98,
                CloudMaterial {
                    body: storm_body,
                    rim: cloud_rim.opacity(0.65 + 0.3 * flash),
                    shadow: cloud_shadow,
                },
                window,
            );

            // Crisp faceted lightning bolt with pop scale on hover/impulse
            let pop = 1.0 + 0.08 * p.hover + 0.10 * p.impulse;
            let bpt = |x: f32, y: f32| {
                let bx = 72. + (x - 72.) * pop;
                let by = 98. + (y - 98.) * pop;
                p.pt(bx, by)
            };
            let vertices = [
                bpt(77., 76.),
                bpt(58., 101.),
                bpt(71., 101.),
                bpt(64., 125.),
                bpt(88., 95.),
                bpt(74., 95.),
            ];
            let mut bolt = PathBuilder::fill();
            bolt.move_to(vertices[0]);
            for v in &vertices[1..] {
                bolt.line_to(*v);
            }
            bolt.close();
            if let Ok(path) = bolt.build() {
                window.paint_path(path, mix(bolt_edge, bolt_gold, 0.72));
            }
        }
        WeatherAtmosphere::Snow => {
            let ice_cyan: Hsla = rgb(if dark { 0x67E8F9 } else { 0x38BDF8 }).into();
            let snow_white: Hsla = rgb(0xFFFFFF).into();
            paint_ambient_halo(p.pt(70., 68.), p.r(44.), ice_cyan, window);

            // Drifting & swirling crystalline snowflakes
            for (i, base_x) in [45.0_f32, 60., 75., 90., 101., 52.].into_iter().enumerate() {
                let ph = (p.precip_phase + i as f32 * 0.17).rem_euclid(1.0);
                let sway =
                    (p.t * 1.9 + i as f32 * 1.3).sin() * (4.5 + 5.5 * p.hover + 6. * p.impulse);
                let cx = base_x + sway;
                let cy = 84. + ph * 38. - p.impulse * 5. * ((i % 2) as f32 * 2. - 1.);
                let alpha = (ph * PI).sin().clamp(0., 1.) * 0.95;
                let flake_col =
                    mix(ice_cyan, snow_white, if dark { 0.65 } else { 0.35 }).opacity(alpha);

                if i % 2 == 0 {
                    // 6-spoke crystal star
                    let spin = p.t * 0.8 + i as f32 + p.hover * 1.1;
                    let arm = 4.2;
                    for k in 0..3 {
                        let a = spin + k as f32 * (PI / 3.);
                        let (sa, ca) = a.sin_cos();
                        stroke_capsule(
                            p.pt(cx - ca * arm, cy - sa * arm),
                            p.pt(cx + ca * arm, cy + sa * arm),
                            p.r(1.8),
                            flake_col,
                            window,
                        );
                    }
                } else {
                    fill_circle(p.pt(cx, cy), p.r(3.1), flake_col, window);
                }
            }

            let cloud_y = 58. + (p.t * 1.1).sin() * 2.0;
            paint_cloud(p, 70., cloud_y, 0.96, base_cloud, window);
        }
        WeatherAtmosphere::Fog => {
            // Diffused warm orb behind parting mist ribbons
            let orb_gold: Hsla = rgb(if dark { 0xFBBF24 } else { 0xF59E0B })
                .opacity(0.76 + 0.20 * p.hover)
                .into();
            paint_ambient_halo(p.pt(72., 60.), p.r(38. + 6. * p.hover), orb_gold, window);
            fill_circle(
                p.pt(72., 60. - 2. * p.hover),
                p.r(24. + 2. * p.hover),
                orb_gold,
                window,
            );

            // 4 laminar mist bands that part gently left & right on hover/tap
            let mist_base: Hsla = rgb(if dark { 0xCBD5E1 } else { 0x94A3B8 }).into();
            for (idx, (y, half_w, dir)) in [
                (64.0_f32, 34.0_f32, -1.0_f32),
                (79., 42., 1.0),
                (94., 38., -1.0),
                (109., 28., 1.0),
            ]
            .into_iter()
            .enumerate()
            {
                let drift = (p.t * 0.9 + idx as f32 * 1.2).sin() * 4.5;
                let part = dir * (p.hover * 9.5 + p.impulse * 5.5);
                let cx = 70. + drift + part;
                let alpha = if dark { 0.58 } else { 0.72 } - 0.08 * p.hover;
                stroke_capsule(
                    p.pt(cx - half_w, y),
                    p.pt(cx + half_w, y),
                    p.r(6.8),
                    mist_base.opacity(alpha),
                    window,
                );
            }
        }
        WeatherAtmosphere::Unknown => {
            paint_ambient_halo(p.pt(70., 70.), p.r(40.), p.palette.accent, window);
            let float_y = 72. + (p.t * 1.2).sin() * 2.4;
            paint_cloud(p, 70., float_y, 0.92, base_cloud, window);
            for i in 0..3 {
                let a = p.t * 0.9 + i as f32 * (TAU / 3.) + p.hover * 0.8;
                let ox = 70. + a.cos() * 38.;
                let oy = 68. + a.sin() * 22.;
                fill_circle(
                    p.pt(ox, oy),
                    p.r(2.8 + 0.8 * p.hover),
                    p.palette.accent.opacity(0.55 + 0.25 * p.hover),
                    window,
                );
            }
        }
    }
}
