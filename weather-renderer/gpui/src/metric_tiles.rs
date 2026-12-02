//! Interactive 4×2 Bento observation metric tiles with comfort-zone and baseline gauges:
//! - **体感温度 (Feels-Like)**: referenced to the `18°C–26°C` human thermal comfort zone
//! - **相对湿度 (Humidity)**: referenced to the `40%–65%` respiratory/skin comfort band with wave hover
//! - **大气压强 (Air Pressure)**: high/low deflection relative to `1013.25 hPa` standard sea-level pressure
//! - **风向风力 & 实时风速 (Wind)**: directional compass vane + flowing laminar wind streamlines
//! - **实时降水 & 日出 / 日落**: rain gauge & horizon solar arc micro-visualizations
use crate::style::{Palette, kit_icon, label, mix, tabular};
use crate::weather_view::{clock_time, value};
use gpui_kit::{prelude::*, *};
use std::f32::consts::{PI, TAU};
use std::time::{Duration, Instant};
use weather_gui_core::AnimationSpeed;
use weather_schema::WeatherSnapshot;

pub(crate) const STANDARD_PRESSURE_HPA: f64 = 1013.25;
const THERMAL_COMFORT_MIN_C: f64 = 18.0;
const THERMAL_COMFORT_MAX_C: f64 = 26.0;
const HUMIDITY_COMFORT_MIN: f64 = 40.0;
const HUMIDITY_COMFORT_MAX: f64 = 65.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ComfortBand {
    Cold,
    Cool,
    Comfortable,
    Warm,
    Hot,
}

impl ComfortBand {
    pub fn from_feels_like(celsius: f64) -> Self {
        if celsius < 10.0 {
            Self::Cold
        } else if celsius < THERMAL_COMFORT_MIN_C {
            Self::Cool
        } else if celsius <= THERMAL_COMFORT_MAX_C {
            Self::Comfortable
        } else if celsius <= 32.0 {
            Self::Warm
        } else {
            Self::Hot
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Cold => "寒冷",
            Self::Cool => "偏凉",
            Self::Comfortable => "舒适",
            Self::Warm => "偏热",
            Self::Hot => "闷热",
        }
    }

