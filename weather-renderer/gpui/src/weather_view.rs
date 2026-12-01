//! Ordinary weather cards projected from protocol DTOs. No synthetic observations.
use gpui_kit::{prelude::*, *};
use weather_gui_core::presentation::{
    air::{AirPollutants, pollutant_readings},
    weather::usable_weather_description,
};
use weather_schema::WeatherSnapshot;

pub(crate) fn text(value: Option<&str>) -> String {
    usable_weather_description([value])
        .unwrap_or("暂无")
        .to_owned()
}
fn number(value: Option<f64>, unit: &str) -> String {
    value
        .filter(|n| n.is_finite())
        .map(|n| format!("{n:.1}{unit}"))
        .unwrap_or_else(|| "暂无".into())
}
#[derive(Debug, PartialEq)]
pub(crate) struct Card {
    pub title: String,
    pub lines: Vec<String>,
}
fn card(title: impl Into<String>, lines: Vec<String>) -> Card {
    Card {
        title: title.into(),
        lines,
    }
}
pub(crate) fn cards(snapshot: Option<&WeatherSnapshot>) -> Vec<Card> {
    let real = snapshot.and_then(|s| s.real.as_ref());
    let first = snapshot
        .and_then(|s| s.predict.as_ref())
        .and_then(|p| p.days.first());
    let description = usable_weather_description([
        real.and_then(|r| r.info.as_deref()),
        first.and_then(|d| d.day_info.as_deref()),
        first.and_then(|d| d.night_info.as_deref()),
    ]);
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
    let mut result = vec![card(
        "实况天气",
        vec![
            format!(
                "{} · {}",
                number(real.and_then(|r| r.temperature), " °C"),
                text(description)
            ),
            format!(
                "最高 {} °C · 最低 {} °C",
                text(first.and_then(|d| d.day_temperature.as_deref())),
                text(first.and_then(|d| d.night_temperature.as_deref()))
            ),
            format!(
                "观测时间：{}",
                text(real.and_then(|r| r.publish_time.as_deref()))
            ),
            format!(
                "体感 {} · 湿度 {} · 降水 {}",
                number(real.and_then(|r| r.feel_temperature), " °C"),
                number(real.and_then(|r| r.humidity), "%"),
                number(real.and_then(|r| r.rain), " mm")
            ),
            format!(
                "气压 {} · 风向风力 {} {} · 风速 {}",
                number(pressure, " hPa"),
                text(real.and_then(|r| r.wind_direct.as_deref())),
                text(real.and_then(|r| r.wind_power.as_deref())),
                number(real.and_then(|r| r.wind_speed), " m/s")
            ),
            format!(
                "日出 {} · 日落 {} · 舒适度 {} {}",
                text(real.and_then(|r| r.sunrise.as_deref())),
                text(real.and_then(|r| r.sunset.as_deref())),
                text(real.and_then(|r| r.comfort_label.as_deref())),
                text(real.and_then(|r| r.comfort_index.as_deref()))
            ),
        ],
    )];
    if let Some(real) = real {
        for alert in &real.alerts {
            result.push(card(
                format!(
                    "天气预警 · {} · {}",
                    text(alert.alert.as_deref()),
                    text(alert.signal_level.as_deref())
                ),
                vec![
                    format!(
                        "{} · {} {}",
                        if alert.inherited {
                            "父级站点"
                        } else {
                            "当前站点"
                        },
                        text(alert.province.as_deref()),
                        text(alert.city.as_deref())
                    ),
                    text(alert.issue_content.as_deref()),
                    format!("防御建议：{}", text(alert.prevention.as_deref())),
                ],
            ));
        }
    }
    let forecast = snapshot.and_then(|s| s.predict.as_ref());
    let days = forecast.map(|p| p.days.as_slice()).unwrap_or_default();
    let mut lines = vec![format!(
        "发布时间：{}",
        text(forecast.and_then(|p| p.publish_time.as_deref()))
    )];
    for day in days {
        lines.push(format!(
            "{} · 白天 {} {} °C · 夜间 {} {} °C",
            day.date,
            text(day.day_info.as_deref()),
            text(day.day_temperature.as_deref()),
            text(day.night_info.as_deref()),
            text(day.night_temperature.as_deref())
        ));
        lines.push(format!(
            "白天风向风力 {} {} · 夜间 {} {} · 降水 {}",
            text(
                day.day_wind_direct
                    .as_deref()
                    .or(day.wind_direct.as_deref())
            ),
            text(day.day_wind_power.as_deref().or(day.wind_power.as_deref())),
            text(
                day.night_wind_direct
                    .as_deref()
                    .or(day.wind_direct.as_deref())
            ),
            text(
                day.night_wind_power
                    .as_deref()
                    .or(day.wind_power.as_deref())
            ),
            number(day.precipitation, " mm")
        ));
    }
    if days.is_empty() {
        lines.push("暂无预报数据".into());
    }
    result.push(card("未来天气", lines));
    let air = snapshot.and_then(|s| s.air.as_ref());
    let pollutants = air.map(|a| AirPollutants {
        pm2_5: a.pm2_5,
        pm10: a.pm10,
        no2: a.no2,
        so2: a.so2,
        co: a.co,
        o3: a.o3,
    });
    let mut lines = vec![
        format!(
            "AQI {} · {} {} · 首要污染物 {}",
            number(air.and_then(|a| a.aqi), ""),
            text(air.and_then(|a| a.category.as_deref())),
            text(air.and_then(|a| a.level.as_deref())),
            text(air.and_then(|a| a.primary_pollutant.as_deref()))
        ),
        format!(
            "发布时间：{}",
            text(air.and_then(|a| a.publish_time.as_deref()))
        ),
    ];
    lines.extend(
        pollutant_readings(pollutants.as_ref())
            .into_iter()
            .map(|p| format!("{} {}", p.label, number(p.reading, p.unit))),
    );
    result.push(card("空气质量", lines));
    let climate = snapshot.and_then(|s| s.climate.as_ref());
    let mut lines = vec![format!(
        "统计时段：{}",
        text(climate.and_then(|c| c.period.as_deref()))
    )];
    if let Some(climate) = climate {
        for month in &climate.month {
            lines.push(format!(
                "{}月 · 平均最高 {} · 平均最低 {} · 降水 {}",
                month
                    .month
                    .map(|m| m.to_string())
                    .unwrap_or_else(|| "暂无".into()),
                number(month.average_max_temperature, " °C"),
                number(month.average_min_temperature, " °C"),
                number(month.precipitation, " mm")
            ));
        }
    }
    if climate.is_none_or(|c| c.month.is_empty()) {
        lines.push("暂无气候资料".into());
    }
    result.push(card("气候常年值", lines));
    result
}
pub(crate) fn render_preview(snapshot: Option<&WeatherSnapshot>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_4()
        .children(cards(snapshot).into_iter().map(|card| {
            div()
                .border_1()
                .border_color(rgba(0x72989b55))
                .rounded_lg()
                .p_4()
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_xl().child(card.title))
                .children(card.lines.into_iter().map(|line| div().child(line)))
        }))
}
use crate::legacy_style::{Layout, Palette, icon, kicker, label, mix};
use weather_gui_core::presentation::{
    date::{LocalCalendarDay, multi_day_date_label},
    weather::{weather_asset, weather_atmosphere},
};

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
/// Old main.ts toFixed projection, scoped to this view's 0–2 decimal places.
/// Round the exact binary64 rational with integers: multiplying the f64 by
/// 10^digits first would incorrectly move 2.55 / 1.005 onto a midpoint.
fn fixed_weather_number(n: f64, digits: usize) -> String {
    assert!(digits <= 2, "weather precision is limited to 0–2 decimals");
    debug_assert!(n.is_finite());
    if n.abs() >= 1e21 {
        // JS toFixed delegates to Number::toString at this threshold.
        let scientific = format!("{n:e}");
        let (coefficient, exponent) = scientific.split_once('e').expect("scientific notation");
        return format!("{coefficient}e+{exponent}");
    }
    let bits = n.abs().to_bits();
    let biased_exponent = ((bits >> 52) & 0x7ff) as i32;
    let fraction = bits & ((1_u64 << 52) - 1);
    let (significand, exponent) = if biased_exponent == 0 {
        (fraction, -1074)
    } else {
        (fraction | (1_u64 << 52), biased_exponent - 1023 - 52)
    };
    // n * 10^digits = (significand * 5^digits) * 2^(exponent + digits).
    // The numerator fits 58 bits; the result below 1e21 fits u128 at 0–2 dp.
    let numerator = u128::from(significand) * 5_u128.pow(digits as u32);
    let shift = exponent + digits as i32;
    let rounded = if shift >= 0 {
        numerator << shift
    } else if shift <= -128 {
        0
    } else {
        let right = (-shift) as u32;
        let integral = numerator >> right;
        let remainder = numerator & ((1_u128 << right) - 1);
        integral + u128::from(remainder >= (1_u128 << (right - 1)))
    };
    let mut result = format!("{rounded:0width$}", width = digits + 1);
    if digits > 0 {
        result.insert(result.len() - digits, '.');
    }
    // JS treats -0 as +0, but retains the sign of a negative value rounded to 0.
    if n < 0. {
        result.insert(0, '-');
    }
    result
}
pub(crate) fn value(n: Option<f64>, suffix: &str, digits: usize) -> String {
    n.filter(|n| n.is_finite())
        .map(|n| format!("{}{suffix}", fixed_weather_number(n, digits)))
        .unwrap_or_else(|| "—".into())
}
fn plain(value: Option<&str>) -> String {
    value
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("—")
        .to_owned()
}
pub(crate) fn forecast_temperature(value: Option<&str>) -> String {
    let Some(value) = value.map(str::trim).filter(|s| !s.is_empty()) else {
        return "—".into();
    };
    if let Some(value) = value.strip_suffix('℃') {
        format!("{value}°")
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
        "最高 {} · 最低 {}",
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
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" · ");
    if title.is_empty() {
        "天气预警".into()
    } else {
        title
    }
}
fn forecast_wind(day: Option<&weather_schema::ForecastDay>) -> String {
    // JS || falls back for an empty string, not only for an absent field.
    // Unlike the metric joiner, filter(Boolean) must not trim whitespace.
    let wind = [
        day.and_then(|d| {
            d.day_wind_direct
                .as_deref()
                .filter(|s| !s.is_empty())
                .or(d.wind_direct.as_deref())
        }),
        day.and_then(|d| {
            d.day_wind_power
                .as_deref()
                .filter(|s| !s.is_empty())
                .or(d.wind_power.as_deref())
        }),
    ]
    .into_iter()
    .flatten()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" ");
    if wind.is_empty() { "—".into() } else { wind }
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
pub(crate) fn metrics(snapshot: Option<&WeatherSnapshot>) -> [(&'static str, String); 8] {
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
        ("体感", value(real.and_then(|r| r.feel_temperature), "°", 1)),
        ("湿度", value(real.and_then(|r| r.humidity), "%", 0)),
        ("降水", value(real.and_then(|r| r.rain), " mm", 1)),
        ("气压", value(pressure, " hPa", 0)),
        (
            "风向风力",
            joined([
                real.and_then(|r| r.wind_direct.as_deref()),
                real.and_then(|r| r.wind_power.as_deref()),
            ]),
        ),
        ("风速", value(real.and_then(|r| r.wind_speed), " m/s", 1)),
        ("日出", clock_time(real.and_then(|r| r.sunrise.as_deref()))),
        ("日落", clock_time(real.and_then(|r| r.sunset.as_deref()))),
    ]
}
fn hero_weather_image(description: Option<&str>, side: f32, palette: Palette) -> Div {
    let offset = crate::legacy_style::weather_shift(description, side);
    div().relative().size(px(side)).child(
        div()
            .absolute()
            .left(offset.x - px(72.))
            .top(offset.y - px(72.))
            .w(px(side + 144.))
            .h(px(side + 162.))
            .child(crate::weather_material::layer(
                crate::weather_material::Material::WeatherIcon {
                    asset: weather_asset(description),
                },
                palette,
            )),
    )
}

