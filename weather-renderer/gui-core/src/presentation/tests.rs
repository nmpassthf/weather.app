use super::*;

#[derive(Clone, Debug, PartialEq)]
struct Row {
    time: Option<String>,
    temp: Option<f64>,
}

impl TemperatureHistoryRow for Row {
    fn observation_time(&self) -> Option<&str> {
        self.time.as_deref()
    }

    fn temperature(&self) -> Option<f64> {
        self.temp
    }
}

fn row(time: &str, temp: f64) -> Row {
    Row {
        time: Some(time.into()),
        temp: Some(temp),
    }
}

#[test]
fn air_pollutants_and_aqi_levels_filter_nonfinite_and_classify_bands() {
    assert_eq!(aqi_level(None), AqiLevel::None);
    assert_eq!(aqi_level(Some(-5.0)), AqiLevel::Good);
    assert_eq!(aqi_level(Some(50.0)), AqiLevel::Good);
    assert_eq!(aqi_level(Some(50.1)), AqiLevel::Moderate);
    assert_eq!(aqi_level(Some(100.0)), AqiLevel::Moderate);
    assert_eq!(aqi_level(Some(101.0)), AqiLevel::Poor);
    assert_eq!(aqi_level(Some(f64::NAN)), AqiLevel::Poor);

    assert_eq!(
        pollutant_readings(None),
        pollutant_readings(Some(&AirPollutants::default()))
    );

    let readings = pollutant_readings(Some(&AirPollutants {
        pm2_5: Some(18.5),
        pm10: Some(f64::NAN),
        no2: Some(f64::INFINITY),
        so2: None,
        co: Some(0.6),
        o3: Some(72.0),
    }));
    assert_eq!(readings[0].label, "PM2.5");
    assert_eq!(readings[0].reading, Some(18.5));
    assert_eq!(readings[0].unit, "µg/m³");
    assert_eq!(readings[1].reading, None);
    assert_eq!(readings[2].reading, None);
    assert_eq!(readings[3].reading, None);
    assert_eq!(readings[4].label, "CO");
    assert_eq!(readings[4].reading, Some(0.6));
    assert_eq!(readings[4].unit, "mg/m³");
    assert_eq!(readings[5].reading, Some(72.0));
}

#[test]
fn calendar_labels_and_iso_dates_handle_relative_days_and_whitespace() {
    let now = LocalCalendarDay::new(2026, 1, 1);
    assert!(LocalCalendarDay::new(99, 1, 1).is_none());
    assert!(LocalCalendarDay::new(2026, 2, 29).is_none());

    assert_eq!(multi_day_date_label(None, now), "—");
    assert_eq!(multi_day_date_label(Some("  "), now), "—");
    assert_eq!(multi_day_date_label(Some("2025-12-31"), now), "昨天");
    assert_eq!(multi_day_date_label(Some("2026-01-01"), now), "今天");
    assert_eq!(multi_day_date_label(Some("1月2日"), now), "明天");
    assert_eq!(multi_day_date_label(Some("2026/01/04"), now), "星期日");
    assert_eq!(multi_day_date_label(Some("2026-01-12"), now), "2026-01-12");

    assert_eq!(
        calendar_date_iso(Some("\u{feff}2026-01-01\u{feff}"), now).as_deref(),
        Some("2026-01-01")
    );
    assert_eq!(calendar_date_iso(Some("2026-01-01\u{0085}"), now), None);
    assert_eq!(
        multi_day_date_time_label(Some("2026-01-01 9:00:0"), now),
        "今天 9:00"
    );
    assert_eq!(
        multi_day_date_time_label(Some("2026-01-01\u{00a0}9:00:03"), now),
        "今天 9:00:03"
    );
}