    pub fn color(self, p: Palette) -> Hsla {
        match self {
            Self::Cold => p.temp_cool,
            Self::Cool => p.accent,
            Self::Comfortable => p.success,
            Self::Warm => p.temp_warm,
            Self::Hot => p.danger,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HumidityBand {
    Dry,
    Comfortable,
    Humid,
}

impl HumidityBand {
    pub fn from_percent(rh: f64) -> Self {
        if rh < HUMIDITY_COMFORT_MIN {
            Self::Dry
        } else if rh <= HUMIDITY_COMFORT_MAX {
            Self::Comfortable
        } else {
            Self::Humid
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Dry => "偏干",
            Self::Comfortable => "适宜",
            Self::Humid => "偏潮",
        }
    }

    pub fn color(self, p: Palette) -> Hsla {
        match self {
            Self::Dry => p.warning,
            Self::Comfortable => p.success,
            Self::Humid => p.temp_cool,
        }
    }
}

/// Returns `(delta_hpa, badge_text, color_selector)` relative to `1013.25 hPa`.
pub(crate) fn pressure_baseline_status(hpa: f64, p: Palette) -> (f64, String, Hsla) {
    let delta = hpa - STANDARD_PRESSURE_HPA;
    if delta.abs() < 2.5 {
        (delta, "标准气压".into(), p.success)
    } else if delta > 0.0 {
        (delta, format!("+{delta:.0} 偏高"), p.accent)
    } else {
        (delta, format!("{delta:.0} 偏低"), p.temp_warm)
    }
}

/// Parses Chinese / cardinal wind direction into compass radians (`0` = North, clockwise;
/// arrow points in the **flow** direction, i.e., `from_bearing + PI`).
pub(crate) fn parse_wind_flow_radians(direct: Option<&str>) -> Option<f32> {
    let s = direct?.trim();
    if s.is_empty() || s == "—" || s.contains("无持续") || s.contains("静风") {
        return None;
    }
    let from_deg: f32 = if s.contains("东北") || s.eq_ignore_ascii_case("NE") {
        45.0
    } else if s.contains("东南") || s.eq_ignore_ascii_case("SE") {
        135.0
    } else if s.contains("西南") || s.eq_ignore_ascii_case("SW") {
        225.0
    } else if s.contains("西北") || s.eq_ignore_ascii_case("NW") {
        315.0
    } else if s.contains('北') || s.eq_ignore_ascii_case("N") {
        0.0
    } else if s.contains('东') || s.eq_ignore_ascii_case("E") {
        90.0
    } else if s.contains('南') || s.eq_ignore_ascii_case("S") {
        180.0
    } else if s.contains('西') || s.eq_ignore_ascii_case("W") {
        270.0
    } else {
        return None;
    };
    // Convert meteorological "coming from" bearing (0° = North, clockwise) to screen flow vector
    let flow_deg = (from_deg + 180.0).rem_euclid(360.0);
    Some((flow_deg - 90.0).to_radians())
}

/// Extracts numeric Beaufort wind level (`0.0..12.0`) from strings like `"3级"`, `"3-4级"`, `"微风"`.
pub(crate) fn parse_wind_power_level(power: Option<&str>, speed_ms: Option<f64>) -> f32 {
    if let Some(ms) = speed_ms.filter(|v| v.is_finite() && *v >= 0.0) {
        return (ms as f32 / 2.2).clamp(0.4, 10.0);
    }
    let Some(s) = power.map(str::trim).filter(|s| !s.is_empty()) else {
        return 1.2;
    };
    let mut nums = Vec::new();
    let mut cur: Option<u32> = None;
    for b in s.bytes() {
        if b.is_ascii_digit() {
            cur = Some(cur.unwrap_or(0) * 10 + u32::from(b - b'0'));
        } else if let Some(n) = cur.take() {
            nums.push(n as f32);
        }
    }
    if let Some(n) = cur {
        nums.push(n as f32);
    }
    if !nums.is_empty() {
        let avg = nums.iter().copied().sum::<f32>() / nums.len() as f32;
        avg.clamp(0.5, 12.0)
    } else if s.contains("微") || s.contains("软") || s.contains("轻") {
        1.8
    } else {
        2.5
    }
}

struct TileHoverState {
    origin: Instant,
    hovered: bool,
    hover_at: Option<Instant>,
}

impl TileHoverState {
    fn new() -> Self {
        Self {
            origin: Instant::now(),
            hovered: false,
            hover_at: None,
        }
    }
}

#[derive(Clone, Copy)]
enum VisualKind {
    FeelsLike {
        feels: Option<f64>,
        actual: Option<f64>,
    },
    Humidity {
        rh: Option<f64>,
    },
    Rain {
        mm: Option<f64>,
    },
    Pressure {
        hpa: Option<f64>,
    },
    WindVane {
        flow_angle: Option<f32>,
        power: f32,
    },
    WindStream {
        speed_ms: Option<f64>,
        power: f32,
    },
    SunEvent {
        sunrise: bool,
        valid: bool,
    },
}

struct TileSpec {
    id: &'static str,
    icon: &'static str,
    title: &'static str,
    reading: String,
    badge: Option<(String, Hsla)>,
    visual: VisualKind,
    ambient_wind: bool,
}

pub(crate) fn render_grid(
    snapshot: Option<&WeatherSnapshot>,
    columns: u16,
    p: Palette,
    speed: AnimationSpeed,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let real = snapshot.and_then(|s| s.real.as_ref());
    let actual_temp = real.and_then(|r| r.temperature).filter(|v| v.is_finite());
    let feels_temp = real
        .and_then(|r| r.feel_temperature)
        .filter(|v| v.is_finite());
    let humidity = real.and_then(|r| r.humidity).filter(|v| v.is_finite());
    let rain = real.and_then(|r| r.rain).filter(|v| v.is_finite());
    let pressure = real
        .and_then(|r| r.air_pressure)
        .filter(|v| v.is_finite())
        .or_else(|| {
            snapshot.and_then(|s| {
                s.passedchart
                    .iter()
                    .find_map(|pt| pt.pressure.filter(|v| v.is_finite()))
            })
        });
    let wind_direct = real.and_then(|r| r.wind_direct.as_deref());
    let wind_power_str = real.and_then(|r| r.wind_power.as_deref());
    let wind_speed = real.and_then(|r| r.wind_speed).filter(|v| v.is_finite());
    let wind_level = parse_wind_power_level(wind_power_str, wind_speed);
    let wind_angle = parse_wind_flow_radians(wind_direct);

    let wind_joined = {
        let parts: Vec<&str> = [wind_direct, wind_power_str]
            .into_iter()
            .flatten()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .collect();
        if parts.is_empty() {
            "—".into()
        } else {
            parts.join(" ")
        }
    };

    let sunrise_str = clock_time(real.and_then(|r| r.sunrise.as_deref()));
    let sunset_str = clock_time(real.and_then(|r| r.sunset.as_deref()));

    let specs = [
        TileSpec {
            id: "metric-feels-like",
            icon: "thermometer",
            title: "体感温度",
            reading: value(feels_temp, "°", 1),
            badge: feels_temp.map(|c| {
                let band = ComfortBand::from_feels_like(c);
                (band.label().into(), band.color(p))
            }),
            visual: VisualKind::FeelsLike {
                feels: feels_temp,
                actual: actual_temp,
            },
            ambient_wind: false,
        },
        TileSpec {
            id: "metric-humidity",
            icon: "droplets",
            title: "相对湿度",
            reading: value(humidity, "%", 0),
            badge: humidity.map(|rh| {
                let band = HumidityBand::from_percent(rh);
                (band.label().into(), band.color(p))
            }),
            visual: VisualKind::Humidity { rh: humidity },
            ambient_wind: false,
        },
        TileSpec {
            id: "metric-rain",
            icon: "cloud-rain",
            title: "实时降水",
            reading: value(rain, " mm", 1),
            badge: rain.map(|mm| {
                if mm <= 0.01 {
                    ("无降水".into(), p.muted)
                } else if mm < 2.5 {
                    ("小雨".into(), p.temp_cool)
                } else {
                    ("明显降水".into(), p.accent)
                }
            }),
            visual: VisualKind::Rain { mm: rain },
            ambient_wind: false,
        },
        TileSpec {
            id: "metric-pressure",
            icon: "gauge",
            title: "大气压强",
            reading: value(pressure, " hPa", 0),
            badge: pressure.map(|hpa| {
                let (_, text, col) = pressure_baseline_status(hpa, p);
                (text, col)
            }),
            visual: VisualKind::Pressure { hpa: pressure },
            ambient_wind: false,
        },
        TileSpec {
            id: "metric-wind-dir",
            icon: "compass",
            title: "风向风力",
            reading: wind_joined,
            badge: wind_angle
                .map(|_| ("风向实测".into(), p.accent))
                .or_else(|| (wind_direct.is_some()).then(|| ("静稳".into(), p.muted))),
            visual: VisualKind::WindVane {
                flow_angle: wind_angle,
                power: wind_level,
            },
            ambient_wind: wind_angle.is_some(),
        },
        TileSpec {
            id: "metric-wind-speed",
            icon: "wind",
            title: "实时风速",
            reading: value(wind_speed, " m/s", 1),
            badge: wind_speed.map(|ms| {
                if ms < 1.6 {
                    ("轻风".into(), p.success)
                } else if ms < 8.0 {
                    ("和风".into(), p.accent)
                } else {
                    ("劲风".into(), p.warning)
                }
            }),
            visual: VisualKind::WindStream {
                speed_ms: wind_speed,
                power: wind_level,
            },
            ambient_wind: wind_speed.is_some_and(|ms| ms > 0.1),
        },
        TileSpec {
            id: "metric-sunrise",
            icon: "sunrise",
            title: "日出时间",
            reading: sunrise_str.clone(),
            badge: (sunrise_str != "—").then(|| ("破晓".into(), p.temp_warm)),
            visual: VisualKind::SunEvent {
                sunrise: true,
                valid: sunrise_str != "—",
            },
            ambient_wind: false,
        },
        TileSpec {
            id: "metric-sunset",
            icon: "sunset",
            title: "日落时间",
            reading: sunset_str.clone(),
            badge: (sunset_str != "—").then(|| ("暮色".into(), p.warning)),
            visual: VisualKind::SunEvent {
                sunrise: false,
                valid: sunset_str != "—",
            },
            ambient_wind: false,
        },
    ];

    div().grid().grid_cols(columns).gap(px(12.)).children(
        specs
            .into_iter()
            .map(|spec| render_tile(spec, p, speed, window, cx)),
    )
}

fn render_tile(
    spec: TileSpec,
    p: Palette,
    speed: AnimationSpeed,
    window: &mut Window,
    cx: &mut App,
) -> Stateful<Div> {
    let state = window.use_keyed_state((spec.id, 0usize), cx, |_, _| TileHoverState::new());
    let now = Instant::now();
    let reduced = cx.reduce_motion() || speed.is_disabled();
    let factor = speed.speed_factor();

    let (hovered, t_ambient, hover_elapsed) = state.update(cx, |s, _| {
        let t = if reduced {
            0.0
        } else {
            now.saturating_duration_since(s.origin).as_secs_f32() * factor
        };
        let he = s.hover_at.filter(|_| !reduced).map_or(0.0, |at| {
            now.saturating_duration_since(at).as_secs_f32() * factor
        });
        (s.hovered, t, he)
    });

    let spring_cfg =
        gpui_kit::base::motion::Spring::new(speed.scale_duration(Duration::from_millis(240)))
            .with_damping(0.80)
            .with_epsilon(0.002)
            .with_travel(!reduced);
    let hover_t = gpui_kit::base::motion::spring(
        (spec.id, "hover-spring"),
        if hovered { 1.0_f32 } else { 0.0_f32 },
        spring_cfg,
        window,
        cx,
    );

    // Smoothly spring the primary metric normalized position across station switches!
    let target_norm = match spec.visual {
        VisualKind::FeelsLike { feels, .. } => {
            feels.map_or(0.5, |c| ((c + 10.0) / 52.0).clamp(0.03, 0.97) as f32)
        }
        VisualKind::Humidity { rh } => rh.map_or(0.5, |v| (v / 100.0).clamp(0.03, 0.97) as f32),
        VisualKind::Rain { mm } => mm.map_or(0.0, |v| (v / 20.0).clamp(0.0, 1.0) as f32),
        VisualKind::Pressure { hpa } => hpa.map_or(0.5, |v| {
            ((v - (STANDARD_PRESSURE_HPA - 32.0)) / 64.0).clamp(0.04, 0.96) as f32
        }),
        VisualKind::WindVane { flow_angle, .. } => flow_angle.unwrap_or(0.0),
        VisualKind::WindStream { power, .. } => (power / 10.0).clamp(0.08, 1.0),
        VisualKind::SunEvent { sunrise, .. } => {
            if sunrise {
                0.32
            } else {
                0.68
            }
        }
    };
    let live_norm = gpui_kit::base::motion::spring(
        (spec.id, "value-spring"),
        target_norm,
        gpui_kit::base::motion::Spring::new(speed.scale_duration(Duration::from_millis(320)))
            .with_epsilon(0.002)
            .with_travel(!reduced),
        window,
        cx,
    );

    let hover_state = state.clone();
    let border_col = if hover_t > 0.02 {
        mix(p.border, p.border_strong, hover_t.clamp(0., 1.))
    } else {
        p.border
    };
    let card_bg = if hover_t > 0.02 {
        mix(p.card, p.card_elevated, (hover_t * 0.42).clamp(0., 1.))
    } else {
        p.card
    };

    let needs_frames =
        !reduced && window.is_window_active() && (hovered || hover_t > 0.01 || spec.ambient_wind);
    let visual = spec.visual;

    div()
        .id(spec.id)
        .min_w_0()
        .px(px(15.))
        .py(px(13.))
        .rounded(px(14.))
        .border_1()
        .border_color(border_col)
        .bg(card_bg)
        .shadow(p.card_shadows())
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(7.))
        .on_hover(move |is_hovered, _, cx| {
            hover_state.update(cx, |s, cx| {
                if *is_hovered && !s.hovered {
                    s.hover_at = Some(Instant::now());
                }
                s.hovered = *is_hovered;
                cx.notify();
            });
        })
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(6.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.5))
                        .min_w_0()
                        .child(kit_icon(spec.icon, 13.).text_color(if hovered {
                            p.accent
                        } else {
                            p.muted
                        }))
                        .child(label(spec.title, 11.5, 500.).truncate().text_color(p.muted)),
                )
                .when_some(spec.badge, |row, (b_text, b_col)| {
                    row.child(
                        label(b_text, 10., 560.)
                            .px(px(6.))
                            .py(px(1.5))
                            .rounded_full()
                            .bg(b_col.opacity(if p.dark { 0.16 } else { 0.12 }))
                            .text_color(b_col)
                            .flex_shrink_0(),
                    )
                }),
        )
        .child(
            tabular(spec.reading, 19., 600.)
                .whitespace_nowrap()
                .truncate()
                .text_color(p.text),
        )
        .child(
            canvas(
                move |_, window, _| {
                    if needs_frames {
                        window.request_animation_frame();
                    }
                },
                move |bounds, _, window, _| {
                    paint_tile_visual(
                        visual,
                        bounds,
                        live_norm,
                        hover_t.clamp(0., 1.25),
                        t_ambient,
                        hover_elapsed,
                        p,
                        window,
                    );
                },
            )
            .w_full()
            .h(px(22.)),
        )
}

