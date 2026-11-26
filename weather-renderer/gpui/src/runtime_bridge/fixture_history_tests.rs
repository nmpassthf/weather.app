//! CPU-only tests of the fixture's actual command/dispatch/received-state path.
use super::*;
use crate::{RunMode, fixtures::Scenario};
use weather_schema::GetTemperatureHistoryResponse;

struct Fixture {
    scenario: Scenario,
    states: watch::Sender<DisplayState>,
    updates: Updates,
    job: Option<Job>,
}
impl Fixture {
    fn new(name: &str) -> Self {
        let scenario = Scenario::load(name).unwrap();
        let (states, updates) = watch::channel(scenario.state().unwrap());
        Self {
            scenario,
            states,
            updates: Updates(updates),
            job: None,
        }
    }
    async fn command(&mut self, command: Command) -> DisplayState {
        fixture_command(&self.scenario, &self.states, &mut self.job, command).await;
        self.updates.next().await.unwrap()
    }
    async fn result(&mut self) -> (Request, Result<GetTemperatureHistoryResponse, String>) {
        match self.job.take().unwrap().await.unwrap().unwrap() {
            Reply::History(request, result) => (request, *result),
            _ => panic!("expected the shared History reply envelope"),
        }
    }
    async fn deliver(
        &mut self,
        request: Request,
        result: Result<GetTemperatureHistoryResponse, String>,
    ) -> DisplayState {
        complete_history(
            &self.states,
            Ok(Ok(Reply::History(request, Box::new(result)))),
        );
        self.updates.next().await.unwrap()
    }
    async fn page(&mut self) -> DisplayState {
        self.command(Command::History).await;
        let (request, result) = self.result().await;
        self.deliver(request, result).await
    }
}

#[tokio::test]
async fn fixture_history_ordered_pages_use_real_requests_and_raw_merge() {
    let mut f = Fixture::new("history-pagination");
    let initial = f.states.borrow().clone();
    assert_eq!(initial.history.points.len(), 40);
    assert_eq!(initial.history.before.as_deref(), Some("2026-06-17"));
    assert!(initial.history.more && initial.history.accepted_request.is_none());
    for (id, before, next, raw_page, raw_total, eligible_total, more) in [
        (1, "2026-06-17", "2026-06-14", 4, 43, 43, true),
        (2, "2026-06-14", "2026-06-11", 4, 46, 45, true),
        (3, "2026-06-11", "2026-06-09", 3, 48, 47, false),
    ] {
        let pending = f.command(Command::History).await;
        let request = pending.history.pending.clone().unwrap();
        assert_eq!(request.id, id);
        assert_eq!(request.station, initial.station.clone().unwrap());
        assert_eq!(request.generation, initial.history.generation);
        assert_eq!(request.before.as_deref(), Some(before));
        assert_eq!(pending.tasks.get(TaskKind::History), TaskState::Running);
        // The actual handler suppresses another in-flight command (no publish).
        fixture_command(&f.scenario, &f.states, &mut f.job, Command::History).await;
        assert_eq!(f.states.borrow().history.pending.as_ref(), Some(&request));
        let (delivered, result) = f.result().await;
        assert_eq!(delivered, request);
        let page = result.as_ref().unwrap();
        assert_eq!(page.points.len(), raw_page);
        assert_eq!(page.next_before_date.as_deref(), Some(next));
        assert_eq!(page.has_more_history, more);
        let accepted = f.deliver(delivered, result).await;
        assert_eq!(accepted.history.accepted_request.as_ref(), Some(&request));
        assert!(accepted.history.pending.is_none() && accepted.history.error.is_none());
        assert_eq!(accepted.history.points.len(), raw_total);
        assert_eq!(
            crate::chart_model::daily_chart_rows(&accepted.history.points).len(),
            eligible_total
        );
        assert!(
            accepted
                .history
                .points
                .windows(2)
                .all(|p| p[0].date < p[1].date)
        );
        assert_eq!(accepted.history.before.as_deref(), Some(next));
        assert_eq!(accepted.history.more, more);
        assert_eq!(accepted.tasks.get(TaskKind::History), TaskState::Completed);
        assert_eq!(accepted.weather, initial.weather);
        assert_eq!(
            accepted.weather_event_revision,
            initial.weather_event_revision
        );
    }
    let last = f.states.borrow().clone();
    for (date, high, low) in [
        ("2026-06-17", Some(35.), Some(23.)),
        ("2026-06-14", Some(28.), Some(19.)),
        ("2026-06-11", Some(25.), Some(16.)),
        ("2026-06-12", None, None),
        ("2026-06-13", Some(26.), None),
    ] {
        let row = last.history.points.iter().find(|p| p.date == date).unwrap();
        assert_eq!((row.max_temperature, row.min_temperature), (high, low));
        assert!(!row.forecast);
    }
    assert_eq!(
        last.history.points.iter().filter(|p| p.forecast).count(),
        10
    );
    for _ in 0..2 {
        let exhausted = f.command(Command::History).await;
        assert!(f.job.is_none() && exhausted.history.pending.is_none());
        assert!(Arc::ptr_eq(&last.history.points, &exhausted.history.points));
        assert_eq!(
            exhausted.history.accepted_request,
            last.history.accepted_request
        );
        assert_eq!(exhausted.history.before.as_deref(), Some("2026-06-09"));
        assert!(!exhausted.history.more);
    }
}

