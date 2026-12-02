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

/// Continuous rainfall intensity profile (`0 mm` dry state vs drizzle / light / moderate / heavy).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct RainProfile {
    pub is_raining: bool,
    pub badge: Option<&'static str>,
    pub drop_count: usize,
    pub fall_hz: f32,
    pub drop_length: f32,
    pub slant_px: f32,
    pub stroke_width: f32,
    pub ripple_radius: f32,
}

impl RainProfile {
    pub fn from_mm(mm: Option<f64>) -> Self {
        let Some(v) = mm.filter(|v| v.is_finite() && *v >= 0.0) else {
            return Self {
                is_raining: false,
                badge: None,
                drop_count: 0,
                fall_hz: 0.30,
                drop_length: 0.0,
                slant_px: 0.0,
                stroke_width: 0.0,
                ripple_radius: 0.0,
            };
        };
        if v <= 0.01 {
            return Self {
                is_raining: false,
                badge: Some("无降水"),
                drop_count: 0,
                fall_hz: 0.30,
                drop_length: 0.0,
                slant_px: 0.0,
                stroke_width: 0.0,
                ripple_radius: 0.0,
            };
        }
        if v < 0.5 {
            Self {
                is_raining: true,
                badge: Some("零星小雨"),
                drop_count: 2,
                fall_hz: 0.85,
                drop_length: 2.8,
                slant_px: 0.5,
                stroke_width: 1.25,
                ripple_radius: 2.6,
            }
        } else if v < 2.5 {
            let t = ((v - 0.5) / 2.0) as f32;
            Self {
                is_raining: true,
                badge: Some("小雨"),
                drop_count: 3 + usize::from(t >= 0.5),
                fall_hz: 1.10 + 0.35 * t,
                drop_length: 3.6 + 1.0 * t,
                slant_px: 0.8 + 0.6 * t,
                stroke_width: 1.35 + 0.15 * t,
                ripple_radius: 3.2 + 0.8 * t,
            }
        } else if v < 8.0 {
            let t = ((v - 2.5) / 5.5) as f32;
            Self {
                is_raining: true,
                badge: Some("中雨"),
                drop_count: 5 + usize::from(t >= 0.5),
                fall_hz: 1.55 + 0.55 * t,
                drop_length: 4.8 + 1.4 * t,
                slant_px: 1.5 + 0.8 * t,
                stroke_width: 1.55 + 0.20 * t,
                ripple_radius: 4.2 + 1.2 * t,
            }
        } else {
            let t = ((v - 8.0) / 18.0).clamp(0.0, 1.0) as f32;
            Self {
                is_raining: true,
                badge: Some(if v < 16.0 { "大雨" } else { "暴雨" }),
                drop_count: 7 + (t * 2.0).round() as usize,
                fall_hz: 2.20 + 0.95 * t,
                drop_length: 6.4 + 2.2 * t,
                slant_px: 2.4 + 1.2 * t,
                stroke_width: 1.75 + 0.35 * t,
                ripple_radius: 5.5 + 2.0 * t,
            }
        }
    }
}

/// Calibrates laminar streamline traverse frequency (`cycles/sec`) directly from physical wind
/// speed (`m/s`) so light breeze (`轻风`) drifts slowly (`~0.12–0.20 Hz`, 5–8s per pass) even on
/// hover, while strong wind (`劲风`) flows briskly.
pub(crate) fn wind_stream_hz(speed_ms: Option<f64>, hover: f32) -> f32 {
    let Some(ms) = speed_ms.filter(|v| v.is_finite() && *v > 0.15) else {
        return 0.06 * hover;
    };
    let base = (0.08 + 0.042 * (ms as f32).powf(0.90)).clamp(0.10, 0.88);
    base * (1.0 + 0.12 * hover)
}

struct TileHoverState {
    last_frame: Instant,
    hovered: bool,
    hover_at: Option<Instant>,
    flow_phase: f32,
}

impl TileHoverState {
    fn new() -> Self {
        Self {
            last_frame: Instant::now(),
            hovered: false,
            hover_at: None,
            flow_phase: 0.0,
        }
    }
}

