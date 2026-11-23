//! Expectations are the old Node/TS outputs, not recalculated Rust expectations.
use super::*;
use serde_json::{Value, json};

fn number(value: &Value) -> Option<f64> {
    value.as_f64().or_else(|| {
        match (value.get("$type")?.as_str()?, value.get("value")?.as_str()?) {
            ("number", "NaN") => Some(f64::NAN),
            ("number", "Infinity") => Some(f64::INFINITY),
            ("number", "-Infinity") => Some(f64::NEG_INFINITY),
            ("number", "-0") => Some(-0.0),
            _ => None,
        }
    })
}
impl TemperatureHistoryRow for Value {
    fn observation_time(&self) -> Option<&str> {
        self.get("time").and_then(Value::as_str)
    }
    fn temperature(&self) -> Option<f64> {
        self.get("temperature").and_then(number)
    }
}
fn fixture() -> Value {
    serde_json::from_str(include_str!("fixtures/typescript-goldens.json"))
        .expect("actual TS output JSON")
}
fn same_number(actual: f64, expected: &Value, id: &str) {
    let expected = number(expected).expect("numeric golden or explicit special-number tag");
    assert!(
        actual.to_bits() == expected.to_bits() || (actual.is_nan() && expected.is_nan()),
        "{id}: actual {actual:?} != {expected:?}"
    );
}
fn local_day(value: &Value) -> Option<LocalCalendarDay> {
    // Explicit calendar dates from the fixture's recorded Asia/Shanghai clock,
    // not the UTC date component and not the test machine's timezone.
    match value.get("iso").and_then(Value::as_str) {
        Some("2025-12-31T16:30:00.000Z") => LocalCalendarDay::new(2026, 1, 1),
        Some("2023-12-31T16:30:00.000Z") => LocalCalendarDay::new(2024, 1, 1),
        None if value["value"] == "Invalid Date" => None,
        other => panic!("unmapped fixture clock: {other:?}"),
    }
}
fn date_call(name: &str, args: &[Value]) -> Value {
    let value = args[0].as_str();
    let now = local_day(&args[1]);
    match name {
        "multiDayDateLabel" => json!(multi_day_date_label(value, now)),
        "multiDayDateTimeLabel" => json!(multi_day_date_time_label(value, now)),
        "calendarDateIso" => json!(calendar_date_iso(value, now)),
        _ => panic!("unknown date function: {name}"),
    }
}

