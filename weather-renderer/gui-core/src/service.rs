//! Framework-independent GUI business service. A single session owns one event pump.
use crate::{
    AnimationSpeed, GuiConfigPayload, GuiConfigStore, GuiEngineEvent, GuiWeatherCache,
    ResourceBytes, decode_engine_event, download_resource,
};
use serde::Serialize;
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        Arc, Mutex as StdMutex, Weak,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tokio::{
    sync::{Mutex, broadcast, watch},
    task::JoinHandle,
};
use weather_renderer_common::{
    DaemonExecutableNotFound, DaemonSupervisor, EngineClient, EngineEvent, EngineOwnership,
    require_config,
};
use weather_schema::{
    AppConfig, Empty, EngineStatus, FuzzyMatchStationsRequest, GetTemperatureHistoryRequest,
    GetTemperatureHistoryResponse, GetWeatherRequest, RpcKind, StationConfig, StationRef,
    WeatherSnapshot, unified_station_uuid,
};
const SEARCH_PAGE_SIZE: u32 = 24;

#[derive(Debug, Clone)]
pub enum ServiceEvent {
    Engine(Box<GuiEngineEvent>),
    Connection(&'static str),
    Resynchronized(Box<AppConfig>),
}

struct RequestIdentity {
    epoch: u64,
    revision: u64,
    selection_revision: u64,
    id: u64,
    key: String,
    inner: Weak<ServiceInner>,
}

impl Drop for RequestIdentity {
    fn drop(&mut self) {
        if let Some(inner) = self.inner.upgrade() {
            let mut requests = inner.requests.lock().unwrap();
            if requests.get(&self.key) == Some(&self.id) {
                requests.remove(&self.key);
            }
        }
    }
}

struct RendererSession {
    client: EngineClient,
    ownership: EngineOwnership,
    owner_identity: Option<(u32, String)>,
    events: JoinHandle<()>,
}

impl Drop for RendererSession {
    fn drop(&mut self) {
        self.events.abort();
    }
}

#[derive(Clone)]
pub struct GuiService {
    inner: Arc<ServiceInner>,
}

struct ServiceInner {
    session: Mutex<Option<RendererSession>>,
    config_update: Mutex<()>,
    gui_config: Mutex<GuiConfigStore>,
    gui_weather_cache: GuiWeatherCache,
    gui_cache_update: Mutex<()>,
    session_epoch: AtomicU64,
    revision: AtomicU64,
    selection_revision: AtomicU64,
    recovery: Mutex<()>,
    config_dirty: AtomicBool,
    next_request: AtomicU64,
    requests: StdMutex<HashMap<String, u64>>,
    selected_station: StdMutex<Option<String>>,
    selection_request: AtomicU64,
    shutdown_timeout: Duration,
    shutdown_wait_finished: watch::Sender<bool>,
    shutdown_timed_out: AtomicBool,
    cached_station_names: Mutex<HashSet<String>>,
    closing: AtomicBool,
    closing_started: watch::Sender<bool>,
    closed: watch::Sender<bool>,
    events: StdMutex<Option<broadcast::Sender<ServiceEvent>>>,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BootstrapPayload {
    pub config: AppConfig,
    pub status: EngineStatus,
    pub initial_weather: Option<WeatherSnapshot>,
    pub cached_weather: Vec<WeatherSnapshot>,
}

impl GuiService {
    pub fn new(gui_config: GuiConfigStore, gui_weather_cache: GuiWeatherCache) -> Self {
        Self::with_shutdown_timeout(gui_config, gui_weather_cache, Duration::from_secs(5))
    }

    /// Five seconds is the PLAN example policy, not a measured production budget.
    /// Timeout releases GUI waiters; resource ownership stays in background cleanup.
    pub fn with_shutdown_timeout(
        gui_config: GuiConfigStore,
        gui_weather_cache: GuiWeatherCache,
        shutdown_timeout: Duration,
    ) -> Self {
        let (shutdown_wait_finished, _) = watch::channel(false);
        let (events, _) = broadcast::channel(256);
        let (closed, _) = watch::channel(false);
        let (closing_started, _) = watch::channel(false);
        Self {
            inner: Arc::new(ServiceInner {
                session: Mutex::new(None),
                config_update: Mutex::new(()),
                gui_config: Mutex::new(gui_config),
                gui_weather_cache,
                gui_cache_update: Mutex::new(()),
                session_epoch: AtomicU64::new(1),
                revision: AtomicU64::new(1),
                selection_revision: AtomicU64::new(1),
                recovery: Mutex::new(()),
                config_dirty: AtomicBool::new(false),
                next_request: AtomicU64::new(1),
                requests: StdMutex::new(HashMap::new()),
                selected_station: StdMutex::new(None),
                selection_request: AtomicU64::new(0),
                shutdown_timeout,
                shutdown_wait_finished,
                shutdown_timed_out: AtomicBool::new(false),
                cached_station_names: Mutex::new(HashSet::new()),
                closing: AtomicBool::new(false),
                closing_started,
                closed,
                events: StdMutex::new(Some(events)),
            }),
        }
    }

