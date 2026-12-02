//! Apple Weather-inspired atmospheric hero, severity-coded alerts, 4×2 observation Bento tiles,
//! proportional multi-day temperature range bars, AQI spectrum card, and 12-month climate strip.
use crate::style::{
    Layout, Palette, display_temp, glass_card, heading_lg, kit_icon, label, mix, section_header,
    tabular,
};
use chrono::Datelike;
use gpui_kit::{prelude::*, *};
use weather_gui_core::presentation::{
    air::{AirPollutants, PollutantReading, pollutant_readings},
    date::{LocalCalendarDay, multi_day_date_label},
    weather::{usable_weather_description, weather_asset},
};
use weather_schema::WeatherSnapshot;

pub(crate) fn description(snapshot: Option<&WeatherSnapshot>) -> Option<&str> {
    let real = snapshot.and_then(|s| s.real.as_ref());
    let first = snapshot
        .and_then(|s| s.predict.as_ref())
        .and_then(|p| p.days.first());
    usable_weather_description([
        real.and_then(|r| r.info.as_deref()),
        first.and_then(|d| d.day_info.as_deref()),
        first.and_then(|d| d.night_info.as_deref()),
    ])
}

pub(crate) fn value(n: Option<f64>, suffix: &str, digits: usize) -> String {
    let Some(n) = n.filter(|v| v.is_finite()) else {
        return "—".into();
    };
    let normalized = if n == 0.0 { 0.0 } else { n };
    format!("{normalized:.digits$}{suffix}")
}

fn plain(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("—")
        .to_owned()
}

pub(crate) fn parse_temp(value: Option<&str>) -> Option<f64> {
    let raw = value?.trim();
    let trimmed = raw
        .strip_suffix('℃')
        .or_else(|| raw.strip_suffix("°C"))
        .or_else(|| raw.strip_suffix('°'))
        .unwrap_or(raw)
        .trim();
    trimmed.parse::<f64>().ok().filter(|n| n.is_finite())
}

pub(crate) fn forecast_temperature(value: Option<&str>) -> String {
    let Some(value) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return "—".into();
    };
    if let Some(v) = value.strip_suffix('℃') {
        format!("{v}°")
    } else if value.ends_with('°') {
        value.into()
    } else {
        format!("{value}°")
    }
}

pub(crate) fn high_low(snapshot: Option<&WeatherSnapshot>) -> String {
    let day = snapshot
        .and_then(|s| s.predict.as_ref())
        .and_then(|p| p.days.first());
    format!(
        "最高 {}   最低 {}",
        forecast_temperature(day.and_then(|d| d.day_temperature.as_deref())),
        forecast_temperature(day.and_then(|d| d.night_temperature.as_deref()))
    )
}

pub(crate) fn compact_high_low(snapshot: Option<&WeatherSnapshot>) -> String {
    let day = snapshot
        .and_then(|s| s.predict.as_ref())
        .and_then(|p| p.days.first());
    format!(
        "高 {}  低 {}",
        forecast_temperature(day.and_then(|d| d.day_temperature.as_deref())),
        forecast_temperature(day.and_then(|d| d.night_temperature.as_deref()))
    )
}

fn joined(values: impl IntoIterator<Item = Option<impl AsRef<str>>>) -> String {
    let parts: Vec<String> = values
        .into_iter()
        .flatten()
        .map(|s| s.as_ref().trim().to_owned())
        .filter(|s| !s.is_empty())
        .collect();
    if parts.is_empty() {
        "—".into()
    } else {
        parts.join(" ")
    }
}

fn alert_title(alert: &weather_schema::WeatherAlert) -> String {
    let title = [alert.alert.as_deref(), alert.signal_level.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if title.is_empty() {
        "气象预警".into()
    } else {
        title
    }
}

/// Maps NMC signal levels (红 / 橙 / 黄 / 蓝) to semantic Apple alert colors.
fn alert_severity_color(level: Option<&str>, p: Palette) -> Hsla {
    let s = level.unwrap_or_default();
    if s.contains("红") || s.eq_ignore_ascii_case("red") {
        p.danger
    } else if s.contains("橙") || s.eq_ignore_ascii_case("orange") {
        p.temp_warm
    } else if s.contains("蓝") || s.eq_ignore_ascii_case("blue") {
        p.accent
    } else {
        p.warning
    }
}

fn alert_location(alert: &weather_schema::WeatherAlert) -> String {
    let mut parts = Vec::new();
    for value in [alert.province.as_deref(), alert.city.as_deref()]
        .into_iter()
        .flatten()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if !parts.contains(&value) {
            parts.push(value);
        }
    }
    parts.join(" · ")
}

fn forecast_wind(day: Option<&weather_schema::ForecastDay>) -> String {
    let wind = [
        day.and_then(|d| {
            d.day_wind_direct
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    d.wind_direct
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
        }),
        day.and_then(|d| {
            d.day_wind_power
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| {
                    d.wind_power
                        .as_deref()
                        .map(str::trim)
                        .filter(|s| !s.is_empty())
                })
        }),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" ");
    if wind.is_empty() { "—".into() } else { wind }
}

