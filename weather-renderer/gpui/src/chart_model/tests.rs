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
fn daily_eligible_projection_empty_acceptance_keeps_unestablished_span() {
    let mut h = history();
    let previous = h.clone();
    let request = h.begin().unwrap();
    h.complete(
        &request,
        Ok(page(
            vec![point("2026-11-23", None, None, true)],
            Some("2026-11-23"),
            true,
        )),
    );
    let mut viewport = Viewport::default();
    viewport.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
    assert_eq!(viewport.intervals, 0.);
    assert_eq!(viewport.date, None);
    assert_eq!(h.points.len(), 1);
    assert!(h.more);
    assert_eq!(h.accepted_request, Some(request));
}

#[test]
fn daily_eligible_projection_preserves_merge_and_finite_members() {
    let raw = vec![
        point("2026-11-20", None, None, true),
        point("2026-11-21", Some(f64::NAN), Some(f64::INFINITY), false),
        point("2026-11-22", Some(-0.), None, false),
        point("2026-11-23", None, Some(-5.), true),
        point("2026-11-24", Some(0.), Some(f64::NEG_INFINITY), false),
    ];
    let eligible = daily_chart_rows(&raw);
    assert_eq!(eligible.len(), 3);
    assert!(eligible[0].max_temperature.unwrap().is_sign_negative());
    assert_eq!(eligible[1].min_temperature, Some(-5.));
    assert_eq!(eligible[2].max_temperature, Some(0.));
    assert_eq!(raw.len(), 5);
    for reversed in [false, true] {
        let missing = point("2026-11-23", None, None, true);
        let finite = point("2026-11-23", Some(0.), None, false);
        let pair = if reversed {
            vec![finite, missing]
        } else {
            vec![missing, finite]
        };
        let merged = merge(&[], pair);
        let merged = merge(&merged, vec![point("2026-11-23", None, Some(-5.), false)]);
        let merged = merge(
            &merged,
            vec![
                point("2026-11-23", Some(f64::NAN), None, false),
                point("2026-11-22", None, None, false),
            ],
        );
        assert_eq!(merged.len(), 2);
        let rows = daily_chart_rows(&merged);
        assert_eq!(rows, vec![point("2026-11-23", Some(0.), Some(-5.), true)]);
        assert_eq!(merged[0].date, "2026-11-22");
    }
}

fn daily_eligible_history_rows(forecast: usize) -> Vec<DailyTemperaturePoint> {
    let first = chrono::NaiveDate::from_ymd_opt(2026, 1, 1).unwrap();
    (0..40)
        .map(|i| {
            point(
                &(first + chrono::Days::new(i)).to_string(),
                Some(10.),
                Some(-2.),
                i as usize >= forecast,
            )
        })
        .collect()
}

#[test]
fn daily_eligible_projection_mixed_prepend_uses_dates_and_zoom_ownership() {
    for input in [
        None,
        Some(DailyZoom::In),
        Some(DailyZoom::Out),
        Some(DailyZoom::Pinch(0.2)),
    ] {
        let mut h = history();
        let mut v = Viewport::default();
        daily_default_span_accept(
            &mut h,
            &mut v,
            daily_eligible_history_rows(30),
            "2026-01-01",
            640.,
        );
        let rows = daily_chart_rows(&h.points);
        if let Some(input) = input {
            v.zoom(&rows, 640., input);
        }
        v.set(&rows, 10.25, 640.);
        let anchor = v.clone();
        let previous = h.clone();
        let request = h.begin().unwrap();
        h.complete(
            &request,
            Ok(page(
                vec![
                    point("2025-12-29", None, None, false),
                    point("2025-12-30", Some(0.), None, false),
                    point("2025-12-31", None, None, false),
                ],
                Some("2025-12-29"),
                true,
            )),
        );
        let rows = daily_chart_rows(&h.points);
        assert_eq!(h.points.len(), 43);
        assert_eq!(rows.len(), 41);
        v.sync_history(&previous, &h, &rows, 640.);
        assert_eq!(v.date, anchor.date);
        assert_eq!(v.fraction, 0.25);
        near(v.start(&rows), 11.25);
        near(v.intervals, anchor.intervals);
        assert_eq!(v.explicit_zoom, input.is_some());
        for width in [800., 640.] {
            v.clamp(&rows, width);
            assert_eq!(v.date, anchor.date);
        }
    }
}