    pub fn subscribe(&self) -> broadcast::Receiver<ServiceEvent> {
        let events = self
            .inner
            .events
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        match events.as_ref() {
            Some(events) => events.subscribe(),
            None => {
                let (_, receiver) = broadcast::channel(1);
                receiver
            }
        }
    }
    pub fn subscribe_closing(&self) -> watch::Receiver<bool> {
        self.inner.closing_started.subscribe()
    }
    pub fn subscribe_closed(&self) -> watch::Receiver<bool> {
        self.inner.closed.subscribe()
    }
    pub fn is_closed(&self) -> bool {
        *self.inner.closed.borrow()
    }
    fn ensure_running(&self) -> Result<(), String> {
        if self.inner.closing.load(Ordering::Acquire) {
            Err("GUI 服务正在关闭".to_string())
        } else {
            Ok(())
        }
    }
    /// The shared GUI wait finished (actual cleanup OR the configured timeout).
    /// `is_closed` remains false until resources have actually drained.
    pub fn shutdown_wait_finished(&self) -> bool {
        *self.inner.shutdown_wait_finished.borrow()
    }
    pub fn shutdown_timed_out(&self) -> bool {
        self.inner.shutdown_timed_out.load(Ordering::Acquire)
    }
    async fn identity(&self, key: String) -> RequestIdentity {
        let _gate = self.inner.gui_cache_update.lock().await;
        let id = self.inner.next_request.fetch_add(1, Ordering::AcqRel);
        self.inner.requests.lock().unwrap().insert(key.clone(), id);
        RequestIdentity {
            epoch: self.inner.session_epoch.load(Ordering::Acquire),
            revision: self.inner.revision.load(Ordering::Acquire),
            selection_revision: self.inner.selection_revision.load(Ordering::Acquire),
            id,
            key,
            inner: Arc::downgrade(&self.inner),
        }
    }
    fn check(&self, identity: &RequestIdentity) -> Result<(), String> {
        self.ensure_running()?;
        if self.inner.session_epoch.load(Ordering::Acquire) != identity.epoch
            || self.inner.revision.load(Ordering::Acquire) != identity.revision
            || self.inner.selection_revision.load(Ordering::Acquire) != identity.selection_revision
            || self.inner.requests.lock().unwrap().get(&identity.key) != Some(&identity.id)
        {
            return Err("GUI 请求已过期".into());
        }
        Ok(())
    }
    fn epoch_current(&self, epoch: u64) -> bool {
        !self.inner.closing.load(Ordering::Acquire)
            && self.inner.session_epoch.load(Ordering::Acquire) == epoch
    }
    fn emit(&self, event: ServiceEvent) {
        if let Some(events) = self
            .inner
            .events
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .as_ref()
        {
            let _ = events.send(event);
        }
    }
    fn log(&self, level: &'static str, message: String) {
        self.emit(ServiceEvent::Engine(Box::new(GuiEngineEvent::Log {
            level,
            message,
        })));
    }

    fn rpc_error(&self, error: anyhow::Error, epoch: u64) -> String {
        // Business failures keep the current transport. Only explicit Retry recovers I/O failure.
        if self.epoch_current(epoch)
            && error
                .downcast_ref::<weather_renderer_common::RemoteRpcError>()
                .is_none()
        {
            self.emit(ServiceEvent::Connection("failed"));
        }
        display_error(error)
    }

    async fn client(&self) -> Result<EngineClient, String> {
        self.ensure_running()?;
        let service = self.clone();
        // The session, not an individual command future, owns connection setup and its guard.
        tokio::spawn(async move { service.connect_client().await })
            .await
            .map_err(display_error)?
    }

    async fn connect_client(&self) -> Result<EngineClient, String> {
        let mut session = self.inner.session.lock().await;
        self.ensure_running()?;
        if let Some(active) = session.as_ref() {
            return Ok(active.client.clone());
        }
        let epoch = self.inner.session_epoch.load(Ordering::Acquire);
        let connection_deadline = tokio::time::Instant::now() + self.inner.shutdown_timeout;
        let hmac_key = resolve_hmac_key()?;
        self.emit(ServiceEvent::Connection("connecting"));
        let (rpc_endpoint, pub_endpoint, ownership, owner_identity) =
            self.discover(connection_deadline).await?;
        let mut closing = self.inner.closing_started.subscribe();
        let connection = async {
            if *closing.borrow_and_update() { return Err("GUI 服务正在关闭".to_string()); }
            tokio::select! {
                result = tokio::time::timeout_at(connection_deadline, EngineClient::connect(rpc_endpoint, pub_endpoint, hmac_key)) =>
                    result.map_err(|_| "引擎连接等待超时".to_string())?.map_err(display_error),
                _ = wait_for_closing(closing) => Err("GUI 服务正在关闭".to_string()),
            }
        }.await;
        let client = match connection {
            Ok(client) => client,
            Err(error) => {
                // An owned foreground guard may synchronously reap a child on Drop.
                let _ = tokio::task::spawn_blocking(move || {
                    let mut ownership = ownership;
                    if let EngineOwnership::Owned { foreground, .. } = &mut ownership {
                        foreground.mark_graceful_shutdown_requested();
                    }
                    drop(ownership);
                })
                .await;
                return Err(error);
            }
        };
        let events = spawn_event_pump(Arc::downgrade(&self.inner), client.subscribe_events());
        let active = RendererSession {
            client: client.clone(),
            ownership,
            owner_identity,
            events,
        };
        if !self.epoch_current(epoch) {
            close_session(active, false, self.inner.shutdown_timeout).await?;
            return Err("GUI 服务正在关闭".into());
        }
        *session = Some(active);
        self.emit(ServiceEvent::Connection("connected"));
        Ok(client)
    }

