//! The only Tokio boundary. One owner task, one service/session, one subscription.
//! UI cancellation never cancels core's owned-session cleanup.
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};
use tokio::{
    runtime::Handle,
    sync::{mpsc, watch},
    task::JoinHandle,
};
use weather_gui_core::{
    GuiConfigStore, GuiEngineEvent, GuiService, GuiWeatherCache, ServiceEvent,
    resolve_gui_cache_path, resolve_gui_config_path,
};
use weather_schema::WeatherSnapshot;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Phase {
    Loading,
    Ready,
    Failed,
    Closing,
    Closed,
}

#[derive(Clone, Debug)]
pub(crate) struct DisplayState {
    pub phase: Phase,
    pub connection: String,
    pub station: Option<String>,
    pub weather: Option<WeatherSnapshot>,
    pub source: &'static str,
    pub error: Option<String>,
    pub ready: bool,
}
impl Default for DisplayState {
    fn default() -> Self {
        Self {
            phase: Phase::Loading,
            connection: "连接中".into(),
            station: None,
            weather: None,
            source: "尚无天气数据",
            error: None,
            ready: false,
        }
    }
}

#[derive(Clone)]
pub(crate) struct CloseSignal {
    sender: watch::Sender<bool>,
    pub completed: Arc<AtomicBool>,
}
impl CloseSignal {
    pub fn channel() -> (Self, watch::Receiver<bool>) {
        let (sender, receiver) = watch::channel(false);
        (
            Self {
                sender,
                completed: Arc::new(AtomicBool::new(false)),
            },
            receiver,
        )
    }
    pub fn request(&self) {
        self.sender.send_replace(true);
    }
}

pub(crate) struct Bridge {
    retry: mpsc::Sender<()>,
    pub close: CloseSignal,
    // Kept until the UI is released; Drop requests cleanup, never aborts it.
    _owner: JoinHandle<()>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.close.request();
    }
}
impl Bridge {
    pub fn start(runtime: Handle) -> (Self, Updates) {
        let (retry, mut commands) = mpsc::channel(1);
        let (close, mut closing) = CloseSignal::channel();
        let (states, updates) = watch::channel(DisplayState::default());
        let completion = close.completed.clone();
        let owner = runtime.spawn(async move {
            loop {
                match open_service() {
                    Ok(service) => {
                        if let Err(error) =
                            drive(service, commands, closing, &states, &completion).await
                        {
                            publish(&states, |state| {
                                state.phase = Phase::Closing;
                                state.error = Some(format!("等待实际会话清理失败：{error}"));
                            });
                        }
                        return;
                    }
                    Err(error) => {
                        publish(&states, |state| {
                            state.phase = Phase::Failed;
                            state.error = Some(error);
                        });
                        tokio::select! {
                            _ = closing.changed() => break,
                            command = commands.recv() => if command.is_none() { break; },
                        }
                    }
                }
            }
            // No service was opened, so there are no owned resources to drain.
            mark_closed(&states, &completion);
        });
        (
            Self {
                retry,
                close,
                _owner: owner,
            },
            Updates(updates),
        )
    }
    pub fn retry(&self) {
        let _ = self.retry.try_send(());
    }
}

pub(crate) struct Updates(watch::Receiver<DisplayState>);
impl Updates {
    // Tokio watch is runtime-independent; all business futures stay in drive().
    pub async fn next(&mut self) -> Option<DisplayState> {
        self.0.changed().await.ok()?;
        Some(self.0.borrow_and_update().clone())
    }
}
fn publish(states: &watch::Sender<DisplayState>, update: impl FnOnce(&mut DisplayState)) {
    states.send_modify(update);
}
fn open_service() -> Result<GuiService, String> {
    let config = resolve_gui_config_path().map_err(|error| error.to_string())?;
    let cache = resolve_gui_cache_path(&config).map_err(|error| error.to_string())?;
    Ok(GuiService::new(
        GuiConfigStore::open(config),
        GuiWeatherCache::new(cache),
    ))
}