fn day_condition_text(day: Option<&weather_schema::ForecastDay>) -> String {
    let d_info = usable_weather_description([day.and_then(|d| d.day_info.as_deref())]);
    let n_info = usable_weather_description([day.and_then(|d| d.night_info.as_deref())]);
    match (d_info, n_info) {
        (Some(a), Some(b)) if a != b => format!("{a}转{b}"),
        (Some(a), _) | (None, Some(a)) => a.to_owned(),
        (None, None) => "—".into(),
    }
}

/// Normalizes multi-day forecast labels so every row renders a concise 2–3 character label
/// (`今天` / `明天` / `昨天` / `星期X`) instead of falling back to 10-char ISO dates beyond 7 days.
fn forecast_weekday_label(date_str: Option<&str>, today: Option<LocalCalendarDay>) -> String {
    let base = multi_day_date_label(date_str, today);
    if base.len() == 10
        && let Ok(parsed) = chrono::NaiveDate::parse_from_str(&base, "%Y-%m-%d")
    {
        return [
            "星期日",
            "星期一",
            "星期二",
            "星期三",
            "星期四",
            "星期五",
            "星期六",
        ][parsed.weekday().num_days_from_sunday() as usize]
            .into();
    }
    base
}

pub(crate) fn clock_time(value: Option<&str>) -> String {
    let bytes = value.unwrap_or_default().as_bytes();
    for start in 0..bytes.len() {
        for hour_len in [2, 1] {
            let colon = start + hour_len;
            if colon + 2 >= bytes.len()
                || bytes[colon] != b':'
                || !bytes[start..colon].iter().all(u8::is_ascii_digit)
                || !bytes[colon + 1..colon + 3].iter().all(u8::is_ascii_digit)
            {
                continue;
            }
            let number = |slice: &[u8]| slice.iter().fold(0u32, |n, b| n * 10 + (b - b'0') as u32);
            let h = number(&bytes[start..colon]);
            let m = number(&bytes[colon + 1..colon + 3]);
            let seconds = if colon + 5 < bytes.len()
                && bytes[colon + 3] == b':'
                && bytes[colon + 4..colon + 6].iter().all(u8::is_ascii_digit)
            {
                number(&bytes[colon + 4..colon + 6])
            } else {
                0
            };
            return if h <= 23 && m <= 59 && seconds <= 59 {
                format!("{h:02}:{m:02}")
            } else {
                "—".into()
            };
        }
    }
    "—".into()
}

#[cfg(test)]
pub(crate) fn metrics(
    snapshot: Option<&WeatherSnapshot>,
) -> [(&'static str, &'static str, String); 8] {
    let real = snapshot.and_then(|s| s.real.as_ref());
    let pressure = real
        .and_then(|r| r.air_pressure)
        .filter(|v| v.is_finite())
        .or_else(|| {
            snapshot.and_then(|s| {
                s.passedchart
                    .iter()
                    .find_map(|p| p.pressure.filter(|v| v.is_finite()))
            })
        });
    [
        (
            "thermometer",
            "体感温度",
            value(real.and_then(|r| r.feel_temperature), "°", 1),
        ),
        (
            "droplets",
            "相对湿度",
            value(real.and_then(|r| r.humidity), "%", 0),
        ),
        (
            "cloud-rain",
            "实时降水",
            value(real.and_then(|r| r.rain), " mm", 1),
        ),
        ("gauge", "大气压强", value(pressure, " hPa", 0)),
        (
            "compass",
            "风向风力",
            joined([
                real.and_then(|r| r.wind_direct.as_deref()),
                real.and_then(|r| r.wind_power.as_deref()),
            ]),
        ),
        (
            "wind",
            "实时风速",
            value(real.and_then(|r| r.wind_speed), " m/s", 1),
        ),
        (
            "sunrise",
            "日出时间",
            clock_time(real.and_then(|r| r.sunrise.as_deref())),
        ),
        (
            "sunset",
            "日落时间",
            clock_time(real.and_then(|r| r.sunset.as_deref())),
        ),
    ]
}

fn aqi_presentation(reading: Option<f64>, p: Palette) -> (String, Hsla) {
    let reading = reading.filter(|n| n.is_finite());
    let color = match reading {
        None => p.muted,
        Some(n) if n <= 50. => p.success,
        Some(n) if n <= 100. => p.warning,
        Some(n) if n <= 150. => p.temp_warm,
        Some(_) => p.danger,
    };
    (
        reading
            .map(|n| format!("{n:.0}"))
            .unwrap_or_else(|| "—".into()),
        color,
    )
}

fn format_pollutant_value(reading: PollutantReading) -> String {
    let Some(n) = reading.reading.filter(|v| v.is_finite()) else {
        return "—".into();
    };
    let rounded = (n * 10.).round() / 10.;
    let s = format!("{rounded:.1}");
    s.strip_suffix(".0").unwrap_or(&s).to_owned()
}

fn available_pollutant_readings(air: Option<&AirPollutants>) -> Vec<PollutantReading> {
    pollutant_readings(air)
        .into_iter()
        .filter(|r| r.reading.is_some_and(|v| v.is_finite() && v >= 0.0))
        .collect()
}