fn weather_image(description: Option<&str>, side: f32) -> Div {
    let offset = crate::legacy_style::weather_shift(description, side);
    div().relative().size(px(side)).child(
        img(weather_asset(description))
            .relative()
            .left(offset.x)
            .top(offset.y)
            .size(px(side))
            .object_fit(ObjectFit::Contain),
    )
}
fn tabular(value: String, size: f32, weight: f32) -> Div {
    label(value, size, weight).font_features(FontFeatures(std::sync::Arc::new(vec![
        ("tnum".into(), 1),
        ("lnum".into(), 1),
    ])))
}
fn heading(k: &'static str, title: &'static str, p: Palette) -> Div {
    div()
        .flex()
        .flex_col()
        .gap(px(4.))
        .child(kicker(k, p))
        .child(label(title, 18., 720.))
}
fn alert_location(alert: &weather_schema::WeatherAlert) -> String {
    let mut parts = Vec::new();
    for value in [alert.province.as_deref(), alert.city.as_deref()]
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
    {
        if !parts.contains(&value) {
            parts.push(value);
        }
    }
    parts.join(" · ")
}
fn pollutant_text(reading: weather_gui_core::presentation::air::PollutantReading) -> String {
    let Some(n) = reading.reading else {
        return format!("{} -", reading.label);
    };
    // Intl.NumberFormat uses decimal half-expand, not Rust's ties-to-even.
    let rounded = if n.abs() <= f64::MAX / 10. {
        (n * 10.).round() / 10.
    } else {
        n
    };
    let value = format!("{rounded:.1}");
    let value = value.strip_suffix(".0").unwrap_or(&value);
    let (integer, fraction) = value.split_once('.').unwrap_or((value, ""));
    let (sign, digits) = integer
        .strip_prefix('-')
        .map(|s| ("-", s))
        .unwrap_or(("", integer));
    let grouped = digits
        .chars()
        .enumerate()
        .fold(String::new(), |mut out, (i, c)| {
            if i > 0 && (digits.len() - i).is_multiple_of(3) {
                out.push(',');
            }
            out.push(c);
            out
        });
    format!(
        "{} {sign}{grouped}{} {}",
        reading.label,
        if fraction.is_empty() {
            String::new()
        } else {
            format!(".{fraction}")
        },
        reading.unit
    )
}
fn aqi_presentation(reading: Option<f64>, p: Palette) -> (String, Hsla) {
    let reading = reading.filter(|n| n.is_finite());
    let color = match reading {
        None => p.muted,
        Some(n) if n <= 50. => p.success,
        Some(n) if n <= 100. => p.warning,
        Some(_) => p.danger,
    };
    (
        reading
            .map(|n| fixed_weather_number(n, 0))
            .unwrap_or_else(|| "-".into()),
        color,
    )
}
fn air_card(snapshot: Option<&WeatherSnapshot>, p: Palette) -> Div {
    let air = snapshot.and_then(|s| s.air.as_ref());
    let (aqi, color) = aqi_presentation(air.and_then(|a| a.aqi), p);
    let pollutants = air.map(|a| AirPollutants {
        pm2_5: a.pm2_5,
        pm10: a.pm10,
        no2: a.no2,
        so2: a.so2,
        co: a.co,
        o3: a.o3,
    });
    let summary = air
        .map(|a| {
            [
                a.category.clone(),
                a.level.clone(),
                a.primary_pollutant
                    .as_ref()
                    .map(|s| format!("首要污染物 {s}")),
            ]
            .into_iter()
            .flatten()
            .filter(|s| !s.is_empty())
            .collect::<Vec<_>>()
            .join(" · ")
        })
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "-".into());
    div()
        .min_w_0()
        .p(px(22.))
        .border_1()
        .border_color(p.line)
        .bg(p.solid)
        .rounded(px(22.))
        .rounded_tl(px(8.))
        .shadow(vec![p.detail_shadow()])
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .mb(px(16.))
                .child(heading("空气质量", "呼吸指数", p))
                .child(tabular(aqi, 27., 700.).text_color(color)),
        )
        .child(
            div()
                .min_h(px(116.))
                .child(
                    label(summary, 12., 400.)
                        .line_height(relative(1.6))
                        .mb(px(17.)),
                )
                .child(
                    div().grid().grid_cols(3).gap(px(7.)).children(
                        pollutant_readings(pollutants.as_ref())
                            .into_iter()
                            .map(|r| {
                                label(pollutant_text(r), 10., 400.)
                                    .p(px(8.))
                                    .border_l_2()
                                    .border_color(p.accent.opacity(0.35))
                                    .bg(p.surface_muted.opacity(0.84))
                                    .rounded(px(9.))
                                    .rounded_tl(px(2.))
                                    .rounded_bl(px(2.))
                                    .text_color(p.muted)
                            }),
                    ),
                ),
        )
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