// The actor serializes bootstrap/retry. The one request is joined or aborted+joined
// before shutdown; replies cannot outlive their request or overwrite a newer one.
// No reconnect/switch-station API is exposed here until core's safety lane lands.
async fn drive(
    service: GuiService,
    mut commands: mpsc::Receiver<()>,
    mut closing: watch::Receiver<bool>,
    states: &watch::Sender<DisplayState>,
    completion: &AtomicBool,
) -> Result<(), watch::error::RecvError> {
    let termination = termination_signal();
    tokio::pin!(termination);
    let mut events = service.subscribe();
    let mut service_closed = service.subscribe_closed();
    let mut request = Some(start_preview(service.clone(), states.clone()));
    loop {
        if *closing.borrow_and_update() {
            break;
        }
        tokio::select! {
            biased;
            _ = closing.changed() => break,
            _ = &mut termination => break,
            _ = service_closed.changed() => break,
            command = commands.recv() => {
                if command.is_none() { break; }
                if request.is_none() {
                    publish(states, |state| { state.phase = Phase::Loading; state.error = None; });
                    request = Some(start_preview(service.clone(), states.clone()));
                }
            }
            result = async { request.as_mut().expect("guarded request").await }, if request.is_some() => {
                request.take();
                match result {
                    Ok(Ok(preview)) => publish(states, |state| {
                        state.phase = if preview.error.is_some() && preview.weather.is_none() { Phase::Failed } else { Phase::Ready };
                        state.station = preview.station;
                        state.weather = preview.weather;
                        state.source = preview.source;
                        state.ready = preview.ready;
                        state.error = preview.error;
                    }),
                    result => publish(states, |state| {
                        state.phase = Phase::Failed;
                        state.error = Some(match result { Ok(Err(error)) => error, Err(error) => error.to_string(), _ => unreachable!() });
                    }),
                }
            }
            event = events.recv() => match event {
                Ok(ServiceEvent::Connection(connection)) => publish(states, |state| state.connection = connection.into()),
                Ok(ServiceEvent::Resynchronized(_)) => {
                    if request.is_none() { request = Some(start_preview(service.clone(), states.clone())); }
                },
                Ok(ServiceEvent::Engine(event)) => match *event {
                    GuiEngineEvent::Weather { snapshot } => publish(states, |state| {
                        if matching_station(state.station.as_deref(), &snapshot) {
                            state.source = if snapshot.stale { "引擎事件 · 过期缓存" } else { "引擎实时事件" };
                            state.weather = Some(*snapshot);
                        }
                    }),
                    GuiEngineEvent::Status { status } => publish(states, |state| state.ready = status.ready),
                    _ => {},
                },
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    publish(states, |state| state.error = Some(format!("遗漏 {skipped} 条事件，重新读取状态/天气")));
                    if request.is_none() { request = Some(start_preview(service.clone(), states.clone())); }
                },
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }
    publish(states, |state| {
        state.phase = Phase::Closing;
        state.connection = "正在清理本窗口拥有的会话…".into();
    });
    eprintln!("weather-gpui: Closing; waiting for core shutdown_owned");
    if let Some(request) = request {
        request.abort();
        let _ = request.await;
    }
    drop(events);
    // Deliberately no 200ms GPUI quit hook, forced daemon stop, or optimistic timeout.
    // Core is the sole authority on whether this renderer owns a daemon.
    service.shutdown_owned().await;
    if service.shutdown_timed_out() {
        publish(states, |state| {
            state.error = Some("GUI 退出等待超时；仍在等待实际会话清理完成".into());
        });
    }
    // The GUI wait deadline is diagnostic, not permission to quit. Keep the
    // service and actor alive until core has actually drained/reaped resources.
    finish_close(service_closed, states, completion).await
}

async fn finish_close(
    mut actual_closed: watch::Receiver<bool>,
    states: &watch::Sender<DisplayState>,
    completion: &AtomicBool,
) -> Result<(), watch::error::RecvError> {
    while !*actual_closed.borrow_and_update() {
        // A lost signal is not successful cleanup or permission for AppKit YES.
        actual_closed.changed().await?;
    }
    mark_closed(states, completion);
    Ok(())
}

fn mark_closed(states: &watch::Sender<DisplayState>, completion: &AtomicBool) {
    completion.store(true, Ordering::Release);
    publish(states, |state| state.phase = Phase::Closed);
    eprintln!("weather-gpui: Closed; actual core cleanup completed");
}

fn matching_station(selected: Option<&str>, snapshot: &WeatherSnapshot) -> bool {
    selected.is_some_and(|name| {
        snapshot
            .station
            .as_ref()
            .is_some_and(|station| station.name == name)
    })
}
struct Preview {
    station: Option<String>,
    weather: Option<WeatherSnapshot>,
    source: &'static str,
    ready: bool,
    error: Option<String>,
}
fn start_preview(
    service: GuiService,
    states: watch::Sender<DisplayState>,
) -> JoinHandle<Result<Preview, String>> {
    tokio::spawn(async move {
        let bootstrap = service.bootstrap().await?;
        let station = bootstrap
            .config
            .stations
            .iter()
            .find(|station| station.enabled)
            .map(|station| station.name.clone());
        // Core selection is explicit; bootstrap/sidebar reads do not select it.
        if let Some(name) = station.as_ref() {
            service.select_station(name.clone()).await?;
        }
        let cached = bootstrap.initial_weather;
        publish(&states, |state| {
            state.station = station.clone();
            state.ready = bootstrap.status.ready;
            state.weather = cached.clone();
            state.source = if cached.is_some() {
                "GUI 当日显示缓存 · 正在查询引擎"
            } else {
                "站点已读取 · 正在查询引擎"
            };
        });
        let Some(name) = station.as_ref() else {
            return Ok(Preview {
                station,
                weather: None,
                source: "没有启用站点；请在现有配置中添加站点",
                ready: bootstrap.status.ready,
                error: None,
            });
        };
        let (weather, source, error) = match service.weather(name.clone(), None, false).await {
            Ok(weather) => {
                let source = if weather.stale {
                    "引擎查询 · 过期缓存"
                } else {
                    "引擎查询（非强制刷新）"
                };
                (Some(weather), source, None)
            }
            Err(error) => (cached, "GUI 当日显示缓存（查询失败）", Some(error)),
        };
        eprintln!(
            "weather-gpui: preview station={:?} temperature={:?} stale={:?} source={source} error={error:?}",
            station,
            weather
                .as_ref()
                .and_then(|weather| weather.real.as_ref())
                .and_then(|real| real.temperature),
            weather.as_ref().map(|weather| weather.stale)
        );
        Ok(Preview {
            station,
            weather,
            source,
            ready: bootstrap.status.ready,
            error,
        })
    })
}

// Signals request the same cleanup path as window/menu close. No process kill or
// shutdown RPC is issued here; GuiService decides ownership during cleanup.
async fn termination_signal() {
    #[cfg(unix)]
    {
        if let Ok(mut terminate) =
            tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            tokio::select! { _ = terminate.recv() => {}, _ = tokio::signal::ctrl_c() => {} }
        } else {
            let _ = tokio::signal::ctrl_c().await;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = tokio::signal::ctrl_c().await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    // Integration seam: core's GUI wait can finish before its Closed watch.
    #[tokio::test]
    async fn gui_wait_timeout_does_not_publish_closed_until_actual_cleanup() {
        let (actual, closed) = watch::channel(false);
        let (states, updates) = watch::channel(DisplayState {
            phase: Phase::Closing,
            ..Default::default()
        });
        let completion = Arc::new(AtomicBool::new(false));
        let done = completion.clone();
        let mut owner = tokio::spawn(async move { finish_close(closed, &states, &done).await });
        // Simulate the bounded GUI wait returning a timeout while core retains
        // the cleanup owner. That outcome must not open either quit gate.
        let gui_wait = tokio::time::timeout(std::time::Duration::from_millis(20), &mut owner).await;
        assert!(gui_wait.is_err());
        assert_eq!(updates.borrow().phase, Phase::Closing);
        assert!(!completion.load(Ordering::Acquire));
        actual.send_replace(true);
        owner.await.unwrap().unwrap();
        assert_eq!(updates.borrow().phase, Phase::Closed);
        assert!(completion.load(Ordering::Acquire));
    }

    #[tokio::test]
    async fn actual_cleanup_success_publishes_closed_and_lost_watch_does_not() {
        for actual_complete in [true, false] {
            let (actual, closed) = watch::channel(actual_complete);
            let (states, updates) = watch::channel(DisplayState {
                phase: Phase::Closing,
                ..Default::default()
            });
            let completion = AtomicBool::new(false);
            drop(actual);
            assert_eq!(
                finish_close(closed, &states, &completion).await.is_ok(),
                actual_complete
            );
            assert_eq!(completion.load(Ordering::Acquire), actual_complete);
            assert_eq!(
                updates.borrow().phase,
                if actual_complete {
                    Phase::Closed
                } else {
                    Phase::Closing
                }
            );
        }
    }

    #[test]
    fn events_only_update_the_selected_station() {
        let snapshot = WeatherSnapshot {
            station: Some(weather_schema::StationRef {
                name: "北京".into(),
                ..Default::default()
            }),
            ..Default::default()
        };
        assert!(matching_station(Some("北京"), &snapshot));
        assert!(!matching_station(Some("上海"), &snapshot));
        assert!(!matching_station(None, &snapshot));
    }
    #[test]
    fn closing_is_idempotent_and_not_completion() {
        let (sender, receiver) = watch::channel(false);
        let signal = CloseSignal {
            sender,
            completed: Arc::new(AtomicBool::new(false)),
        };
        signal.request();
        signal.request();
        assert!(*receiver.borrow());
        assert!(!signal.completed.load(Ordering::Acquire));
    }
}