#[test]
fn daily_eligible_projection_empty_and_removed_anchor_repair_without_rescale() {
    for manual in [false, true] {
        let mut h = history();
        let mut v = Viewport::default();
        daily_default_span_accept(
            &mut h,
            &mut v,
            daily_eligible_history_rows(30),
            "2026-01-01",
            640.,
        );
        let rows = daily_chart_rows(&h.points);
        if manual {
            v.zoom(&rows, 640., DailyZoom::Out);
        }
        v.set(&rows, 10.25, 640.);
        let intervals = v.intervals;
        // Direct replacement seam, not a fabricated Weather reset/merge removal.
        let previous = h.clone();
        h.points = Arc::new(
            rows.iter()
                .filter(|r| Some(&r.date) != v.date.as_ref())
                .cloned()
                .collect(),
        );
        let rows = daily_chart_rows(&h.points);
        v.sync_history(&previous, &h, &rows, 640.);
        assert_eq!(v.date.as_ref(), Some(&rows[0].date));
        assert_eq!((v.fraction, v.trailing_intervals), (0., 0));
        near(v.intervals, intervals);
        let previous = h.clone();
        h.points = Arc::new(vec![point("2026-01-01", None, None, false)]);
        v.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v.date, None);
        near(v.intervals, intervals);
        assert_eq!(v.explicit_zoom, manual);
        let previous = h.clone();
        h.points = Arc::new(daily_eligible_history_rows(0)); // would default to I=7, B=0
        let rows = daily_chart_rows(&h.points);
        v.sync_history(&previous, &h, &rows, 640.);
        assert_eq!(v.date.as_ref(), Some(&rows[0].date));
        near(v.intervals, intervals); // same accepted identity must not own scale
        assert_eq!(v.explicit_zoom, manual);
        let previous = h.clone();
        let request = h.begin().unwrap();
        h.complete(
            &request,
            Ok(page(
                vec![point("2025-12-31", Some(1.), None, false)],
                Some("2025-12-31"),
                true,
            )),
        );
        let rows = daily_chart_rows(&h.points);
        v.sync_history(&previous, &h, &rows, 640.);
        near(v.intervals, if manual { intervals } else { 8. });
        assert_eq!(v.date.as_deref(), Some("2026-01-01"));
    }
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
    v.initialize(&points, 320.);
    v.set(&points, 5.25, 320.);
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
    v.set(&points, 10., 320.);
    v.reveal(&points, 1, 320.);
    assert_eq!(v.start(&points), 1.);
    v.reveal(&points, 18, 320.);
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

