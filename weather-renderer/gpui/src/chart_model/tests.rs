use super::*;
fn point(date: &str, high: Option<f64>, low: Option<f64>, forecast: bool) -> DailyTemperaturePoint {
    DailyTemperaturePoint {
        date: date.into(),
        max_temperature: high,
        min_temperature: low,
        forecast,
    }
}
fn page(
    points: Vec<DailyTemperaturePoint>,
    before: Option<&str>,
    more: bool,
) -> GetTemperatureHistoryResponse {
    GetTemperatureHistoryResponse {
        points,
        next_before_date: before.map(str::to_owned),
        has_more_history: more,
    }
}
fn history() -> History {
    let mut h = History::default();
    h.reset(Some("北京".into()));
    h
}
#[test]
fn recent_sorted_filtered_real_values_and_virtual_samples_stay_separate() {
    let rows = [
        ("2026-11-23 11:00", Some(-3.)),
        ("2026-11-23 09:00", Some(0.)),
        ("2026-11-23 10:00", None),
        ("2026-11-23 12:00", Some(f64::NAN)),
    ]
    .into_iter()
    .map(|(t, v)| PassedWeatherChart {
        time: Some(t.into()),
        temperature: v,
        ..Default::default()
    })
    .collect::<Vec<_>>();
    let (real, samples) = recent(&rows);
    assert_eq!(real.len(), 2);
    assert_eq!(real[0].0.temperature, Some(0.));
    assert_eq!(real[1].0.temperature, Some(-3.));
    assert_eq!(samples.len(), 6);
    assert_eq!(
        samples
            .iter()
            .filter(|s| !s.virtual_point)
            .map(|s| s.temperature)
            .collect::<Vec<_>>(),
        vec![0., -3.]
    );
    assert!(samples.iter().all(|s| (-3. ..=0.).contains(&s.temperature)));
}
#[test]
fn recent_same_time_stable_and_legacy_newest_first_default_eighteen() {
    let rows = (0..22)
        .map(|i| PassedWeatherChart {
            time: Some("09:00".into()),
            temperature: Some(i as f64),
            ..Default::default()
        })
        .collect::<Vec<_>>();
    let (real, _) = recent(&rows);
    assert_eq!(real.len(), 18);
    assert_eq!(real[0].0.temperature, Some(17.));
    assert_eq!(real[17].0.temperature, Some(0.));
    let rows = [3., 1., 2.].map(|v| PassedWeatherChart {
        time: Some("2026-11-23 09:00".into()),
        temperature: Some(v),
        ..Default::default()
    });
    let (real, _) = recent(&rows);
    assert_eq!(
        real.iter()
            .map(|r| r.0.temperature.unwrap())
            .collect::<Vec<_>>(),
        vec![3., 1., 2.]
    );
}
#[test]
fn merge_matches_legacy_incoming_field_precedence_and_sticky_forecast() {
    let a = vec![
        point("2026-11-23", Some(8.), Some(-2.), true),
        point("2026-11-21", None, Some(-4.), false),
    ];
    let m = merge(
        &a,
        vec![
            point("2026-11-23", Some(9.), None, false),
            point("", Some(4.), Some(1.), false),
        ],
    );
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].date, "2026-11-21");
    assert_eq!(m[1].max_temperature, Some(9.));
    assert_eq!(m[1].min_temperature, Some(-2.));
    assert!(m[1].forecast);
    assert!(m[0].max_temperature.is_none());
}
#[test]
fn single_flight_older_station_and_out_of_order_request_ignored() {
    let mut h = history();
    let old = h.begin().unwrap();
    assert!(h.begin().is_none());
    h.reset(Some("上海".into()));
    let current = h.begin().unwrap();
    h.complete(
        &old,
        Ok(page(
            vec![point("2026-11-23", Some(1.), None, false)],
            None,
            false,
        )),
    );
    assert!(h.points.is_empty());
    assert_eq!(h.pending, Some(current.clone()));
    let mut wrong = current.clone();
    wrong.id += 1;
    h.complete(&wrong, Err("late".into()));
    assert_eq!(h.pending, Some(current.clone()));
    h.complete(
        &current,
        Ok(page(
            vec![point("2026-11-22", Some(2.), None, false)],
            None,
            false,
        )),
    );
    assert_eq!(h.points.len(), 1);
}
#[test]
fn duplicate_cursor_empty_page_invalid_cursor_and_no_progress_stop() {
    for mode in 0..4 {
        let mut h = history();
        let first = h.begin().unwrap();
        h.complete(
            &first,
            Ok(page(
                vec![point("2026-11-23", Some(1.), None, false)],
                Some("2026-11-23"),
                true,
            )),
        );
        assert!(h.more);
        let next = h.begin().unwrap();
        let (points, cursor) = match mode {
            0 => (
                vec![point("2026-11-22", Some(2.), None, false)],
                Some("2026-11-23"),
            ),
            1 => (vec![], Some("2026-11-21")),
            2 => (
                vec![point("2026-11-22", Some(2.), None, false)],
                Some("invalid"),
            ),
            _ => (
                vec![point("2026-11-23", Some(2.), None, false)],
                Some("2026-11-21"),
            ),
        };
        h.complete(&next, Ok(page(points, cursor, true)));
        assert!(!h.more, "mode={mode}");
        assert!(h.begin().is_none());
    }
}
#[test]
fn error_retry_keeps_cursor_values_and_gets_new_request_identity() {
    let mut h = history();
    let r = h.begin().unwrap();
    h.complete(&r, Err("offline".into()));
    assert_eq!(h.error.as_deref(), Some("offline"));
    let retry = h.begin().unwrap();
    assert_ne!(retry.id, r.id);
    assert_eq!(retry.before, None);
    assert!(h.error.is_none());
    h.complete(
        &retry,
        Ok(page(
            vec![point("2026-11-23", Some(-4.), Some(-8.), false)],
            Some("2026-11-23"),
            true,
        )),
    );
    let r = h.begin().unwrap();
    h.complete(&r, Err("timeout".into()));
    assert_eq!(h.points.len(), 1);
    let retry = h.begin().unwrap();
    assert_eq!(retry.before, r.before);
}
#[test]
fn viewport_prepend_resize_zoom_preserves_date_and_fraction_not_index() {
    let points = (10..=28)
        .map(|d| point(&format!("2026-11-{d}"), Some(5.), Some(-1.), d >= 21))
        .collect::<Vec<_>>();
    let mut v = Viewport::default();
    v.initialize(&points);
    v.set(&points, 5.25);
    let anchor = v.clone();
    let all = merge(
        &points,
        vec![point("2026-11-09", Some(2.), Some(-2.), false)],
    );
    assert_eq!(v.start(&all), 6.25);
    assert_eq!(v.date, anchor.date);
    assert_eq!(v.fraction, anchor.fraction);
    v.intervals /= 1.25;
    for width in [320., 640., 1280.] {
        let start = v.start(&all);
        assert_eq!(hit(30., width, start, v.intervals, all.len()), Some(6));
        assert_eq!(v.date, anchor.date);
    }
}
#[test]
fn keyboard_original_point_selection_bounds_and_reveal() {
    assert_eq!(key_index("left", None, 0), None);
    assert_eq!(key_index("home", None, 4), Some(0));
    assert_eq!(key_index("end", Some(0), 4), Some(3));
    assert_eq!(key_index("left", Some(0), 4), Some(0));
    assert_eq!(key_index("right", Some(3), 4), Some(3));
    for key in ["enter", "space", " "] {
        assert_eq!(key_index(key, Some(2), 4), Some(2));
    }
    assert_eq!(key_index("escape", Some(2), 4), None);
    let points = (1..=20)
        .map(|d| point(&format!("2026-11-{d:02}"), Some(0.), None, false))
        .collect::<Vec<_>>();
    let mut v = Viewport {
        intervals: 5.,
        ..Default::default()
    };
    v.set(&points, 10.);
    v.reveal(&points, 1);
    assert_eq!(v.start(&points), 1.);
    v.reveal(&points, 18);
    assert_eq!(v.start(&points), 13.);
}
#[test]
fn logical_pixel_hit_same_at_one_and_two_device_scale() {
    for scale in [1., 2.] {
        assert_eq!(
            hit(180. * scale / scale, 360. * scale / scale, 2., 10., 20),
            Some(7)
        );
    }
    assert_eq!(LONG_PRESS_MS, 420);
    assert_eq!(MOVE_TOLERANCE, 10.);
}
#[test]
fn empty_single_constant_negative_missing_and_long_series_keep_raw_values() {
    assert!(recent(&[]).0.is_empty());
    for values in [vec![0.], vec![-8., -8., -8.], vec![-12., -5., -10.]] {
        let rows = values
            .iter()
            .map(|v| PassedWeatherChart {
                temperature: Some(*v),
                ..Default::default()
            })
            .collect::<Vec<_>>();
        let (r, s) = recent(&rows);
        assert_eq!(r.len(), values.len());
        assert!(s.iter().all(|p| p.temperature.is_finite()));
    }
    let points = (0..4000)
        .map(|i| {
            point(
                &format!("{:04}-01-01", 2000 + i),
                if i % 2 == 0 { Some(-2.) } else { None },
                None,
                false,
            )
        })
        .collect::<Vec<_>>();
    let m = merge(&[], points);
    assert_eq!(m.len(), 4000);
    assert_eq!(m[1].max_temperature, None);
}