    async fn discover(
        &self,
        deadline: tokio::time::Instant,
    ) -> Result<(String, String, EngineOwnership, Option<(u32, String)>), String> {
        self.ensure_running()?;
        if let Some((rpc, publisher)) = resolve_direct_endpoints()? {
            return Ok((rpc, publisher, EngineOwnership::Direct, None));
        }
        let ready = resolve_daemon_supervisor()
            .map_err(display_error)?
            .ready_until(deadline, self.subscribe_closing())
            .await
            .map_err(display_daemon_error)?;
        let owner_identity = ready
            .probe
            .lock_metadata
            .as_ref()
            .and_then(|m| m.owner_token.clone().map(|token| (m.pid, token)));
        Ok((
            ready.probe.rpc_endpoint,
            ready.probe.pub_endpoint,
            ready.ownership,
            owner_identity,
        ))
    }

    /// Explicit recovery only: never replay failed commands or retry on a timer.
    /// Serialize with config reconciliation and retain the original process guard until drained.
    pub async fn reconnect(&self) -> Result<(), String> {
        self.ensure_running()?;
        let service = self.clone();
        tokio::spawn(async move {
            let _update = service.inner.config_update.lock().await;
            let mut session = service.inner.session.lock().await;
            service.ensure_running()?;
            {
                let _gate = service.inner.gui_cache_update.lock().await;
                service.inner.session_epoch.fetch_add(1, Ordering::AcqRel);
            }
            if let Some(active) = session.as_mut() {
                active.events.abort();
            }
            service.emit(ServiceEvent::Connection("connecting"));
            let discovery_deadline = tokio::time::Instant::now() + service.inner.shutdown_timeout;
            let discovery = service.discover(discovery_deadline).await;
            let (rpc, publisher, mut ownership, owner_identity) = match discovery {
                Ok(ready) => ready,
                Err(error) => {
                    if let Some(active) = session.as_mut()
                        && service.ensure_running().is_ok()
                    {
                        let _ = (&mut active.events).await;
                        active.events = spawn_event_pump(Arc::downgrade(&service.inner), active.client.subscribe_events());
                    }
                    if service.ensure_running().is_ok() { service.emit(ServiceEvent::Connection("failed")); }
                    return Err(error);
                }
            };
            if let Some(mut old) = session.take() {
                // A running probe is Adopted; only its exact process/token can inherit our guard.
                if matches!(&old.ownership, EngineOwnership::Owned { owner_token, .. } if owner_identity.as_ref().is_some_and(|(_, token)| owner_token == token)) && old.owner_identity == owner_identity {
                    std::mem::swap(&mut old.ownership, &mut ownership);
                }
                if let Err(error) = close_session(old, false, service.inner.shutdown_timeout).await {
                    service.log("warning", format!("旧引擎会话关闭失败：{error}"));
                }
            }
            // This detached session owner retains the guard through setup and cleanup.
            // Closing waits on the session lock until all ownership has actually drained.
            // Old Owned cleanup has its own budget; B gets a fresh bounded connection phase.
            let deadline = tokio::time::Instant::now() + service.inner.shutdown_timeout;
            let key = resolve_hmac_key();
            let connection = async {
                let key = key?;
                service.ensure_running()?;
                tokio::select! {
                    result = tokio::time::timeout_at(deadline, EngineClient::connect(rpc, publisher, key)) =>
                        result.map_err(|_| "引擎连接等待超时".to_string())?.map_err(display_error),
                    _ = wait_for_closing(service.subscribe_closing()) => Err("GUI 服务正在关闭".into()),
                }
            }.await;
            match connection {
                Ok(client) => {
                    let active = RendererSession {
                        events: spawn_event_pump(Arc::downgrade(&service.inner), client.subscribe_events()),
                        client,
                        ownership,
                        owner_identity,
                    };
                    if service.ensure_running().is_err() {
                        let _ = close_session(active, false, service.inner.shutdown_timeout).await;
                        return Err("GUI 服务正在关闭".into());
                    }
                    *session = Some(active);
                    service.emit(ServiceEvent::Connection("connected"));
                    Ok(())
                }
                Err(error) => {
                    let _ = tokio::task::spawn_blocking(move || {
                        if let EngineOwnership::Owned { foreground, .. } = &mut ownership {
                            foreground.mark_graceful_shutdown_requested();
                        }
                        drop(ownership);
                    }).await;
                    service.emit(ServiceEvent::Connection("failed"));
                    Err(error)
                }
            }
        }).await.map_err(display_error)?
    }

    /// One cleanup owns all resources; cancellation or a timeout never drops its guard.
    /// Running: !closing. Closing: closing && !closed. Closed: closed.
    /// All callers share one deadline; timeout is not reported as actual Closed.
    pub async fn shutdown_owned(&self) {
        if !self.inner.closing.swap(true, Ordering::AcqRel) {
            self.inner.closing_started.send_replace(true);
            let service = self.clone();
            tokio::spawn(async move {
                let cleanup_service = service.clone();
                let mut cleanup = tokio::spawn(async move {
                    // A successful remote config mutation must finish local reconciliation first.
                    let _update = cleanup_service.inner.config_update.lock().await;
                    let mut session = cleanup_service.inner.session.lock().await;
                    // Drain detached cache commits, including their spawn_blocking SQLite work.
                    let gate = cleanup_service.inner.gui_cache_update.lock().await;
                    cleanup_service
                        .inner
                        .session_epoch
                        .fetch_add(1, Ordering::AcqRel);
                    drop(gate);
                    if let Some(active) = session.take()
                        && let Err(error) =
                            close_session(active, false, cleanup_service.inner.shutdown_timeout)
                                .await
                    {
                        cleanup_service.log("warning", format!("GUI 引擎会话关闭失败：{error}"));
                    }
                    cleanup_service.inner.closed.send_replace(true);
                });
                if tokio::time::timeout(service.inner.shutdown_timeout, &mut cleanup)
                    .await
                    .is_err()
                {
                    service
                        .inner
                        .shutdown_timed_out
                        .store(true, Ordering::Release);
                    let message = "GUI 退出等待超时；资源仍由后台清理任务持有";
                    service.log("warning", message.into());
                    eprintln!("{message}");
                }
                service
                    .inner
                    .events
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .take();
                service.inner.shutdown_wait_finished.send_replace(true);
                // JoinHandle drop detaches; never abort the resource owner on timeout.
            });
        }
        let mut finished = self.inner.shutdown_wait_finished.subscribe();
        while !*finished.borrow_and_update() {
            if finished.changed().await.is_err() {
                break;
            }
        }
    }