fn aqi_guidance_text(aqi: Option<f64>) -> &'static str {
    match aqi.filter(|v| v.is_finite()) {
        None => "当前站点暂未提供实时空气质量细分数据",
        Some(n) if n <= 50. => "空气清新，基本无空气污染，适宜各类户外活动",
        Some(n) if n <= 100. => "空气质量尚可，极少数异常敏感人群建议适度减少剧烈户外运动",
        Some(n) if n <= 150. => "敏感人群建议减少长时间或高强度户外活动",
        Some(_) => "空气污染较明显，建议减少户外停留并做好防护",
    }
}

/// Proportional range bar (`low..high` within `domain_min..domain_max`), optionally showing a
/// live current-temperature dot (`current`) on today's row.
fn range_bar(
    low: Option<f64>,
    high: Option<f64>,
    current: Option<f64>,
    domain: Option<(f64, f64)>,
    height: f32,
    min_track_width: f32,
    p: Palette,
) -> Div {
    let track = div()
        .relative()
        .flex_1()
        .min_w(px(min_track_width))
        .h(px(height))
        .rounded_full()
        .bg(p.fill_subtle);

    let (Some(lo), Some(hi), Some((d_min, d_max))) = (low, high, domain) else {
        return track;
    };
    let actual_lo = lo.min(hi);
    let actual_hi = lo.max(hi);
    let span = (d_max - d_min).max(1.0);
    let start_frac = ((actual_lo - d_min) / span).clamp(0.0, 0.94) as f32;
    let end_frac = ((actual_hi - d_min) / span).clamp(f64::from(start_frac + 0.06), 1.0) as f32;
    let width_frac = (end_frac - start_frac).clamp(0.06, 1.0 - start_frac);

    track
        .child(
            div()
                .absolute()
                .top_0()
                .bottom_0()
                .left(relative(start_frac))
                .w(relative(width_frac))
                .rounded_full()
                .bg(linear_gradient(
                    90.,
                    linear_color_stop(p.temp_cool, 0.),
                    linear_color_stop(p.temp_warm, 1.),
                )),
        )
        .when_some(current.filter(|v| v.is_finite()), |t, curr| {
            let dot_frac = ((curr - d_min) / span).clamp(0.02, 0.98) as f32;
            let dot_size = height + 4.;
            t.child(
                div()
                    .absolute()
                    .top(px(-2.))
                    .left(relative(dot_frac))
                    .ml(px(-dot_size / 2.))
                    .size(px(dot_size))
                    .rounded_full()
                    .bg(rgb(0xFFFFFF))
                    .border_2()
                    .border_color(if p.dark { p.bg } else { p.text }),
            )
        })
}

fn air_card(snapshot: Option<&WeatherSnapshot>, p: Palette) -> Div {
    let air = snapshot.and_then(|s| s.air.as_ref());
    let raw_aqi = air.and_then(|a| a.aqi).filter(|n| n.is_finite());
    let (aqi_text, aqi_color) = aqi_presentation(raw_aqi, p);
    let category = air
        .and_then(|a| {
            a.category
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .or_else(|| a.level.as_deref().map(str::trim).filter(|s| !s.is_empty()))
        })
        .unwrap_or("暂无评级");
    let primary_raw = air
        .and_then(|a| a.primary_pollutant.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != "-" && *s != "—" && *s != "无");
    let publish = air
        .and_then(|a| a.publish_time.as_deref())
        .map(|t| clock_time(Some(t)))
        .filter(|t| t != "—")
        .unwrap_or_default();

    let pollutants = air.map(|a| AirPollutants {
        pm2_5: a.pm2_5,
        pm10: a.pm10,
        no2: a.no2,
        so2: a.so2,
        co: a.co,
        o3: a.o3,
    });
    let present_pollutants = available_pollutant_readings(pollutants.as_ref());
    let has_breakdown = !present_pollutants.is_empty();
    let primary_text = primary_raw
        .map(|s| format!("首要污染物 {s}"))
        .or_else(|| has_breakdown.then(|| "无首要污染物".into()));

    glass_card(p)
        .h_full()
        .overflow_hidden()
        .flex()
        .flex_col()
        .justify_between()
        .gap(px(14.))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .min_w_0()
                .child(section_header("wind", "空气质量", p))
                .when(!publish.is_empty(), |d| {
                    d.child(
                        tabular(publish, 11., 450.)
                            .whitespace_nowrap()
                            .text_color(p.muted),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_baseline()
                .justify_between()
                .gap(px(10.))
                .min_w_0()
                .child(
                    div()
                        .flex()
                        .items_baseline()
                        .gap(px(10.))
                        .child(
                            tabular(aqi_text, if has_breakdown { 34. } else { 40. }, 620.)
                                .line_height(relative(1.0))
                                .text_color(aqi_color),
                        )
                        .child(label(category.to_owned(), 15., 600.).text_color(p.text)),
                )
                .when_some(primary_text, |row, primary| {
                    row.child(label(primary, 11.5, 450.).text_color(p.muted))
                }),
        )
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(6.))
                .child(
                    // Apple Weather AQI Spectrum Track
                    div()
                        .relative()
                        .w_full()
                        .h(px(6.))
                        .rounded_full()
                        .bg(linear_gradient(
                            90.,
                            linear_color_stop(p.success, 0.0),
                            linear_color_stop(p.danger, 1.0),
                        ))
                        .when_some(raw_aqi, |bar, aqi| {
                            let frac = (aqi / 300.0).clamp(0.02, 0.98) as f32;
                            bar.child(
                                div()
                                    .absolute()
                                    .top(px(-2.5))
                                    .left(relative(frac))
                                    .ml(px(-5.5))
                                    .size(px(11.))
                                    .rounded_full()
                                    .bg(rgb(0xFFFFFF))
                                    .border_2()
                                    .border_color(aqi_color),
                            )
                        }),
                )
                .when(!has_breakdown, |col| {
                    col.child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(tabular("0 优", 10., 450.).text_color(p.muted))
                            .child(tabular("50 良", 10., 450.).text_color(p.muted))
                            .child(tabular("100 轻度", 10., 450.).text_color(p.muted))
                            .child(tabular("200+ 重度", 10., 450.).text_color(p.muted)),
                    )
                }),
        )
        .when(has_breakdown, |card| {
            let cols = present_pollutants.len().clamp(1, 3) as u16;
            card.child(div().grid().grid_cols(cols).gap(px(8.)).children(
                present_pollutants.into_iter().map(|r| {
                    let val = format_pollutant_value(r);
                    div()
                        .min_w_0()
                        .px(px(10.))
                        .py(px(7.))
                        .rounded(px(9.))
                        .bg(p.fill_subtle)
                        .flex()
                        .flex_col()
                        .gap(px(3.))
                        .child(label(r.label, 10.5, 500.).truncate().text_color(p.muted))
                        .child(
                            div()
                                .flex()
                                .items_baseline()
                                .gap(px(3.))
                                .min_w_0()
                                .child(tabular(val, 13., 600.).text_color(p.text))
                                .child(label(r.unit, 9.5, 420.).truncate().text_color(p.muted)),
                        )
                }),
            ))
        })
        .when(!has_breakdown, |card| {
            card.child(
                label(aqi_guidance_text(raw_aqi), 12., 430.)
                    .line_height(relative(1.5))
                    .text_color(p.text_secondary),
            )
        })
}