fn assert_golden_samples(fixture: &Value) -> usize {
    assert_eq!(fixture["TZ"], "Asia/Shanghai");
    let samples = fixture["samples"].as_array().unwrap();
    let mut calls = 0;
    for case in samples {
        let id = case["id"].as_str().unwrap();
        let args = case["input"].as_array().unwrap();
        let expected = &case["output"];
        if let Some(names) = case["function"].as_array() {
            for name in names {
                let name = name.as_str().unwrap();
                assert_eq!(date_call(name, args), expected[name], "{id}/{name}");
                calls += 1;
            }
            continue;
        }
        calls += 1;
        match case["function"].as_str().unwrap() {
            "recentTemperatureHistoryRows" => {
                let input = args[0].as_array().unwrap();
                let original = input.clone();
                let result = recent_temperature_history_rows(input, args.get(1).and_then(number));
                assert_eq!(json!(result), *expected, "{id}");
                assert_eq!(*input, original, "{id}: input mutation");
            }
            "temperatureHistoryTickIndices" => {
                let actual = temperature_history_tick_indices(number(&args[0]).unwrap());
                let expected = expected.as_array().unwrap();
                assert_eq!(actual.len(), expected.len(), "{id}");
                for (actual, expected) in actual.into_iter().zip(expected) {
                    same_number(actual, expected, id);
                }
            }
            "savitzkyGolayTemperaturePlotSamples" => {
                let input: Vec<_> = args[0]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|v| number(v).unwrap())
                    .collect();
                let actual =
                    savitzky_golay_temperature_plot_samples(&input, args.get(1).and_then(number))
                        .unwrap();
                let expected = expected.as_array().unwrap();
                assert_eq!(actual.len(), expected.len(), "{id}");
                for (actual, expected) in actual.into_iter().zip(expected) {
                    same_number(actual.position, &expected["position"], id);
                    assert_eq!(
                        actual.virtual_point,
                        expected["virtual"].as_bool().unwrap(),
                        "{id}"
                    );
                    // The stored IEEE-754 golden currently agrees bit-for-bit;
                    // no blanket rounding or widened epsilon is applied.
                    same_number(actual.temperature, &expected["temperature"], id);
                }
            }
            "multiDayDateLabel" | "multiDayDateTimeLabel" | "calendarDateIso" => {
                assert_eq!(
                    date_call(case["function"].as_str().unwrap(), args),
                    *expected,
                    "{id}"
                );
            }
            "pollutantReadings" => {
                let input = &args[0];
                let air = AirPollutants {
                    pm2_5: input.get("pm2_5").and_then(number),
                    pm10: input.get("pm10").and_then(number),
                    no2: input.get("no2").and_then(number),
                    so2: input.get("so2").and_then(number),
                    co: input.get("co").and_then(number),
                    o3: input.get("o3").and_then(number),
                };
                let actual = pollutant_readings(Some(&air));
                let expected = expected.as_array().unwrap();
                assert_eq!(actual.len(), expected.len(), "{id}");
                for (actual, expected) in actual.into_iter().zip(expected) {
                    assert_eq!(actual.label, expected["label"].as_str().unwrap(), "{id}");
                    assert_eq!(actual.unit, expected["unit"].as_str().unwrap(), "{id}");
                    match actual.reading {
                        Some(value) => same_number(value, &expected["reading"], id),
                        None => assert!(expected["reading"].is_null(), "{id}"),
                    }
                }
            }
            "aqiLevel (private source extraction)" => assert_eq!(
                json!(aqi_level(number(&args[0])).as_str()),
                *expected,
                "{id}"
            ),
            "weatherAtmosphere" => assert_eq!(
                json!(weather_atmosphere(args[0].as_str()).as_str()),
                *expected,
                "{id}"
            ),
            "weatherAsset" => assert_eq!(json!(weather_asset(args[0].as_str())), *expected, "{id}"),
            "usableWeatherDescription" => assert_eq!(
                json!(usable_weather_description(args.iter().map(Value::as_str))),
                *expected,
                "{id}"
            ),
            other => panic!("unhandled golden function: {other}"),
        }
    }
    calls
}

#[test]
fn typescript_goldens_all_94_inputs_and_134_calls() {
    let fixture = fixture();
    assert_eq!(fixture["samples"].as_array().unwrap().len(), 94);
    assert_eq!(assert_golden_samples(&fixture), 134);
}

#[test]
fn typescript_additional_numeric_calendar_and_whitespace_boundaries() {
    let fixture: Value =
        serde_json::from_str(include_str!("fixtures/typescript-boundary-goldens.json")).unwrap();
    assert_eq!(
        fixture["samples"].as_array().unwrap().len(),
        fixture["sampleCount"].as_u64().unwrap() as usize
    );
    assert_eq!(
        assert_golden_samples(&fixture),
        fixture["callCount"].as_u64().unwrap() as usize
    );
}