#[derive(Clone, Copy)]
enum VisualKind {
    FeelsLike { feels: Option<f64> },
    Humidity { rh: Option<f64> },
    Rain { mm: Option<f64> },
    Pressure { hpa: Option<f64> },
    WindVane { flow_angle: Option<f32>, power: f32 },
    WindStream { speed_ms: Option<f64>, power: f32 },
    SunEvent { sunrise: bool, valid: bool },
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
            visual: VisualKind::FeelsLike { feels: feels_temp },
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
            badge: RainProfile::from_mm(rain).badge.map(|b| {
                let col = match b {
                    "无降水" => p.muted,
                    "零星小雨" | "小雨" => p.temp_cool,
                    "暴雨" => p.warning,
                    _ => p.accent,
                };
                (b.into(), col)
            }),
            visual: VisualKind::Rain { mm: rain },
            ambient_wind: rain.is_some_and(|mm| mm >= 2.5),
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
                if ms <= 0.2 {
                    ("静风".into(), p.muted)
                } else if ms < 3.4 {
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
            ambient_wind: wind_speed.is_some_and(|ms| ms > 0.15),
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

    let hovered = state.update(cx, |s, _| s.hovered);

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

    let hover_clamped = hover_t.clamp(0., 1.25);
    let (flow_phase, hover_elapsed) = state.update(cx, |s, _| {
        let dt = if reduced {
            0.0
        } else {
            now.saturating_duration_since(s.last_frame)
                .as_secs_f32()
                .min(0.05)
                * factor
        };
        s.last_frame = now;
        let phase_hz = match spec.visual {
            VisualKind::WindStream { speed_ms, .. } => wind_stream_hz(speed_ms, hover_clamped),
            VisualKind::WindVane { power, .. } => 0.30 + power * 0.05,
            VisualKind::Rain { mm } => {
                let prof = RainProfile::from_mm(mm);
                if prof.is_raining {
                    prof.fall_hz * (0.85 + 0.15 * hover_clamped)
                } else {
                    prof.fall_hz * hover_clamped
                }
            }
            VisualKind::FeelsLike { .. } => 0.36 * hover_clamped.max(0.15),
            _ => 0.45 * hover_clamped,
        };
        s.flow_phase = (s.flow_phase + dt * phase_hz).rem_euclid(1000.0);
        let he = s.hover_at.filter(|_| !reduced).map_or(0.0, |at| {
            now.saturating_duration_since(at).as_secs_f32() * factor
        });
        (s.flow_phase, he)
    });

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
                        hover_clamped,
                        flow_phase,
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

/// Flat geometric 6-spoke ice crystal (`冰花`) — pure 2D graphic hairlines, zero skeuomorphism.
fn paint_flat_ice_crystal(
    center: Point<Pixels>,
    radius: f32,
    rotation: f32,
    stroke: f32,
    color: Hsla,
    window: &mut Window,
) {
    if radius <= 0.6 || color.a <= 0.004 {
        return;
    }
    for k in 0..3 {
        let a = rotation + k as f32 * (PI / 3.0);
        let (sa, ca) = a.sin_cos();
        stroke_line(
            center - point(px(ca * radius), px(sa * radius)),
            center + point(px(ca * radius), px(sa * radius)),
            stroke,
            color,
            window,
        );
    }
}

/// Flat geometric 4-point star-spark (`✦`) for comfortable thermal balance.
fn paint_flat_spark(
    center: Point<Pixels>,
    arm: f32,
    rotation: f32,
    color: Hsla,
    window: &mut Window,
) {
    if arm <= 0.5 || color.a <= 0.004 {
        return;
    }
    for (k, scale) in [(0usize, 1.0_f32), (1, 1.0), (2, 0.52), (3, 0.52)] {
        let a = rotation
            + match k {
                0 => 0.0,
                1 => PI * 0.5,
                2 => PI * 0.25,
                _ => PI * 0.75,
            };
        let r = arm * scale;
        let (sa, ca) = a.sin_cos();
        stroke_line(
            center - point(px(ca * r), px(sa * r)),
            center + point(px(ca * r), px(sa * r)),
            1.25,
            color,
            window,
        );
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_tile_visual(
    kind: VisualKind,
    bounds: Bounds<Pixels>,
    live_norm: f32,
    hover: f32,
    flow_phase: f32,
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
        VisualKind::FeelsLike { feels } => {
            // Base track (-10°C .. 42°C) + highlighted 18°C..26°C human comfort zone
            let track_h = 4.2 + 0.8 * hover;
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
            let zone_alpha = 0.28 + 0.28 * hover;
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
                let band = ComfortBand::from_feels_like(c);
                let band_col = band.color(p);
                let marker_x = (ox + live_norm * w).clamp(ox + 6., ox + w - 6.);
                let icon_alpha = hover.clamp(0.0, 1.0);
                let rest_dot_alpha = (1.0 - icon_alpha * 1.15).clamp(0.0, 1.0);

                // Band-specific flat geometric hover motifs (non-skeuomorphic planar graphics)
                if icon_alpha > 0.03 {
                    match band {
                        ComfortBand::Cold => {
                            // Drifting 6-spoke flat ice crystals (`冰花`)
                            for i in 0..3 {
                                let ph = (flow_phase * 1.15 + i as f32 * 0.34).rem_euclid(1.0);
                                let span_l = ox + 8.0;
                                let span_r = (marker_x + 28.0).min(ox + w - 8.0).max(span_l + 24.0);
                                let fx = span_l
                                    + (span_r - span_l) * ((i as f32 + 0.35) / 3.0)
                                    + (ph * TAU + i as f32).sin() * 4.5;
                                let fy = oy + 2.5 + ph * (h - 5.0);
                                let alpha = (ph * PI).sin() * 0.85 * icon_alpha;
                                paint_flat_ice_crystal(
                                    point(px(fx), px(fy)),
                                    3.2 + (i % 2) as f32 * 0.7,
                                    ph * PI * 0.65 + i as f32 * 0.5,
                                    1.2,
                                    band_col.opacity(alpha),
                                    window,
                                );
                            }
                        }
                        ComfortBand::Cool => {
                            // Crisp flat cool-breeze chevrons drifting gently
                            for i in 0..3 {
                                let ph = (flow_phase * 1.1 + i as f32 * 0.33).rem_euclid(1.0);
                                let cx_i = (marker_x - 16.0 + i as f32 * 16.0 - ph * 8.0)
                                    .clamp(ox + 6., ox + w - 6.);
                                let cy_i = cy - 6.0 + (i % 2) as f32 * 11.5;
                                let alpha = (ph * PI).sin() * 0.78 * icon_alpha;
                                stroke_line(
                                    point(px(cx_i + 2.6), px(cy_i - 2.4)),
                                    point(px(cx_i), px(cy_i)),
                                    1.25,
                                    band_col.opacity(alpha),
                                    window,
                                );
                                stroke_line(
                                    point(px(cx_i + 2.6), px(cy_i + 2.4)),
                                    point(px(cx_i), px(cy_i)),
                                    1.25,
                                    band_col.opacity(alpha),
                                    window,
                                );
                            }
                        }
                        ComfortBand::Comfortable => {
                            // Crisp flat 4-point star-sparks (`✦`) & comfort bracket ticks
                            for mark in [c_start, c_end] {
                                stroke_line(
                                    point(px(ox + mark), px(cy - 5.2 * icon_alpha)),
                                    point(px(ox + mark), px(cy + 5.2 * icon_alpha)),
                                    1.3,
                                    band_col.opacity(0.65 * icon_alpha),
                                    window,
                                );
                            }
                            for (i, dx) in [-12.0_f32, 12.0].into_iter().enumerate() {
                                let ph = (flow_phase * 1.2 + i as f32 * 0.5).rem_euclid(1.0);
                                let pulse = (ph * PI).sin();
                                let sx = (marker_x + dx).clamp(ox + 6., ox + w - 6.);
                                let sy = cy - 5.5 + (i as f32 * 10.5);
                                paint_flat_spark(
                                    point(px(sx), px(sy)),
                                    2.2 + 1.4 * pulse,
                                    0.0,
                                    band_col.opacity(0.82 * pulse * icon_alpha),
                                    window,
                                );
                            }
                        }
                        ComfortBand::Warm => {
                            // Flat geometric 8-spoke solar ray ticks rotating around the marker
                            let rays = 8usize;
                            let inner_r = 4.6;
                            let outer_r = 6.8 + 1.4 * icon_alpha;
                            for k in 0..rays {
                                let a = flow_phase * 1.4 + (k as f32 / rays as f32) * TAU;
                                let (sa, ca) = a.sin_cos();
                                stroke_line(
                                    point(px(marker_x + ca * inner_r), px(cy + sa * inner_r)),
                                    point(px(marker_x + ca * outer_r), px(cy + sa * outer_r)),
                                    1.25,
                                    band_col.opacity(0.85 * icon_alpha),
                                    window,
                                );
                            }
                        }
                        ComfortBand::Hot => {
                            // Flat vertical sinusoidal thermal shimmer waves rising upward
                            for (i, dx) in [-9.5_f32, 0.0, 9.5].into_iter().enumerate() {
                                let wx_base = (marker_x + dx).clamp(ox + 5., ox + w - 5.);
                                let steps = 7usize;
                                let mut wave =
                                    PathBuilder::stroke(px(if i == 1 { 1.65 } else { 1.30 }));
                                for s in 0..=steps {
                                    let u = s as f32 / steps as f32;
                                    let wy = oy + h - 2.0 - u * (h - 4.0);
                                    let sway = (u * TAU - flow_phase * TAU * 1.8 + i as f32 * 1.4)
                                        .sin()
                                        * 2.1
                                        * icon_alpha;
                                    let pt = point(px(wx_base + sway), px(wy));
                                    if s == 0 {
                                        wave.move_to(pt);
                                    } else {
                                        wave.line_to(pt);
                                    }
                                }
                                if let Ok(built) = wave.build() {
                                    window.paint_path(
                                        built,
                                        band_col.opacity(
                                            (if i == 1 { 0.92 } else { 0.68 }) * icon_alpha,
                                        ),
                                    );
                                }
                            }
                        }
                    }
                }

                // Track knock-out + smooth crossfade from resting dot `·` into the flat center glyph
                fill_dot(point(px(marker_x), px(cy)), 4.8, p.card_elevated, window);
                if rest_dot_alpha > 0.01 {
                    fill_dot(
                        point(px(marker_x), px(cy)),
                        3.2 * (0.55 + 0.45 * rest_dot_alpha),
                        band_col.opacity(rest_dot_alpha),
                        window,
                    );
                }
                if icon_alpha > 0.01 {
                    match band {
                        ComfortBand::Cold => {
                            paint_flat_ice_crystal(
                                point(px(marker_x), px(cy)),
                                3.2 + 1.2 * icon_alpha,
                                flow_phase * 0.8,
                                1.45,
                                band_col.opacity(icon_alpha),
                                window,
                            );
                        }
                        ComfortBand::Cool => {
                            paint_flat_spark(
                                point(px(marker_x), px(cy)),
                                2.8 + 1.1 * icon_alpha,
                                PI * 0.25 + flow_phase * 0.5,
                                band_col.opacity(icon_alpha),
                                window,
                            );
                        }
                        ComfortBand::Comfortable => {
                            paint_flat_spark(
                                point(px(marker_x), px(cy)),
                                3.0 + 1.2 * icon_alpha,
                                0.0,
                                band_col.opacity(icon_alpha),
                                window,
                            );
                        }
                        ComfortBand::Warm => {
                            fill_dot(
                                point(px(marker_x), px(cy)),
                                2.5,
                                band_col.opacity(icon_alpha),
                                window,
                            );
                        }
                        ComfortBand::Hot => {
                            // Center wave already rises cleanly through `(marker_x, cy)`
                        }
                    }
                }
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
            let profile = RainProfile::from_mm(mm);
            if !profile.is_raining {
                // Zero-precipitation state: dry graduated pluviometer baseline + calm clear-sky dome on hover
                let dry_y = cy + 2.0;
                stroke_line(
                    point(px(ox + 2.), px(dry_y)),
                    point(px(ox + w - 2.), px(dry_y)),
                    1.6,
                    p.border_strong,
                    window,
                );
                let sweep_pos = flow_phase.rem_euclid(1.0);
                for frac in [0.04_f32, 0.27, 0.50, 0.73, 0.96] {
                    let tx = ox + w * frac;
                    let is_zero = frac < 0.08;
                    let dist = (frac - sweep_pos).abs();
                    let gleam = (1.0 - dist * 4.5).clamp(0.0, 1.0) * hover;
                    stroke_line(
                        point(px(tx), px(dry_y)),
                        point(
                            px(tx),
                            px(dry_y - if is_zero { 5.5 } else { 3.2 } - gleam * 1.8),
                        ),
                        if is_zero { 1.5 } else { 1.1 },
                        mix(p.border_strong, p.success, gleam * 0.75),
                        window,
                    );
                }
                if mm.is_some() {
                    let zero_x = ox + w * 0.04;
                    fill_dot(point(px(zero_x), px(dry_y)), 3.2, p.card_elevated, window);
                    fill_dot(
                        point(px(zero_x), px(dry_y)),
                        2.1 + 0.4 * hover,
                        mix(p.muted, p.success, hover * 0.8),
                        window,
                    );
                }
                // Flat geometric protective dry-sky arc rising gently on hover (never rain streaks!)
                if hover > 0.03 {
                    let steps = 16usize;
                    let mut dome = PathBuilder::stroke(px(1.35));
                    for i in 0..=steps {
                        let u = i as f32 / steps as f32;
                        let dx = ox + w * (0.16 + 0.68 * u);
                        let dy = dry_y - 3.5 - (u * PI).sin() * (5.2 + 2.8 * hover);
                        if i == 0 {
                            dome.move_to(point(px(dx), px(dy)));
                        } else {
                            dome.line_to(point(px(dx), px(dy)));
                        }
                    }
                    if let Ok(built) = dome.build() {
                        window.paint_path(
                            built,
                            mix(p.text_secondary, p.success, 0.45).opacity(0.55 * hover),
                        );
                    }
                }
            } else {
                // Active precipitation: gauge bar + intensity-scaled falling streaks & surface ripples
                let track_h = 4.5;
                let base_y = cy + 3.5;
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(ox), px(base_y - track_h * 0.5)),
                            size(px(w), px(track_h)),
                        ),
                        p.fill_subtle,
                    )
                    .corner_radii(Corners::all(px(2.5))),
                );
                let fill_w = (w * live_norm).clamp(8., w);
                let rain_col = if profile.badge == Some("暴雨") || profile.badge == Some("大雨")
                {
                    p.accent
                } else {
                    p.temp_cool
                };
                window.paint_quad(
                    fill(
                        Bounds::new(
                            point(px(ox), px(base_y - track_h * 0.5)),
                            size(px(fill_w), px(track_h)),
                        ),
                        rain_col.opacity(0.84),
                    )
                    .corner_radii(Corners::all(px(2.5))),
                );

                let activity = if mm.unwrap_or(0.0) >= 2.5 {
                    hover.max(0.38)
                } else {
                    hover
                };
                if activity > 0.03 && profile.drop_count > 0 {
                    let count = profile.drop_count;
                    for i in 0..count {
                        let stagger = i as f32 / count as f32 + (i % 3) as f32 * 0.07;
                        let ph = (flow_phase + stagger).rem_euclid(1.0);
                        let lane_u = (i as f32 + 0.5) / count as f32;
                        let rx = ox + w * (0.08 + 0.84 * lane_u) - ph * profile.slant_px;
                        let ry = oy + 1.0 + ph * (base_y - oy - profile.drop_length * 0.65);
                        let alpha = (ph * PI).sin().clamp(0., 1.) * 0.82 * activity;
                        stroke_line(
                            point(px(rx), px(ry)),
                            point(
                                px(rx - profile.slant_px * 0.55),
                                px((ry + profile.drop_length).min(base_y)),
                            ),
                            profile.stroke_width,
                            rain_col.opacity(alpha),
                            window,
                        );
                        if ph > 0.76 {
                            let imp = (ph - 0.76) / 0.24;
                            let r_half = profile.ripple_radius * imp;
                            let r_x = rx - profile.slant_px * 0.55;
                            stroke_line(
                                point(px(r_x - r_half), px(base_y - 1.5)),
                                point(px(r_x + r_half), px(base_y - 1.5)),
                                1.15,
                                rain_col.opacity((1.0 - imp) * 0.65 * activity),
                                window,
                            );
                        }
                    }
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
                let flutter = (flow_phase * TAU).sin() * (0.07 + 0.10 * hover + power * 0.012);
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
            // 3 laminar streamlines whose speed is smoothly integrated from physical m/s:
            // light wind (`轻风`) drifts slowly as soft ribbons; strong wind (`劲风`) elongates briskly.
            let ms = speed_ms.unwrap_or(0.0);
            let has_wind = ms > 0.15;
            let wind_norm = (power / 10.0).clamp(0.05, 1.0);
            for (lane, y_off) in [-4.8_f32, 0.0, 4.8].into_iter().enumerate() {
                let y_lane = cy + y_off;
                stroke_line(
                    point(px(ox), px(y_lane)),
                    point(px(ox + w), px(y_lane)),
                    1.05,
                    p.fill_subtle,
                    window,
                );
                if has_wind {
                    let phase = (flow_phase + lane as f32 * 0.33).rem_euclid(1.0);
                    let seg_len =
                        (w * (0.24 + 0.18 * wind_norm + 0.06 * hover)).clamp(16., w * 0.58);
                    let head_x = ox - seg_len + phase * (w + seg_len * 1.35);
                    let x0 = head_x.max(ox);
                    let x1 = (head_x + seg_len).min(ox + w);
                    if x1 > x0 + 3.0 {
                        // Gentle laminar ribbon curve (soft wave in light breeze, tauter in strong wind)
                        let amp = (0.7 + 1.0 * hover) * (1.15 - 0.55 * wind_norm);
                        let steps = 8usize;
                        let mut ribbon = PathBuilder::stroke(px(1.5 + 0.45 * wind_norm));
                        for s in 0..=steps {
                            let u = s as f32 / steps as f32;
                            let rx = x0 + (x1 - x0) * u;
                            let spatial_u = (rx - ox) / w.max(1.0);
                            let wy = y_lane
                                + (spatial_u * TAU * 1.1 - phase * TAU + lane as f32 * 1.7).sin()
                                    * amp;
                            if s == 0 {
                                ribbon.move_to(point(px(rx), px(wy)));
                            } else {
                                ribbon.line_to(point(px(rx), px(wy)));
                            }
                        }
                        if let Ok(built) = ribbon.build() {
                            let edge_fade = (phase * PI).sin().clamp(0.25, 1.0);
                            window.paint_path(
                                built,
                                p.accent.opacity((0.46 + 0.38 * hover) * edge_fade),
                            );
                        }
                    }
                } else if hover > 0.04 {
                    // Calm air (`静风`): stationary gentle breathing highlight along center
                    let breath = (flow_phase * TAU + lane as f32 * 0.9).sin() * 0.5 + 0.5;
                    let pad = w * 0.22;
                    stroke_line(
                        point(px(ox + pad), px(y_lane)),
                        point(px(ox + w - pad), px(y_lane)),
                        1.2,
                        p.muted.opacity((0.20 + 0.25 * breath) * hover),
                        window,
                    );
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
        ComfortBand, HumidityBand, RainProfile, STANDARD_PRESSURE_HPA, parse_wind_flow_radians,
        parse_wind_power_level, pressure_baseline_status, wind_stream_hz,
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
    fn rain_profile_eliminates_raindrops_when_dry_and_scales_monotonically_with_rainfall() {
        let none = RainProfile::from_mm(None);
        assert!(!none.is_raining);
        assert_eq!(none.drop_count, 0);
        assert_eq!(none.badge, None);

        let dry = RainProfile::from_mm(Some(0.0));
        assert!(!dry.is_raining);
        assert_eq!(dry.drop_count, 0);
        assert_eq!(dry.badge, Some("无降水"));

        let drizzle = RainProfile::from_mm(Some(0.2));
        let light = RainProfile::from_mm(Some(1.8));
        let moderate = RainProfile::from_mm(Some(5.5));
        let heavy = RainProfile::from_mm(Some(20.0));
        assert!(drizzle.is_raining && light.is_raining && moderate.is_raining && heavy.is_raining);
        assert!(drizzle.drop_count < light.drop_count);
        assert!(light.drop_count < moderate.drop_count);
        assert!(moderate.drop_count < heavy.drop_count);
        assert!(
            drizzle.fall_hz < light.fall_hz
                && light.fall_hz < moderate.fall_hz
                && moderate.fall_hz < heavy.fall_hz
        );
        assert!(drizzle.drop_length < heavy.drop_length);
    }

    #[test]
    fn light_breeze_streamlines_stay_slow_on_hover_while_gales_accelerate() {
        let calm_hover = wind_stream_hz(Some(0.0), 1.0);
        let light_rest = wind_stream_hz(Some(1.2), 0.0);
        let light_hover = wind_stream_hz(Some(1.2), 1.0);
        let gale_hover = wind_stream_hz(Some(14.0), 1.0);
        assert!(calm_hover < 0.08);
        assert!(
            light_hover < 0.20,
            "light breeze (`轻风`) must remain slow (<0.20 cycles/s, >5s per pass), got {light_hover}"
        );
        assert!(
            (light_hover / light_rest) <= 1.15,
            "hover must not turn light breeze into fast speed lines"
        );
        assert!(gale_hover > light_hover * 3.0);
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