#[tokio::test]
async fn fixture_history_delivered_id_station_generation_and_cursor_must_match() {
    let mut f = Fixture::new("history-pagination");
    let pending = f.command(Command::History).await;
    let (request, result) = f.result().await;
    let page = result.unwrap();
    for field in 0..4 {
        let mut wrong = request.clone();
        match field {
            0 => wrong.id += 1,
            1 => wrong.station = "unsupported-synthetic-station".into(),
            2 => wrong.generation += 1,
            _ => wrong.before = Some("2026-06-14".into()),
        }
        let rejected = f.deliver(wrong, Ok(page.clone())).await;
        assert_eq!(rejected.history.pending, pending.history.pending);
        assert!(Arc::ptr_eq(
            &rejected.history.points,
            &pending.history.points
        ));
        assert!(rejected.history.accepted_request.is_none());
        assert_eq!(rejected.history.before, pending.history.before);
    }
    let accepted = f.deliver(request.clone(), Ok(page.clone())).await;
    assert_eq!(accepted.history.accepted_request, Some(request.clone()));
    assert_eq!(accepted.history.points.len(), 43);
    let duplicate = f.deliver(request, Ok(page)).await;
    assert!(Arc::ptr_eq(
        &accepted.history.points,
        &duplicate.history.points
    ));
    assert_eq!(
        duplicate.history.accepted_request,
        accepted.history.accepted_request
    );
}

#[tokio::test]
async fn fixture_history_replay_retires_old_generation_and_rearms_bounded_error() {
    for replay in [Command::Retry, Command::Reload, Command::Restart] {
        let mut f = Fixture::new("history-pagination-error");
        f.command(Command::History).await;
        let (old, old_result) = f.result().await;
        let reset = f.command(replay).await;
        assert_eq!(reset.history.generation, old.generation + 1);
        assert_eq!(reset.history.points.len(), 40);
        assert!(reset.history.accepted_request.is_none());
        let pending = f.command(Command::History).await;
        let current = pending.history.pending.clone().unwrap();
        assert_eq!(current.id, old.id);
        assert_eq!(current.before, old.before);
        assert_ne!(current.generation, old.generation);
        let rejected = f.deliver(old, old_result).await;
        assert_eq!(rejected.history.pending, Some(current.clone()));
        assert_eq!(rejected.history.points.len(), 40);
        let (request, result) = f.result().await;
        assert_eq!(request, current);
        let accepted = f.deliver(request, result).await;
        assert_eq!(accepted.history.points.len(), 43);
        let failed = f.page().await;
        assert!(failed.history.error.is_some());
        assert_eq!(failed.history.accepted_request.unwrap().id, 1);
        assert_eq!(f.page().await.history.accepted_request.unwrap().id, 3);
    }
}

#[tokio::test]
async fn fixture_history_retirement_cancels_job_and_blocks_unselected_or_closed_dispatch() {
    for command in [Command::ClearSelection, Command::Stop, Command::Reload] {
        let mut f = Fixture::new("history-pagination");
        let pending = f.command(Command::History).await;
        let replay = matches!(command, Command::Reload);
        let retired = f.command(command).await;
        assert!(f.job.is_none() && retired.history.pending.is_none());
        assert_eq!(retired.history.generation, pending.history.generation + 1);
        assert_eq!(retired.tasks.get(TaskKind::History), TaskState::Cancelled);
        if !replay {
            f.command(Command::History).await;
            assert!(f.job.is_none());
        }
    }
    for phase in [Phase::Closing, Phase::Closed] {
        let mut f = Fixture::new("history-pagination");
        publish(&f.states, |s| s.phase = phase);
        let before = f.states.borrow().trace_revision;
        fixture_command(&f.scenario, &f.states, &mut f.job, Command::History).await;
        assert!(f.job.is_none() && f.states.borrow().history.pending.is_none());
        assert_eq!(f.states.borrow().trace_revision, before);
    }
}