fn forecast_days(
    snapshot: Option<&WeatherSnapshot>,
    loading: bool,
) -> Vec<Option<&weather_schema::ForecastDay>> {
    if snapshot.is_none() && loading {
        vec![None; 6]
    } else {
        snapshot
            .and_then(|s| s.predict.as_ref())
            .map(|p| p.days.iter().map(Some).collect())
            .unwrap_or_default()
    }
}

/// Compact live weather preview card rendered inside the city search modal.
pub(crate) fn render_preview(
    snapshot: Option<&WeatherSnapshot>,
    station_name: Option<&str>,
    loading: bool,
    p: Palette,
) -> Div {
    let real = snapshot.and_then(|s| s.real.as_ref());
    let desc = description(snapshot);
    let title = snapshot
        .and_then(|s| s.station.as_ref())
        .map(|s| s.name.as_str())
        .or(station_name)
        .unwrap_or("预览站点")
        .to_owned();
    let temp = value(real.and_then(|r| r.temperature), "°", 1);
    let (aqi_val, aqi_col) =
        aqi_presentation(snapshot.and_then(|s| s.air.as_ref()).and_then(|a| a.aqi), p);

    div()
        .p(px(16.))
        .rounded(px(12.))
        .border_1()
        .border_color(p.border_strong)
        .bg(p.fill_subtle)
        .flex()
        .items_center()
        .justify_between()
        .gap(px(16.))
        .child(
            div()
                .flex()
                .flex_col()
                .gap(px(5.))
                .min_w_0()
                .child(label(title, 15., 630.).text_color(p.text))
                .child(
                    label(
                        if loading && snapshot.is_none() {
                            "正在读取实时气象数据…".into()
                        } else {
                            format!("{} · {}", plain(desc), high_low(snapshot))
                        },
                        12.5,
                        450.,
                    )
                    .text_color(p.text_secondary),
                )
                .when(snapshot.is_some(), |d| {
                    d.child(
                        label(
                            format!(
                                "湿度 {} · 风向 {} · AQI {}",
                                value(real.and_then(|r| r.humidity), "%", 0),
                                joined([
                                    real.and_then(|r| r.wind_direct.as_deref()),
                                    real.and_then(|r| r.wind_power.as_deref()),
                                ]),
                                aqi_val
                            ),
                            11.5,
                            430.,
                        )
                        .text_color(if aqi_val != "—" {
                            aqi_col
                        } else {
                            p.muted
                        }),
                    )
                }),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.))
                .flex_shrink_0()
                .child(
                    img(weather_asset(desc))
                        .size(px(40.))
                        .object_fit(ObjectFit::Contain),
                )
                .child(display_temp(temp, 36.).text_color(p.text)),
        )
}

pub(crate) struct RenderInput<'a> {
    pub snapshot: Option<&'a WeatherSnapshot>,
    pub station: Option<&'a str>,
    pub loading: bool,
    pub layout: Layout,
    pub palette: Palette,
    pub animation_speed: weather_gui_core::AnimationSpeed,
}