    /// GUI timeout is diagnostic only. Never permit process exit before actual cleanup.
    pub async fn shutdown_and_wait_closed(&self) {
        self.shutdown_owned().await;
        let mut closed = self.subscribe_closed();
        while !*closed.borrow_and_update() {
            if closed.changed().await.is_err() {
                break;
            }
        }
    }

    #[cfg(test)]
    async fn publish_engine_event(&self, payload: GuiEngineEvent) {
        let epoch = self.inner.session_epoch.load(Ordering::Acquire);
        self.publish_for_epoch(payload, epoch).await;
    }
    async fn publish_for_epoch(&self, payload: GuiEngineEvent, epoch: u64) {
        let revision = self.inner.revision.load(Ordering::Acquire);
        let service = self.clone();
        let _ = tokio::spawn(async move {
            let _gate = service.inner.gui_cache_update.lock().await;
            if !service.epoch_current(epoch)
                || service.inner.revision.load(Ordering::Acquire) != revision
            {
                return;
            }
            if let GuiEngineEvent::Weather { snapshot } = &payload {
                service.store_weather(snapshot).await;
            }
            if service.epoch_current(epoch) {
                service.emit(ServiceEvent::Engine(Box::new(payload)));
            }
        })
        .await;
    }
    async fn configure_cached_stations(&self, config: &AppConfig) -> HashSet<String> {
        let names = config
            .stations
            .iter()
            .map(|station| station.name.clone())
            .collect::<HashSet<_>>();
        *self.inner.cached_station_names.lock().await = names.clone();
        names
    }
    async fn store_weather(&self, snapshot: &WeatherSnapshot) {
        if self.inner.config_dirty.load(Ordering::Acquire) {
            return;
        }
        let Some(name) = snapshot.station.as_ref().map(|s| s.name.as_str()) else {
            return;
        };
        if !self.inner.cached_station_names.lock().await.contains(name) {
            return;
        }
        if let Err(error) = self.inner.gui_weather_cache.store(snapshot.clone()).await {
            self.log("warning", format!("GUI 天气缓存写入失败：{error:#}"));
        }
    }
    #[cfg(test)]
    async fn cache_weather_if_configured(&self, snapshot: &WeatherSnapshot) {
        let _gate = self.inner.gui_cache_update.lock().await;
        self.store_weather(snapshot).await;
    }