fn observation_badge(fixture: bool) -> &'static str {
    if fixture {
        "合成夹具 / 非实时"
    } else {
        "OBS / LIVE"
    }
}

pub(crate) struct RenderInput<'a> {
    pub snapshot: Option<&'a WeatherSnapshot>,
    pub station: Option<&'a str>,
    pub loading: bool,
    pub fixture: bool,
    pub layout: Layout,
    pub palette: Palette,
}

pub(crate) fn render(
    input: RenderInput<'_>,
    refresh: AnyElement,
    forecast_scroll: ScrollHandle,
    recent_chart: AnyElement,
) -> Div {
    let RenderInput {
        snapshot,
        station,
        loading,
        fixture,
        layout,
        palette: p,
    } = input;
    let description = description(snapshot);
    let real = snapshot.and_then(|s| s.real.as_ref());
    let comfort = [
        (
            "comfort",
            "舒适度",
            real.and_then(|r| r.comfort_label.as_deref()),
        ),
        (
            "air",
            "空气质量",
            snapshot.and_then(|s| s.air.as_ref()).and_then(|a| {
                a.category
                    .as_deref()
                    .filter(|s| !s.trim().is_empty())
                    .or(a.level.as_deref())
            }),
        ),
    ];
    let comfort: Vec<_> = comfort
        .into_iter()
        .filter_map(|(i, l, v)| {
            v.map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|v| (i, l, v))
        })
        .collect();
    let publish = real
        .and_then(|r| r.publish_time.as_ref())
        .map(|s| format!("观测时间 {s}"))
        .unwrap_or_else(|| {
            if loading {
                "观测时间 —".into()
            } else {
                "等待天气数据".into()
            }
        });
    let hero =
        div()
            .relative()
            .overflow_hidden()
            .rounded(px(if layout.compact { 24. } else { 30. }))
            .rounded_bl(px(if layout.compact { 8. } else { 10. }))
            .border_1()
            .border_color(mix(p.weather_line, p.line, 0.44))
            .shadow(vec![p.shadow()])
            .child(crate::weather_material::layer(
                crate::weather_material::Material::Hero {
                    compact: layout.compact,
                },
                p,
            ))
            .child(
                div()
                    .absolute()
                    .top(px(if layout.compact { 16. } else { 21. }))
                    .right(px(if layout.compact { 18. } else { 24. }))
                    .child(label(observation_badge(fixture), 8., 780.).text_color(mix(
                        p.weather_accent,
                        p.muted,
                        0.35,
                    ))),
            )
            .child(
                div()
                    .flex()
                    .gap(px(22.))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .py(px(layout.hero_padding))
                            .pl(px(layout.hero_padding))
                            .when(layout.compact, |d| d.pr(px(22.)))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(
                                        label(
                                            snapshot
                                                .and_then(|s| s.station.as_ref())
                                                .map(|s| s.name.as_str())
                                                .or(station)
                                                .unwrap_or("—")
                                                .to_owned(),
                                            layout.location_size,
                                            730.,
                                        )
                                        .line_height(relative(1.08)),
                                    )
                                    .when(snapshot.is_some_and(|s| s.stale), |d| {
                                        d.child(
                                            label("缓存数据", 10., 800.)
                                                .px(px(7.))
                                                .py(px(4.))
                                                .rounded(px(7.))
                                                .bg(p.warning.opacity(0.15))
                                                .text_color(p.warning),
                                        )
                                    }),
                            )
                            .child(
                                label(publish, 11., 400.)
                                    .text_color(p.muted)
                                    .mt(px(6.))
                                    .mb(px(18.)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(17.))
                                    .child(
                                        tabular(
                                            value(real.and_then(|r| r.temperature), "°", 1),
                                            layout.temperature_size,
                                            280.,
                                        )
                                        .line_height(relative(0.92)),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(label(plain(description), 21., 720.))
                                            .child(
                                                label(high_low(snapshot), 13.333, 400.)
                                                    .text_color(p.muted),
                                            ),
                                    ),
                            )
                            .when(!comfort.is_empty(), |d| {
                                d.child(
                                    div()
                                        .mt(px(18.))
                                        .px(px(10.))
                                        .py(px(7.))
                                        .border_1()
                                        .border_color(p.accent.opacity(0.18))
                                        .rounded(px(10.))
                                        .rounded_tl(px(4.))
                                        .bg(p.accent_soft.opacity(0.8))
                                        .flex()
                                        .flex_wrap()
                                        .items_center()
                                        .children(comfort.into_iter().enumerate().map(
                                            |(index, (i, l, v))| {
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(5.))
                                                    .when(index > 0, |d| {
                                                        d.ml(px(9.))
                                                            .pl(px(9.))
                                                            .border_l_1()
                                                            .border_color(p.accent.opacity(0.3))
                                                    })
                                                    .text_color(p.accent)
                                                    .child(icon(i, 14.))
                                                    .child(label(l, 11., 650.).text_color(p.muted))
                                                    .child(label(v.to_owned(), 11., 700.))
                                            },
                                        )),
                                )
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .flex_shrink_0()
                            .min_w(px(if layout.narrow { 120. } else { 190. }))
                            .my(px(25.))
                            .mr(px(layout.hero_padding))
                            .flex()
                            .items_center()
                            .justify_center()
                            .when(layout.compact, |d| {
                                d.absolute().top(px(28.)).right(px(22.)).m_0().opacity(0.62)
                            })
                            .child(
                                div()
                                    .id("weather-icon-wrap")
                                    .role(Role::Image)
                                    .aria_label(format!(
                                        "当前天气：{}",
                                        description.unwrap_or(if loading {
                                            "天气信息加载中"
                                        } else {
                                            "暂无天气信息"
                                        })
                                    ))
                                    .tab_index(0)
                                    .size(px(layout.weather_size))
                                    .relative()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(crate::weather_material::layer(
                                        crate::weather_material::Material::WeatherRing,
                                        p,
                                    ))
                                    .child(hero_weather_image(
                                        description,
                                        layout.weather_size * 0.82,
                                        p,
                                    )),
                            )
                            .child(
                                div()
                                    .absolute()
                                    .right_0()
                                    .bottom(px(-5.))
                                    .when(layout.compact, |d| d.bottom_auto().top(px(118.)))
                                    .child(refresh),
                            ),
                    ),
            )
            .child(
                div()
                    .grid()
                    .grid_cols(layout.metric_columns)
                    .gap_y(px(if layout.metric_columns < 8 { 15. } else { 0. }))
                    .pt(px(18.))
                    .pb(px(20.))
                    .px(px(layout.hero_padding))
                    .border_t_1()
                    .border_color(p.line)
                    .bg(p.surface_muted.opacity(0.81))
                    .children(metrics(snapshot).into_iter().enumerate().map(
                        |(i, (name, value))| {
                            div()
                                .min_w(px(76.))
                                .flex()
                                .flex_col()
                                .gap(px(6.))
                                .pr(px(14.))
                                .when(!layout.metric_starts_row(i), |d| {
                                    d.pl(px(14.)).border_l_1().border_color(p.line)
                                })
                                .child(label(name, 9., 400.).text_color(p.muted))
                                .child(tabular(value, 12., 700.).whitespace_nowrap())
                        },
                    )),
            );
    let alerts = real.map(|r| r.alerts.as_slice()).unwrap_or_default();
    let forecast = snapshot.and_then(|s| s.predict.as_ref());
    let days = forecast_days(snapshot, loading);
    use chrono::Datelike;
    let now = chrono::Local::now();
    let today = LocalCalendarDay::new(now.year(), now.month(), now.day());

    div()
        .flex()
        .flex_col()
        .child(hero)
        .when(!alerts.is_empty(), |d| {
            d.child(
                div()
                    .mt(px(18.))
                    .py(px(if layout.compact { 18. } else { 20. }))
                    .px(px(if layout.compact { 18. } else { 22. }))
                    .rounded(px(20.))
                    .rounded_tl(px(8.))
                    .border_1()
                    .border_color(p.warning.opacity(0.4))
                    .bg(mix(p.solid, p.warning, 0.04))
                    .shadow(vec![p.small_shadow()])
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .items_center()
                            .mb(px(16.))
                            .child(
                                div()
                                    .size(px(38.))
                                    .rounded(px(12.))
                                    .bg(p.warning.opacity(0.18))
                                    .text_color(p.warning)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .child(icon("warning", 21.)),
                            )
                            .child(
                                div()
                                    .child(kicker("天气预警", p))
                                    .child(label("当前生效预警", 16., 700.).mt(px(4.)).mb(px(7.))),
                            ),
                    )
                    .children(alerts.iter().map(|a| {
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(5.))
                            .py(px(13.))
                            .border_t_1()
                            .border_color(p.warning.opacity(0.22))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.))
                                    .child(label(alert_title(a), 13., 700.))
                                    .child(
                                        label(
                                            if a.inherited {
                                                "父级站点"
                                            } else {
                                                "当前站点"
                                            },
                                            9.,
                                            780.,
                                        )
                                        .px(px(7.))
                                        .py(px(3.))
                                        .rounded_full()
                                        .bg(p.warning.opacity(0.16))
                                        .text_color(p.warning),
                                    ),
                            )
                            .when(!alert_location(a).is_empty(), |d| {
                                d.child(label(alert_location(a), 9., 400.).text_color(p.muted))
                            })
                            .child(
                                label(plain(a.issue_content.as_deref()), 11., 400.)
                                    .line_height(relative(1.65)),
                            )
                            .when_some(a.prevention.clone(), |d, v| {
                                d.child(
                                    label(format!("防御建议：{v}"), 10., 400.).text_color(p.muted),
                                )
                            })
                    })),
            )
        })
        .child(
            div()
                .mt(px(32.))
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .items_center()
                        .gap(px(18.))
                        .mb(px(14.))
                        .child(heading("逐日趋势", "未来天气", p))
                        .child(
                            label(
                                forecast
                                    .and_then(|f| f.publish_time.as_ref())
                                    .map(|s| format!("发布 {s}"))
                                    .unwrap_or_default(),
                                10.,
                                400.,
                            )
                            .text_color(p.muted),
                        ),
                )
                .child(
                    div()
                        .id("forecast-list")
                        .track_scroll(&forecast_scroll)
                        .overflow_x_scroll()
                        .restrict_scroll_to_axis()
                        .overflow_y_hidden()
                        .on_scroll(move |event, window, cx| {
                            if forecast_scroll.bounds().contains(&event.position) {
                                let delta = event.delta.pixel_delta(px(30.));
                                if event.modifiers.shift && delta.x == px(0.) {
                                    let offset = forecast_scroll.offset();
                                    forecast_scroll.set_offset(point(offset.x + delta.y, px(0.)));
                                    window.refresh();
                                }
                                if event.modifiers.shift || delta.x != px(0.) {
                                    cx.stop_propagation();
                                }
                            }
                        })
                        .flex()
                        .border_1()
                        .border_color(p.line)
                        .bg(p.solid.opacity(0.95))
                        .rounded(px(22.))
                        .rounded_tr(px(8.))
                        .when(days.is_empty(), |d| {
                            d.child(
                                label("暂无预报数据", 12., 400.)
                                    .p(px(20.))
                                    .text_color(p.muted),
                            )
                        })
                        .children(days.into_iter().enumerate().map(|(i, day)| {
                            let info = usable_weather_description([
                                day.and_then(|d| d.day_info.as_deref()),
                                day.and_then(|d| d.night_info.as_deref()),
                            ]);
                            let accent =
                                Palette::new(p.dark, weather_atmosphere(info)).weather_accent;
                            div()
                                .relative()
                                .flex_1()
                                .flex_shrink_0()
                                .min_w(px(132.))
                                .min_h(px(188.))
                                .pt(px(20.))
                                .px(px(10.))
                                .pb(px(17.))
                                .flex()
                                .flex_col()
                                .items_center()
                                .gap(px(8.))
                                .when(i == 0, |d| {
                                    d.bg(p.accent_soft.opacity(0.79))
                                        .rounded_tl(px(22.))
                                        .rounded_bl(px(22.))
                                })
                                .when(i > 0, |d| d.border_l_1().border_color(p.line))
                                .child(
                                    div()
                                        .absolute()
                                        .top_0()
                                        .left(relative(0.2))
                                        .right(relative(0.2))
                                        .h(px(3.))
                                        .bg(accent.opacity(0.72))
                                        .rounded_b(px(3.)),
                                )
                                .child(
                                    label(
                                        multi_day_date_label(day.map(|d| d.date.as_str()), today),
                                        10.,
                                        400.,
                                    )
                                    .text_color(p.muted),
                                )
                                .child(weather_image(info, 62.))
                                .child(label(plain(info), 12., 720.))
                                .child(tabular(
                                    format!(
                                        "{} / {}",
                                        forecast_temperature(
                                            day.and_then(|d| d.day_temperature.as_deref())
                                        ),
                                        forecast_temperature(
                                            day.and_then(|d| d.night_temperature.as_deref())
                                        )
                                    ),
                                    12.,
                                    700.,
                                ))
                                .child(label(forecast_wind(day), 10., 400.).text_color(p.muted))
                        })),
                ),
        )
        .child(
            div()
                .grid()
                .grid_cols(if layout.narrow { 1 } else { 2 })
                .gap(px(14.))
                .mt(px(20.))
                .child(air_card(snapshot, p))
                .child(div().id("recent-chart-slot").min_w_0().child(recent_chart)),
        )
}
pub(crate) fn climate(snapshot: Option<&WeatherSnapshot>, p: Palette) -> Div {
    let climate = snapshot.and_then(|weather| weather.climate.as_ref());
    let months = climate
        .map(|climate| climate.month.as_slice())
        .unwrap_or_default();
    div()
        .min_w_0()
        .p(px(16.))
        .border_1()
        .border_color(p.line)
        .bg(p.surface_muted.opacity(0.8))
        .rounded(px(16.))
        .rounded_tl(px(5.))
        .child(
            div()
                .flex()
                .items_end()
                .justify_between()
                .gap(px(12.))
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.))
                        .child(kicker("气候资料", p))
                        .child(label("气候常年值", 13., 700.)),
                )
                .child(
                    label(
                        climate
                            .and_then(|climate| climate.period.as_deref())
                            .unwrap_or("—")
                            .replace('-', "—"),
                        9.,
                        400.,
                    )
                    .text_color(p.muted),
                ),
        )
        .when(months.is_empty(), |d| {
            d.child(
                label("暂无气候数据", 11., 400.)
                    .my(px(20.))
                    .text_color(p.muted),
            )
        })
        .child(div().grid().grid_cols(3).gap(px(7.)).mt(px(12.)).children(
            months.iter().take(12).map(|month| {
                div()
                    .min_w_0()
                    .p(px(9.))
                    .rounded(px(10.))
                    .rounded_tl(px(3.))
                    .border_1()
                    .border_color(p.line.opacity(0.76))
                    .bg(p.solid.opacity(0.7))
                    .child(label(
                        month
                            .month
                            .map(|m| format!("{m}月"))
                            .unwrap_or_else(|| "—".into()),
                        11.,
                        700.,
                    ))
                    .child(
                        div().flex().flex_col().gap(px(5.)).mt(px(8.)).children(
                            [
                                ("平均高温", month.average_max_temperature, "°", p.danger),
                                ("平均低温", month.average_min_temperature, "°", p.accent),
                                (
                                    "降水",
                                    month.precipitation,
                                    " mm",
                                    mix(p.accent, p.text, 0.25),
                                ),
                            ]
                            .into_iter()
                            .map(|(name, v, unit, color)| {
                                div()
                                    .flex()
                                    .justify_between()
                                    .items_baseline()
                                    .gap(px(5.))
                                    .child(label(name, 8., 400.).text_color(p.muted))
                                    .child(label(value(v, unit, 1), 9., 750.).text_color(color))
                            }),
                        ),
                    )
            }),
        ))
}
#[cfg(test)]
mod tests {
    #[test]
    fn fixture_observation_badge_is_explicitly_synthetic_and_not_live() {
        assert_eq!(super::observation_badge(true), "合成夹具 / 非实时");
        assert_eq!(super::observation_badge(false), "OBS / LIVE");
    }
    use super::{cards, number};
    use weather_schema::WeatherSnapshot;
    #[test]
    fn missing_dto_has_six_explicit_empty_pollutants_not_zero() {
        let cards = cards(None);
        assert_eq!(cards.len(), 4);
        assert_eq!(cards[2].lines.len(), 8);
        assert!(
            cards[2].lines[2..]
                .iter()
                .all(|line| line.ends_with("暂无"))
        );
        assert!(!cards[0].lines[0].contains("0.0"));
    }
    #[test]
    fn real_dto_keeps_zero_and_never_derives_pollutants_from_aqi() {
        let snapshot = WeatherSnapshot {
            real: Some(weather_schema::ObservedWeather {
                temperature: Some(0.),
                info: Some("晴".into()),
                ..Default::default()
            }),
            air: Some(weather_schema::AirQuality {
                aqi: Some(95.),
                ..Default::default()
            }),
            ..Default::default()
        };
        let cards = cards(Some(&snapshot));
        assert_eq!(cards[0].lines[0], "0.0 °C · 晴");
        assert!(cards[2].lines[0].starts_with("AQI 95.0"));
        assert!(cards[2].lines[2].ends_with("暂无"));
        assert_eq!(number(Some(f64::NAN), "°C"), "暂无");
    }
}

