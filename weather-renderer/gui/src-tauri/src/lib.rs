#![cfg(feature = "gui-tauri")]
mod legacy_theme;

use legacy_theme::LegacyThemeExporter;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};
use tauri::{AppHandle, Emitter as _, Listener as _, Manager as _, RunEvent, State, WindowEvent};
use weather_gui_core::{
    BootstrapPayload, GuiConfigPayload, GuiConfigStore, GuiEngineEvent, GuiService,
    GuiWeatherCache, ServiceEvent, resolve_gui_cache_path, resolve_gui_config_path,
};
use weather_schema::{
    AppConfig, EngineStatus, GetTemperatureHistoryResponse, StationConfig, StationRef,
    WeatherSnapshot,
};
struct ExitCoordinator(AtomicBool);

const GUI_EXIT_ANIMATION_DELAY: Duration = Duration::from_millis(180);

#[tauri::command]
async fn bootstrap(state: State<'_, GuiService>) -> Result<BootstrapPayload, String> {
    state.bootstrap().await
}
#[tauri::command]
async fn get_weather(
    state: State<'_, GuiService>,
    station_name: String,
    unified_uuid: Option<String>,
    refresh: bool,
) -> Result<WeatherSnapshot, String> {
    state.weather(station_name, unified_uuid, refresh).await
}
#[tauri::command]
async fn get_temperature_history(
    state: State<'_, GuiService>,
    station_name: String,
    unified_uuid: Option<String>,
    before_date: Option<String>,
    page_size: u32,
) -> Result<GetTemperatureHistoryResponse, String> {
    state
        .temperature_history(station_name, unified_uuid, before_date, page_size)
        .await
}
#[tauri::command]
async fn get_resource_bytes(
    state: State<'_, GuiService>,
    resource_id: String,
) -> Result<tauri::ipc::Response, String> {
    state
        .resource(resource_id)
        .await
        .map(|resource| tauri::ipc::Response::new(resource.bytes))
}
#[tauri::command]
async fn search_stations(
    state: State<'_, GuiService>,
    query: String,
) -> Result<Vec<StationRef>, String> {
    state.search_stations(query).await
}
#[tauri::command]
async fn update_stations(
    state: State<'_, GuiService>,
    stations: Vec<StationConfig>,
) -> Result<AppConfig, String> {
    state.update_stations(stations).await
}
#[tauri::command]
async fn get_config_text(state: State<'_, GuiService>, defaults: bool) -> Result<String, String> {
    state.config_text(defaults).await
}
#[tauri::command]
async fn get_gui_config(state: State<'_, GuiService>) -> Result<GuiConfigPayload, String> {
    state.gui_config().await
}
#[tauri::command]
async fn export_legacy_theme(
    state: State<'_, LegacyThemeExporter>,
    theme: String,
) -> Result<(), String> {
    state.export(theme).await
}
#[tauri::command]
async fn set_gui_debug(
    state: State<'_, GuiService>,
    debug: bool,
) -> Result<GuiConfigPayload, String> {
    state.set_debug(debug).await
}
#[tauri::command]
async fn engine_status(state: State<'_, GuiService>) -> Result<EngineStatus, String> {
    state.status().await
}
#[tauri::command]
async fn restart_engine(state: State<'_, GuiService>) -> Result<String, String> {
    state.restart_engine().await
}
#[tauri::command]
async fn stop_engine(state: State<'_, GuiService>) -> Result<String, String> {
    state.stop_engine().await
}
#[tauri::command]
async fn open_gui_devtools(app: AppHandle, state: State<'_, GuiService>) -> Result<(), String> {
    if !state.debug_for_launch().await? {
        return Err("GUI 调试模式未启用".to_string());
    }
    let window = app
        .get_webview_window("main")
        .ok_or_else(|| "未找到主窗口".to_string())?;
    window.open_devtools();
    Ok(())
}

async fn prepare_gui_exit(state: &GuiService, minimum_delay: Duration) {
    tokio::join!(
        state.shutdown_and_wait_closed(),
        tokio::time::sleep(minimum_delay),
    );
}

fn schedule_gui_exit(app: AppHandle) {
    if app
        .state::<ExitCoordinator>()
        .0
        .swap(true, Ordering::AcqRel)
    {
        return;
    }
    let _ = app.emit("gui-close-requested", ());
    tauri::async_runtime::spawn(async move {
        prepare_gui_exit(&app.state::<GuiService>(), GUI_EXIT_ANIMATION_DELAY).await;
        // A diagnostic timeout never grants permission for process::exit.
        if app.state::<GuiService>().is_closed() {
            app.exit(0);
        }
    });
}