pub(crate) fn render(
    input: RenderInput<'_>,
    _forecast_scroll: ScrollHandle,
    recent_chart: AnyElement,
    window: &mut Window,
    cx: &mut App,
) -> Div {
    let RenderInput {
        snapshot,
        station,
        loading,
        layout,
        palette: p,
        animation_speed,
    } = input;

    let desc = description(snapshot);
    let real = snapshot.and_then(|s| s.real.as_ref());
    let current_temp = real.and_then(|r| r.temperature).filter(|v| v.is_finite());

    let chips: Vec<(&'static str, String)> = [
        (
            "sparkles",
            real.and_then(|r| r.comfort_label.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|s| format!("体感{s}")),
        ),
        (
            "wind",
            snapshot.and_then(|s| s.air.as_ref()).and_then(|a| {
                let cat = a
                    .category
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .or_else(|| a.level.as_deref().map(str::trim).filter(|s| !s.is_empty()))?;
                Some(match a.aqi.filter(|n| n.is_finite()) {
                    Some(n) => format!("空气{cat} · {n:.0}"),
                    None => format!("空气{cat}"),
                })
            }),
        ),
    ]
    .into_iter()
    .filter_map(|(icon, text)| text.map(|t| (icon, t)))
    .collect();

    let publish_label = real
        .and_then(|r| r.publish_time.as_deref())
        .map(|s| {
            let hm = clock_time(Some(s));
            if hm != "—" {
                format!("观测于 {hm}")
            } else {
                format!("观测时间 {s}")
            }
        })
        .unwrap_or_else(|| {
            if loading {
                "正在更新天气实况…".into()
            } else {
                "等待天气实况数据".into()
            }
        });

    // 1. Open Atmospheric Hero — breathes freely on the sky canvas without a heavy box.
    let hero = div()
        .pt(px(8.))
        .pb(px(22.))
        .px(px(4.))
        .flex()
        .items_center()
        .justify_between()
        .gap(px(24.))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(heading_lg(
                            snapshot
                                .and_then(|s| s.station.as_ref())
                                .map(|s| s.name.as_str())
                                .or(station)
                                .unwrap_or("—")
                                .to_owned(),
                            layout.location_size,
                        ))
                        .when(snapshot.is_some_and(|s| s.stale), |d| {
                            d.child(
                                label("缓存数据", 11., 600.)
                                    .px(px(8.))
                                    .py(px(3.))
                                    .rounded_full()
                                    .bg(p.warning.opacity(0.15))
                                    .text_color(p.warning),
                            )
                        }),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .items_end()
                        .flex_wrap()
                        .gap(px(18.))
                        .child(
                            display_temp(value(current_temp, "°", 1), layout.temperature_size)
                                .text_color(p.text),
                        )
                        .child(
                            div()
                                .pb(px((layout.temperature_size * 0.13).round()))
                                .flex()
                                .flex_col()
                                .gap(px(5.))
                                .child(
                                    label(plain(desc), 20., 600.)
                                        .line_height(relative(1.15))
                                        .text_color(p.text),
                                )
                                .child(
                                    tabular(high_low(snapshot), 14.5, 500.)
                                        .line_height(relative(1.15))
                                        .text_color(p.text_secondary),
                                ),
                        ),
                )
                .child(
                    div()
                        .mt(px(14.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .children(chips.into_iter().map(|(icon_name, chip_text)| {
                            div()
                                .flex()
                                .items_center()
                                .gap(px(5.))
                                .px(px(10.))
                                .py(px(4.5))
                                .rounded_full()
                                .bg(p.card)
                                .border_1()
                                .border_color(p.border)
                                .child(kit_icon(icon_name, 12.5).text_color(p.accent))
                                .child(label(chip_text, 11.5, 550.).text_color(p.text_secondary))
                        }))
                        .child(label(publish_label, 11.5, 430.).text_color(p.muted)),
                ),
        )
        .child(
            div()
                .id("weather-icon-wrap")
                .role(Role::Image)
                .aria_label(format!(
                    "当前天气：{}",
                    desc.unwrap_or(if loading {
                        "天气信息加载中"
                    } else {
                        "暂无天气信息"
                    })
                ))
                .flex_shrink_0()
                .mr(px(if layout.compact { 4. } else { 14. }))
                .child(crate::hero_scene::render(
                    desc,
                    layout.weather_size,
                    p,
                    animation_speed,
                    window,
                    cx,
                )),
        );

    let alerts = real.map(|r| r.alerts.as_slice()).unwrap_or_default();
    let forecast = snapshot.and_then(|s| s.predict.as_ref());
    let days = forecast_days(snapshot, loading);

    // Compute multi-day temperature domain for proportional range bars
    let mut day_extents: Option<(f64, f64)> = None;
    let mut push_bound = |v: f64| {
        day_extents = Some(match day_extents {
            Some((lo, hi)) => (lo.min(v), hi.max(v)),
            None => (v, v),
        });
    };
    if let Some(curr) = current_temp {
        push_bound(curr);
    }
    for d in days.iter().flatten() {
        if let Some(hi) = parse_temp(d.day_temperature.as_deref()) {
            push_bound(hi);
        }
        if let Some(lo) = parse_temp(d.night_temperature.as_deref()) {
            push_bound(lo);
        }
    }

    let now = chrono::Local::now();
    let today = LocalCalendarDay::new(now.year(), now.month(), now.day());

    div()
        .flex()
        .flex_col()
        .gap(px(16.))
        .child(hero)
        // 2. Active Weather Alerts (color-coded by NMC signal severity)
        .when(!alerts.is_empty(), |d| {
            let lead_color =
                alert_severity_color(alerts.first().and_then(|a| a.signal_level.as_deref()), p);
            d.child(
                glass_card(p)
                    .border_color(lead_color.opacity(0.36))
                    .bg(mix(p.card, lead_color, 0.06))
                    .flex()
                    .flex_col()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(kit_icon("triangle-alert", 15.).text_color(lead_color))
                            .child(label("生效气象预警", 13., 620.).text_color(lead_color)),
                    )
                    .children(alerts.iter().enumerate().map(|(idx, a)| {
                        let color = alert_severity_color(a.signal_level.as_deref(), p);
                        let loc = alert_location(a);
                        div()
                            .when(idx > 0, |r| {
                                r.pt(px(12.)).border_t_1().border_color(p.border)
                            })
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .flex_wrap()
                                    .gap(px(8.))
                                    .child(label(alert_title(a), 14., 650.).text_color(p.text))
                                    .child(
                                        label(
                                            if a.inherited {
                                                "上级台站"
                                            } else {
                                                "本站发布"
                                            },
                                            10.5,
                                            600.,
                                        )
                                        .px(px(7.))
                                        .py(px(2.))
                                        .rounded_full()
                                        .bg(color.opacity(0.14))
                                        .text_color(color),
                                    )
                                    .when(!loc.is_empty(), |r| {
                                        r.child(label(loc, 11.5, 430.).text_color(p.muted))
                                    }),
                            )
                            .child(
                                label(plain(a.issue_content.as_deref()), 12.5, 430.)
                                    .line_height(relative(1.6))
                                    .text_color(p.text_secondary),
                            )
                            .when_some(
                                a.prevention
                                    .as_deref()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .map(str::to_owned),
                                |r, guide| {
                                    r.child(
                                        label(format!("防御指南：{guide}"), 11.5, 430.)
                                            .line_height(relative(1.5))
                                            .text_color(p.muted),
                                    )
                                },
                            )
                    })),
            )
        })
        // 3. 8 Real-Time Observation Metrics in a 4×2 Interactive Apple Bento Grid
        .child(crate::metric_tiles::render_grid(
            snapshot,
            layout.metric_columns,
            p,
            animation_speed,
            window,
            cx,
        ))
        // 4. Apple Weather Multi-Day Forecast List with Proportional Range Bars
        .child(
            glass_card(p)
                .id("forecast-list")
                .flex()
                .flex_col()
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .mb(px(10.))
                        .child(section_header("calendar-days", "未来天气预报", p))
                        .when_some(
                            forecast
                                .and_then(|f| f.publish_time.as_deref())
                                .filter(|s| !s.trim().is_empty())
                                .map(|s| format!("发布于 {}", clock_time(Some(s)))),
                            |d, pub_time| d.child(label(pub_time, 11., 430.).text_color(p.muted)),
                        ),
                )
                .when(days.is_empty(), |d| {
                    d.child(
                        label("暂无多日预报数据", 12.5, 430.)
                            .py(px(18.))
                            .text_center()
                            .text_color(p.muted),
                    )
                })
                .children(days.into_iter().enumerate().map(|(i, day)| {
                    let info = usable_weather_description([
                        day.and_then(|d| d.day_info.as_deref()),
                        day.and_then(|d| d.night_info.as_deref()),
                    ]);
                    let cond_text = day_condition_text(day);
                    let day_label = forecast_weekday_label(day.map(|d| d.date.as_str()), today);
                    let short_date = day
                        .map(|d| d.date.as_str())
                        .and_then(|s| (s.len() >= 10).then(|| &s[5..10]))
                        .unwrap_or("")
                        .replace('-', "/");
                    let hi_num = parse_temp(day.and_then(|d| d.day_temperature.as_deref()));
                    let lo_num = parse_temp(day.and_then(|d| d.night_temperature.as_deref()));
                    let hi_str =
                        forecast_temperature(day.and_then(|d| d.day_temperature.as_deref()));
                    let lo_str =
                        forecast_temperature(day.and_then(|d| d.night_temperature.as_deref()));
                    let precip = day
                        .and_then(|d| d.precipitation)
                        .filter(|v| v.is_finite() && *v > 0.0);

                    div()
                        .py(px(10.))
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .gap(px(if layout.compact { 10. } else { 16. }))
                        // Equal-width weekday column + aligned MM/DD sub-column
                        .child(
                            div()
                                .w(px(if layout.compact { 52. } else { 94. }))
                                .flex_shrink_0()
                                .flex()
                                .items_baseline()
                                .gap(px(6.))
                                .child(
                                    label(day_label, 13.5, if i == 0 { 650. } else { 520. })
                                        .w(px(46.))
                                        .flex_shrink_0()
                                        .text_color(p.text),
                                )
                                .when(!layout.compact && !short_date.is_empty(), |d| {
                                    d.child(
                                        tabular(short_date, 11.5, 450.)
                                            .w(px(40.))
                                            .flex_shrink_0()
                                            .text_color(p.muted),
                                    )
                                }),
                        )
                        // Icon + condition + optional precip
                        .child(
                            div()
                                .w(px(if layout.compact { 104. } else { 148. }))
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    img(weather_asset(info))
                                        .size(px(26.))
                                        .flex_shrink_0()
                                        .object_fit(ObjectFit::Contain),
                                )
                                .child(
                                    div()
                                        .min_w_0()
                                        .flex()
                                        .flex_col()
                                        .gap(px(2.))
                                        .child(
                                            label(cond_text, 12.5, 520.)
                                                .truncate()
                                                .text_color(p.text_secondary),
                                        )
                                        .when_some(precip, |c, mm| {
                                            c.child(
                                                tabular(format!("{mm:.1} mm"), 10.5, 550.)
                                                    .text_color(p.temp_cool),
                                            )
                                        }),
                                ),
                        )
                        // Min temp + proportional bar + Max temp
                        .child(
                            div()
                                .flex_1()
                                .min_w(px(120.))
                                .flex()
                                .items_center()
                                .gap(px(10.))
                                .child(
                                    tabular(lo_str, 13.5, 500.)
                                        .w(px(36.))
                                        .text_right()
                                        .text_color(p.muted),
                                )
                                .child(range_bar(
                                    lo_num,
                                    hi_num,
                                    (i == 0).then_some(current_temp).flatten(),
                                    day_extents,
                                    6.,
                                    48.,
                                    p,
                                ))
                                .child(tabular(hi_str, 13.5, 620.).w(px(36.)).text_color(p.text)),
                        )
                        // Wind column on non-compact widths
                        .when(!layout.compact, |row| {
                            row.child(
                                label(forecast_wind(day), 11.5, 430.)
                                    .w(px(96.))
                                    .flex_shrink_0()
                                    .text_right()
                                    .truncate()
                                    .text_color(p.muted),
                            )
                        })
                })),
        )
        // 5. Two-Column Bento: Recent Observations Curve + Air Quality
        .child(
            div()
                .grid()
                .grid_cols(if layout.narrow { 1 } else { 2 })
                .gap(px(16.))
                .child(div().id("recent-chart-slot").min_w_0().child(recent_chart))
                .child(air_card(snapshot, p)),
        )
}