    pub async fn bootstrap(&self) -> Result<BootstrapPayload, String> {
        let service = self.clone();
        tokio::spawn(async move { service.bootstrap_inner().await })
            .await
            .map_err(display_error)?
    }
    async fn bootstrap_inner(&self) -> Result<BootstrapPayload, String> {
        self.ensure_running()?;
        let _update = self.inner.config_update.lock().await;
        let identity = self.identity("bootstrap".into()).await;
        let client = self.client().await.inspect_err(|_error| {
            self.emit(ServiceEvent::Connection("failed"));
        })?;
        let closing = self.subscribe_closing();
        let (config_response, status) = tokio::select! {
            result = async { tokio::try_join!(client.get_config(false), client.status()) } => result.map_err(|error| self.rpc_error(error, identity.epoch))?,
            _ = wait_for_closing(closing) => return Err("GUI 服务正在关闭".into()),
        };
        let config = require_config(config_response.config, "get-config").map_err(display_error)?;
        let _cache_update = self.inner.gui_cache_update.lock().await;
        self.check(&identity)?;
        let cached_station_names = self.configure_cached_stations(&config).await;
        self.inner.config_dirty.store(false, Ordering::Release);
        let cached_weather = match self
            .inner
            .gui_weather_cache
            .load_today(cached_station_names)
            .await
        {
            Ok(cached) => cached,
            Err(error) => {
                self.log("warning", format!("GUI 天气缓存读取失败：{error:#}"));
                Vec::new()
            }
        };
        let initial_station = config
            .stations
            .iter()
            .find(|station| station.enabled)
            .map(|station| station.name.as_str());
        let initial_weather = initial_station.and_then(|name| {
            cached_weather
                .iter()
                .find(|snapshot| {
                    snapshot
                        .station
                        .as_ref()
                        .is_some_and(|station| station.name == name)
                })
                .cloned()
        });
        self.check(&identity)?;
        Ok(BootstrapPayload {
            config,
            status,
            initial_weather,
            cached_weather,
        })
    }
    pub async fn weather(
        &self,
        station_name: String,
        unified_uuid: Option<String>,
        refresh: bool,
    ) -> Result<WeatherSnapshot, String> {
        self.ensure_running()?;
        let uuid = unified_uuid
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| unified_station_uuid(&station_name));
        let identity = self.identity(format!("weather:{uuid}")).await;
        let client = self.client().await?;
        let snapshot = weather_for(&client, &station_name, Some(uuid.clone()), refresh)
            .await
            .map_err(|error| self.rpc_error(error, identity.epoch))?;
        let service = self.clone();
        tokio::spawn(async move {
            let _gate = service.inner.gui_cache_update.lock().await;
            service.check(&identity)?;
            if snapshot
                .station
                .as_ref()
                .is_none_or(|s| !s.unified_uuid.is_empty() && s.unified_uuid != uuid)
            {
                return Err("天气响应站点不匹配".into());
            }
            service.store_weather(&snapshot).await;
            service.check(&identity)?;
            Ok(snapshot)
        })
        .await
        .map_err(display_error)?
    }
    pub async fn temperature_history(
        &self,
        station_name: String,
        unified_uuid: Option<String>,
        before_date: Option<String>,
        page_size: u32,
    ) -> Result<GetTemperatureHistoryResponse, String> {
        self.ensure_running()?;
        let unified_uuid = unified_uuid
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| unified_station_uuid(&station_name));
        let identity = self
            .identity(format!("history:{unified_uuid}:{before_date:?}"))
            .await;
        let response = self
            .client()
            .await?
            .request(
                RpcKind::GetTemperatureHistory,
                GetTemperatureHistoryRequest {
                    unified_uuid,
                    before_date,
                    page_size,
                },
            )
            .await
            .map_err(display_error)?;
        self.check(&identity)?;
        Ok(response)
    }
    pub async fn search_stations(&self, query: String) -> Result<Vec<StationRef>, String> {
        self.ensure_running()?;
        let identity = self.identity("search".into()).await;
        let client = self.client().await?;
        let mut cursor = weather_renderer_common::pagination::PageCursor::default();
        let mut stations = Vec::new();
        let mut seen = HashSet::new();
        loop {
            let (page_offset, page_size) =
                cursor.request(SEARCH_PAGE_SIZE).map_err(display_error)?;
            let page = client
                .request::<_, weather_schema::FuzzyMatchStationsResponse>(
                    RpcKind::FuzzyMatchStations,
                    FuzzyMatchStationsRequest {
                        query: query.clone(),
                        province: None,
                        page_offset,
                        page_size,
                    },
                )
                .await
                .map_err(display_error)?;
            self.check(&identity)?;
            for station in page.stations {
                let key = if station.unified_uuid.is_empty() {
                    format!("{}|{}|{}", station.province, station.city, station.name)
                } else {
                    station.unified_uuid.clone()
                };
                if seen.insert(key) {
                    stations.push(station);
                }
            }
            if !cursor
                .advance(page.has_more, page.next_offset)
                .map_err(display_error)?
            {
                break;
            }
        }
        Ok(stations)
    }
    pub async fn update_stations(&self, stations: Vec<StationConfig>) -> Result<AppConfig, String> {
        self.ensure_running()?;
        validate_stations(&stations)?;
        let service = self.clone();
        tokio::spawn(async move { service.update_stations_inner(stations).await })
            .await
            .map_err(display_error)?
    }
    async fn update_stations_inner(
        &self,
        stations: Vec<StationConfig>,
    ) -> Result<AppConfig, String> {
        let _update = self.inner.config_update.lock().await;
        let identity = self.identity("update_config".into()).await;
        let client = self.client().await?;
        let closing = self.subscribe_closing();
        let response = tokio::select! {
            result = client.get_config(false) => result.map_err(display_error)?,
            _ = wait_for_closing(closing) => return Err("GUI 服务正在关闭".into()),
        };
        let mut config = require_config(response.config, "get-config").map_err(display_error)?;
        self.ensure_running()?;
        if self.inner.session_epoch.load(Ordering::Acquire) != identity.epoch {
            return Err("GUI 请求已过期".into());
        }
        config.stations = stations;
        // Cancellation may leave an ambiguous remote mutation; never retain an authoritative
        // old allowlist in that case. A successful reply, however, is always reconciled below.
        let closing = self.subscribe_closing();
        let response = tokio::select! {
            result = client.update_config(config) => result.map_err(display_error)?,
            _ = wait_for_closing(closing) => {
                self.inner.config_dirty.store(true, Ordering::Release);
                let _gate = self.inner.gui_cache_update.lock().await;
                self.inner.cached_station_names.lock().await.clear();
                return Err("配置提交结果未知：服务正在关闭，需重新读取引擎配置".into());
            }
        };
        let updated = require_config(response.config, "update-config").map_err(display_error)?;
        let _cache_update = self.inner.gui_cache_update.lock().await;
        if self.inner.session_epoch.load(Ordering::Acquire) != identity.epoch {
            self.inner.config_dirty.store(true, Ordering::Release);
            self.inner.cached_station_names.lock().await.clear();
            if self.ensure_running().is_ok() {
                let service = self.clone();
                tokio::spawn(async move {
                    let _ = service.resynchronize().await;
                });
            }
            return Err("配置已由引擎提交；会话改变，正在重新读取权威配置".into());
        }
        // Selection cannot roll back a successful engine mutation. This owned task holds
        // config_update through local commit even when its command waiter was cancelled.
        self.inner.revision.fetch_add(1, Ordering::AcqRel);
        self.inner.config_dirty.store(false, Ordering::Release);
        let station_names = self.configure_cached_stations(&updated).await;
        if let Err(error) = self.inner.gui_weather_cache.load_today(station_names).await {
            self.log("warning", format!("GUI 天气缓存清理失败：{error:#}"));
        }
        Ok(updated)
    }
    pub async fn config_text(&self, defaults: bool) -> Result<String, String> {
        self.ensure_running()?;
        let identity = self.identity(format!("config:{defaults}")).await;
        let client = self.client().await?;
        let response = client.get_config(defaults).await.map_err(display_error)?;
        self.check(&identity)?;
        let config = require_config(response.config, "get-config").map_err(display_error)?;
        toml::to_string_pretty(&config).map_err(display_error)
    }
    pub async fn gui_config(&self) -> Result<GuiConfigPayload, String> {
        self.ensure_running()?;
        let config = self.inner.gui_config.lock().await;
        self.ensure_running()?;
        config.payload()
    }
    pub async fn set_debug(&self, debug: bool) -> Result<GuiConfigPayload, String> {
        self.ensure_running()?;
        let mut config = self.inner.gui_config.lock().await;
        self.ensure_running()?;
        config.set_debug(debug)
    }
    pub async fn set_animation_speed(
        &self,
        speed: AnimationSpeed,
    ) -> Result<GuiConfigPayload, String> {
        self.ensure_running()?;
        let mut config = self.inner.gui_config.lock().await;
        self.ensure_running()?;
        config.set_animation_speed(speed)
    }
    pub async fn set_hidden_stations(
        &self,
        hidden: HashSet<String>,
    ) -> Result<GuiConfigPayload, String> {
        self.ensure_running()?;
        let mut config = self.inner.gui_config.lock().await;
        self.ensure_running()?;
        config.set_hidden_stations(hidden)
    }
    pub async fn install_service(&self) -> Result<String, String> {
        self.ensure_running()?;
        let supervisor = resolve_daemon_supervisor().map_err(display_error)?;
        supervisor
            .install_service()
            .await
            .map_err(display_daemon_error)
    }
    pub async fn status(&self) -> Result<EngineStatus, String> {
        self.ensure_running()?;
        let identity = self.identity("status".into()).await;
        let result = self
            .client()
            .await?
            .status()
            .await
            .map_err(|error| self.rpc_error(error, identity.epoch))?;
        self.check(&identity)?;
        Ok(result)
    }
    pub async fn restart_engine(&self) -> Result<String, String> {
        self.ensure_running()?;
        self.client().await?;
        let service = self.clone();
        tokio::spawn(async move {
            let mut session = service.inner.session.lock().await;
            service.ensure_running()?;
            let _gate = service.inner.gui_cache_update.lock().await;
            service.inner.session_epoch.fetch_add(1, Ordering::AcqRel);
            drop(_gate);
            let active = session.as_ref().ok_or("引擎未连接")?;
            let closing = service.subscribe_closing();
            let result = tokio::select! {
                result = active.client.request::<_, Empty>(RpcKind::RestartEngine, Empty {}) => result.map_err(display_error),
                _ = wait_for_closing(closing) => Err("GUI 服务正在关闭".into()),
            };
            let _gate = service.inner.gui_cache_update.lock().await;
            service.inner.session_epoch.fetch_add(1, Ordering::AcqRel);
            service.ensure_running()?;
            // Restart retains ownership of an owned foreground supervisor. Its client reconnects
            // through the same common session; never drop the foreground guard to "reconnect".
            if let Some(active) = session.as_mut() {
                active.events.abort();
                let _ = (&mut active.events).await;
                active.events = spawn_event_pump(
                    Arc::downgrade(&service.inner),
                    active.client.subscribe_events(),
                );
            }
            result?;
            Ok("引擎已接受重启请求".to_string())
        })
        .await
        .map_err(display_error)?
    }

