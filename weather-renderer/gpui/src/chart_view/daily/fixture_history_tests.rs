//! In-memory bridge updates through the unchanged chart models; no App/Window.
use super::Entrance;
use crate::{
    RunMode,
    chart_model::{DailyZoom, Viewport, daily_chart_rows},
    runtime_bridge::{Bridge, Command, DisplayState, Phase, Updates},
};

fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.001, "{actual} != {expected}");
}
fn anchor_x(viewport: &Viewport, state: &DisplayState, width: f32) -> f32 {
    let rows = daily_chart_rows(&state.history.points);
    let index = rows
        .iter()
        .position(|p| Some(&p.date) == viewport.date.as_ref())
        .unwrap();
    viewport
        .metrics(&rows, width)
        .x(index as f32, viewport.start(&rows))
}
fn observed(stage: &str, name: &str, viewport: &Viewport, state: &DisplayState, width: f32) {
    let rows = daily_chart_rows(&state.history.points);
    eprintln!(
        "fixture-history-model scenario={name} stage={stage} raw={} eligible={} W={width} I={} manual={} date={:?} fraction={} tail={} T={} X={}",
        state.history.points.len(),
        rows.len(),
        viewport.intervals,
        viewport.explicit_zoom,
        viewport.date,
        viewport.fraction,
        viewport.trailing_intervals,
        viewport.start(&rows),
        anchor_x(viewport, state, width),
    );
}
async fn received(
    updates: &mut Updates,
    previous: &mut DisplayState,
    viewport: &mut Viewport,
    entrance: &mut Entrance,
    width: f32,
) {
    loop {
        let next = updates.next().await.unwrap();
        let rows = daily_chart_rows(&next.history.points);
        // These are the same acceptance -> eligible projection -> model calls as
        // Charts::sync, including any pending/error states watch does deliver.
        entrance.sync(&previous.history, &next.history);
        viewport.sync_history(&previous.history, &next.history, &rows, width);
        assert!(!entrance.armed && entrance.started.is_none());
        let settled = next.phase == Phase::Ready && next.history.pending.is_none();
        *previous = next;
        if settled {
            return;
        }
    }
}
async fn prepend_case(name: &str, manual: bool) {
    let (bridge, mut updates) = Bridge::start(
        tokio::runtime::Handle::current(),
        RunMode::fixture(name).unwrap(),
    );
    let mut current = DisplayState::default();
    let mut viewport = Viewport::default();
    let mut entrance = Entrance::default();
    // Physical plot width W excludes the existing 36px fixed axis.
    let mut width = 676. - 36.;
    received(
        &mut updates,
        &mut current,
        &mut viewport,
        &mut entrance,
        width,
    )
    .await;
    assert_eq!(current.history.points.len(), 40);
    assert_eq!(viewport.date.as_deref(), Some("2026-07-15"));
    assert_eq!(viewport.intervals, 9.);
    let rows = daily_chart_rows(&current.history.points);
    if manual {
        viewport.zoom(&rows, width, DailyZoom::In);
        near(viewport.intervals, 7.2);
        assert!(viewport.explicit_zoom);
    }
    // Exercise actual pan conversion rather than setting a new absolute index
    // during prepend: establish June18 + .25 before any page arrives.
    let delta = (viewport.start(&rows) - 1.25) * viewport.metrics(&rows, width).spacing;
    viewport.pan(&rows, delta, width);
    assert_eq!(viewport.date.as_deref(), Some("2026-06-18"));
    near(viewport.fraction, 0.25);
    let span = viewport.intervals;
    let anchor = viewport.date.clone();
    let screen_x = anchor_x(&viewport, &current, width);
    near(screen_x, if manual { 9.861111 } else { 13.888889 });
    observed("pan", name, &viewport, &current, width);
    let mut accepted_pages = 0;
    let mut raw_len = 40;
    for id in 1..=if name.ends_with("-error") { 4 } else { 3 } {
        bridge.send(Command::History).unwrap();
        received(
            &mut updates,
            &mut current,
            &mut viewport,
            &mut entrance,
            width,
        )
        .await;
        observed("received", name, &viewport, &current, width);
        assert_eq!(viewport.date, anchor);
        near(viewport.fraction, 0.25);
        assert_eq!(viewport.trailing_intervals, 0);
        near(viewport.intervals, span);
        assert_eq!(viewport.explicit_zoom, manual);
        near(anchor_x(&viewport, &current, width), screen_x);
        if current.history.error.is_some() {
            assert_eq!(name, "history-pagination-error");
            assert_eq!(id, 2);
            assert_eq!(current.history.points.len(), raw_len);
            near(
                viewport.start(&daily_chart_rows(&current.history.points)),
                4.25,
            );
        } else {
            accepted_pages += 1;
            raw_len = [43, 46, 48][accepted_pages - 1];
            assert_eq!(current.history.points.len(), raw_len);
            near(
                viewport.start(&daily_chart_rows(&current.history.points)),
                [4.25, 6.25, 8.25][accepted_pages - 1],
            );
            assert_eq!(current.history.accepted_request.as_ref().unwrap().id, id);
        }
    }
    assert_eq!(accepted_pages, 3);
    assert!(!current.history.more);
    assert_eq!(daily_chart_rows(&current.history.points).len(), 47);
    if manual {
        let rows = daily_chart_rows(&current.history.points);
        for resized in [420., 80., 640.] {
            width = resized;
            // The real measured-width path calls clamp, not initialize/zoom.
            viewport.clamp(&rows, width);
            observed("resize", name, &viewport, &current, width);
            assert_eq!(viewport.date, anchor);
            near(viewport.fraction, 0.25);
            near(viewport.intervals, span);
            assert!(viewport.explicit_zoom);
            near(viewport.start(&rows), 8.25);
            let expected_spacing = (width.max(320.) - 60.) / span;
            near(viewport.metrics(&rows, width).spacing, expected_spacing);
            near(
                anchor_x(&viewport, &current, width),
                30. - 0.25 * expected_spacing,
            );
        }
        near(anchor_x(&viewport, &current, width), screen_x);
    }
    bridge.close.request();
    while updates.next().await.unwrap().phase != Phase::Closed {}
}

#[tokio::test]
async fn fixture_history_received_prepend_preserves_anchor_without_entrance_replay() {
    for name in ["history-pagination", "history-pagination-error"] {
        prepend_case(name, false).await;
    }
}

#[tokio::test]
async fn fixture_history_received_prepend_resize_preserves_manual_span() {
    for name in ["history-pagination", "history-pagination-error"] {
        prepend_case(name, true).await;
    }
}