fn daily_rows(len: usize, forecast: usize) -> Vec<DailyTemperaturePoint> {
    (0..len)
        .map(|i| {
            point(
                &format!("2026-11-{:02}", i + 1),
                Some(10.),
                Some(-2.),
                i >= forecast,
            )
        })
        .collect()
}
fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.0001, "{actual} != {expected}");
}
#[test]
fn daily_narrow_metrics_extent_initial_restore_and_reveal() {
    for (len, anchor, width, intervals, spacing, content, max_start) in [
        (1, 0, 200., 1., 260., 320., 120. / 260.),
        (3, 0, 200., 2., 130., 320., 120. / 130.),
        (19, 11, 200., 9., 260. / 9., 580., 380. / (260. / 9.)),
        (19, 11, 320., 9., 260. / 9., 580., 9.),
        (19, 11, 640., 9., 580. / 9., 1220., 9.),
    ] {
        let rows = daily_rows(len, anchor);
        let mut v = Viewport::default();
        v.initialize(&rows, width);
        assert_eq!(v.intervals, intervals);
        let m = v.metrics(&rows, width);
        near(m.spacing, spacing);
        near(m.content_width, content);
        near(m.max_start(), max_start);
        if len == 19 && width == 200. {
            assert_eq!(v.start(&rows), 9.);
            near(m.x(11., v.start(&rows)), 87.777_78);
        }
        v.set(&rows, max_start, width);
        near(v.start(&rows), max_start);
        near(
            m.x((len - 1) as f32, v.start(&rows)),
            if len == 1 { 40. } else { width - 30. },
        );
        if len == 3 {
            v.set(&rows, 0., width);
            for (i, x) in [30., 160., 290.].into_iter().enumerate() {
                near(m.x(i as f32, 0.), x);
            }
            v.reveal(&rows, 2, width);
            near(m.scroll(v.start(&rows)), 120.);
        }
    }
}
#[test]
fn daily_narrow_metrics_stable_i_prepend_resize_and_extent_clamped_exception() {
    let rows = (10..=28)
        .map(|d| point(&format!("2026-11-{d}"), Some(5.), Some(-1.), d >= 21))
        .collect::<Vec<_>>();
    let mut v = Viewport::default();
    v.initialize(&rows, 200.);
    v.set(&rows, 5.25, 200.);
    let saved = v.clone();
    v.reveal(&rows, 6, 200.);
    assert_eq!(v, saved); // Revealing an already visible point is a true anchor no-op.
    near(v.metrics(&rows, 200.).x(6., v.start(&rows)), 51.666667);
    let prepended = merge(
        &rows,
        (7..=9)
            .map(|d| point(&format!("2026-11-{d:02}"), Some(4.), None, false))
            .collect(),
    );
    v.initialize(&prepended, 200.);
    v.clamp(&prepended, 200.);
    assert_eq!(v, saved);
    assert_eq!(v.start(&prepended), 8.25);
    near(
        v.metrics(&prepended, 200.).x(9., v.start(&prepended)),
        51.666667,
    );
    v.clamp(&rows, 640.);
    assert_eq!(v, saved);
    near(v.metrics(&rows, 640.).x(6., v.start(&rows)), 78.333333);
    v.set(&rows, v.metrics(&rows, 200.).max_start(), 200.);
    v.clamp(&rows, 640.); // Extent-clamped exception: narrow right edge is not admissible at W640.
    near(v.start(&rows), 9.);
    assert_eq!(v.intervals, 9.);
    v.intervals = (v.intervals * 1.25).min(MAX_DAILY_INTERVALS);
    v.clamp(&rows, 640.);
    near(v.start(&rows), 6.75);
    v.initialize(&prepended, 640.);
    assert_eq!(v.intervals, 11.25); // Explicit zoom is not recomputed on prepend.
}
#[test]
fn daily_narrow_metrics_singleton_boundary_keeps_real_date_fraction_and_reset() {
    let rows = daily_rows(1, 0);
    let mut v = Viewport::default();
    v.initialize(&rows, 60.);
    v.pan(&rows, -260., 60.);
    assert_eq!(v.start(&rows), 1.);
    assert_eq!(v.trailing_intervals, 1);
    assert_eq!(v.fraction, 0.);
    assert_eq!(v.date.as_deref(), Some(rows[0].date.as_str()));
    assert_eq!(hit(30., 60., v.start(&rows), v.intervals, 1), Some(0));
    assert!(v.metrics(&rows, 60.).x(0., v.start(&rows)) < 0.);
    v.clamp(&rows, 59.);
    assert_eq!(v.trailing_intervals, 1); // Still valid: do not discard legitimate offset.
    v.reveal(&rows, 0, 60.);
    near(v.start(&rows), 0.5);
    assert_eq!(v.trailing_intervals, 0);
    assert_eq!(hit(30., 60., v.start(&rows), v.intervals, 1), Some(0));
    assert_eq!(v.metrics(&rows, 60.).visible_range(v.start(&rows)), (0, 0));
    v.pan(&rows, -1000., 60.);
    v.clamp(&rows, 200.);
    near(v.start(&rows), 120. / 260.);
    assert_eq!(v.trailing_intervals, 0);
    assert_eq!(v.date.as_deref(), Some(rows[0].date.as_str()));
    v.clamp(&rows, 640.);
    assert_eq!(v.start(&rows), 0.);
    v.pan(&rows, -1000., 60.);
    v.clamp(&daily_rows(2, 0), 60.);
    assert_eq!(v.trailing_intervals, 0); // A real second date now represents the interval.
    assert_eq!(v.date.as_deref(), Some("2026-11-02"));
    v.initialize(&[], 60.);
    assert_eq!(v.date, None);
    assert_eq!(v.start(&[]), 0.);
    assert_eq!(v.trailing_intervals, 0);
    assert_eq!(Viewport::default().trailing_intervals, 0);
    v.initialize(&rows, 200.);
    assert_eq!(v.start(&rows), 0.);
}
#[test]
fn daily_narrow_metrics_shared_pan_hit_culling_and_physical_reveal() {
    let rows = daily_rows(19, 11);
    let mut wheel = Viewport::default();
    wheel.initialize(&rows, 200.);
    wheel.set(&rows, 5.25, 200.);
    let mut touch = wheel.clone();
    let m = wheel.metrics(&rows, 200.);
    wheel.pan(&rows, -m.spacing, 200.);
    touch.pan(&rows, -m.spacing, 200.);
    assert_eq!(wheel, touch);
    near(wheel.start(&rows), 6.25);
    let saved = wheel.clone();
    for dx in [0., f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
        wheel.pan(&rows, dx, 200.);
        assert_eq!(wheel, saved);
    }
    for scale in [1., 2.] {
        for i in 0..rows.len() {
            let x = m.x(i as f32, wheel.start(&rows));
            if (0. ..=200.).contains(&x) {
                assert_eq!(
                    hit(
                        x * scale / scale,
                        200. * scale / scale,
                        wheel.start(&rows),
                        wheel.intervals,
                        rows.len()
                    ),
                    Some(i)
                );
                let (first, last) = m.visible_range(wheel.start(&rows));
                assert!((first..=last).contains(&i));
            }
        }
    }
    assert_eq!(hit(-1., 200., 6.25, 9., 19), None);
    assert_eq!(hit(201., 200., 6.25, 9., 19), None);
    assert_eq!(hit(0., 200., 6.25, 9., 19), Some(5)); // candidate is rejected by pointer_selection behind physical clip
    assert!(m.x(5., 6.25) < 0.);
    wheel.reveal(&rows, 18, 200.);
    near(m.x(18., wheel.start(&rows)), 170.);
    wheel.reveal(&rows, 0, 200.);
    assert_eq!(wheel.start(&rows), 0.);
}