    pub async fn resource(&self, resource_id: String) -> Result<ResourceBytes, String> {
        self.ensure_running()?;
        if resource_id.trim().is_empty() {
            return Err("resource_id 不能为空".to_string());
        }
        let identity = self.identity(format!("resource:{resource_id}")).await;
        let client = self.client().await?;
        let result = download_resource(&client, resource_id).await?;
        self.check(&identity)?;
        Ok(result)
    }
    pub async fn debug_for_launch(&self) -> Result<bool, String> {
        self.ensure_running()?;
        let config = self.inner.gui_config.lock().await;
        self.ensure_running()?;
        Ok(config.debug_for_launch())
    }
    /// Selection is explicit: sidebar weather queries must not change the selected station.
    /// A native renderer calls this before dispatching requests for a new selection.
    pub async fn select_station(&self, station_name: String) -> Result<(), String> {
        let _gate = self.inner.gui_cache_update.lock().await;
        self.ensure_running()?;
        self.commit_selection(station_name);
        Ok(())
    }
    /// Compatibility events may be scheduled out of order; their UI sequence owns selection.
    pub async fn select_station_request(
        &self,
        station_name: String,
        request_id: u64,
    ) -> Result<(), String> {
        let _gate = self.inner.gui_cache_update.lock().await;
        self.ensure_running()?;
        if request_id <= self.inner.selection_request.load(Ordering::Acquire) {
            return Err("选站请求已过期".into());
        }
        self.inner
            .selection_request
            .store(request_id, Ordering::Release);
        self.commit_selection(station_name);
        Ok(())
    }
    fn commit_selection(&self, station_name: String) {
        let mut selected = self.inner.selected_station.lock().unwrap();
        if selected.as_ref() != Some(&station_name) {
            *selected = Some(station_name);
            self.inner.selection_revision.fetch_add(1, Ordering::AcqRel);
        }
    }
    /// Recover lag in either the raw or renderer subscription without changing legacy events.
    pub async fn resynchronize(&self) -> Result<(), String> {
        let service = self.clone();
        tokio::spawn(async move { service.resynchronize_inner().await })
            .await
            .map_err(display_error)?
    }
    async fn resynchronize_inner(&self) -> Result<(), String> {
        // Coalesce overlapping raw/typed lag requests; a bounded receiver detects renewed lag.
        let Ok(_recovery) = self.inner.recovery.try_lock() else {
            return Ok(());
        };
        let _update = self.inner.config_update.lock().await;
        let client = self.client().await?;
        let mut session = self.inner.session.lock().await;
        self.ensure_running()?;
        // Subscribe BEFORE any snapshots, and hand this exact receiver to the next pump.
        // Snapshot commits first; queued updates then replay in receive order, never backwards.
        let receiver = client.subscribe_events();
        if let Some(active) = session.as_mut() {
            active.events.abort();
            let _ = (&mut active.events).await;
        }
        let epoch = {
            let _gate = self.inner.gui_cache_update.lock().await;
            self.inner.session_epoch.fetch_add(1, Ordering::AcqRel) + 1
        };
        let closing = self.subscribe_closing();
        let snapshot = async {
            let (config, status) = tokio::try_join!(client.get_config(false), client.status())
                .map_err(display_error)?;
            let config = require_config(config.config, "resynchronize").map_err(display_error)?;
            let selected = self.inner.selected_station.lock().unwrap().clone();
            let name = selected
                .filter(|name| config.stations.iter().any(|s| s.enabled && s.name == *name))
                .or_else(|| {
                    config
                        .stations
                        .iter()
                        .find(|s| s.enabled)
                        .map(|s| s.name.clone())
                });
            let weather = match &name {
                Some(name) => Some(
                    weather_for(&client, name, None, false)
                        .await
                        .map_err(display_error)?,
                ),
                None => None,
            };
            Ok::<_, String>((config, status, name, weather))
        };
        let result = tokio::select! {
            result = snapshot => result,
            _ = wait_for_closing(closing) => Err("GUI 服务正在关闭".into()),
        };
        let result = match result {
            Ok((config, status, name, weather)) => {
                let _gate = self.inner.gui_cache_update.lock().await;
                if !self.epoch_current(epoch) {
                    Err("GUI 请求已过期".into())
                } else {
                    self.inner.revision.fetch_add(1, Ordering::AcqRel);
                    // Preserve any newer selection made during recovery RPCs, then normalize
                    // against the authoritative configuration rather than restoring an old pick.
                    {
                        let mut current = self.inner.selected_station.lock().unwrap();
                        *current = current
                            .take()
                            .filter(|name| {
                                config.stations.iter().any(|s| s.enabled && s.name == *name)
                            })
                            .or(name);
                    }
                    let names = self.configure_cached_stations(&config).await;
                    match self.inner.gui_weather_cache.load_today(names).await {
                        Err(error) => Err(display_error(error)),
                        Ok(_) => {
                            self.inner.config_dirty.store(false, Ordering::Release);
                            if let Some(snapshot) = weather {
                                self.store_weather(&snapshot).await;
                                if self.epoch_current(epoch) {
                                    self.emit(ServiceEvent::Engine(Box::new(
                                        GuiEngineEvent::Weather {
                                            snapshot: Box::new(snapshot),
                                        },
                                    )));
                                }
                            }
                            if self.epoch_current(epoch) {
                                self.emit(ServiceEvent::Engine(Box::new(GuiEngineEvent::Status {
                                    status,
                                })));
                                self.emit(ServiceEvent::Resynchronized(Box::new(config)));
                                self.emit(ServiceEvent::Connection("connected"));
                            }
                            Ok(())
                        }
                    }
                }
            }
            Err(error) => Err(error),
        };
        if let Some(active) = session.as_mut()
            && self.epoch_current(epoch)
        {
            active.events = spawn_event_pump(Arc::downgrade(&self.inner), receiver);
        }
        if let Err(error) = &result {
            self.log("warning", format!("事件重同步失败：{error}"));
            self.emit(ServiceEvent::Connection("failed"));
        }
        result
    }
    pub async fn stop_engine(&self) -> Result<String, String> {
        self.ensure_running()?;
        let service = self.clone();
        // Keep cleanup and the foreground guard alive even if the command waiter is cancelled.
        tokio::spawn(async move {
            let mut session = service.inner.session.lock().await;
            service.ensure_running()?;
            let _gate = service.inner.gui_cache_update.lock().await;
            service.inner.session_epoch.fetch_add(1, Ordering::AcqRel);
            drop(_gate);
            let Some(active) = session.take() else {
                return Ok("引擎未连接".to_string());
            };
            close_session(active, true, service.inner.shutdown_timeout)
                .await
                .map(|_| "引擎已接受停止请求".to_string())
        })
        .await
        .map_err(display_error)?
    }
}

