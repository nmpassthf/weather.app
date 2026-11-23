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
pub(crate) fn render(snapshot: Option<&WeatherSnapshot>) -> impl IntoElement {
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
#[cfg(test)]
mod tests {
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