// Exercise the same accepted-request seam used by Charts::sync, including
// coalesced begin/completion publications; no request IDs are manufactured.
fn daily_default_span_accept(
    history: &mut History,
    viewport: &mut Viewport,
    rows: Vec<DailyTemperaturePoint>,
    cursor: &str,
    width: f32,
) {
    let previous = history.clone();
    let request = history.begin().unwrap();
    history.complete(&request, Ok(page(rows, Some(cursor), true)));
    assert_eq!(history.accepted_request.as_ref(), Some(&request));
    viewport.sync_history(
        &previous,
        history,
        &daily_chart_rows(&history.points),
        width,
    );
}

#[test]
fn daily_default_span_preserves_fraction_until_physical_boundary_requires_clamp() {
    let mut h = history();
    let mut v = Viewport::default();
    daily_default_span_accept(&mut h, &mut v, daily_rows(7, 0), "2026-11-01", 200.);
    v.set(&h.points, 0.25, 200.);
    let date = v.date.clone();
    let rows = (1..=31)
        .map(|day| point(&format!("2026-10-{day:02}"), Some(5.), None, false))
        .collect();
    daily_default_span_accept(&mut h, &mut v, rows, "2026-10-01", 200.);
    assert_eq!(v.intervals, 8.);
    assert!(!v.explicit_zoom);
    assert_eq!(v.date, date);
    assert_eq!(v.fraction, 0.25);
    assert_eq!(v.start(&h.points), 31.25); // Not reset to default B=29.
    v.clamp(&h.points, 640.);
    assert_eq!(v.start(&h.points), 29.); // Boundary exception, not date drift.
    assert_ne!(v.date, date);
    assert_eq!(v.fraction, 0.);
    assert_eq!(v.intervals, 8.);
    assert!(!v.explicit_zoom);
}