async fn wait_for_closing(mut closing: watch::Receiver<bool>) {
    if !*closing.borrow_and_update() {
        let _ = closing.changed().await;
    }
}

fn spawn_event_pump(
    inner: Weak<ServiceInner>,
    mut events: broadcast::Receiver<EngineEvent>,
) -> JoinHandle<()> {
    let epoch = inner
        .upgrade()
        .map(|inner| inner.session_epoch.load(Ordering::Acquire))
        .unwrap_or(0);
    tokio::spawn(async move {
        loop {
            let event = events.recv().await;
            let Some(inner) = inner.upgrade() else {
                break;
            };
            let service = GuiService { inner };
            if !service.epoch_current(epoch) {
                break;
            }
            match event {
                Ok(event) => {
                    if let Some(payload) = decode_engine_event(event) {
                        service.publish_for_epoch(payload, epoch).await;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    service.log("warning", format!("事件流过载，已跳过 {skipped} 条消息"));
                    // Recovery owns handover, including cancellation of this old pump.
                    {
                        let recovery = service.inner.recovery.lock().await;
                        drop(recovery);
                    }
                    if service.epoch_current(epoch) {
                        let _ = service.resynchronize().await;
                    }
                    break;
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

/// Keep ownership alive until the sockets and event subscription have finished closing.
async fn close_session(
    mut session: RendererSession,
    explicit_stop: bool,
    timeout: Duration,
) -> Result<(), String> {
    session.events.abort();
    let _ = (&mut session.events).await;
    let shutdown = async {
        if explicit_stop {
            session.client.shutdown().await.map_err(display_error)
        } else if let EngineOwnership::Owned { owner_token, .. } = &session.ownership {
            session
                .client
                .shutdown_if_owned(owner_token)
                .await
                .map_err(display_error)
        } else {
            Ok(Empty {})
        }
    };
    let result = tokio::time::timeout(timeout, shutdown)
        .await
        .map_err(|_| "引擎关闭请求等待超时".to_string())
        .and_then(|r| r);
    if let EngineOwnership::Owned { foreground, .. } = &mut session.ownership {
        foreground.mark_graceful_shutdown_requested();
    }
    session.client.close().await;
    // ForegroundDaemon's existing drop may wait for process exit. Never block the runtime worker.
    let _ = tokio::task::spawn_blocking(move || drop(session)).await;
    result.map(|_| ())
}
fn resolve_daemon_supervisor() -> anyhow::Result<DaemonSupervisor> {
    if let Some(path) = std::env::var_os("WEATHER_DAEMON_EXE") {
        return DaemonSupervisor::new(Some(PathBuf::from(path)), resolve_config_path());
    }
    if cfg!(feature = "daemon") {
        DaemonSupervisor::for_current_exe(resolve_config_path())
    } else {
        DaemonSupervisor::new(None, resolve_config_path())
    }
}

fn resolve_config_path() -> Option<PathBuf> {
    std::env::var_os("WEATHER_CONFIG").map(PathBuf::from)
}

fn resolve_direct_endpoints() -> Result<Option<(String, String)>, String> {
    let rpc = std::env::var("WEATHER_RPC_ENDPOINT").ok();
    let publisher = std::env::var("WEATHER_PUB_ENDPOINT").ok();
    match (rpc, publisher) {
        (None, None) => Ok(None),
        (Some(rpc), Some(publisher)) if !rpc.is_empty() && !publisher.is_empty() => {
            Ok(Some((rpc, publisher)))
        }
        _ => Err("WEATHER_RPC_ENDPOINT 与 WEATHER_PUB_ENDPOINT 必须同时设置且不能为空".to_string()),
    }
}

fn resolve_hmac_key() -> Result<Option<[u8; 32]>, String> {
    let direct = std::env::var("WEATHER_HMAC_KEY").ok();
    let from_named_env = std::env::var("WEATHER_HMAC_ENV_KEY_NAME")
        .ok()
        .filter(|name| !name.is_empty())
        .map(|name| {
            std::env::var(&name).map_err(|_| format!("HMAC 环境变量 `{name}` 未设置或不是 UTF-8"))
        })
        .transpose()?;
    let value = direct.or(from_named_env);
    if value.as_ref().is_some_and(String::is_empty) {
        return Err("HMAC key 不能为空".to_string());
    }
    value
        .map(|key| weather_schema::hmac_key_from_str(&key).map_err(display_error))
        .transpose()
}

fn display_error(error: impl std::fmt::Display) -> String {
    error.to_string()
}

fn display_daemon_error(error: anyhow::Error) -> String {
    if let Some(missing) = error.downcast_ref::<DaemonExecutableNotFound>() {
        return format!(
            "未找到 daemon 命令 `{}`。请使用包含 daemon feature 的 weather.app，或设置 WEATHER_DAEMON_EXE 指向外部 daemon。",
            missing.executable().display()
        );
    }
    display_error(error)
}

async fn weather_for(
    client: &EngineClient,
    station_name: &str,
    unified_uuid: Option<String>,
    refresh: bool,
) -> anyhow::Result<WeatherSnapshot> {
    let unified_uuid = unified_uuid
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| unified_station_uuid(station_name));
    client
        .request(
            RpcKind::GetWeather,
            GetWeatherRequest {
                unified_uuid,
                refresh,
                include_debug: false,
            },
        )
        .await
}

fn validate_stations(stations: &[StationConfig]) -> Result<(), String> {
    let mut names = HashSet::new();
    for station in stations {
        if station.name.trim().is_empty() {
            return Err("站点名称不能为空".to_string());
        }
        if !names.insert(station.name.as_str()) {
            return Err(format!("站点 `{}` 重复", station.name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