fn fill_dot(center: Point<Pixels>, radius: f32, color: Hsla, window: &mut Window) {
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

fn stroke_line(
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
}

#[allow(clippy::too_many_arguments)]
fn paint_tile_visual(
    kind: VisualKind,
    bounds: Bounds<Pixels>,
    live_norm: f32,
    hover: f32,
    t_ambient: f32,
    hover_elapsed: f32,
    p: Palette,
    window: &mut Window,
) {
    let w = f32::from(bounds.size.width);
    let h = f32::from(bounds.size.height);
    if w <= 12. || h <= 6. {
        return;
    }
    let ox = f32::from(bounds.origin.x);
    let oy = f32::from(bounds.origin.y);
    let cy = oy + h * 0.56;

    match kind {
        VisualKind::FeelsLike { feels, actual } => {
            // Base track (-10°C .. 42°C) + highlighted 18°C..26°C human comfort zone
            let track_h = 4.5 + 1.2 * hover;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(ox), px(cy - track_h * 0.5)),
                        size(px(w), px(track_h)),
                    ),
                    p.fill_subtle,
                )
                .corner_radii(Corners::all(px(track_h * 0.5))),
            );

            let c_start = ((THERMAL_COMFORT_MIN_C + 10.0) / 52.0) as f32 * w;
            let c_end = ((THERMAL_COMFORT_MAX_C + 10.0) / 52.0) as f32 * w;
            let zone_alpha = 0.28 + 0.30 * hover;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(ox + c_start), px(cy - track_h * 0.5)),
                        size(px((c_end - c_start).max(6.)), px(track_h)),
                    ),
                    p.success.opacity(zone_alpha),
                )
                .corner_radii(Corners::all(px(track_h * 0.5))),
            );

            if let Some(c) = feels {
                let band_col = ComfortBand::from_feels_like(c).color(p);
                let bob = (hover_elapsed * 4.2).sin() * 2.2 * hover;
                let marker_x = (ox + live_norm * w + bob).clamp(ox + 4., ox + w - 4.);

                // Show actual-vs-feels bridge on hover when wind-chill / heat-index shifts perception
                if hover > 0.05
                    && let Some(act) = actual
                {
                    let act_norm = ((act + 10.0) / 52.0).clamp(0.03, 0.97) as f32;
                    let act_x = ox + act_norm * w;
                    if (act_x - marker_x).abs() >= 2.5 {
                        stroke_line(
                            point(px(act_x), px(cy)),
                            point(px(marker_x), px(cy)),
                            2.4,
                            band_col.opacity(0.55 * hover),
                            window,
                        );
                        fill_dot(
                            point(px(act_x), px(cy)),
                            2.4,
                            p.muted.opacity(0.75 * hover),
                            window,
                        );
                    }
                }

                let pulse_r = 6.5 + 3.2 * hover + (hover_elapsed * 5.0).sin().abs() * 1.8 * hover;
                fill_dot(
                    point(px(marker_x), px(cy)),
                    pulse_r,
                    band_col.opacity(0.20 + 0.16 * hover),
                    window,
                );
                fill_dot(point(px(marker_x), px(cy)), 4.6, p.card_elevated, window);
                fill_dot(
                    point(px(marker_x), px(cy)),
                    3.2 + 0.5 * hover,
                    band_col,
                    window,
                );
            }
        }
        VisualKind::Humidity { rh } => {
            // Comfort window [40%..65%] + animated capillary wave fill on hover
            let track_h = 5.0;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(ox), px(cy - track_h * 0.5)),
                        size(px(w), px(track_h)),
                    ),
                    p.fill_subtle,
                )
                .corner_radii(Corners::all(px(3.))),
            );
            // Comfort bracket ticks at 40% and 65%
            for mark in [0.40_f32, 0.65_f32] {
                let mx = ox + w * mark;
                stroke_line(
                    point(px(mx), px(cy - 5.5)),
                    point(px(mx), px(cy + 5.5)),
                    1.2,
                    p.success.opacity(0.42 + 0.35 * hover),
                    window,
                );
            }
            if let Some(val) = rh {
                let col = HumidityBand::from_percent(val).color(p);
                let fill_w = (w * live_norm).clamp(4., w);
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(ox), px(cy - track_h * 0.5)),
                            size(px(fill_w), px(track_h)),
                        ),
                        col.opacity(0.72 + 0.20 * hover),
                    )
                    .corner_radii(Corners::all(px(3.))),
                );

                // Animated sinusoidal moisture wave crest along the filled span on hover
                if hover > 0.03 {
                    let steps = 16usize;
                    let mut wave = PathBuilder::stroke(px(1.6));
                    for i in 0..=steps {
                        let u = i as f32 / steps as f32;
                        let x = ox + fill_w * u;
                        let y_off = (u * TAU * 1.5 - hover_elapsed * 6.0).sin() * 2.4 * hover;
                        let pt = point(px(x), px(cy - 3.0 + y_off));
                        if i == 0 {
                            wave.move_to(pt);
                        } else {
                            wave.line_to(pt);
                        }
                    }
                    if let Ok(built) = wave.build() {
                        window.paint_path(built, col.opacity(0.65 * hover));
                    }
                }
                fill_dot(
                    point(px(ox + fill_w), px(cy)),
                    3.6 + 0.8 * hover,
                    col,
                    window,
                );
            }
        }
        VisualKind::Rain { mm } => {
            let track_h = 4.5;
            window.paint_quad(
                fill(
                    Bounds::new(
                        point(px(ox), px(cy - track_h * 0.5)),
                        size(px(w), px(track_h)),
                    ),
                    p.fill_subtle,
                )
                .corner_radii(Corners::all(px(2.5))),
            );
            let amount = mm.unwrap_or(0.0);
            if amount > 0.01 {
                let fill_w = (w * live_norm).max(8.);
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(ox), px(cy - track_h * 0.5)),
                            size(px(fill_w), px(track_h)),
                        ),
                        p.temp_cool.opacity(0.82),
                    )
                    .corner_radii(Corners::all(px(2.5))),
                );
            }
            if hover > 0.05 {
                for i in 0..4 {
                    let ph = (hover_elapsed * 2.4 + i as f32 * 0.25).rem_euclid(1.0);
                    let rx = ox + w * (0.18 + i as f32 * 0.21) - ph * 3.0;
                    let ry = oy + 2.0 + ph * (h - 6.0);
                    stroke_line(
                        point(px(rx), px(ry)),
                        point(px(rx - 1.5), px(ry + 4.5)),
                        1.5,
                        p.temp_cool.opacity((ph * PI).sin() * 0.65 * hover),
                        window,
                    );
                }
            }
        }
        VisualKind::Pressure { hpa } => {
            // Center-zero baseline gauge anchored at 1013.25 hPa
            let mid_x = ox + w * 0.5;
            stroke_line(
                point(px(ox + 2.), px(cy)),
                point(px(ox + w - 2.), px(cy)),
                3.5,
                p.fill_subtle,
                window,
            );
            // Subtle scale ticks + crisp 1013.25 hPa baseline notch at center
            for frac in [0.15_f32, 0.325, 0.5, 0.675, 0.85] {
                let tx = ox + w * frac;
                let is_base = (frac - 0.5).abs() < 0.01;
                let half_h = if is_base { 6.5 } else { 3.0 };
                stroke_line(
                    point(px(tx), px(cy - half_h)),
                    point(px(tx), px(cy + half_h)),
                    if is_base { 1.6 } else { 1.0 },
                    if is_base {
                        p.text_secondary.opacity(0.65)
                    } else {
                        p.border_strong
                    },
                    window,
                );
            }
            if let Some(val) = hpa {
                let (_, _, col) = pressure_baseline_status(val, p);
                let bob = (hover_elapsed * 4.8).sin() * 2.6 * hover;
                let px_val = (ox + live_norm * w + bob * (live_norm - 0.5).signum())
                    .clamp(ox + 5., ox + w - 5.);

                // Deflection bar from 1013.25 hPa center baseline -> current pressure
                let bar_l = mid_x.min(px_val);
                let bar_w = (px_val - mid_x).abs().max(2.0);
                window.paint_quad(
                    fill(
                        Bounds::new(point(px(bar_l), px(cy - 2.2)), size(px(bar_w), px(4.4))),
                        col.opacity(0.68 + 0.25 * hover),
                    )
                    .corner_radii(Corners::all(px(2.2))),
                );

                // Up/down vertical impulse arrow on hover showing high vs low pressure tendency
                if hover > 0.05 && (val - STANDARD_PRESSURE_HPA).abs() >= 1.5 {
                    let up = val > STANDARD_PRESSURE_HPA;
                    let lift = ((hover_elapsed * 4.0).sin() * 1.5 + 2.5) * hover;
                    let dir_y = if up { -1.0 } else { 1.0 };
                    let tip_y = cy + dir_y * (4.5 + lift);
                    stroke_line(
                        point(px(px_val - 3.2), px(tip_y - dir_y * 3.0)),
                        point(px(px_val), px(tip_y)),
                        1.5,
                        col.opacity(0.85 * hover),
                        window,
                    );
                    stroke_line(
                        point(px(px_val + 3.2), px(tip_y - dir_y * 3.0)),
                        point(px(px_val), px(tip_y)),
                        1.5,
                        col.opacity(0.85 * hover),
                        window,
                    );
                }

                fill_dot(point(px(px_val), px(cy)), 4.6, p.card_elevated, window);
                fill_dot(point(px(px_val), px(cy)), 3.2 + 0.5 * hover, col, window);
            }
        }
        VisualKind::WindVane { flow_angle, power } => {
            // Compass track on left + live fluttering directional vane arrow
            let compass_cx = ox + 12.0;
            let compass_r = 8.5;
            fill_dot(
                point(px(compass_cx), px(cy)),
                compass_r,
                p.fill_subtle,
                window,
            );
            if flow_angle.is_some() {
                let flutter = (t_ambient * (1.8 + power * 0.35)).sin()
                    * (0.08 + 0.14 * hover + power * 0.015);
                let a = live_norm + flutter;
                let (sa, ca) = a.sin_cos();
                let tip = point(
                    px(compass_cx + ca * (compass_r - 1.5)),
                    px(cy + sa * (compass_r - 1.5)),
                );
                let tail = point(
                    px(compass_cx - ca * (compass_r - 2.5)),
                    px(cy - sa * (compass_r - 2.5)),
                );
                stroke_line(tail, tip, 1.9, p.accent, window);
                fill_dot(tip, 2.2, p.accent, window);
            } else {
                fill_dot(point(px(compass_cx), px(cy)), 2.4, p.muted, window);
            }

            // Beaufort scale pips to the right of the compass
            let pips_x = ox + 28.0;
            let avail = (w - 30.0).max(20.0);
            let count = 8usize;
            let gap = avail / count as f32;
            let active_pips = ((power / 10.0) * count as f32).ceil() as usize;
            for i in 0..count {
                let px_i = pips_x + i as f32 * gap + gap * 0.3;
                let active = i < active_pips && flow_angle.is_some();
                let bar_h = 4.0 + i as f32 * 0.9 + if active { hover * 1.6 } else { 0.0 };
                stroke_line(
                    point(px(px_i), px(cy + 4.5)),
                    point(px(px_i), px(cy + 4.5 - bar_h)),
                    2.2,
                    if active {
                        p.accent.opacity(0.68 + 0.28 * hover)
                    } else {
                        p.fill_hover
                    },
                    window,
                );
            }
        }
        VisualKind::WindStream { speed_ms, power } => {
            // 3 flowing laminar wind streamlines whose speed scales with wind power & hover
            let has_wind = speed_ms.is_some_and(|v| v > 0.05);
            let flow_rate = (1.1 + power * 0.42) * (1.0 + 0.85 * hover);
            for (lane, y_off) in [-4.8_f32, 0.0, 4.8].into_iter().enumerate() {
                let y_lane = cy + y_off;
                stroke_line(
                    point(px(ox), px(y_lane)),
                    point(px(ox + w), px(y_lane)),
                    1.1,
                    p.fill_subtle,
                    window,
                );
                if has_wind {
                    let phase = (t_ambient * flow_rate * 0.28 + lane as f32 * 0.33).rem_euclid(1.0);
                    let seg_len = (w * (0.26 + 0.10 * hover)).clamp(14., w * 0.55);
                    let head_x = ox - seg_len + phase * (w + seg_len * 1.4);
                    let x0 = head_x.max(ox);
                    let x1 = (head_x + seg_len).min(ox + w);
                    if x1 > x0 + 2.0 {
                        let wave_y = (phase * TAU + lane as f32).sin() * (0.8 + 1.4 * hover);
                        stroke_line(
                            point(px(x0), px(y_lane + wave_y)),
                            point(px(x1), px(y_lane - wave_y * 0.5)),
                            1.9,
                            p.accent.opacity(0.55 + 0.35 * hover),
                            window,
                        );
                        fill_dot(
                            point(px(x1), px(y_lane - wave_y * 0.5)),
                            1.8,
                            p.accent.opacity(0.75 + 0.25 * hover),
                            window,
                        );
                    }
                }
            }
        }
        VisualKind::SunEvent { sunrise, valid } => {
            // Horizon line + solar trajectory arc + warm sun orb lifting/settling on hover
            let horizon_y = oy + h - 4.0;
            stroke_line(
                point(px(ox + 2.), px(horizon_y)),
                point(px(ox + w - 2.), px(horizon_y)),
                1.3,
                p.border_strong,
                window,
            );
            let steps = 18usize;
            let mut arc = PathBuilder::stroke(px(1.5));
            for i in 0..=steps {
                let u = i as f32 / steps as f32;
                let ax = ox + 6.0 + (w - 12.0) * u;
                let ay = horizon_y - (u * PI).sin() * (h - 7.0);
                if i == 0 {
                    arc.move_to(point(px(ax), px(ay)));
                } else {
                    arc.line_to(point(px(ax), px(ay)));
                }
            }
            if let Ok(built) = arc.build() {
                window.paint_path(built, p.temp_warm.opacity(0.38 + 0.28 * hover));
            }
            if valid {
                let base_u = if sunrise {
                    0.28 + 0.10 * hover
                } else {
                    0.72 + 0.08 * hover
                };
                let sx = ox + 6.0 + (w - 12.0) * base_u;
                let sy = horizon_y - (base_u * PI).sin() * (h - 7.0);
                fill_dot(
                    point(px(sx), px(sy)),
                    6.0 + 2.0 * hover,
                    p.temp_warm.opacity(0.22 + 0.18 * hover),
                    window,
                );
                fill_dot(
                    point(px(sx), px(sy)),
                    3.3 + 0.5 * hover,
                    p.temp_warm,
                    window,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        ComfortBand, HumidityBand, STANDARD_PRESSURE_HPA, parse_wind_flow_radians,
        parse_wind_power_level, pressure_baseline_status,
    };
    use crate::style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    #[test]
    fn comfort_and_humidity_bands_align_with_human_perception_thresholds() {
        assert_eq!(ComfortBand::from_feels_like(4.0), ComfortBand::Cold);
        assert_eq!(ComfortBand::from_feels_like(15.0), ComfortBand::Cool);
        assert_eq!(ComfortBand::from_feels_like(22.5), ComfortBand::Comfortable);
        assert_eq!(ComfortBand::from_feels_like(29.0), ComfortBand::Warm);
        assert_eq!(ComfortBand::from_feels_like(35.0), ComfortBand::Hot);

        assert_eq!(HumidityBand::from_percent(28.0), HumidityBand::Dry);
        assert_eq!(HumidityBand::from_percent(52.0), HumidityBand::Comfortable);
        assert_eq!(HumidityBand::from_percent(78.0), HumidityBand::Humid);
    }

    #[test]
    fn pressure_baseline_and_wind_parsers_handle_standard_high_low_and_cardinals() {
        let p = Palette::new(false, WeatherAtmosphere::Clear);
        let (_, std_lbl, std_col) = pressure_baseline_status(STANDARD_PRESSURE_HPA + 1.0, p);
        assert_eq!(std_lbl, "标准气压");
        assert_eq!(std_col, p.success);

        let (hi_d, hi_lbl, hi_col) = pressure_baseline_status(1024.0, p);
        assert!(hi_d > 10.0 && hi_lbl.starts_with('+') && hi_col == p.accent);

        let (lo_d, lo_lbl, lo_col) = pressure_baseline_status(1001.0, p);
        assert!(lo_d < -10.0 && lo_lbl.starts_with('-') && lo_col == p.temp_warm);

        assert!(parse_wind_flow_radians(Some("东南风")).is_some());
        assert!(parse_wind_flow_radians(Some("北风")).is_some());
        assert!(parse_wind_flow_radians(Some("静风")).is_none());
        assert!((parse_wind_power_level(Some("3-4级"), None) - 3.5).abs() < 1e-4);
        assert!(parse_wind_power_level(Some("3级"), Some(6.6)) > 2.5);
    }
}