#[tauri::command]
async fn exit_gui(app: AppHandle, state: State<'_, GuiService>) -> Result<(), String> {
    let _ = state;
    schedule_gui_exit(app);
    Ok(())
}

fn forward_service_events(
    app: AppHandle,
    mut events: tokio::sync::broadcast::Receiver<ServiceEvent>,
    mut closed: tokio::sync::watch::Receiver<bool>,
    service: GuiService,
) {
    tauri::async_runtime::spawn(async move {
        loop {
            if *closed.borrow() {
                break;
            }
            tokio::select! {
                biased;
                _ = closed.changed() => break,
                event = events.recv() => match event {
                    Ok(ServiceEvent::Engine(payload)) => { let _ = app.emit("engine-event", payload); },
                    Ok(ServiceEvent::Resynchronized(config)) => { let _ = app.emit("gui-resynchronized", config); },
                    Ok(ServiceEvent::Connection(status)) => { let _ = app.emit("connection-status", status); },
                    Err(tokio::sync::broadcast::error::RecvError::Lagged(skipped)) => {
                        let _ = app.emit("engine-event", GuiEngineEvent::Log { level: "warning", message: format!("事件流过载，已跳过 {skipped} 条消息") });
                        // Keep consuming while core recovery broadcasts authoritative state.
                        let service = service.clone();
                        tauri::async_runtime::spawn(async move {
                            if let Err(error) = service.resynchronize().await { eprintln!("事件重同步失败：{error}"); }
                        });
                    },
                    Err(tokio::sync::broadcast::error::RecvError::Closed) => break,
                }
            }
        }
    });
}
pub fn run() {
    let gui_config_path =
        resolve_gui_config_path().expect("failed to resolve weather GUI config path");
    let gui_cache_path =
        resolve_gui_cache_path(&gui_config_path).expect("failed to resolve weather GUI cache path");
    let legacy_theme_exporter = LegacyThemeExporter::new(gui_config_path.clone());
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

    let service = GuiService::new(gui_config, gui_weather_cache);
    let events = service.subscribe();
    let closed = service.subscribe_closing();
    let event_service = service.clone();
    let app = tauri::Builder::default()
        .manage(service)
        .manage(legacy_theme_exporter)
        .manage(ExitCoordinator(AtomicBool::new(false)))
        .setup(move |app| {
            let selection_service = event_service.clone();
            let selection_app = app.handle().clone();
            let selection_sequence = Arc::new(AtomicU64::new(0));
            app.listen("gui-selection-changed", move |event| {
                #[derive(serde::Deserialize)]
                #[serde(rename_all = "camelCase")]
                struct Selection {
                    station_name: String,
                    request_id: u64,
                }
                if let Ok(selection) = serde_json::from_str::<Selection>(event.payload()) {
                    let service = selection_service.clone();
                    let app = selection_app.clone();
                    // Sequence on event arrival, not task scheduling; UI request ids may reset
                    // after a WebView reload and are used only for acknowledgement matching.
                    let sequence = selection_sequence.fetch_add(1, Ordering::AcqRel) + 1;
                    tauri::async_runtime::spawn(async move {
                        let error = service
                            .select_station_request(selection.station_name, sequence)
                            .await
                            .err();
                        let _ =
                            app.emit("gui-selection-synchronized", (selection.request_id, error));
                    });
                }
            });
            forward_service_events(app.handle().clone(), events, closed, event_service);
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            bootstrap,
            get_weather,
            get_temperature_history,
            get_resource_bytes,
            search_stations,
            update_stations,
            get_config_text,
            get_gui_config,
            export_legacy_theme,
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
            schedule_gui_exit(app_handle.clone());
        }
        RunEvent::ExitRequested { api, .. } if !app_handle.state::<GuiService>().is_closed() => {
            api.prevent_exit();
            schedule_gui_exit(app_handle.clone());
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
        let state = GuiService::new(
            GuiConfigStore::open(temp.path().join("weather-gui.toml")),
            GuiWeatherCache::new(temp.path().join("weather-gui.sqlite")),
        );
        prepare_gui_exit(&state, Duration::ZERO).await;
        assert!(state.is_closed());
    }
}