#[test]
fn weather_classification_and_usable_descriptions_prioritize_severe_conditions() {
    assert_eq!(
        usable_weather_description([None, Some(" — "), Some(" 多云 ")]),
        Some("多云")
    );
    assert_eq!(usable_weather_description([Some("--"), Some("")]), None);
    assert_eq!(
        usable_weather_description([Some("\u{feff}晴\u{feff}")]),
        Some("晴")
    );

    assert_eq!(
        weather_atmosphere(Some("雷阵雨伴有冰雹")),
        WeatherAtmosphere::Storm
    );
    assert_eq!(weather_atmosphere(Some("雨夹雪")), WeatherAtmosphere::Snow);
    assert_eq!(
        weather_atmosphere(Some("小雨转阴")),
        WeatherAtmosphere::Rain
    );
    assert_eq!(weather_atmosphere(Some("轻雾")), WeatherAtmosphere::Fog);
    assert_eq!(
        weather_atmosphere(Some("晴转多云")),
        WeatherAtmosphere::Cloudy
    );
    assert_eq!(weather_atmosphere(Some("晴")), WeatherAtmosphere::Clear);
    assert_eq!(weather_atmosphere(None), WeatherAtmosphere::Unknown);
    assert_eq!(weather_asset(Some("阵雨")), "assets/weather/rain.svg");
}

#[test]
fn recent_history_sorting_tick_indices_and_numeric_boundaries() {
    let rows = vec![
        row("2026-01-01 02:00", 12.0),
        Row {
            time: Some("2026-01-01 01:30".into()),
            temp: Some(f64::NAN),
        },
        row("2026-01-01 00:00", 10.0),
        row("2026-01-01 01:00", 11.0),
    ];
    let sorted = recent_temperature_history_rows(&rows, Some(2.0));
    assert_eq!(
        sorted,
        vec![row("2026-01-01 01:00", 11.0), row("2026-01-01 02:00", 12.0),]
    );

    let mut legacy = vec![row("legacy", 1.0), row("2026-01-01 00:00", 2.0)];
    assert!(recent_temperature_history_rows(&legacy, Some(0.5)).is_empty());
    assert!(recent_temperature_history_rows(&legacy, Some(f64::NAN)).is_empty());
    legacy[0] = row("2026-01-01 01:00", 1.0);
    assert_eq!(recent_temperature_history_rows(&legacy, Some(0.5)).len(), 2);
    assert_eq!(
        recent_temperature_history_rows(&legacy, Some(f64::NAN)).len(),
        2
    );
    assert_eq!(
        recent_temperature_history_rows(&legacy, Some(f64::INFINITY)).len(),
        2
    );
    assert!(recent_temperature_history_rows(&legacy, Some(f64::NEG_INFINITY)).is_empty());

    assert!(temperature_history_tick_indices(f64::NAN).is_empty());
    assert!(temperature_history_tick_indices(0.5).is_empty());
    assert_eq!(temperature_history_tick_indices(1.9), [0.0]);
    assert_eq!(
        temperature_history_tick_indices(18.0),
        [0.0, 3.0, 6.0, 9.0, 12.0, 15.0]
    );
    assert_eq!(
        temperature_history_tick_indices(10.0),
        [0.0, 2.0, 5.0, 7.0, 9.0]
    );
}

#[test]
fn savitzky_golay_interpolation_and_sample_budget_guards() {
    let samples = savitzky_golay_temperature_plot_samples(&[10.0, 14.0, 13.0, 16.0, 15.0], None)
        .expect("five-point interpolation");
    assert_eq!(samples.len(), 21);
    assert!(!samples.first().unwrap().virtual_point);
    assert!(!samples.last().unwrap().virtual_point);
    for sample in &samples {
        assert!(
            (10.0..=16.0).contains(&sample.temperature),
            "overshoot outside real min/max: {sample:?}"
        );
    }

    let budget = history::MAX_TEMPERATURE_PLOT_SAMPLES;
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(f64::INFINITY)),
        Err(PlotSampleError::InfiniteVirtualPointCount)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(budget as f64)),
        Err(PlotSampleError::SampleBudgetExceeded)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0; 4], Some((usize::MAX / 2) as f64)),
        Err(PlotSampleError::SampleCountOverflow)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(f64::MAX)),
        Err(PlotSampleError::SampleCountOverflow)
    );

    let exact =
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some((budget - 2) as f64)).unwrap();
    assert_eq!(exact.len(), budget);
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some((budget - 1) as f64)),
        Err(PlotSampleError::SampleBudgetExceeded)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0; 18], None)
            .unwrap()
            .len(),
        86
    );
}