/// 12-Month Climate Normals Card with aligned monthly temperature bars and precipitation.
pub(crate) fn climate(snapshot: Option<&WeatherSnapshot>, p: Palette) -> Div {
    let climate = snapshot.and_then(|weather| weather.climate.as_ref());
    let months = climate
        .map(|climate| climate.month.as_slice())
        .unwrap_or_default();

    let mut year_extents: Option<(f64, f64)> = None;
    for m in months.iter().take(12) {
        for v in [m.average_min_temperature, m.average_max_temperature]
            .into_iter()
            .flatten()
            .filter(|v| v.is_finite())
        {
            year_extents = Some(match year_extents {
                Some((lo, hi)) => (lo.min(v), hi.max(v)),
                None => (v, v),
            });
        }
    }

    let month_count = months.len().min(12);

    glass_card(p)
        .overflow_hidden()
        .flex()
        .flex_col()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(10.))
                .mb(px(10.))
                .min_w_0()
                .child(section_header("thermometer-sun", "常年气候均值", p))
                .child(
                    tabular(
                        climate
                            .and_then(|c| c.period.as_deref())
                            .unwrap_or("—")
                            .replace('-', "—"),
                        11.,
                        430.,
                    )
                    .min_w_0()
                    .whitespace_nowrap()
                    .truncate()
                    .text_color(p.muted),
                ),
        )
        .when(months.is_empty(), |d| {
            d.child(
                label("暂无常年气候统计数据", 12.5, 430.)
                    .py(px(28.))
                    .text_center()
                    .text_color(p.muted),
            )
        })
        .when(!months.is_empty(), |d| {
            d.child(div().w_full().min_w_0().flex().flex_col().children(
                months.iter().take(12).enumerate().map(|(idx, month)| {
                    let m_label = month
                        .month
                        .map(|m| format!("{m}月"))
                        .unwrap_or_else(|| "—".into());
                    let lo = month.average_min_temperature.filter(|v| v.is_finite());
                    let hi = month.average_max_temperature.filter(|v| v.is_finite());
                    let precip = value(month.precipitation, " mm", 0);

                    div()
                        .w_full()
                        .min_w_0()
                        .py(px(3.5))
                        .when(idx + 1 < month_count, |r| {
                            r.border_b_1().border_color(p.border.opacity(0.55))
                        })
                        .flex()
                        .items_center()
                        .gap(px(8.))
                        .child(
                            tabular(m_label, 11.5, 580.)
                                .w(px(32.))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_color(p.text),
                        )
                        .child(
                            tabular(value(lo, "°", 0), 11., 450.)
                                .w(px(32.))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .text_color(p.muted),
                        )
                        .child(range_bar(lo, hi, None, year_extents, 4.5, 24., p))
                        .child(
                            tabular(value(hi, "°", 0), 11., 580.)
                                .w(px(32.))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_color(p.text),
                        )
                        .child(
                            tabular(precip, 10.5, 450.)
                                .w(px(52.))
                                .flex_shrink_0()
                                .whitespace_nowrap()
                                .text_right()
                                .text_color(p.temp_cool),
                        )
                }),
            ))
        })
}