#[test]
fn daily_default_span_singleton_tail_normalizes_only_when_real_date_arrives() {
    let mut h = history();
    let mut v = Viewport::default();
    daily_default_span_accept(&mut h, &mut v, daily_rows(1, 0), "2026-11-01", 59.);
    v.set(&h.points, 1.001, 59.);
    assert_eq!(v.trailing_intervals, 1);
    let saved = v.clone();
    v.sync_history(&h, &h, &daily_chart_rows(&h.points), 59.);
    assert_eq!(v, saved);
    // History accepts the page but closes pagination when it adds no earlier date.
    daily_default_span_accept(
        &mut h,
        &mut v,
        vec![point("2026-11-02", Some(5.), None, true)],
        "2026-10-31",
        59.,
    );
    assert!(!h.more);
    assert_eq!(v.intervals, 1.);
    assert_eq!(v.trailing_intervals, 0);
    assert_eq!(v.date.as_deref(), Some("2026-11-02"));
    near(v.fraction, saved.fraction);
    near(v.start(&h.points), 1.001);
    assert!(!v.explicit_zoom);
    v.clamp(&h.points, 640.);
    assert_eq!(v.start(&h.points), 0.);
}

#[test]
fn daily_default_span_noop_zoom_does_not_claim_override_and_limits_stay_fixed() {
    let mut h = history();
    let mut v = Viewport::default();
    v.zoom(&[], 640., DailyZoom::Out);
    assert_eq!(v, Viewport::default());
    daily_default_span_accept(&mut h, &mut v, daily_rows(1, 0), "2026-11-01", 640.);
    let saved = v.clone();
    for input in [
        DailyZoom::In,
        DailyZoom::Pinch(1.),
        DailyZoom::Pinch(0.),
        DailyZoom::Pinch(f32::NAN),
        DailyZoom::Pinch(f32::INFINITY),
        DailyZoom::Pinch(f32::NEG_INFINITY),
    ] {
        v.zoom(&h.points, 640., input);
        assert_eq!(v, saved);
    }
    daily_default_span_accept(
        &mut h,
        &mut v,
        vec![
            point("2026-10-30", Some(5.), None, false),
            point("2026-10-31", Some(5.), None, false),
        ],
        "2026-10-30",
        640.,
    );
    assert_eq!(v.intervals, 2.); // Still auto after bounded/no-op user inputs.
    assert!(!v.explicit_zoom);
    v.zoom(&h.points, 640., DailyZoom::Pinch(-2.)); // Existing divisor floor 0.1.
    assert_eq!(v.intervals, 20.);
    assert!(v.explicit_zoom);
    for _ in 0..16 {
        v.zoom(&h.points, 640., DailyZoom::Out);
    }
    assert_eq!(v.intervals, MAX_DAILY_INTERVALS);
    let saved = v.clone();
    v.zoom(&h.points, 640., DailyZoom::Out);
    v.zoom(&h.points, 640., DailyZoom::Pinch(-0.5));
    assert_eq!(v, saved);
    v.zoom(&h.points, 640., DailyZoom::Pinch(f32::MAX));
    assert_eq!(v.intervals, 1.);
    assert!(v.explicit_zoom);
}

#[test]
fn daily_zoom_supports_full_year_span_while_keeping_rightmost_day_stationary() {
    let start_date = chrono::NaiveDate::from_ymd_opt(2025, 12, 2).unwrap();
    let year_rows: Vec<DailyTemperaturePoint> = (0..366)
        .map(|offset| {
            let d = start_date + chrono::Days::new(offset);
            point(&d.to_string(), Some(18.), Some(6.), offset >= 359)
        })
        .collect();
    let width = 820.;
    let mut v = Viewport::default();
    v.initialize(&year_rows, width);
    assert!(v.intervals < 15.);
    while v.intervals < MAX_DAILY_INTERVALS {
        v.zoom(&year_rows, width, DailyZoom::Out);
        let m = v.metrics(&year_rows, width);
        assert!(
            (m.x(365., v.start(&year_rows)) - (width - 30.)).abs() < 0.002,
            "rightmost day drifted at intervals={}: {}",
            v.intervals,
            m.x(365., v.start(&year_rows))
        );
    }
    assert_eq!(v.intervals, 365.);
    let m = v.metrics(&year_rows, width);
    near(v.start(&year_rows), 0.);
    near(m.x(0., v.start(&year_rows)), 30.);
    near(m.x(365., v.start(&year_rows)), width - 30.);
}