#[cfg(test)]
mod dto_tests {
    use super::cards;
    use weather_schema::{
        ClimateMonth, ClimateSummary, ForecastDay, ForecastReport, ObservedWeather, WeatherAlert,
        WeatherSnapshot,
    };
    #[test]
    fn alert_origin_day_night_and_climate_units_survive_projection() {
        let snapshot = WeatherSnapshot {
            real: Some(ObservedWeather {
                alerts: vec![WeatherAlert {
                    alert: Some("大风".into()),
                    signal_level: Some("黄色".into()),
                    inherited: true,
                    issue_content: Some("注意安全".into()),
                    prevention: Some("减少外出".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            predict: Some(ForecastReport {
                days: vec![ForecastDay {
                    date: "2026-11-23".into(),
                    day_info: Some("晴".into()),
                    night_info: Some("多云".into()),
                    day_temperature: Some("12".into()),
                    night_temperature: Some("-2".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            climate: Some(ClimateSummary {
                period: Some("1991—2020".into()),
                month: vec![ClimateMonth {
                    month: Some(11),
                    average_max_temperature: Some(13.5),
                    average_min_temperature: None,
                    precipitation: Some(22.),
                }],
            }),
            ..Default::default()
        };
        let result = cards(Some(&snapshot));
        assert!(result[1].title.contains("大风 · 黄色"));
        assert!(result[1].lines[0].contains("父级站点"));
        assert_eq!(result[1].lines[2], "防御建议：减少外出");
        assert!(result[2].lines[1].contains("白天 晴 12 °C · 夜间 多云 -2 °C"));
        assert!(
            result[4].lines[1].contains("11月 · 平均最高 13.5 °C · 平均最低 暂无 · 降水 22.0 mm")
        );
    }
}

#[cfg(test)]
mod parity_tests {
    use super::{
        AirPollutants, LocalCalendarDay, alert_location, clock_time, description, forecast_days,
        forecast_temperature, high_low, metrics, multi_day_date_label, pollutant_readings,
        pollutant_text, value,
    };
    use weather_schema::WeatherSnapshot;
    use weather_schema::{ForecastDay, ForecastReport, ObservedWeather, WeatherAlert};
    #[test]
    fn production_metrics_preserve_zero_negative_missing_and_clock_validation() {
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
            m.map(|(k, _)| k),
            [
                "体感",
                "湿度",
                "降水",
                "气压",
                "风向风力",
                "风速",
                "日出",
                "日落"
            ]
        );
        let m = metrics(Some(&snapshot));
        assert_eq!(
            m.map(|(_, v)| v),
            ["0.0°", "60%", "0.0 mm", "—", "北风", "—", "06:08", "—"]
        );
        assert_eq!(
            value(snapshot.real.as_ref().unwrap().temperature, "°", 1),
            "-2.5°"
        );
        assert!(metrics(None).iter().all(|(_, v)| v == "—"));
        for input in [None, Some(""), Some("bad"), Some("12:61"), Some("12:30:60")] {
            assert_eq!(clock_time(input), "—");
        }
        assert_eq!(clock_time(Some("23:59:59")), "23:59");
    }
    #[test]
    fn production_forecast_and_sidebar_share_fallback_without_fabricated_days() {
        let snapshot = WeatherSnapshot {
            real: Some(ObservedWeather {
                info: Some("—".into()),
                ..Default::default()
            }),
            predict: Some(ForecastReport {
                days: vec![ForecastDay {
                    date: "2026-11-24".into(),
                    day_info: Some("--".into()),
                    night_info: Some(" 雨 ".into()),
                    day_temperature: Some(" 12℃ ".into()),
                    night_temperature: Some("-2°".into()),
                    ..Default::default()
                }],
                ..Default::default()
            }),
            ..Default::default()
        };
        assert_eq!(description(Some(&snapshot)), Some("雨"));
        assert_eq!(high_low(Some(&snapshot)), "最高 12° · 最低 -2°");
        assert_eq!(forecast_temperature(Some("0")), "0°");
        assert_eq!(forecast_temperature(None), "—");
        assert_eq!(forecast_days(None, true).len(), 6);
        assert!(forecast_days(None, false).is_empty());
        assert_eq!(forecast_days(Some(&snapshot), true).len(), 1);
        assert!(forecast_days(Some(&WeatherSnapshot::default()), false).is_empty());
        let today = LocalCalendarDay::new(2026, 11, 24);
        assert_eq!(
            multi_day_date_label(
                Some(&snapshot.predict.as_ref().unwrap().days[0].date),
                today
            ),
            "今天"
        );
    }
    #[test]
    fn pressure_fallback_and_air_bands_use_actual_render_projection() {
        let mut snapshot = WeatherSnapshot {
            real: Some(ObservedWeather {
                air_pressure: Some(f64::NAN),
                ..Default::default()
            }),
            passedchart: vec![
                weather_schema::PassedWeatherChart {
                    pressure: Some(f64::NAN),
                    ..Default::default()
                },
                weather_schema::PassedWeatherChart {
                    pressure: Some(1001.2),
                    ..Default::default()
                },
            ],
            ..Default::default()
        };
        assert_eq!(metrics(Some(&snapshot))[3].1, "1001 hPa");
        snapshot.real.as_mut().unwrap().air_pressure = Some(0.);
        assert_eq!(metrics(Some(&snapshot))[3].1, "0 hPa");
        let p = crate::legacy_style::Palette::new(
            false,
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        for (n, color) in [
            (None, p.muted),
            (Some(f64::NAN), p.muted),
            (Some(0.), p.success),
            (Some(50.), p.success),
            (Some(50.1), p.warning),
            (Some(100.), p.warning),
            (Some(101.), p.danger),
        ] {
            assert_eq!(super::aqi_presentation(n, p).1, color);
        }
        assert_eq!(super::aqi_presentation(None, p).0, "-");
        assert_eq!(super::aqi_presentation(Some(0.), p).0, "0");
    }
    #[test]
    fn production_air_and_alert_projection_keep_origin_units_and_deduplication() {
        let alert = WeatherAlert {
            province: Some("北京".into()),
            city: Some("北京".into()),
            inherited: true,
            ..Default::default()
        };
        assert_eq!(alert_location(&alert), "北京");
        let readings = pollutant_readings(Some(&AirPollutants {
            pm2_5: Some(0.),
            co: Some(1.25),
            o3: Some(1234.5),
            ..Default::default()
        }));
        assert_eq!(pollutant_text(readings[0]), "PM2.5 0 µg/m³");
        assert_eq!(pollutant_text(readings[1]), "PM10 -");
        assert_eq!(pollutant_text(readings[4]), "CO 1.3 mg/m³");
        assert_eq!(pollutant_text(readings[5]), "O₃ 1,234.5 µg/m³");
    }
}

#[cfg(test)]
mod projection_fix_tests {
    use super::{alert_title, aqi_presentation, forecast_wind, metrics, value};
    use crate::legacy_style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;
    use weather_schema::{ForecastDay, ObservedWeather, WeatherAlert, WeatherSnapshot};

    #[test]
    fn value_matches_legacy_to_fixed_midpoints_and_binary64_edges() {
        // Golden strings from O main.ts's value expression executed in Node;
        // inputs are binary64 numbers, not rounded decimal intermediates.
        for (number, digits, expected) in [
            (2.25, 1, "2.3°"),
            (-2.25, 1, "-2.3°"),
            (60.5, 0, "61°"),
            (-60.5, 0, "-61°"),
            (2.55, 1, "2.5°"),
            (1.005, 2, "1.00°"),
            (2.675, 2, "2.67°"),
            (1.25, 1, "1.3°"),
            (0., 1, "0.0°"),
            (-0., 1, "0.0°"),
            (-0.001, 1, "-0.0°"),
            (f64::MIN_POSITIVE, 1, "0.0°"),
            (f64::from_bits(1), 1, "0.0°"),
            (999999999999999900000., 1, "999999999999999868928.0°"),
            (1e21, 1, "1e+21°"),
            (1e23, 2, "1e+23°"),
            (-1e21, 0, "-1e+21°"),
            (f64::MAX, 0, "1.7976931348623157e+308°"),
        ] {
            assert_eq!(
                value(Some(number), "°", digits),
                expected,
                "n={number:?}, digits={digits}"
            );
        }
        for n in [
            None,
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ] {
            assert_eq!(value(n, "°", 1), "—");
        }
    }

    #[test]
    fn actual_metrics_and_aqi_share_the_legacy_rounding_path() {
        let snapshot = WeatherSnapshot {
            real: Some(ObservedWeather {
                feel_temperature: Some(-2.25),
                humidity: Some(60.5),
                rain: Some(2.25),
                air_pressure: Some(1000.5),
                wind_speed: Some(2.55),
                ..Default::default()
            }),
            ..Default::default()
        };
        let m = metrics(Some(&snapshot));
        assert_eq!(m[0].1, "-2.3°");
        assert_eq!(m[1].1, "61%");
        assert_eq!(m[2].1, "2.3 mm");
        assert_eq!(m[3].1, "1001 hPa");
        assert_eq!(m[5].1, "2.5 m/s");
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        assert_eq!(aqi_presentation(Some(50.5), p), ("51".into(), p.warning));
        assert_eq!(aqi_presentation(Some(-0.), p), ("0".into(), p.success));
        for n in [
            None,
            Some(f64::NAN),
            Some(f64::INFINITY),
            Some(f64::NEG_INFINITY),
        ] {
            assert_eq!(aqi_presentation(n, p), ("-".into(), p.muted));
        }
    }

    #[test]
    fn forecast_wind_empty_day_override_does_not_hide_general_wind() {
        for override_value in [None, Some("")] {
            let day = ForecastDay {
                day_wind_direct: override_value.map(str::to_owned),
                day_wind_power: override_value.map(str::to_owned),
                wind_direct: Some("北风".into()),
                wind_power: Some("3级".into()),
                ..Default::default()
            };
            assert_eq!(forecast_wind(Some(&day)), "北风 3级");
        }
        let day = ForecastDay {
            day_wind_direct: Some("南风".into()),
            wind_direct: Some("北风".into()),
            day_wind_power: Some("2级".into()),
            wind_power: Some("3级".into()),
            ..Default::default()
        };
        assert_eq!(forecast_wind(Some(&day)), "南风 2级");
        assert_eq!(forecast_wind(None), "—");
        assert_eq!(forecast_wind(Some(&ForecastDay::default())), "—");
        // JS || and filter(Boolean) preserve whitespace-only strings.
        let day = ForecastDay {
            day_wind_direct: Some(" ".into()),
            wind_direct: Some("北风".into()),
            wind_power: Some("3级".into()),
            ..Default::default()
        };
        assert_eq!(forecast_wind(Some(&day)), "  3级");
    }

    #[test]
    fn alert_title_filters_empty_fields_and_restores_identifiable_fallback() {
        for (name, level, expected) in [
            (None, None, "天气预警"),
            (Some(""), Some(""), "天气预警"),
            (Some(""), Some("黄色"), "黄色"),
            (None, Some("黄色"), "黄色"),
            (Some("大风"), None, "大风"),
            (Some("大风"), Some("黄色"), "大风 · 黄色"),
            (Some(" "), None, " "),
        ] {
            let alert = WeatherAlert {
                alert: name.map(str::to_owned),
                signal_level: level.map(str::to_owned),
                ..Default::default()
            };
            assert_eq!(alert_title(&alert), expected);
        }
    }
}