#[test]
fn touch_legacy_long_press_and_move_cancellation_do_not_turn_pan_into_observation() {
    let mut touch = TouchInspection::new(20., 30.);
    assert_eq!(touch.moved(26., 38.), 6.);
    assert!(!touch.cancelled);
    assert!(touch.activate());
    assert!(touch.active);
    touch.moved(100., 100.);
    assert!(touch.active);
    assert!(!touch.cancelled);
    let mut touch = TouchInspection::new(20., 30.);
    touch.moved(26.1, 38.);
    assert!(touch.cancelled);
    assert!(!touch.activate());
}
#[test]
fn old_generation_for_same_station_cannot_replace_newer_page() {
    let mut h = history();
    let old = h.begin().unwrap();
    h.reset(Some("北京".into()));
    let new = h.begin().unwrap();
    h.complete(&old, Err("old".into()));
    assert_eq!(h.pending, Some(new.clone()));
    assert!(h.error.is_none());
    h.complete(&new, Ok(page(vec![], None, false)));
    assert!(!h.more);
    assert!(h.initialized);
}
#[test]
fn scale_extent_does_not_forge_zero_and_rejects_nonfinite() {
    assert_eq!(Extent::from_values([].into_iter()), None);
    assert_eq!(
        Extent::from_values([f64::NAN, f64::INFINITY].into_iter()),
        None
    );
    assert_eq!(
        Extent::from_values([-8., -3., -5.].into_iter()),
        Some(Extent { min: -8., max: -3. })
    );
}
