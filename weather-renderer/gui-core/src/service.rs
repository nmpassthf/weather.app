//! Framework-independent GUI business service. A single session owns one event pump.
use crate::{
    GuiConfigPayload, GuiConfigStore, GuiEngineEvent, GuiWeatherCache, ResourceBytes,
    decode_engine_event, download_resource,
};
use serde::Serialize;
use std::{
    collections::HashSet,
    path::PathBuf,
    sync::{
        Arc, Mutex as StdMutex, Weak,
        atomic::{AtomicBool, Ordering},
    },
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
}

struct RendererSession {
    client: EngineClient,
    ownership: EngineOwnership,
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
    cached_station_names: Mutex<HashSet<String>>,
    closing: AtomicBool,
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
        let (events, _) = broadcast::channel(256);
        let (closed, _) = watch::channel(false);
        Self {
            inner: Arc::new(ServiceInner {
                session: Mutex::new(None),
                config_update: Mutex::new(()),
                gui_config: Mutex::new(gui_config),
                gui_weather_cache,
                gui_cache_update: Mutex::new(()),
                cached_station_names: Mutex::new(HashSet::new()),
                closing: AtomicBool::new(false),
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
        self.emit(ServiceEvent::Connection("connecting"));
        let (rpc_endpoint, pub_endpoint, ownership) = match resolve_direct_endpoints()? {
            Some((rpc, publisher)) => (rpc, publisher, EngineOwnership::Direct),
            None => {
                let daemon = resolve_daemon_supervisor().map_err(display_error)?;
                let probe = daemon.probe().await.map_err(display_daemon_error)?;
                let ready = daemon
                    .ensure_ready(probe)
                    .await
                    .map_err(display_daemon_error)?;
                (
                    ready.probe.rpc_endpoint,
                    ready.probe.pub_endpoint,
                    ready.ownership,
                )
            }
        };
        let client = EngineClient::connect(rpc_endpoint, pub_endpoint, resolve_hmac_key()?)
            .await
            .map_err(display_error)?;
        let events = spawn_event_pump(Arc::downgrade(&self.inner), client.subscribe_events());
        *session = Some(RendererSession {
            client: client.clone(),
            ownership,
            events,
        });
        self.emit(ServiceEvent::Connection("connected"));
        Ok(client)
    }

    /// All callers wait for the same cleanup; cancelling one waiter cannot drop the owned guard.
    pub async fn shutdown_owned(&self) {
        if !self.inner.closing.swap(true, Ordering::AcqRel) {
            let service = self.clone();
            tokio::spawn(async move {
                let mut session = service.inner.session.lock().await;
                if let Some(active) = session.take()
                    && let Err(error) = close_session(active, false).await
                {
                    service.log("warning", format!("GUI 引擎会话关闭失败：{error}"));
                }
                service
                    .inner
                    .events
                    .lock()
                    .unwrap_or_else(|error| error.into_inner())
                    .take();
                service.inner.closed.send_replace(true);
            });
        }
        let mut closed = self.subscribe_closed();
        while !*closed.borrow_and_update() {
            if closed.changed().await.is_err() {
                break;
            }
        }
    }

    async fn publish_engine_event(&self, payload: GuiEngineEvent) {
        if let GuiEngineEvent::Weather { snapshot } = &payload {
            self.cache_weather_if_configured(snapshot).await;
        }
        self.emit(ServiceEvent::Engine(Box::new(payload)));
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

    async fn cache_weather_if_configured(&self, snapshot: &WeatherSnapshot) {
        let Some(station_name) = snapshot
            .station
            .as_ref()
            .map(|station| station.name.as_str())
            .filter(|name| !name.is_empty())
        else {
            return;
        };
        let _cache_update = self.inner.gui_cache_update.lock().await;
        if !self
            .inner
            .cached_station_names
            .lock()
            .await
            .contains(station_name)
        {
            return;
        }
        if let Err(error) = self.inner.gui_weather_cache.store(snapshot.clone()).await {
            self.log("warning", format!("GUI 天气缓存写入失败：{error:#}"));
        }
    }

    pub async fn bootstrap(&self) -> Result<BootstrapPayload, String> {
        self.ensure_running()?;
        let client = self.client().await.inspect_err(|_error| {
            self.emit(ServiceEvent::Connection("failed"));
        })?;
        let (config_response, status) =
            tokio::try_join!(client.get_config(false), client.status()).map_err(display_error)?;
        let config = require_config(config_response.config, "get-config").map_err(display_error)?;
        let cached_station_names = self.configure_cached_stations(&config).await;
        let _cache_update = self.inner.gui_cache_update.lock().await;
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
        let client = self.client().await?;
        let snapshot = weather_for(&client, &station_name, unified_uuid, refresh)
            .await
            .map_err(display_error)?;
        self.cache_weather_if_configured(&snapshot).await;
        Ok(snapshot)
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
        self.client()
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
            .map_err(display_error)
    }
    pub async fn search_stations(&self, query: String) -> Result<Vec<StationRef>, String> {
        self.ensure_running()?;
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
        let _update = self.inner.config_update.lock().await;
        let client = self.client().await?;
        let response = client.get_config(false).await.map_err(display_error)?;
        let mut config = require_config(response.config, "get-config").map_err(display_error)?;
        config.stations = stations;
        let response = client.update_config(config).await.map_err(display_error)?;
        let updated = require_config(response.config, "update-config").map_err(display_error)?;
        let station_names = self.configure_cached_stations(&updated).await;
        let _cache_update = self.inner.gui_cache_update.lock().await;
        if let Err(error) = self.inner.gui_weather_cache.load_today(station_names).await {
            self.log("warning", format!("GUI 天气缓存清理失败：{error:#}"));
        }
        Ok(updated)
    }
    pub async fn config_text(&self, defaults: bool) -> Result<String, String> {
        self.ensure_running()?;
        let client = self.client().await?;
        let response = client.get_config(defaults).await.map_err(display_error)?;
        let config = require_config(response.config, "get-config").map_err(display_error)?;
        toml::to_string_pretty(&config).map_err(display_error)
    }
    pub async fn gui_config(&self) -> Result<GuiConfigPayload, String> {
        self.ensure_running()?;
        self.inner.gui_config.lock().await.payload()
    }
    pub async fn set_debug(&self, debug: bool) -> Result<GuiConfigPayload, String> {
        self.ensure_running()?;
        self.inner.gui_config.lock().await.set_debug(debug)
    }
    pub async fn status(&self) -> Result<EngineStatus, String> {
        self.ensure_running()?;
        self.client().await?.status().await.map_err(display_error)
    }
    pub async fn restart_engine(&self) -> Result<String, String> {
        self.ensure_running()?;
        let _: Empty = self
            .client()
            .await?
            .request(RpcKind::RestartEngine, Empty {})
            .await
            .map_err(display_error)?;
        Ok("引擎已接受重启请求".to_string())
    }

    pub async fn resource(&self, resource_id: String) -> Result<ResourceBytes, String> {
        self.ensure_running()?;
        if resource_id.trim().is_empty() {
            return Err("resource_id 不能为空".to_string());
        }
        let client = self.client().await?;
        download_resource(&client, resource_id).await
    }
    pub async fn debug_for_launch(&self) -> Result<bool, String> {
        self.ensure_running()?;
        Ok(self.inner.gui_config.lock().await.debug_for_launch())
    }
    pub async fn stop_engine(&self) -> Result<String, String> {
        self.ensure_running()?;
        let service = self.clone();
        // Keep cleanup and the foreground guard alive even if the command waiter is cancelled.
        tokio::spawn(async move {
            let mut session = service.inner.session.lock().await;
            service.ensure_running()?;
            let Some(active) = session.take() else {
                return Ok("引擎未连接".to_string());
            };
            close_session(active, true)
                .await
                .map(|_| "引擎已接受停止请求".to_string())
        })
        .await
        .map_err(display_error)?
    }
}

fn spawn_event_pump(
    inner: Weak<ServiceInner>,
    mut events: broadcast::Receiver<EngineEvent>,
) -> JoinHandle<()> {
    tokio::spawn(async move {
        loop {
            let event = events.recv().await;
            let Some(inner) = inner.upgrade() else {
                break;
            };
            let service = GuiService { inner };
            match event {
                Ok(event) => {
                    if let Some(payload) = decode_engine_event(event) {
                        service.publish_engine_event(payload).await;
                    }
                }
                Err(broadcast::error::RecvError::Lagged(skipped)) => {
                    service.log("warning", format!("事件流过载，已跳过 {skipped} 条消息"))
                }
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    })
}

/// Keep ownership alive until the sockets and event subscription have finished closing.
async fn close_session(mut session: RendererSession, explicit_stop: bool) -> Result<(), String> {
    session.events.abort();
    let _ = (&mut session.events).await;
    let result = if explicit_stop {
        session.client.shutdown().await.map_err(display_error)
    } else if let EngineOwnership::Owned { owner_token, .. } = &session.ownership {
        session
            .client
            .shutdown_if_owned(owner_token)
            .await
            .map_err(display_error)
    } else {
        Ok(Empty {})
    };
    if result.is_ok()
        && let EngineOwnership::Owned { foreground, .. } = &mut session.ownership
    {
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