#[test]
fn rust_numeric_domain_and_nontermination_boundary() {
    let valid = vec![
        json!({"time":"2026-01-01 01:00", "temperature":1}),
        json!({"time":"2026-01-01 00:00", "temperature":2}),
    ];
    let mut legacy = valid.clone();
    legacy[0]["time"] = json!("legacy");
    // These are direct JS slice/number semantics outside the 94 stored inputs.
    assert_eq!(recent_temperature_history_rows(&valid, Some(0.5)).len(), 2);
    assert!(recent_temperature_history_rows(&legacy, Some(0.5)).is_empty());
    assert_eq!(
        recent_temperature_history_rows(&valid, Some(f64::NAN)).len(),
        2
    );
    assert!(recent_temperature_history_rows(&legacy, Some(f64::NAN)).is_empty());
    assert_eq!(
        recent_temperature_history_rows(&valid, Some(f64::INFINITY)).len(),
        2
    );
    assert!(recent_temperature_history_rows(&valid, Some(f64::NEG_INFINITY)).is_empty());
    assert!(temperature_history_tick_indices(f64::NAN).is_empty());
    assert!(temperature_history_tick_indices(0.5).is_empty());
    assert_eq!(temperature_history_tick_indices(1.9), [0.0]);
    let infinite_ticks = temperature_history_tick_indices(f64::INFINITY);
    assert!(infinite_ticks[0].is_nan());
    assert!(infinite_ticks[1..].iter().all(|v| *v == f64::INFINITY));
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(f64::INFINITY)),
        Err(PlotSampleError::InfiniteVirtualPointCount)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(f64::MAX)),
        Err(PlotSampleError::SampleCountOverflow)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(f64::NAN))
            .unwrap()
            .len(),
        2
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[], Some(f64::INFINITY)).unwrap(),
        []
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[1.0], Some(f64::INFINITY))
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        pollutant_readings(None),
        pollutant_readings(Some(&AirPollutants::default()))
    );
    assert_eq!(aqi_level(None), AqiLevel::None);
}

#[test]
fn calendar_strictness_and_ecmascript_whitespace() {
    let now = LocalCalendarDay::new(2026, 1, 1);
    assert!(LocalCalendarDay::new(99, 1, 1).is_none());
    assert!(LocalCalendarDay::new(2026, 2, 29).is_none());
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
    assert_eq!(
        usable_weather_description([Some("\u{feff}晴\u{feff}")]),
        Some("晴")
    );
    assert_eq!(
        usable_weather_description([Some("\u{0085}")]),
        Some("\u{0085}")
    );
}

#[test]
fn temperature_plot_sample_budget_rejects_finite_excess_and_overflow() {
    let budget = history::MAX_TEMPERATURE_PLOT_SAMPLES;
    // Finite, representable, and non-overflowing: must reject on the budget,
    // not on allocator failure. No billion-point/large-memory call is executed.
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(budget as f64)),
        Err(PlotSampleError::SampleBudgetExceeded)
    );
    // Four real points make multiplication overflow with this finite count;
    // the f64-to-usize range guard alone would allow the count through.
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0; 4], Some((usize::MAX / 2) as f64)),
        Err(PlotSampleError::SampleCountOverflow)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some(f64::MAX)),
        Err(PlotSampleError::SampleCountOverflow)
    );
}

#[test]
fn temperature_plot_sample_budget_includes_real_points_and_exact_boundary() {
    let budget = history::MAX_TEMPERATURE_PLOT_SAMPLES;
    let exact =
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some((budget - 2) as f64)).unwrap();
    assert_eq!(exact.len(), budget);
    assert_eq!(
        exact.iter().filter(|sample| !sample.virtual_point).count(),
        2
    );
    assert_eq!(exact.first().unwrap().temperature, 0.0);
    assert_eq!(exact.last().unwrap().temperature, 1.0);
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0, 1.0], Some((budget - 1) as f64)),
        Err(PlotSampleError::SampleBudgetExceeded)
    );
    let real = vec![2.0; budget + 1];
    let exact_real = savitzky_golay_temperature_plot_samples(&real[..budget], Some(0.0)).unwrap();
    assert_eq!(exact_real.len(), budget);
    assert!(
        exact_real
            .iter()
            .all(|sample| !sample.virtual_point && sample.temperature == 2.0)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&real, Some(0.0)),
        Err(PlotSampleError::SampleBudgetExceeded)
    );
    assert_eq!(
        savitzky_golay_temperature_plot_samples(&[0.0; 18], None)
            .unwrap()
            .len(),
        86
    );
}
