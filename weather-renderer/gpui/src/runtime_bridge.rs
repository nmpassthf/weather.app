//! One runtime owner, service, event subscription; independently cancellable reads.
use crate::chart_model::{History, Request};
use crate::diagnostics::{TaskKind, TaskState, Tasks};
use crate::image_model::{ImageCache, ImageState, Picture};
use std::collections::{HashMap, HashSet};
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
    GuiConfigStore, GuiEngineEvent, GuiService, GuiWeatherCache, ServiceEvent, ThemePreference,
    UiPreferencesStore, resolve_gui_cache_path, resolve_gui_config_path,
    resolve_ui_preferences_path,
};
use weather_schema::{AppConfig, EngineStatus, StationConfig, StationRef, WeatherSnapshot};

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
    pub tasks: Tasks,
    pub fixture: bool,
    // Diagnostic publication sequence only; never an accepted weather-event revision.
    pub trace_revision: u64,
    pub connection: String,
    pub station: Option<String>,
    pub weather: Option<WeatherSnapshot>,
    // Accepted selected-station events, not payload changes or display publishes.
    pub weather_event_revision: u64,
    pub summaries: HashMap<String, WeatherSnapshot>,
    pub source: &'static str,
    pub error: Option<String>,
    // Sticky across reads/restoration; acknowledged by Retry or a new mutation.
    pub mutation_error: Option<String>,
    pub ready: bool,
    pub config: Option<AppConfig>,
    pub status: Option<EngineStatus>,
    pub query: String,
    pub search: Vec<StationRef>,
    pub searching: bool,
    pub busy: bool,
    pub logs: Vec<String>,
    pub config_text: String,
    pub debug: bool,
    pub theme: ThemePreference,
    pub preference_error: Option<String>,
    pub history: History,
    pub image: ImageState,
}
impl Default for DisplayState {
    fn default() -> Self {
        Self {
            phase: Phase::Loading,
            tasks: Tasks::default(),
            fixture: false,
            trace_revision: 0,
            connection: "连接中".into(),
            station: None,
            weather: None,
            weather_event_revision: 0,
            summaries: HashMap::new(),
            source: "尚无天气数据",
            error: None,
            mutation_error: None,
            ready: false,
            config: None,
            status: None,
            query: String::new(),
            search: vec![],
            searching: false,
            busy: false,
            logs: vec![],
            config_text: String::new(),
            debug: false,
            theme: ThemePreference::System,
            preference_error: None,
            history: History::default(),
            image: ImageState::default(),
        }
    }
}
#[derive(Clone, Debug)]
pub(crate) enum Command {
    History,
    Image(String),
    CloseImage,
    Retry,
    Reload,
    ClearSelection,
    RestoreSelection(Option<String>),
    Hidden(HashSet<String>),
    Select(String),
    Search(String),
    SaveStations(Vec<StationConfig>),
    Diagnostics,
    Debug(bool),
    Theme(ThemePreference),
    Restart,
    Stop,
}
impl Command {
    // Names/selection equality only: never log queries, configuration or payloads.
    pub(crate) fn trace_name(&self) -> &'static str {
        match self {
            Self::History => "History",
            Self::Image(_) => "Image",
            Self::CloseImage => "CloseImage",
            Self::Retry => "Retry",
            Self::Reload => "Reload",
            Self::ClearSelection => "ClearSelection",
            Self::RestoreSelection(_) => "RestoreSelection",
            Self::Hidden(_) => "Hidden",
            Self::Select(_) => "Select",
            Self::Search(_) => "Search",
            Self::SaveStations(_) => "SaveStations",
            Self::Diagnostics => "Diagnostics",
            Self::Debug(_) => "Debug",
            Self::Theme(_) => "Theme",
            Self::Restart => "Restart",
            Self::Stop => "Stop",
        }
    }
    pub(crate) fn matches_selection(&self, state: &DisplayState) -> Option<bool> {
        match self {
            Self::Select(name) => Some(state.station.as_ref() == Some(name)),
            Self::RestoreSelection(station) => Some(&state.station == station),
            _ => None,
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
    commands: mpsc::Sender<Command>,
    pub close: CloseSignal,
    _owner: JoinHandle<()>,
}
impl Drop for Bridge {
    fn drop(&mut self) {
        self.close.request();
    }
}
impl Bridge {
    pub fn start(runtime: Handle, mode: crate::RunMode) -> (Self, Updates) {
        Self::start_with_backend(runtime, mode, open_service)
    }
    fn start_with_backend(
        runtime: Handle,
        mode: crate::RunMode,
        open: impl Fn() -> Result<GuiService, String> + Send + 'static,
    ) -> (Self, Updates) {
        // Branch before resolving any production path or discovering a daemon.
        match mode {
            crate::RunMode::Production => {}
            #[cfg(feature = "gui-fixtures")]
            crate::RunMode::Fixture(scenario) => return Self::start_fixture(runtime, scenario),
        }
        let (commands, mut receiver) = mpsc::channel(16);
        let (close, mut closing) = CloseSignal::channel();
        let (states, updates) = watch::channel(DisplayState::default());
        let completion = close.completed.clone();
        let owner = runtime.spawn(async move {
            loop {
                match open() {
                    Ok(service) => { if let Err(error) = drive(service, receiver, closing, &states, &completion).await { publish(&states, |s| { s.phase = Phase::Closing; s.tasks.set(TaskKind::Cleanup, TaskState::Failed); s.error = Some(format!("等待实际会话清理失败：{error}")); }); } return; }
                    Err(error) => { publish(&states, |s| { s.phase = Phase::Failed; s.tasks.set(TaskKind::Read, TaskState::Failed); s.error = Some(error); }); tokio::select! { _ = closing.changed() => break, command = receiver.recv() => if command.is_none() { break; } } }
                }
            }
            mark_closed(&states, &completion);
        });
        (
            Self {
                commands,
                close,
                _owner: owner,
            },
            Updates(updates),
        )
    }
    // Bounded queue saturation is surfaced to the caller, never silently discarded.
    #[track_caller]
    pub fn send(&self, command: Command) -> Result<(), String> {
        let name = command.trace_name();
        let result = self
            .commands
            .try_send(command)
            .map_err(|e| format!("操作未提交，请稍后重试：{e}"));
        crate::trace_event(format_args!(
            "command-submit name={name} origin={} accepted={}",
            std::panic::Location::caller(),
            result.is_ok()
        ));
        result
    }
}
pub(crate) struct Updates(watch::Receiver<DisplayState>);
impl Updates {
    pub async fn next(&mut self) -> Option<DisplayState> {
        self.0.changed().await.ok()?;
        Some(self.0.borrow_and_update().clone())
    }
}
fn publish(states: &watch::Sender<DisplayState>, update: impl FnOnce(&mut DisplayState)) {
    states.send_modify(|state| {
        let revision = state.trace_revision.wrapping_add(1);
        update(state);
        // Replays can replace the whole state; publication IDs must not restart.
        state.trace_revision = revision;
        crate::trace_event(format_args!(
            "publish revision={} phase={:?} fixture={} observed={} error={}",
            state.trace_revision,
            state.phase,
            state.fixture,
            state.weather.as_ref().is_some_and(|w| w.real.is_some()),
            state.error.is_some()
        ));
    });
}
fn open_service() -> Result<GuiService, String> {
    let config = resolve_gui_config_path().map_err(|e| e.to_string())?;
    let cache = resolve_gui_cache_path(&config).map_err(|e| e.to_string())?;
    Ok(GuiService::new(
        GuiConfigStore::open(config),
        GuiWeatherCache::new(cache),
    ))
}
fn log(state: &mut DisplayState, message: String) {
    state.logs.push(message);
    if state.logs.len() > 40 {
        state.logs.drain(..state.logs.len() - 40);
    }
}
// Do not expose credentials, proxy URLs, raw provider payloads or arbitrary log text.
pub(crate) fn redacted_config(config: &str) -> String {
    fn scrub(value: &mut toml::Value) {
        match value {
            toml::Value::Table(table) => {
                for (key, value) in table {
                    if [
                        "key",
                        "proxy",
                        "endpoint",
                        "url",
                        "token",
                        "secret",
                        "password",
                        "credential",
                        "path",
                        "directory",
                        "file",
                    ]
                    .iter()
                    .any(|word| key.to_ascii_lowercase().contains(word))
                    {
                        *value = toml::Value::String("[已脱敏]".into());
                    } else {
                        scrub(value);
                    }
                }
            }
            toml::Value::Array(values) => values.iter_mut().for_each(scrub),
            toml::Value::String(text) if text.contains(['/', '\\', '@']) => {
                *text = "[已脱敏]".into();
            }
            _ => {}
        }
    }
    let Ok(mut value) = config.parse::<toml::Value>() else {
        return "配置无法安全解析；未显示原文".into();
    };
    scrub(&mut value);
    toml::to_string_pretty(&value).unwrap_or_else(|_| "配置无法安全显示".into())
}
#[derive(Debug)]
enum Reply {
    Boot(Box<weather_gui_core::BootstrapPayload>, bool),
    Image {
        id: String,
        station: Option<String>,
        generation: u64,
        result: Result<Picture, String>,
    },
    History(
        Request,
        Box<Result<weather_schema::GetTemperatureHistoryResponse, String>>,
    ),
    Weather {
        station: String,
        generation: u64,
        snapshot: Box<WeatherSnapshot>,
    },
    Search {
        query: String,
        generation: u64,
        stations: Vec<StationRef>,
    },
    Summaries(Vec<WeatherSnapshot>, bool),
    Config(Box<AppConfig>),
    Diagnostics(Box<EngineStatus>, String),
    Debug(bool),
    Theme(ThemePreference),
    Message(String),
}
type Job = JoinHandle<Result<Reply, String>>;
struct ImageJob {
    cancel: watch::Sender<bool>,
    owner: Job,
}
async fn cancel_image(job: &mut Option<ImageJob>) {
    if let Some(job) = job.take() {
        job.cancel.send_replace(true);
        // Download is cancellable; blocking decode is bounded and always joined.
        let _ = job.owner.await;
    }
}
async fn cancel(job: &mut Option<Job>) {
    if let Some(job) = job.take() {
        job.abort();
        let _ = job.await;
    }
}
fn bootstrap(service: GuiService) -> Job {
    tokio::spawn(async move {
        let debug = service.gui_config().await?.debug();
        let data = service.bootstrap().await?;
        Ok(Reply::Boot(Box::new(data), debug))
    })
}
fn weather(service: GuiService, station: String, generation: u64, refresh: bool) -> Job {
    tokio::spawn(async move {
        service
            .select_station_request(station.clone(), generation)
            .await?;
        let snapshot = service.weather(station.clone(), None, refresh).await?;
        eprintln!(
            "weather-gpui: weather station={station:?} generation={generation} stale={} observed={}",
            snapshot.stale,
            snapshot.real.is_some()
        );
        Ok(Reply::Weather {
            station,
            generation,
            snapshot: Box::new(snapshot),
        })
    })
}
// One owned task; at most two concurrent sidebar reads. Never selects a station.
fn station_summaries(
    service: GuiService,
    stations: Vec<StationConfig>,
    selected: Option<String>,
) -> Job {
    tokio::spawn(async move {
        let names: Vec<_> = stations
            .into_iter()
            .filter(|s| s.enabled && selected.as_deref() != Some(&s.name))
            .map(|s| s.name)
            .collect();
        let mut snapshots = Vec::new();
        let mut failed = false;
        for pair in names.chunks(2) {
            if let Some(second) = pair.get(1) {
                let (a, b) = tokio::join!(
                    service.weather(pair[0].clone(), None, false),
                    service.weather(second.clone(), None, false)
                );
                failed |= a.is_err() || b.is_err();
                snapshots.extend(a.ok());
                snapshots.extend(b.ok());
            } else {
                match service.weather(pair[0].clone(), None, false).await {
                    Ok(snapshot) => snapshots.push(snapshot),
                    Err(_) => failed = true,
                }
            }
        }
        Ok(Reply::Summaries(snapshots, failed))
    })
}
fn visible_selection(
    config: &AppConfig,
    preferred: Option<&str>,
    hidden: &HashSet<String>,
) -> Option<String> {
    let visible = |station: &&StationConfig| station.enabled && !hidden.contains(&station.name);
    config
        .stations
        .iter()
        .filter(visible)
        .find(|s| Some(s.name.as_str()) == preferred)
        .or_else(|| config.stations.iter().find(visible))
        .map(|s| s.name.clone())
}
fn current_reply(
    selected: Option<&str>,
    current_generation: u64,
    station: &str,
    generation: u64,
) -> bool {
    selected == Some(station) && current_generation == generation
}
async fn drive(
    service: GuiService,
    mut commands: mpsc::Receiver<Command>,
    mut closing: watch::Receiver<bool>,
    states: &watch::Sender<DisplayState>,
    completion: &AtomicBool,
) -> Result<(), watch::error::RecvError> {
    let termination = termination_signal();
    tokio::pin!(termination);
    let mut events = service.subscribe();
    let service_closed = service.subscribe_closed();
    publish(states, |s| {
        s.tasks.set(TaskKind::Preferences, TaskState::Running)
    });
    let preferences = tokio::task::spawn_blocking(|| {
        resolve_ui_preferences_path().and_then(UiPreferencesStore::open)
    })
    .await;
    publish(states, |s| {
        s.tasks.set(
            TaskKind::Preferences,
            if matches!(&preferences, Ok(Ok(_))) {
                TaskState::Completed
            } else {
                TaskState::Failed
            },
        )
    });
    match preferences {
        Ok(Ok(store)) => publish(states, |s| s.theme = store.preferences().theme),
        Ok(Err(error)) => publish(states, |s| {
            s.preference_error = Some(format!("偏好读取失败，未覆盖原文件：{error:#}"))
        }),
        Err(error) => publish(states, |s| s.preference_error = Some(error.to_string())),
    }
    let mut read = Some(bootstrap(service.clone()));
    let mut image: Option<ImageJob> = None;
    let mut image_generation = 0u64;
    let mut image_cache = ImageCache::default();
    let mut search: Option<Job> = None;
    let mut history: Option<Job> = None;
    let mut summaries: Option<Job> = None;
    let mut diagnostics: Option<Job> = None;
    let mut mutation: Option<Job> = None;
    let mut generation = 0u64;
    let mut search_generation = 0u64;
    let mut hidden = HashSet::new();
    let mut pending_selection = None;
    loop {
        publish(states, |s| {
            s.tasks.sync_active([
                read.is_some(),
                image.is_some(),
                history.is_some(),
                search.is_some(),
                mutation.is_some(),
                diagnostics.is_some(),
                summaries.is_some(),
            ])
        });
        if *closing.borrow_and_update() {
            break;
        }
        let apply_pending = mutation.is_none() && pending_selection.is_some();
        tokio::select! {
            biased;
            _ = closing.changed() => break,
            _ = &mut termination => break,
            command = async {
                if apply_pending { pending_selection.take() } else { commands.recv().await }
            } => {
                let Some(command) = command else { break; };
                let svc = service.clone();
                if matches!(command, Command::Select(_) | Command::ClearSelection | Command::RestoreSelection(_) | Command::Reload | Command::Retry | Command::SaveStations(_) | Command::Restart | Command::Stop | Command::Hidden(_)) {
                    cancel_image(&mut image).await; image_generation += 1;
                    publish(states, |s| s.image = ImageState::default());
                }
                match command {
                    Command::CloseImage => { cancel_image(&mut image).await; image_generation += 1; publish(states, |s| s.image = ImageState::default()); }
                    Command::Image(id) => {
                        // Only expose resource IDs supplied by the current engine snapshot.
                        if !crate::image_view::resources(states.borrow().weather.as_ref()).iter().any(|(_, key)| key == &id) { continue; }
                        if image.is_some() && states.borrow().image.id.as_ref() == Some(&id) { continue; }
                        cancel_image(&mut image).await; image_generation += 1;
                        let cached = image_cache.get(&id);
                        publish(states, |s| s.image = ImageState { id: Some(id.clone()), generation: image_generation, loading: cached.is_none(), picture: cached.clone(), error: None });
                        if cached.is_none() {
                            let station = states.borrow().station.clone(); let generation = image_generation;
                            let (cancel, mut cancelled) = watch::channel(false);
                            let owner = tokio::spawn(async move {
                                let download = tokio::select! { result = svc.resource(id.clone()) => result, _ = cancelled.changed() => return Err("图片请求已取消".into()) };
                                let result = match download {
                                    Ok(bytes) => tokio::task::spawn_blocking(move || crate::image_model::decode(bytes)).await.map_err(|e| e.to_string()).and_then(|r| r),
                                    Err(error) => Err(error),
                                };
                                Ok(Reply::Image { id, station, generation, result })
                            });
                            image = Some(ImageJob { cancel, owner });
                        }
                    }
                    Command::History => {
                        if history.is_none() && read.is_none() { history = start_history(svc, states); }
                    }
                    Command::Hidden(names) => {
                        hidden = names;
                        pending_selection = Some(Command::RestoreSelection(states.borrow().station.clone()));
                    }
                    Command::ClearSelection | Command::RestoreSelection(None) => {
                        if mutation.is_some() { pending_selection = Some(Command::ClearSelection); continue; }
                        cancel(&mut read).await; cancel(&mut summaries).await; cancel(&mut history).await; generation += 1;
                        if let Err(error) = svc.select_station_request(String::new(), generation).await { publish(states, |s| s.error = Some(error)); }
                        publish(states, |s| { s.station = None; s.history.reset(None); s.weather = None; s.phase = Phase::Ready; s.source = "没有可见城市；可恢复隐藏城市或搜索添加"; });
                    }
                    Command::Retry | Command::Reload | Command::Select(_) | Command::RestoreSelection(Some(_)) => {
                        if mutation.is_some() { pending_selection = Some(command); continue; }
                        cancel(&mut read).await;
                        cancel(&mut history).await;
                        cancel(&mut summaries).await;
                        let refresh = matches!(command, Command::Retry);
                        let reconnect = refresh && states.borrow().connection == "failed";
                        if refresh { publish(states, |s| s.mutation_error = None); }
                        let selected = match command {
                            Command::Select(name) => Some(name).filter(|name| !hidden.contains(name)),
                            Command::RestoreSelection(Some(name)) => states.borrow().config.as_ref().and_then(|config| visible_selection(config, Some(&name), &hidden)),
                            Command::Reload => None,
                            _ => states.borrow().station.clone().filter(|name| !hidden.contains(name)),
                        };
                        generation += 1;
                        publish(states, |s| { s.phase = Phase::Loading; s.error = None; if s.station != selected { s.weather = selected.as_ref().and_then(|name| s.summaries.get(name)).cloned(); } s.station = selected.clone(); s.history.reset(selected.clone()); });
                        read = Some(if reconnect {
                            tokio::spawn(async move {
                                svc.reconnect().await?;
                                bootstrap(svc).await.map_err(|e| e.to_string())?
                            })
                        } else { match selected { Some(name) => weather(svc, name, generation, refresh), None => bootstrap(svc) } });
                    }
                    Command::Search(query) => {
                        cancel(&mut search).await; search_generation += 1;
                        publish(states, |s| { s.query = query.clone(); s.search.clear(); s.searching = !query.trim().is_empty(); });
                        if !query.trim().is_empty() { let generation = search_generation; search = Some(tokio::spawn(async move { tokio::time::sleep(std::time::Duration::from_millis(220)).await; let stations = svc.search_stations(query.clone()).await?; Ok(Reply::Search { query, generation, stations }) })); }
                    }
                    Command::Diagnostics => {
                        cancel(&mut diagnostics).await;
                        diagnostics = Some(tokio::spawn(async move { let status = svc.status().await?; let config = svc.config_text(false).await?; Ok(Reply::Diagnostics(Box::new(status), redacted_config(&config))) }));
                    }
                    command => {
                        if mutation.is_some() { publish(states, |s| s.error = Some("操作未提交：上一操作尚未完成".into())); continue; }
                        if matches!(command, Command::SaveStations(_) | Command::Restart | Command::Stop) { cancel(&mut read).await; cancel(&mut search).await; cancel(&mut summaries).await; cancel(&mut history).await; publish(states, |s| s.history.reset(s.station.clone())); generation += 1; }
                        publish(states, |s| { s.busy = true; s.error = None; s.mutation_error = None; s.searching = false; });
                        mutation = Some(tokio::spawn(async move { match command {
                            Command::SaveStations(stations) => svc.update_stations(stations).await.map(|c| Reply::Config(Box::new(c))),
                            Command::Debug(value) => { svc.set_debug(value).await?; Ok(Reply::Debug(value)) }
                            Command::Theme(theme) => { tokio::task::spawn_blocking(move || { let mut store = resolve_ui_preferences_path().and_then(UiPreferencesStore::open).map_err(|e| format!("{e:#}"))?; store.set_theme(theme).map_err(|e| format!("{e:#}"))?; Ok(Reply::Theme(theme)) }).await.map_err(|e| e.to_string())? }
                            Command::Restart => svc.restart_engine().await.map(Reply::Message),
                            Command::Stop => svc.stop_engine().await.map(Reply::Message),
                            _ => unreachable!("read commands handled above"),
                        }}));
                    }
                }
            }
            result = async { read.as_mut().expect("guarded").await }, if read.is_some() => {
                record_result(states, TaskKind::Read, &result);
                read.take();
                match result {
                    Ok(Ok(Reply::Boot(data, debug))) => {
                        eprintln!("weather-gpui: bootstrap ready; configured_stations={}", data.config.stations.len());
                        let selected = visible_selection(&data.config, states.borrow().station.as_deref(), &hidden);
                        publish(states, |s| { s.phase = Phase::Ready; s.station = selected.clone(); s.config = Some(data.config); s.status = Some(data.status.clone()); s.ready = data.status.ready; s.debug = debug; s.summaries = data.cached_weather.into_iter().filter_map(|w| w.station.as_ref().map(|station| (station.name.clone(), w.clone()))).collect(); s.weather = selected.as_ref().and_then(|name| s.summaries.get(name)).cloned(); s.source = if selected.is_some() { "GUI 当日缓存 · 正在查询引擎" } else { "没有可见城市；可恢复隐藏城市或搜索添加" }; s.error = None; });
                        cancel(&mut history).await;
                        publish(states, |s| s.history.reset(s.station.clone()));
                        cancel(&mut summaries).await;
                        summaries = Some(station_summaries(service.clone(), states.borrow().config.as_ref().map(|c| c.stations.clone()).unwrap_or_default(), selected.clone()));
                        if let Some(name) = selected { generation += 1; read = Some(weather(service.clone(), name, generation, false)); }
                    }
                    Ok(Ok(Reply::Weather { station, generation: reply_generation, snapshot })) => { publish(states, |s| { apply_weather_reply(s, generation, station, reply_generation, *snapshot) }); if history.is_none() && !states.borrow().history.initialized && states.borrow().history.error.is_none() { history = start_history(service.clone(), states); } }
                    result => {publish(states, |s| fail_weather(s, reply_error(result))); if history.is_none() && states.borrow().history.station.is_some() && !states.borrow().history.initialized && states.borrow().history.error.is_none() { history=start_history(service.clone(),states); }}
                }
            }
            result = async { (&mut image.as_mut().expect("guarded").owner).await }, if image.is_some() => {
                record_result(states, TaskKind::Image, &result);
                image.take();
                match result {
                    Ok(Ok(Reply::Image { id, station, generation: request_generation, result })) if request_generation == image_generation && station == states.borrow().station && states.borrow().image.id.as_ref() == Some(&id) => {
                        if let Ok(picture) = &result { image_cache.insert(id, picture.clone()); }
                        publish(states, |s| { s.image.loading = false; match result { Ok(picture) => s.image.picture = Some(picture), Err(error) => s.image.error = Some(error) } });
                    }
                    Ok(Ok(_)) => {},
                    other => publish(states, |s| { s.image.loading = false; s.image.error = Some(reply_error(other)); }),
                }
            }
            result = async { history.as_mut().expect("guarded").await }, if history.is_some() => {
                history.take();
                complete_history(states, result);
            }
            result = async { search.as_mut().expect("guarded").await }, if search.is_some() => {
                record_result(states, TaskKind::Search, &result);
                search.take(); publish(states, |s| apply_search(s, search_generation, result));
            }
            result = async { mutation.as_mut().expect("guarded").await }, if mutation.is_some() => {
                record_result(states, TaskKind::Mutation, &result);
                mutation.take(); let mut reload = false;
                publish(states, |s| reload = apply_mutation(s, result));
                if reload && pending_selection.is_none() { read = Some(bootstrap(service.clone())); }
            }
            result = async { diagnostics.as_mut().expect("guarded").await }, if diagnostics.is_some() => {
                record_result(states, TaskKind::Diagnostics, &result);
                diagnostics.take(); publish(states, |s| match result {
                    Ok(Ok(Reply::Diagnostics(status, text))) => { s.ready = status.ready; s.status = Some(*status); s.config_text = text; }
                    result => s.error = Some(reply_error(result)),
                });
            }
            result = async { summaries.as_mut().expect("guarded").await }, if summaries.is_some() => {
                record_result(states, TaskKind::Summaries, &result);
                summaries.take(); if let Ok(Ok(Reply::Summaries(snapshots, _))) = result { publish(states, |s| { for snapshot in snapshots { if let Some(station) = &snapshot.station { s.summaries.insert(station.name.clone(), snapshot); } } }); }
            }
            event = events.recv() => match event {
                Ok(ServiceEvent::Connection(connection)) => publish(states, |s| s.connection = connection.into()),
                Ok(ServiceEvent::Resynchronized(config)) => { publish(states, |s| s.config = Some(*config)); if read.is_none() && mutation.is_none() { read = Some(bootstrap(service.clone())); } }
                Ok(ServiceEvent::Engine(event)) => handle_engine_event(states, &mut history, *event, |states| start_history(service.clone(), states)).await,
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => { publish(states, |s| log(s, format!("遗漏 {skipped} 条事件，重新读取"))); if read.is_none() && mutation.is_none() { read = Some(bootstrap(service.clone())); } }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    }
    begin_close(states);
    eprintln!("weather-gpui: Closing; waiting for core shutdown_owned");
    cancel(&mut read).await;
    cancel_image(&mut image).await;
    cancel(&mut search).await;
    cancel(&mut history).await;
    cancel(&mut summaries).await;
    cancel(&mut diagnostics).await;
    // Never abort a remote-successful mutation before core has reconciled it.
    if let Some(mutation) = mutation {
        let result = mutation.await;
        record_result(states, TaskKind::Mutation, &result);
    }
    publish(states, |s| {
        s.tasks.cancelled();
        s.tasks.set(TaskKind::Cleanup, TaskState::Running);
    });
    drop(events);
    service.shutdown_owned().await;
    if service.shutdown_timed_out() {
        publish(states, |s| {
            s.error = Some("GUI 退出等待超时；仍在等待实际会话清理完成".into())
        });
    }
    finish_close(service_closed, states, completion).await
}
fn begin_close(states: &watch::Sender<DisplayState>) {
    publish(states, |s| {
        s.phase = Phase::Closing;
        // Retire identities before joining, including already-finished jobs.
        s.history.reset(None);
        s.tasks.closing();
        s.image = ImageState::default();
        s.connection = "正在清理本窗口拥有的会话…".into();
    });
}

fn complete_history(
    states: &watch::Sender<DisplayState>,
    result: Result<Result<Reply, String>, tokio::task::JoinError>,
) {
    record_result(states, TaskKind::History, &result);
    publish(states, |s| match result {
        Ok(Ok(Reply::History(request, result))) => s.history.complete(&request, *result),
        other => {
            if let Some(request) = s.history.pending.clone() {
                s.history.complete(&request, Err(reply_error(other)));
            }
        }
    });
}

// Accept and retire atomically, then abort AND join the old task before starting
// its replacement. The driver is the sole owner; bursts never accumulate jobs.
async fn handle_engine_event(
    states: &watch::Sender<DisplayState>,
    history: &mut Option<Job>,
    event: GuiEngineEvent,
    start: impl FnOnce(&watch::Sender<DisplayState>) -> Option<Job>,
) {
    let mut reload = false;
    publish(states, |s| reload = apply_engine_event(s, event));
    if reload {
        cancel(history).await;
        *history = start(states);
    }
}

// One owned history task, cancelled and awaited with the rest of this window's reads.
fn start_history(service: GuiService, states: &watch::Sender<DisplayState>) -> Option<Job> {
    start_history_with(states, move |request, uuid, size| async move {
        service
            .temperature_history(request.station, uuid, request.before, size)
            .await
    })
}
// The production begin/dispatch/completion envelope, with only transport injected
// for offline tests. No alternative request identity or scheduling model.
fn start_history_with<F>(
    states: &watch::Sender<DisplayState>,
    fetch: impl FnOnce(Request, Option<String>, u32) -> F + Send + 'static,
) -> Option<Job>
where
    F: std::future::Future<Output = Result<weather_schema::GetTemperatureHistoryResponse, String>>
        + Send
        + 'static,
{
    if matches!(states.borrow().phase, Phase::Closing | Phase::Closed) {
        return None;
    }
    let mut request = None;
    publish(states, |s| request = s.history.begin());
    let request = request?;
    let uuid = states
        .borrow()
        .weather
        .as_ref()
        .and_then(|w| w.station.as_ref())
        .filter(|s| s.name == request.station)
        .map(|s| s.unified_uuid.clone());
    Some(tokio::spawn(async move {
        let size = if request.before.is_some() { 31 } else { 7 };
        eprintln!(
            "weather-gpui: history request station={:?} generation={} id={} page_size={size} before={:?}",
            request.station, request.generation, request.id, request.before
        );
        let result = fetch(request.clone(), uuid, size).await;
        match &result {
            Ok(page) => eprintln!(
                "weather-gpui: history response id={} points={} has_more={} next={:?}",
                request.id,
                page.points.len(),
                page.has_more_history,
                page.next_before_date
            ),
            Err(_) => eprintln!(
                "weather-gpui: history request id={} failed; explicit retry available",
                request.id
            ),
        }
        Ok(Reply::History(request, Box::new(result)))
    }))
}
// Observe resolved task results, including nested history/image failures; no scheduling changes.
fn record_result(
    states: &watch::Sender<DisplayState>,
    kind: TaskKind,
    result: &Result<Result<Reply, String>, tokio::task::JoinError>,
) {
    let success = match result {
        Ok(Ok(Reply::Image { result, .. })) => result.is_ok(),
        Ok(Ok(Reply::History(_, result))) => result.is_ok(),
        Ok(Ok(Reply::Summaries(_, failed))) => !failed,
        Ok(Ok(_)) => true,
        _ => false,
    };
    publish(states, |s| {
        s.tasks.set(
            kind,
            if success {
                TaskState::Completed
            } else {
                TaskState::Failed
            },
        )
    });
}
fn reply_error(result: Result<Result<Reply, String>, tokio::task::JoinError>) -> String {
    match result {
        Ok(Err(error)) => error,
        Err(error) => error.to_string(),
        Ok(Ok(_)) => "响应类型不匹配".into(),
    }
}
fn fail_weather(state: &mut DisplayState, error: String) {
    state.phase = if state.weather.is_some() {
        Phase::Ready
    } else {
        Phase::Failed
    };
    state.source = if state.weather.is_some() {
        "天气更新失败 · 保留已有天气"
    } else {
        "暂无天气 · 请重试"
    };
    state.error = Some(error);
}
fn apply_search(
    state: &mut DisplayState,
    current_generation: u64,
    result: Result<Result<Reply, String>, tokio::task::JoinError>,
) {
    state.searching = false;
    match result {
        Ok(Ok(Reply::Search {
            query,
            generation,
            stations,
        })) if query == state.query && generation == current_generation => state.search = stations,
        Ok(Ok(_)) => {}
        result => state.error = Some(reply_error(result)),
    }
}
fn apply_mutation(
    state: &mut DisplayState,
    result: Result<Result<Reply, String>, tokio::task::JoinError>,
) -> bool {
    state.busy = false;
    match result {
        Ok(Ok(Reply::Config(config))) => {
            state.config = Some(*config);
            log(state, "站点已保存".into());
            true
        }
        Ok(Ok(Reply::Diagnostics(status, config))) => {
            state.ready = status.ready;
            state.status = Some(*status);
            state.config_text = config;
            false
        }
        Ok(Ok(Reply::Debug(value))) => {
            state.debug = value;
            false
        }
        Ok(Ok(Reply::Theme(theme))) => {
            state.theme = theme;
            state.preference_error = None;
            false
        }
        Ok(Ok(Reply::Message(message))) => {
            log(state, message);
            state.phase = Phase::Ready;
            state.source = "引擎操作已接受；可点击重试重新读取";
            state.ready = false;
            false
        }
        result => {
            state.phase = if state.weather.is_some() {
                Phase::Ready
            } else {
                Phase::Failed
            };
            state.mutation_error = Some(reply_error(result));
            false
        }
    }
}
pub(crate) fn apply_weather_reply(
    state: &mut DisplayState,
    generation: u64,
    station: String,
    reply_generation: u64,
    snapshot: WeatherSnapshot,
) {
    if current_reply(
        state.station.as_deref(),
        generation,
        &station,
        reply_generation,
    ) {
        state.phase = Phase::Ready;
        state.source = if snapshot.stale {
            "引擎查询 · 过期缓存"
        } else {
            "引擎查询"
        };
        state.summaries.insert(station, snapshot.clone());
        state.weather = Some(snapshot);
        state.error = None;
    }
}
// Service publication already gates session/config epochs; retain the UI station gate.
pub(crate) fn apply_engine_event(s: &mut DisplayState, event: GuiEngineEvent) -> bool {
    if matches!(s.phase, Phase::Closing | Phase::Closed) {
        return false;
    }
    match event {
        GuiEngineEvent::Weather { snapshot } => {
            if let Some(station) = &snapshot.station {
                s.summaries.insert(station.name.clone(), *snapshot.clone());
            }
            if matching_station(s.station.as_deref(), &snapshot) {
                s.weather_event_revision = s.weather_event_revision.wrapping_add(1);
                s.weather = Some(*snapshot);
                s.source = "引擎实时事件";
                // Legacy renderExtra discards loaded points/cursor and requests
                // initial7 even for identical weather or an in-flight page.
                s.history.reset(s.station.clone());
                return true;
            }
        }
        GuiEngineEvent::Status { status } => {
            s.ready = status.ready;
            s.status = Some(status);
        }
        GuiEngineEvent::Fetch { event, .. } => log(
            s,
            format!("数据获取：{}", if event.ok { "成功" } else { "失败" }),
        ),
        GuiEngineEvent::Refresh { event, .. } => log(
            s,
            format!(
                "天气刷新：{}",
                if event.completed {
                    "完成"
                } else if event.started {
                    "开始"
                } else {
                    "等待"
                }
            ),
        ),
        GuiEngineEvent::Log { level, .. } => {
            log(s, format!("服务日志 · {level}（详细内容已脱敏）"))
        }
    }
    false
}
fn matching_station(selected: Option<&str>, snapshot: &WeatherSnapshot) -> bool {
    selected.is_some_and(|name| snapshot.station.as_ref().is_some_and(|s| s.name == name))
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
    publish(states, |state| {
        state.phase = Phase::Closed;
        if state.tasks.get(TaskKind::Cleanup) == TaskState::Running {
            state.tasks.set(TaskKind::Cleanup, TaskState::Completed);
        }
    });
    eprintln!("weather-gpui: Closed; actual core cleanup completed");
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
    #[tokio::test]
    async fn diagnostic_tasks_observe_real_success_failure_cancellation_and_close() {
        let (states, updates) = watch::channel(DisplayState::default());
        let mut read = Some(tokio::spawn(async { Ok(Reply::Debug(true)) }));
        publish(&states, |s| {
            s.tasks
                .sync_active([read.is_some(), false, false, false, false, false, false])
        });
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Read),
            TaskState::Running
        );
        let result = read.take().unwrap().await;
        record_result(&states, TaskKind::Read, &result);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Read),
            TaskState::Completed
        );
        let result = tokio::spawn(async { Err("token=secret /Users/private".into()) }).await;
        record_result(&states, TaskKind::Diagnostics, &result);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Diagnostics),
            TaskState::Failed
        );
        let result = tokio::spawn(async { Ok(Reply::Summaries(vec![], true)) }).await;
        record_result(&states, TaskKind::Summaries, &result);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Summaries),
            TaskState::Failed
        );
        let result = tokio::spawn(async {
            Ok(Reply::Image {
                id: "private".into(),
                station: None,
                generation: 0,
                result: Err("secret".into()),
            })
        })
        .await;
        record_result(&states, TaskKind::Image, &result);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Image),
            TaskState::Failed
        );
        let result = tokio::spawn(async {
            Ok(Reply::History(
                Request {
                    station: "private".into(),
                    generation: 0,
                    id: 1,
                    before: None,
                },
                Box::new(Err("secret".into())),
            ))
        })
        .await;
        record_result(&states, TaskKind::History, &result);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::History),
            TaskState::Failed
        );
        let mut read = Some(tokio::spawn(std::future::pending::<Result<Reply, String>>()));
        publish(&states, |s| {
            s.tasks
                .sync_active([read.is_some(), false, false, false, true, false, false]);
            s.phase = Phase::Closing;
            s.tasks.closing();
        });
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Read),
            TaskState::Cancelling
        );
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Mutation),
            TaskState::Running
        );
        cancel(&mut read).await;
        record_result(
            &states,
            TaskKind::Mutation,
            &Ok(Err("mutation failed".into())),
        );
        publish(&states, |s| {
            s.tasks.cancelled();
            s.tasks.set(TaskKind::Cleanup, TaskState::Running);
        });
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Read),
            TaskState::Cancelled
        );
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Mutation),
            TaskState::Failed
        );
        let (actual, closed) = watch::channel(false);
        let completion = Arc::new(AtomicBool::new(false));
        let done = completion.clone();
        let owner = tokio::spawn(async move { finish_close(closed, &states, &done).await });
        tokio::task::yield_now().await;
        assert_eq!(updates.borrow().phase, Phase::Closing);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Cleanup),
            TaskState::Running
        );
        assert!(!completion.load(Ordering::Acquire));
        actual.send_replace(true);
        owner.await.unwrap().unwrap();
        assert_eq!(updates.borrow().phase, Phase::Closed);
        assert_eq!(
            updates.borrow().tasks.get(TaskKind::Cleanup),
            TaskState::Completed
        );
    }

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