#[test]
fn daily_default_span_sync_failure_rejection_and_existing_generation_reset() {
    for manual in [false, true] {
        let mut h = history();
        let mut v = Viewport::default();
        daily_default_span_accept(&mut h, &mut v, daily_rows(7, 0), "2026-11-01", 640.);
        if manual {
            v.zoom(&h.points, 640., DailyZoom::Out);
        }
        let saved = v.clone();
        for _ in 0..3 {
            v.sync_history(&h, &h, &daily_chart_rows(&h.points), 640.);
        }
        assert_eq!(v, saved);
        let previous = h.clone();
        let stale = h.accepted_request.clone().unwrap();
        let request = h.begin().unwrap();
        v.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
        let pending = h.clone();
        h.complete(&stale, Ok(page(daily_rows(20, 0), None, false)));
        assert_eq!(h.pending.as_ref(), Some(&request));
        v.sync_history(&pending, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v, saved);
        h.complete(&request, Err("offline fixture".into()));
        v.sync_history(&pending, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v, saved);
        // Even different rows in an unrelated Arc cannot stand in for an
        // accepted request identity (an adversarial publication, not a new ID).
        let previous = h.clone();
        h.points = Arc::new(daily_rows(9, 0));
        v.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v, saved);
        let retry = h.begin().unwrap();
        let pending = h.clone();
        h.complete(&retry, Ok(page(daily_rows(9, 0), None, false)));
        v.sync_history(&pending, &h, &daily_chart_rows(&h.points), 640.);
        assert_eq!(v.intervals, if manual { 7.5 } else { 7. });
        assert_eq!(v.explicit_zoom, manual);
        for station in ["北京", "上海"] {
            let previous = h.clone();
            h.reset(Some(station.into()));
            v.sync_history(&previous, &h, &daily_chart_rows(&h.points), 640.);
            assert_eq!(v, Viewport::default());
            let reset = h.clone();
            h.complete(&retry, Ok(page(daily_rows(20, 0), None, false)));
            v.sync_history(&reset, &h, &daily_chart_rows(&h.points), 640.);
            assert_eq!(v, Viewport::default());
            // No-forecast fallback is the last real point: B=4, E=6, I=2.
            daily_default_span_accept(&mut h, &mut v, daily_rows(7, 7), "2026-11-01", 640.);
            assert_eq!(v.intervals, 2.);
            assert_eq!(v.start(&h.points), 4.);
            assert!(!v.explicit_zoom);
            v.zoom(&h.points, 640., DailyZoom::Out);
            assert!(v.explicit_zoom);
        }
    }
}

#[test]
fn daily_zoom_anchors_right_point_stationary_across_dense_and_sparse_spans() {
    let rows = daily_rows(30, 23);
    let width = 640.;
    let mut v = Viewport::default();
    v.initialize(&rows, width);
    // Initially anchored near the right end (index 29 at x = 610)
    let initial_right_x = v.metrics(&rows, width).x(29., v.start(&rows));
    near(initial_right_x, width - 30.);

    for step in [
        DailyZoom::Out,
        DailyZoom::Out,
        DailyZoom::Out,
        DailyZoom::In,
        DailyZoom::In,
    ] {
        v.zoom(&rows, width, step);
        let m = v.metrics(&rows, width);
        near(m.x(29., v.start(&rows)), width - 30.);
    }

    // Even when zoomed out wider than total loaded points (e.g. 8 days -> 7 total intervals),
    // the rightmost point remains pinned at `width - 30`: first revealing left points 2..0,
    // then compressing `x(0)` rightward from `30.` once `intervals > 7.`.
    let short = daily_rows(8, 5);
    let mut sv = Viewport::default();
    sv.initialize(&short, width);
    for _ in 0..5 {
        sv.zoom(&short, width, DailyZoom::Out);
        let m = sv.metrics(&short, width);
        near(m.x(7., sv.start(&short)), width - 30.);
        if sv.intervals > 7. {
            near(sv.start(&short), 0.);
            assert!(m.x(0., sv.start(&short)) > 30.);
        } else {
            near(sv.start(&short), 7. - sv.intervals);
        }
    }
}