#[tokio::test]
async fn fixture_history_unknown_cursor_is_error_not_synthetic_exhaustion() {
    let mut f = Fixture::new("history-pagination");
    publish(&f.states, |s| s.history.before = Some("2026-06-16".into()));
    let initial = f.states.borrow().history.clone();
    let failed = f.page().await;
    assert!(
        failed
            .history
            .error
            .as_ref()
            .unwrap()
            .contains("未知历史游标")
    );
    assert!(failed.history.more);
    assert_eq!(failed.history.before, initial.before);
    assert!(Arc::ptr_eq(&failed.history.points, &initial.points));
    assert!(failed.history.accepted_request.is_none());
}

async fn settled(updates: &mut Updates) -> DisplayState {
    loop {
        let state = updates.next().await.unwrap();
        if state.phase == Phase::Ready && state.history.pending.is_none() {
            return state;
        }
    }
}

#[tokio::test]
async fn fixture_history_bridge_receives_explicit_retry_and_terminal_exhaustion() {
    for name in ["history-pagination", "history-pagination-error"] {
        let (bridge, mut updates) =
            Bridge::start_with_backend(Handle::current(), RunMode::fixture(name).unwrap(), || {
                panic!("fixture pagination opened production backend")
            });
        let initial = settled(&mut updates).await;
        assert_eq!(initial.history.points.len(), 40);
        for id in 1..=if name.ends_with("-error") { 4 } else { 3 } {
            bridge.send(Command::History).unwrap();
            let state = settled(&mut updates).await;
            if name.ends_with("-error") && id == 2 {
                let history = state.history.clone();
                assert!(history.error.as_ref().unwrap().contains("合成分页失败"));
                assert_eq!(history.points.len(), 43);
                assert_eq!(history.before.as_deref(), Some("2026-06-14"));
                assert!(history.more && history.pending.is_none());
                assert_eq!(history.accepted_request.as_ref().unwrap().id, 1);
                assert_eq!(state.tasks.get(TaskKind::History), TaskState::Failed);
                // A handled-command barrier, not a sleep: unrelated commands must
                // not replay a failed page. Only the next explicit History retries.
                bridge.send(Command::Diagnostics).unwrap();
                let barrier = settled(&mut updates).await;
                assert_eq!(barrier.logs.len(), 1);
                assert_eq!(barrier.history.error, history.error);
                assert_eq!(barrier.history.accepted_request, history.accepted_request);
                assert!(Arc::ptr_eq(&barrier.history.points, &history.points));
            } else {
                assert_eq!(state.history.accepted_request.as_ref().unwrap().id, id);
                assert!(state.history.error.is_none());
                if state.history.more {
                    assert!(matches!(state.history.points.len(), 43 | 46));
                } else {
                    assert_eq!(state.history.points.len(), 48);
                    assert_eq!(state.history.before.as_deref(), Some("2026-06-09"));
                }
            }
        }
        bridge.send(Command::History).unwrap();
        let exhausted = settled(&mut updates).await;
        assert!(!exhausted.history.more && exhausted.history.pending.is_none());
        assert_eq!(exhausted.history.points.len(), 48);
        bridge.close.request();
        while updates.next().await.unwrap().phase != Phase::Closed {}
        assert!(bridge.close.completed.load(Ordering::Acquire));
    }
}

#[tokio::test]
async fn fixture_history_opt_in_leaves_normal_unknown_and_default_modes_unchanged() {
    assert!(matches!(RunMode::default(), RunMode::Production));
    for name in [
        "history-pagination-unknown",
        "",
        "normal-history-pagination",
    ] {
        assert!(RunMode::fixture(name).is_err());
    }
    for name in ["normal", "short-history", "all-missing"] {
        let mut f = Fixture::new(name);
        assert!(!f.scenario.history_enabled());
        let before = f.states.borrow().clone();
        let after = f.command(Command::History).await;
        assert!(f.job.is_none());
        assert!(Arc::ptr_eq(&before.history.points, &after.history.points));
        assert!(!after.history.more);
        assert!(after.history.before.is_none() && after.history.pending.is_none());
        if name == "normal" {
            assert_eq!(after.history.points.len(), 40);
            let paged = Scenario::load("history-pagination")
                .unwrap()
                .state()
                .unwrap();
            assert_eq!(paged.history.points, after.history.points);
            assert_eq!(paged.weather, after.weather);
        }
    }
}