#[cfg(test)]
mod daily_history_reload_tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;
    use tokio::sync::oneshot;
    use weather_schema::{DailyTemperaturePoint, GetTemperatureHistoryResponse};

    type Page = Result<GetTemperatureHistoryResponse, String>;
    type Dispatch = (Request, Option<String>, u32, oneshot::Sender<Page>);
    struct Live(Arc<AtomicUsize>);
    impl Drop for Live {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }
    fn page() -> GetTemperatureHistoryResponse {
        GetTemperatureHistoryResponse {
            points: (11..=12)
                .map(|day| DailyTemperaturePoint {
                    date: format!("2026-11-{day}"),
                    max_temperature: Some(20.),
                    min_temperature: Some(-5.),
                    ..Default::default()
                })
                .collect(),
            has_more_history: true,
            next_before_date: Some("2026-11-10".into()),
        }
    }
    fn snapshot(name: &str) -> WeatherSnapshot {
        WeatherSnapshot {
            station: Some(StationRef {
                name: name.into(),
                unified_uuid: format!("uuid-{name}"),
                ..Default::default()
            }),
            ..Default::default()
        }
    }
    fn event(name: &str) -> GuiEngineEvent {
        GuiEngineEvent::Weather {
            snapshot: Box::new(snapshot(name)),
        }
    }
    fn state() -> DisplayState {
        let mut s = DisplayState {
            phase: Phase::Ready,
            station: Some("北京".into()),
            weather: Some(snapshot("北京")),
            ..Default::default()
        };
        s.history.reset(s.station.clone());
        let request = s.history.begin().unwrap();
        s.history.complete(&request, Ok(page()));
        s
    }
    fn start_fake(
        states: &watch::Sender<DisplayState>,
        tx: &mpsc::UnboundedSender<Dispatch>,
        live: &Arc<AtomicUsize>,
    ) -> Option<Job> {
        // Checked before replacement spawn, not merely when its future is polled:
        // handle_engine_event must have joined destruction of the retired job.
        assert_eq!(live.load(Ordering::SeqCst), 0);
        let tx = tx.clone();
        let live = live.clone();
        start_history_with(states, move |request, uuid, size| async move {
            assert_eq!(live.fetch_add(1, Ordering::SeqCst), 0);
            let _guard = Live(live);
            let (reply, response) = oneshot::channel();
            tx.send((request, uuid, size, reply)).unwrap();
            response.await.unwrap()
        })
    }
    async fn dispatched(rx: &mut mpsc::UnboundedReceiver<Dispatch>) -> Dispatch {
        tokio::time::timeout(std::time::Duration::from_secs(1), rx.recv())
            .await
            .unwrap()
            .unwrap()
    }
    fn late(states: &watch::Sender<DisplayState>, request: Request) {
        complete_history(
            states,
            Ok(Ok(Reply::History(request, Box::new(Ok(page()))))),
        );
    }

    #[tokio::test]
    async fn daily_history_reload_identical_burst_retires_initial_and_next_page_single_flight() {
        let (states, updates) = watch::channel(state());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let live = Arc::new(AtomicUsize::new(0));
        let mut job = start_fake(&states, &tx, &live);
        let (mut retired, _, size, mut cancelled) = dispatched(&mut rx).await;
        assert_eq!(size, 31);
        assert_eq!(retired.before.as_deref(), Some("2026-11-10"));
        // One pending next-page, then seven pending initials; identical events
        // must each replace the generation without accumulating owned tasks.
        for revision in 1..=8 {
            handle_engine_event(&states, &mut job, event("北京"), |s| {
                start_fake(s, &tx, &live)
            })
            .await;
            assert!(cancelled.is_closed());
            let (request, uuid, size, respond) = dispatched(&mut rx).await;
            assert_eq!(size, 7);
            assert_eq!(uuid.as_deref(), Some("uuid-北京"));
            assert!(request.before.is_none());
            assert!(request.generation > retired.generation);
            assert_eq!(updates.borrow().weather_event_revision, revision);
            assert!(updates.borrow().history.points.is_empty());
            assert!(!updates.borrow().history.initialized);
            late(&states, retired);
            assert_eq!(updates.borrow().history.pending.as_ref(), Some(&request));
            assert!(updates.borrow().history.accepted_request.is_none());
            retired = request;
            cancelled = respond;
        }
        cancelled.send(Ok(page())).unwrap();
        complete_history(&states, job.take().unwrap().await);
        assert_eq!(live.load(Ordering::SeqCst), 0);
        assert_eq!(updates.borrow().history.points.as_ref(), &page().points);
        assert_eq!(
            updates.borrow().history.accepted_request.as_ref(),
            Some(&retired)
        );
        assert!(rx.try_recv().is_err());
    }

    #[tokio::test]
    async fn daily_history_reload_failure_explicit_retry_and_coalesced_success() {
        let (states, updates) = watch::channel(state());
        let mut updates = Updates(updates);
        let (tx, mut rx) = mpsc::unbounded_channel();
        let live = Arc::new(AtomicUsize::new(0));
        let mut job = None;
        handle_engine_event(&states, &mut job, event("北京"), |s| {
            start_fake(s, &tx, &live)
        })
        .await;
        let (failed, _, _, respond) = dispatched(&mut rx).await;
        respond.send(Err("synthetic failure".into())).unwrap();
        complete_history(&states, job.take().unwrap().await);
        assert!(job.is_none());
        assert!(states.borrow().history.points.is_empty());
        assert!(!states.borrow().history.initialized);
        assert_eq!(
            states.borrow().history.error.as_deref(),
            Some("synthetic failure")
        );
        assert!(states.borrow().history.accepted_request.is_none());
        handle_engine_event(
            &states,
            &mut job,
            GuiEngineEvent::Status {
                status: EngineStatus::default(),
            },
            |_| panic!("status must not retry"),
        )
        .await;
        assert!(rx.try_recv().is_err());
        // Command::History uses this same begin/dispatch path; failure does not
        // create an automatic retry loop or retain the pre-reload viewport/data.
        job = start_fake(&states, &tx, &live);
        let (retry, _, size, respond) = dispatched(&mut rx).await;
        assert_eq!(size, 7);
        assert_eq!(retry.generation, failed.generation);
        assert!(retry.id > failed.id);
        late(&states, failed);
        assert_eq!(states.borrow().history.pending.as_ref(), Some(&retry));
        assert!(!states.borrow().history.initialized);
        respond.send(Ok(page())).unwrap();
        complete_history(&states, job.take().unwrap().await);
        // No earlier watch consumption: retirement/error/retry/success coalesced.
        let display = updates.next().await.unwrap();
        assert_eq!(display.history.accepted_request, Some(retry));
        assert!(display.history.initialized && display.history.error.is_none());
        assert_eq!(live.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn daily_history_reload_rejected_events_keep_pending_job_and_cursor() {
        let (states, updates) = watch::channel(state());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let live = Arc::new(AtomicUsize::new(0));
        let mut job = start_fake(&states, &tx, &live);
        let (request, _, _, respond) = dispatched(&mut rx).await;
        let points = updates.borrow().history.points.clone();
        for rejected in [
            event("上海"),
            GuiEngineEvent::Weather {
                snapshot: Box::default(),
            },
            GuiEngineEvent::Status {
                status: EngineStatus::default(),
            },
        ] {
            handle_engine_event(&states, &mut job, rejected, |_| {
                panic!("rejected event reloaded history")
            })
            .await;
            assert!(!respond.is_closed());
            assert_eq!(updates.borrow().history.pending.as_ref(), Some(&request));
            assert!(Arc::ptr_eq(&points, &updates.borrow().history.points));
            assert_eq!(updates.borrow().weather_event_revision, 0);
        }
        publish(&states, |s| {
            apply_weather_reply(s, 9, "北京".into(), 8, snapshot("北京"))
        });
        assert_eq!(updates.borrow().history.pending.as_ref(), Some(&request));
        assert!(rx.try_recv().is_err());
        cancel(&mut job).await;
        assert!(respond.is_closed());
        assert_eq!(live.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn daily_history_reload_late_completion_after_switch_and_close_is_rejected() {
        let (states, updates) = watch::channel(state());
        let (tx, mut rx) = mpsc::unbounded_channel();
        let live = Arc::new(AtomicUsize::new(0));
        let mut job = None;
        handle_engine_event(&states, &mut job, event("北京"), |s| {
            start_fake(s, &tx, &live)
        })
        .await;
        let (old, _, _, respond) = dispatched(&mut rx).await;
        // Existing selection command owns abort/join then History::reset.
        cancel(&mut job).await;
        publish(&states, |s| {
            s.station = Some("上海".into());
            s.history.reset(s.station.clone());
        });
        assert!(respond.is_closed());
        late(&states, old.clone());
        assert!(updates.borrow().history.points.is_empty());
        handle_engine_event(&states, &mut job, event("北京"), |_| {
            panic!("old station event reloaded history")
        })
        .await;
        assert!(job.is_none());
        // stale=true is accepted cached WEATHER, not an obsolete request epoch.
        let mut cached = snapshot("上海");
        cached.stale = true;
        handle_engine_event(
            &states,
            &mut job,
            GuiEngineEvent::Weather {
                snapshot: Box::new(cached),
            },
            |s| start_fake(s, &tx, &live),
        )
        .await;
        let (current, _, _, respond) = dispatched(&mut rx).await;
        late(&states, old);
        assert_eq!(updates.borrow().history.pending.as_ref(), Some(&current));
        // Close while pending: same production retirement used by drive.
        begin_close(&states);
        cancel(&mut job).await;
        assert!(respond.is_closed());
        late(&states, current);
        assert!(updates.borrow().history.points.is_empty());
        assert!(updates.borrow().history.pending.is_none());
        assert!(updates.borrow().history.accepted_request.is_none());
        for phase in [Phase::Closing, Phase::Closed] {
            publish(&states, |s| s.phase = phase);
            handle_engine_event(&states, &mut job, event("上海"), |_| {
                panic!("closed event reloaded history")
            })
            .await;
            assert!(start_fake(&states, &tx, &live).is_none());
        }
        assert_eq!(live.load(Ordering::SeqCst), 0);
    }
}

#[cfg(test)]
mod operation_tests {
    use super::*;
    #[test]
    fn weather_failure_retains_real_cache_or_explicit_empty_error() {
        let mut empty = DisplayState::default();
        fail_weather(&mut empty, "连接失败".into());
        assert_eq!(empty.phase, Phase::Failed);
        assert!(empty.weather.is_none());
        let snapshot = WeatherSnapshot {
            stale: true,
            ..Default::default()
        };
        let mut cached = DisplayState {
            weather: Some(snapshot.clone()),
            ..Default::default()
        };
        fail_weather(&mut cached, "刷新失败".into());
        assert_eq!(cached.phase, Phase::Ready);
        assert_eq!(cached.weather, Some(snapshot));
        assert_eq!(cached.error.as_deref(), Some("刷新失败"));
    }
    #[test]
    fn station_and_generation_both_gate_results() {
        assert!(current_reply(Some("北京"), 8, "北京", 8));
        assert!(!current_reply(Some("北京"), 8, "北京", 7));
        assert!(!current_reply(Some("上海"), 8, "北京", 8));
    }
    #[test]
    fn stale_search_cannot_replace_new_input_or_new_generation() {
        let mut state = DisplayState {
            query: "北京".into(),
            ..Default::default()
        };
        for (query, generation) in [("上海", 5), ("北京", 4)] {
            apply_search(
                &mut state,
                5,
                Ok(Ok(Reply::Search {
                    query: query.into(),
                    generation,
                    stations: vec![StationRef {
                        name: "旧结果".into(),
                        ..Default::default()
                    }],
                })),
            );
            assert!(state.search.is_empty());
        }
        apply_search(
            &mut state,
            5,
            Ok(Ok(Reply::Search {
                query: "北京".into(),
                generation: 5,
                stations: vec![StationRef {
                    name: "北京".into(),
                    ..Default::default()
                }],
            })),
        );
        assert_eq!(state.search[0].name, "北京");
    }
    #[test]
    fn failed_mutation_preserves_authoritative_configuration_and_theme() {
        let config = AppConfig {
            stations: vec![StationConfig {
                name: "北京".into(),
                enabled: true,
            }],
            config_version: 2,
            ..Default::default()
        };
        let mut state = DisplayState {
            config: Some(config.clone()),
            busy: true,
            theme: ThemePreference::Dark,
            ..Default::default()
        };
        assert!(!apply_mutation(&mut state, Ok(Err("远端保存失败".into()))));
        assert_eq!(state.config, Some(config));
        assert_eq!(state.theme, ThemePreference::Dark);
        assert!(!state.busy);
        assert_eq!(state.mutation_error.as_deref(), Some("远端保存失败"));
        assert!(state.error.is_none());
    }
    #[test]
    fn successful_station_commit_keeps_full_core_config() {
        let config = AppConfig {
            config_version: 99,
            engine: Some(weather_schema::EngineConfig {
                request_timeout_ms: 789,
                ..Default::default()
            }),
            ..Default::default()
        };
        let mut state = DisplayState::default();
        assert!(apply_mutation(
            &mut state,
            Ok(Ok(Reply::Config(Box::new(config.clone()))))
        ));
        assert_eq!(state.config, Some(config));
    }
    #[test]
    fn diagnostics_redact_secrets_and_activity_is_bounded() {
        let text = redacted_config(
            "hmac_key = \"secret\"\nhttps_proxy = \"http://user:password@proxy\"\nbase_url = \"https://example/token\"\nconfig_version = 2",
        );
        let multiline = redacted_config("[ipc]\nhmac_key = \"\"\"\nprivate-token\n\"\"\"\n");
        assert!(!multiline.contains("private-token"));
        assert_eq!(redacted_config("invalid"), "配置无法安全解析；未显示原文");
        assert!(!text.contains("secret"));
        assert!(!text.contains("password"));
        assert!(!text.contains("example"));
        assert!(text.contains("config_version = 2"));
        let mut state = DisplayState::default();
        for n in 0..65 {
            log(&mut state, n.to_string());
        }
        assert_eq!(state.logs.len(), 40);
        assert_eq!(state.logs[0], "25");
    }
    #[tokio::test]
    async fn cancelling_read_joins_task_and_full_queue_reports_failure() {
        let mut read = Some(tokio::spawn(async {
            std::future::pending::<Result<Reply, String>>().await
        }));
        cancel(&mut read).await;
        assert!(read.is_none());
        let (commands, _receiver) = mpsc::channel(1);
        let (close, _closing) = CloseSignal::channel();
        let bridge = Bridge {
            commands,
            close,
            _owner: tokio::spawn(async {}),
        };
        bridge.send(Command::Retry).unwrap();
        assert!(
            bridge
                .send(Command::Stop)
                .unwrap_err()
                .contains("操作未提交")
        );
    }
}

#[cfg(test)]
mod sequence_tests;

#[cfg(feature = "gui-fixtures")]
async fn fixture_command(
    scenario: &crate::fixtures::Scenario,
    states: &watch::Sender<DisplayState>,
    history: &mut Option<Job>,
    command: Command,
) {
    if scenario.history_enabled() {
        if matches!(command, Command::History) {
            if history.is_none() {
                let scenario = scenario.clone();
                *history = start_history_with(states, move |request, uuid, size| async move {
                    scenario.history_page(&request, uuid.as_deref(), size)
                });
                if history.is_some() {
                    publish(states, |s| {
                        s.tasks.set(TaskKind::History, TaskState::Running)
                    });
                }
            }
            return;
        }
        let replay = matches!(command, Command::Retry | Command::Reload | Command::Restart);
        if replay || matches!(command, Command::ClearSelection | Command::Stop) {
            // Retire real identities before joining even a finished old reply.
            // Ordinary fixtures retain their historical replay/no-op behavior.
            publish(states, |s| s.history.reset(None));
            let cancelled = history.is_some();
            cancel(history).await;
            publish(states, |s| {
                let retired = s.history.clone();
                scenario.command(s, command);
                if replay {
                    s.history.generation = retired.generation;
                } else {
                    s.history = retired;
                }
                if cancelled {
                    s.tasks.set(TaskKind::History, TaskState::Cancelled);
                }
            });
            return;
        }
    }
    publish(states, |s| scenario.command(s, command));
}

#[cfg(feature = "gui-fixtures")]
impl Bridge {
    fn start_fixture(runtime: Handle, scenario: crate::fixtures::Scenario) -> (Self, Updates) {
        let (commands, mut receiver) = mpsc::channel(16);
        let (close, mut closing) = CloseSignal::channel();
        let (states, updates) = watch::channel(DisplayState {
            fixture: true,
            ..Default::default()
        });
        let completion = close.completed.clone();
        let owner = runtime.spawn(async move {
            match scenario.state() {
                Ok(state) => publish(&states, |s| *s = state),
                Err(error) => publish(&states, |s| { s.phase = Phase::Failed; s.error = Some(format!("FIXTURE: {error}")); }),
            }
            let mut search: Option<(String, tokio::time::Instant)> = None;
            let mut history: Option<Job> = None;
            loop {
                tokio::select! {
                    biased;
                    _ = closing.changed() => break,
                    command = receiver.recv() => match command {
                        None => break,
                        Some(Command::Search(query)) => {
                            crate::trace_event(format_args!("fixture-command name=Search revision={}", states.borrow().trace_revision));
                            let deadline = tokio::time::Instant::now() + scenario.search_delay(&query);
                            publish(&states, |s| { s.query = query.clone(); s.searching = true; });
                            search = Some((query, deadline));
                        }
                        Some(command) => {
                            crate::trace_event(format_args!(
                                "fixture-command name={} revision={} same_selected={:?}",
                                command.trace_name(), states.borrow().trace_revision,
                                command.matches_selection(&states.borrow())
                            ));
                            if matches!(command, Command::Retry | Command::Reload | Command::Restart | Command::Stop) { search = None; }
                            fixture_command(&scenario, &states, &mut history, command).await;
                        },
                    },
                    result = async { history.as_mut().expect("guarded").await }, if history.is_some() => {
                        history.take();
                        complete_history(&states, result);
                    },
                    _ = async {
                        if let Some((_, deadline)) = &search { tokio::time::sleep_until(*deadline).await; }
                        else { std::future::pending::<()>().await; }
                    } => {
                        if let Some((query, _)) = search.take() {
                            publish(&states, |s| scenario.command(s, Command::Search(query)));
                        }
                    }
                }
            }
            if scenario.history_enabled() {
                begin_close(&states);
                cancel(&mut history).await;
                publish(&states, |s| s.tasks.cancelled());
            }
            mark_closed(&states, &completion);
        });
        (
            Self {
                commands,
                close,
                _owner: owner,
            },
            Updates(updates),
        )
    }
}

#[cfg(all(test, feature = "gui-fixtures"))]
mod fixture_history_tests;

#[cfg(all(test, feature = "gui-fixtures"))]
mod fixture_entry_tests {
    use super::*;
    use crate::RunMode;

    async fn next(updates: &mut Updates) -> DisplayState {
        tokio::time::timeout(std::time::Duration::from_secs(3), updates.next())
            .await
            .unwrap()
            .unwrap()
    }
    #[tokio::test]
    async fn fixture_trace_revisions_survive_replay_and_same_station_selection() {
        let (bridge, mut updates) = Bridge::start_with_backend(
            Handle::current(),
            RunMode::fixture("normal").unwrap(),
            || panic!("fixture initialized production"),
        );
        let first = next(&mut updates).await;
        assert_eq!(first.trace_revision, 1);
        let station = first.station.clone().unwrap();
        for (index, command) in [
            Command::Select(station.clone()),
            Command::RestoreSelection(Some(station)),
            Command::Retry,
        ]
        .into_iter()
        .enumerate()
        {
            bridge.send(command).unwrap();
            let state = next(&mut updates).await;
            assert_eq!(state.trace_revision, index as u64 + 2);
            assert_eq!(state.weather_event_revision, first.weather_event_revision);
            assert_eq!(state.weather, first.weather);
            assert_eq!(state.summaries, first.summaries);
            assert!(state.error.is_none());
        }
        bridge.close.request();
        let closed = next(&mut updates).await;
        assert_eq!(closed.phase, Phase::Closed);
        assert_eq!(closed.trace_revision, 5);
    }

    #[tokio::test]
    async fn diagnostic_fixture_export_never_initializes_production() {
        let (bridge, mut updates) = Bridge::start_with_backend(
            Handle::current(),
            RunMode::fixture("normal").unwrap(),
            || panic!("diagnostics initialized production"),
        );
        let state = next(&mut updates).await;
        assert!(state.fixture);
        bridge.send(Command::Diagnostics).unwrap();
        let state = next(&mut updates).await;
        let payload = crate::diagnostics::copy_payload(&state);
        assert!(payload.contains("FIXTURE"));
        assert!(payload.contains("engine_ready = false"));
        assert!(!payload.contains("[tasks]"));
        bridge.close.request();
        while next(&mut updates).await.phase != Phase::Closed {}
    }

    #[tokio::test]
    async fn all_p0_entries_bypass_production_and_close() {
        for name in [
            "normal",
            "empty-stations",
            "short-history",
            "all-missing",
            "negative-temperature",
            "refresh-failure",
            "slow-search",
            "duplicate-results",
            "inherited-alert",
            "corrupt-radar",
            "engine-disconnected",
        ] {
            // This is the same start boundary used by Preview, before open_service resolves paths.
            let (bridge, mut updates) = Bridge::start_with_backend(
                Handle::current(),
                RunMode::fixture(name).unwrap(),
                || panic!("fixture attempted production initialization"),
            );
            let state = next(&mut updates).await;
            assert!(state.source.contains("合成"), "{name}: {:?}", state.error);
            match name {
                "empty-stations" => {
                    assert!(state.config.unwrap().stations.is_empty());
                    assert!(state.weather.is_none());
                }
                "short-history" => {
                    assert_eq!(state.history.points.len(), 2);
                    assert!(!state.history.more);
                }
                "all-missing" => {
                    assert!(state.weather.unwrap().real.unwrap().temperature.is_none());
                    assert!(state.history.points[0].max_temperature.is_none());
                }
                "negative-temperature" => assert!(
                    state
                        .history
                        .points
                        .iter()
                        .all(|p| p.max_temperature.unwrap() < 0.)
                ),
                "refresh-failure" => {
                    assert!(state.weather.unwrap().stale);
                    assert!(state.error.is_some());
                }
                "inherited-alert" => {
                    let alerts = state.weather.unwrap().real.unwrap().alerts;
                    assert!(!alerts[0].inherited);
                    assert!(alerts[1].inherited);
                }
                "engine-disconnected" => {
                    assert!(!state.ready);
                    assert_eq!(state.phase, Phase::Failed);
                }
                "corrupt-radar" => {
                    bridge
                        .send(Command::Image("synthetic-corrupt-radar".into()))
                        .unwrap();
                    assert!(next(&mut updates).await.image.error.is_some());
                }
                "duplicate-results" => {
                    bridge.send(Command::Search("北京".into())).unwrap();
                    loop {
                        let s = next(&mut updates).await;
                        if !s.searching {
                            assert_eq!(s.search.len(), 2);
                            break;
                        }
                    }
                }
                "slow-search" => {
                    bridge.send(Command::Search("北".into())).unwrap();
                    next(&mut updates).await;
                    bridge.send(Command::Search("北京".into())).unwrap();
                    loop {
                        let s = next(&mut updates).await;
                        if !s.searching {
                            assert_eq!(s.query, "北京");
                            break;
                        }
                    }
                }
                _ => {}
            }
            bridge.send(Command::Diagnostics).unwrap();
            next(&mut updates).await;
            bridge.close.request();
            assert_eq!(next(&mut updates).await.phase, Phase::Closed);
            assert!(bridge.close.completed.load(Ordering::Acquire));
        }
    }
    #[tokio::test]
    async fn production_still_enters_existing_backend() {
        let (bridge, mut updates) =
            Bridge::start_with_backend(Handle::current(), RunMode::Production, || {
                Err("production backend selected".into())
            });
        assert_eq!(
            next(&mut updates).await.error.as_deref(),
            Some("production backend selected")
        );
        bridge.close.request();
        assert_eq!(next(&mut updates).await.phase, Phase::Closed);
    }
}
