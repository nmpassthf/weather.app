#![cfg(feature = "gui")]

use std::{
    collections::HashSet,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use serde::Serialize;
use tauri::{AppHandle, Emitter as _, Manager as _, RunEvent, State, WindowEvent};
use tokio::sync::Mutex;
use weather_renderer_common::{
    DaemonExecutableNotFound, DaemonSupervisor, EngineClient, EngineEvent, EngineOwnership,
    require_config,
};
use weather_schema::{
    AppConfig, Empty, EngineStatus, FuzzyMatchStationsRequest, GetTemperatureHistoryRequest,
    GetTemperatureHistoryResponse, GetWeatherRequest, RpcKind, StationConfig, StationRef,
    WeatherSnapshot, unified_station_uuid,
};

use weather_gui_core::{
    GuiConfigPayload, GuiConfigStore, GuiEngineEvent, GuiWeatherCache, decode_engine_event,
    resolve_gui_cache_path, resolve_gui_config_path,
};

const SEARCH_PAGE_SIZE: u32 = 24;
const GUI_EXIT_ANIMATION_DELAY: Duration = Duration::from_millis(180);

struct RendererSession {
    client: EngineClient,
    ownership: EngineOwnership,
}

struct GuiState {
    session: Mutex<Option<RendererSession>>,
    config_update: Mutex<()>,
    gui_config: Mutex<GuiConfigStore>,
    gui_weather_cache: GuiWeatherCache,
    gui_cache_update: Mutex<()>,
    cached_station_names: Mutex<HashSet<String>>,
    shutdown_started: AtomicBool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootstrapPayload {
    config: AppConfig,
    status: EngineStatus,
    initial_weather: Option<WeatherSnapshot>,
    cached_weather: Vec<WeatherSnapshot>,
}

impl GuiState {
    fn new(gui_config: GuiConfigStore, gui_weather_cache: GuiWeatherCache) -> Self {
        Self {
            session: Mutex::new(None),
            config_update: Mutex::new(()),
            gui_config: Mutex::new(gui_config),
            gui_weather_cache,
            gui_cache_update: Mutex::new(()),
            cached_station_names: Mutex::new(HashSet::new()),
            shutdown_started: AtomicBool::new(false),
        }
    }

    async fn configure_cached_stations(&self, config: &AppConfig) -> HashSet<String> {
        let names = config
            .stations
            .iter()
            .map(|station| station.name.clone())
            .collect::<HashSet<_>>();
        *self.cached_station_names.lock().await = names.clone();
        names
    }

    async fn cache_weather_if_configured(&self, app: &AppHandle, snapshot: &WeatherSnapshot) {
        let Some(station_name) = snapshot
            .station
            .as_ref()
            .map(|station| station.name.as_str())
            .filter(|name| !name.is_empty())
        else {
            return;
        };
        let _cache_update = self.gui_cache_update.lock().await;
        if !self
            .cached_station_names
            .lock()
            .await
            .contains(station_name)
        {
            return;
        }
        if let Err(error) = self.gui_weather_cache.store(snapshot.clone()).await {
            emit_gui_log(app, "warning", format!("GUI 天气缓存写入失败：{error:#}"));
        }
    }

    async fn client(&self, app: &AppHandle) -> Result<EngineClient, String> {
        let mut session = self.session.lock().await;
        if let Some(active) = session.as_ref() {
            return Ok(active.client.clone());
        }

        let _ = app.emit("connection-status", "connecting");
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

        forward_engine_events(app.clone(), client.subscribe_events());
        *session = Some(RendererSession {
            client: client.clone(),
            ownership,
        });
        let _ = app.emit("connection-status", "connected");
        Ok(client)
    }

    async fn take_session(&self) -> Option<RendererSession> {
        self.session.lock().await.take()
    }

    async fn shutdown_owned(&self) {
        if self.shutdown_started.swap(true, Ordering::AcqRel) {
            return;
        }
        if let Some(session) = self.take_session().await {
            close_session(session, true).await;
        }
    }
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

fn emit_gui_log(app: &AppHandle, level: &'static str, message: String) {
    let _ = app.emit("engine-event", GuiEngineEvent::Log { level, message });
}

fn forward_engine_events(
    app: AppHandle,
    mut events: tokio::sync::broadcast::Receiver<EngineEvent>,
) {
    tauri::async_runtime::spawn(async move {
        loop {
            match events.recv().await {
                Ok(event) => {
                    if let Some(payload) = decode_engine_event(event) {
                        if let GuiEngineEvent::Weather { snapshot } = &payload {
                            app.state::<GuiState>()
                                .cache_weather_if_configured(&app, snapshot)
                                .await;
                        }
                        let _ = app.emit("engine-event", payload);
                    }
                }
                Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                    let _ = app.emit(
                        "engine-event",
                        GuiEngineEvent::Log {
                            level: "warning",
                            message: format!("事件流过载，已跳过 {skipped} 条消息"),
                        },
                    );
                }
                Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

async fn close_session(mut session: RendererSession, shutdown_owned: bool) {
    if let EngineOwnership::Owned {
        owner_token,
        foreground,
    } = &mut session.ownership
        && shutdown_owned
        && session.client.shutdown_if_owned(owner_token).await.is_ok()
    {
        foreground.mark_graceful_shutdown_requested();
    }
    session.client.close().await;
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

#[tauri::command]
async fn bootstrap(app: AppHandle, state: State<'_, GuiState>) -> Result<BootstrapPayload, String> {
    let client = state.client(&app).await.inspect_err(|_error| {
        let _ = app.emit("connection-status", "failed");
    })?;
    let (config_response, status) =
        tokio::try_join!(client.get_config(false), client.status()).map_err(display_error)?;
    let config = require_config(config_response.config, "get-config").map_err(display_error)?;
    let cached_station_names = state.configure_cached_stations(&config).await;
    let _cache_update = state.gui_cache_update.lock().await;
    let cached_weather = match state
        .gui_weather_cache
        .load_today(cached_station_names)
        .await
    {
        Ok(cached) => cached,
        Err(error) => {
            emit_gui_log(&app, "warning", format!("GUI 天气缓存读取失败：{error:#}"));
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

#[tauri::command]
async fn get_weather(
    app: AppHandle,
    state: State<'_, GuiState>,
    station_name: String,
    unified_uuid: Option<String>,
    refresh: bool,
) -> Result<WeatherSnapshot, String> {
    let client = state.client(&app).await?;
    let snapshot = weather_for(&client, &station_name, unified_uuid, refresh)
        .await
        .map_err(display_error)?;
    state.cache_weather_if_configured(&app, &snapshot).await;
    Ok(snapshot)
}

#[tauri::command]
async fn get_temperature_history(
    app: AppHandle,
    state: State<'_, GuiState>,
    station_name: String,
    unified_uuid: Option<String>,
    before_date: Option<String>,
    page_size: u32,
) -> Result<GetTemperatureHistoryResponse, String> {
    let unified_uuid = unified_uuid
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| unified_station_uuid(&station_name));
    state
        .client(&app)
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

#[tauri::command]
async fn get_resource_bytes(
    app: AppHandle,
    state: State<'_, GuiState>,
    resource_id: String,
) -> Result<tauri::ipc::Response, String> {
    let client = state.client(&app).await?;
    let resource = weather_gui_core::download_resource(&client, resource_id).await?;
    Ok(tauri::ipc::Response::new(resource.bytes))
}

#[tauri::command]
async fn search_stations(
    app: AppHandle,
    state: State<'_, GuiState>,
    query: String,
) -> Result<Vec<StationRef>, String> {
    let client = state.client(&app).await?;
    let mut cursor = weather_renderer_common::pagination::PageCursor::default();
    let mut stations = Vec::new();
    let mut seen = HashSet::new();
    loop {
        let (page_offset, page_size) = cursor.request(SEARCH_PAGE_SIZE).map_err(display_error)?;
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

#[tauri::command]
async fn update_stations(
    app: AppHandle,
    state: State<'_, GuiState>,
    stations: Vec<StationConfig>,
) -> Result<AppConfig, String> {
    validate_stations(&stations)?;
    let _update = state.config_update.lock().await;
    let client = state.client(&app).await?;
    let response = client.get_config(false).await.map_err(display_error)?;
    let mut config = require_config(response.config, "get-config").map_err(display_error)?;
    config.stations = stations;
    let response = client.update_config(config).await.map_err(display_error)?;
    let updated = require_config(response.config, "update-config").map_err(display_error)?;
    let station_names = state.configure_cached_stations(&updated).await;
    let _cache_update = state.gui_cache_update.lock().await;
    if let Err(error) = state.gui_weather_cache.load_today(station_names).await {
        emit_gui_log(&app, "warning", format!("GUI 天气缓存清理失败：{error:#}"));
    }
    Ok(updated)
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

#[tauri::command]
async fn get_config_text(
    app: AppHandle,
    state: State<'_, GuiState>,
    defaults: bool,
) -> Result<String, String> {
    let client = state.client(&app).await?;
    let response = client.get_config(defaults).await.map_err(display_error)?;
    let config = require_config(response.config, "get-config").map_err(display_error)?;
    toml::to_string_pretty(&config).map_err(display_error)
}

#[tauri::command]
async fn get_gui_config(state: State<'_, GuiState>) -> Result<GuiConfigPayload, String> {
    state.gui_config.lock().await.payload()
}

#[tauri::command]
async fn set_gui_debug(
    state: State<'_, GuiState>,
    debug: bool,
) -> Result<GuiConfigPayload, String> {
    state.gui_config.lock().await.set_debug(debug)
}

#[tauri::command]
async fn open_gui_devtools(app: AppHandle, state: State<'_, GuiState>) -> Result<(), String> {
    if !state.gui_config.lock().await.debug_for_launch() {
        return Err("GUI 调试模式未启用".to_string());
    }
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "未找到主窗口".to_string())?;
    window.open_devtools();
    Ok(())
}

async fn prepare_gui_exit(state: &GuiState, minimum_delay: Duration) {
    tokio::join!(state.shutdown_owned(), tokio::time::sleep(minimum_delay),);
}

#[tauri::command]
async fn exit_gui(app: AppHandle, state: State<'_, GuiState>) -> Result<(), String> {
    let _ = app.emit("gui-close-requested", ());
    prepare_gui_exit(&state, GUI_EXIT_ANIMATION_DELAY).await;
    app.exit(0);
    Ok(())
}

#[tauri::command]
async fn engine_status(app: AppHandle, state: State<'_, GuiState>) -> Result<EngineStatus, String> {
    state
        .client(&app)
        .await?
        .status()
        .await
        .map_err(display_error)
}

#[tauri::command]
async fn restart_engine(app: AppHandle, state: State<'_, GuiState>) -> Result<String, String> {
    let _: Empty = state
        .client(&app)
        .await?
        .request(RpcKind::RestartEngine, Empty {})
        .await
        .map_err(display_error)?;
    Ok("引擎已接受重启请求".to_string())
}

#[tauri::command]
async fn stop_engine(state: State<'_, GuiState>) -> Result<String, String> {
    let Some(mut session) = state.take_session().await else {
        return Ok("引擎未连接".to_string());
    };
    let result = session.client.shutdown().await.map_err(display_error);
    if result.is_ok()
        && let EngineOwnership::Owned { foreground, .. } = &mut session.ownership
    {
        foreground.mark_graceful_shutdown_requested();
    }
    session.client.close().await;
    result.map(|_| "引擎已接受停止请求".to_string())
}

pub fn run() {
    let gui_config_path =
        resolve_gui_config_path().expect("failed to resolve weather GUI config path");
    let gui_cache_path =
        resolve_gui_cache_path(&gui_config_path).expect("failed to resolve weather GUI cache path");
    let gui_config = GuiConfigStore::open(gui_config_path);
    let gui_weather_cache = GuiWeatherCache::new(gui_cache_path);
    let debug = gui_config.debug_for_launch();
    let mut context = tauri::generate_context!();
    let main_window = context
        .config_mut()
        .app
        .windows
        .iter_mut()
        .find(|window| window.label == "main")
        .expect("weather GUI main window is missing from Tauri config");
    main_window.devtools = Some(debug);

    let app = tauri::Builder::default()
        .manage(GuiState::new(gui_config, gui_weather_cache))
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            get_weather,
            get_temperature_history,
            get_resource_bytes,
            search_stations,
            update_stations,
            get_config_text,
            get_gui_config,
            set_gui_debug,
            open_gui_devtools,
            exit_gui,
            engine_status,
            restart_engine,
            stop_engine,
        ])
        .build(context)
        .expect("failed to build weather GUI");

    app.run(|app_handle, event| match event {
        RunEvent::WindowEvent {
            label,
            event: WindowEvent::CloseRequested { api, .. },
            ..
        } if label == "main" => {
            api.prevent_close();
            let app_handle = app_handle.clone();
            let _ = app_handle.emit("gui-close-requested", ());
            tauri::async_runtime::spawn(async move {
                let state = app_handle.state::<GuiState>();
                tokio::join!(
                    state.shutdown_owned(),
                    tokio::time::sleep(GUI_EXIT_ANIMATION_DELAY),
                );
                app_handle.exit(0);
            });
        }
        RunEvent::ExitRequested { .. } | RunEvent::Exit => {
            let state = app_handle.state::<GuiState>();
            tauri::async_runtime::block_on(state.shutdown_owned());
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn gui_exit_preparation_finishes_shutdown_before_returning() {
        let temp = tempfile::tempdir().unwrap();
        let state = GuiState::new(
            GuiConfigStore::open(temp.path().join("weather-gui.toml")),
            GuiWeatherCache::new(temp.path().join("weather-gui.sqlite")),
        );

        prepare_gui_exit(&state, Duration::ZERO).await;

        assert!(state.shutdown_started.load(Ordering::Acquire));
    }

    #[test]
    fn missing_daemon_command_has_an_actionable_chinese_message() {
        let message = display_daemon_error(anyhow::Error::new(DaemonExecutableNotFound::new(
            "weather-daemon",
        )));

        assert_eq!(
            message,
            "未找到 daemon 命令 `weather-daemon`。请使用包含 daemon feature 的 weather.app，或设置 WEATHER_DAEMON_EXE 指向外部 daemon。"
        );
    }
}