#[cfg(test)]
mod tests {
    use super::{
        LocalCalendarDay, alert_location, alert_severity_color, alert_title, aqi_presentation,
        clock_time, compact_high_low, day_condition_text, description, forecast_days,
        forecast_weekday_label, forecast_wind, high_low, metrics, parse_temp, value,
    };
    use crate::style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;
    use weather_schema::{
        ForecastDay, ForecastReport, ObservedWeather, WeatherAlert, WeatherSnapshot,
    };

    #[test]
    fn metrics_and_clock_validation_preserve_zero_negative_and_missing_values() {
        let snapshot = WeatherSnapshot {
            real: Some(ObservedWeather {
                temperature: Some(-2.5),
                feel_temperature: Some(0.),
                humidity: Some(60.4),
                rain: Some(0.),
                air_pressure: Some(f64::NAN),
                wind_speed: Some(f64::INFINITY),
                wind_direct: Some("北风".into()),
                sunrise: Some("2026-11-24 6:08:59".into()),
                sunset: Some("24:00".into()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let m = metrics(Some(&snapshot));
        assert_eq!(
            m.map(|(_, _, v)| v),
            ["0.0°", "60%", "0.0 mm", "—", "北风", "—", "06:08", "—"]
        );
        assert_eq!(
            value(snapshot.real.as_ref().unwrap().temperature, "°", 1),
            "-2.5°"
        );
        assert_eq!(value(Some(-0.0), "°", 1), "0.0°");
        assert!(metrics(None).iter().all(|(_, _, v)| v == "—"));
        for input in [None, Some(""), Some("bad"), Some("12:61"), Some("12:30:60")] {
            assert_eq!(clock_time(input), "—");
        }
        assert_eq!(clock_time(Some("23:59:59")), "23:59");
    }

    #[test]
    fn forecast_description_temperature_and_wind_fallbacks_work_cleanly() {
        let snapshot = WeatherSnapshot {
            real: Some(ObservedWeather {
                info: Some("—".into()),
                ..Default::default()
            }),
            predict: Some(ForecastReport {
                days: vec![ForecastDay {
                    date: "2026-11-24".into(),
                    day_info: Some("晴".into()),
                    night_info: Some("多云".into()),
                    day_temperature: Some(" 12℃ ".into()),
                    night_temperature: Some("-2°".into()),
                    wind_direct: Some("北风".into()),
                    wind_power: Some("3级".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(description(Some(&snapshot)), Some("晴"));
        assert_eq!(high_low(Some(&snapshot)), "最高 12°   最低 -2°");
        assert_eq!(compact_high_low(Some(&snapshot)), "高 12°  低 -2°");
        assert_eq!(
            day_condition_text(snapshot.predict.as_ref().unwrap().days.first()),
            "晴转多云"
        );
        assert_eq!(
            forecast_wind(snapshot.predict.as_ref().unwrap().days.first()),
            "北风 3级"
        );
        assert_eq!(parse_temp(Some("12℃")), Some(12.0));
        assert_eq!(parse_temp(Some("-3.5°")), Some(-3.5));
        assert_eq!(forecast_days(None, true).len(), 6);
        assert!(forecast_days(None, false).is_empty());

        let today = LocalCalendarDay::new(2026, 12, 1);
        assert_eq!(forecast_weekday_label(Some("2026-12-01"), today), "今天");
        assert_eq!(forecast_weekday_label(Some("2026-12-02"), today), "明天");
        assert_eq!(forecast_weekday_label(Some("2026-12-12"), today), "星期六");
    }

    #[test]
    fn alert_severity_and_aqi_bands_map_to_distinct_semantic_colors() {
        let p = Palette::new(false, WeatherAtmosphere::Clear);
        assert_eq!(alert_severity_color(Some("红色"), p), p.danger);
        assert_eq!(alert_severity_color(Some("橙色"), p), p.temp_warm);
        assert_eq!(alert_severity_color(Some("黄色"), p), p.warning);
        assert_eq!(alert_severity_color(Some("蓝色"), p), p.accent);

        assert_eq!(aqi_presentation(Some(35.), p).1, p.success);
        assert_eq!(aqi_presentation(Some(80.), p).1, p.warning);
        assert_eq!(aqi_presentation(Some(125.), p).1, p.temp_warm);
        assert_eq!(aqi_presentation(Some(210.), p).1, p.danger);
        assert_eq!(aqi_presentation(None, p), ("—".into(), p.muted));

        let alert = WeatherAlert {
            province: Some("北京".into()),
            city: Some("北京".into()),
            alert: Some("大风".into()),
            signal_level: Some("黄色".into()),
            ..Default::default()
        };
        assert_eq!(alert_location(&alert), "北京");
        assert_eq!(alert_title(&alert), "大风 · 黄色");
    }

    #[test]
    fn missing_aqi_breakdown_pollutants_are_omitted_instead_of_showing_dashes() {
        use weather_gui_core::presentation::air::AirPollutants;
        assert!(super::available_pollutant_readings(None).is_empty());
        assert!(
            super::available_pollutant_readings(Some(&AirPollutants::default())).is_empty(),
            "when upstream provides no PM2.5/PM10 breakdown, breakdown list must be empty"
        );
        let partial = AirPollutants {
            pm2_5: Some(24.0),
            pm10: Some(-1.0),
            o3: Some(68.0),
            ..Default::default()
        };
        let shown = super::available_pollutant_readings(Some(&partial));
        assert_eq!(shown.len(), 2);
        assert_eq!(shown[0].label, "PM2.5");
        assert_eq!(shown[1].label, "O₃");
    }
}
