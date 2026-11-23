use super::*;
use prost::Message as _;
use std::{future::Future, time::Duration};
use tokio::{sync::mpsc, time::timeout};
use weather_schema::{
    EventEnvelope, EventKind, ResponseStatus, RpcRequest, RpcResponse, ShutdownRequest,
    WeatherSnapshotEvent,
};
use zeromq::{PubSocket, RouterSocket, Socket, SocketRecv, SocketSend, ZmqMessage};

struct MockEngine {
    client: EngineClient,
    requests: mpsc::UnboundedReceiver<RpcRequest>,
    task: JoinHandle<()>,
    _publisher: PubSocket,
}

impl Drop for MockEngine {
    fn drop(&mut self) {
        self.task.abort();
    }
}

impl MockEngine {
    async fn new<F, Fut>(mut respond: F) -> Self
    where
        F: FnMut(RpcRequest) -> Fut + Send + 'static,
        Fut: Future<Output = RpcResponse> + Send,
    {
        let mut router = RouterSocket::new();
        let rpc = router.bind("tcp://127.0.0.1:0").await.unwrap();
        let mut publisher = PubSocket::new();
        let publisher_endpoint = publisher.bind("tcp://127.0.0.1:0").await.unwrap();
        let client = EngineClient::connect(rpc.to_string(), publisher_endpoint.to_string(), None)
            .await
            .unwrap();
        let (tx, requests) = mpsc::unbounded_channel();
        let task = tokio::spawn(async move {
            while let Ok(message) = router.recv().await {
                let frames = message.into_vec();
                let request = RpcRequest::decode(frames.last().unwrap().as_ref()).unwrap();
                let _ = tx.send(request.clone());
                let mut response = respond(request.clone()).await;
                response.request_id = request.request_id;
                let message =
                    ZmqMessage::try_from(vec![frames[0].clone(), response.encode_to_vec().into()])
                        .unwrap();
                if router.send(message).await.is_err() {
                    break;
                }
            }
        });
        Self {
            client,
            requests,
            task,
            _publisher: publisher,
        }
    }

    async fn next(&mut self) -> RpcRequest {
        timeout(Duration::from_secs(2), self.requests.recv())
            .await
            .unwrap()
            .unwrap()
    }
}

fn reply(payload: impl prost::Message) -> RpcResponse {
    RpcResponse {
        status: ResponseStatus::Ok as i32,
        payload: payload.encode_to_vec(),
        ..Default::default()
    }
}

fn service() -> (tempfile::TempDir, GuiService) {
    let temp = tempfile::tempdir().unwrap();
    let service = GuiService::new(
        GuiConfigStore::open(temp.path().join("weather-gui.toml")),
        GuiWeatherCache::new(temp.path().join("weather-gui.db")),
    );
    (temp, service)
}

async fn attach(service: &GuiService, client: EngineClient, ownership: EngineOwnership) {
    let events = spawn_event_pump(Arc::downgrade(&service.inner), client.subscribe_events());
    *service.inner.session.lock().await = Some(RendererSession {
        client,
        ownership,
        events,
    });
}

fn snapshot(name: &str) -> WeatherSnapshot {
    WeatherSnapshot {
        station: Some(StationRef {
            name: name.into(),
            ..Default::default()
        }),
        ..Default::default()
    }
}

fn config(names: &[&str]) -> AppConfig {
    AppConfig {
        stations: names
            .iter()
            .map(|name| StationConfig {
                name: (*name).into(),
                enabled: true,
            })
            .collect(),
        ..Default::default()
    }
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

#[tokio::test]
async fn normal_close_never_stops_direct_or_adopted_engines() {
    for ownership in [EngineOwnership::Direct, EngineOwnership::Adopted] {
        let (_temp, service) = service();
        let mut engine = MockEngine::new(|_| async { reply(Empty {}) }).await;
        attach(&service, engine.client.clone(), ownership).await;
        timeout(Duration::from_secs(2), service.shutdown_owned())
            .await
            .unwrap();
        assert!(service.is_closed());
        assert!(engine.requests.try_recv().is_err());
        assert!(
            engine
                .client
                .status()
                .await
                .unwrap_err()
                .to_string()
                .contains("closed")
        );
        assert_eq!(service.status().await.unwrap_err(), "GUI 服务正在关闭");
        assert_eq!(
            service.set_debug(true).await.unwrap_err(),
            "GUI 服务正在关闭"
        );
    }
}

#[tokio::test]
async fn shutdown_callers_share_completion_even_when_first_waiter_is_cancelled() {
    let (_temp, service) = service();
    let held = service.inner.session.lock().await;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    while !service.inner.closing.load(Ordering::Acquire) {
        tokio::task::yield_now().await;
    }
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    first.abort();
    tokio::task::yield_now().await;
    assert!(!second.is_finished());
    assert!(!service.is_closed());
    assert_eq!(service.gui_config().await.unwrap_err(), "GUI 服务正在关闭");
    drop(held);
    timeout(Duration::from_secs(2), second)
        .await
        .unwrap()
        .unwrap();
    assert!(service.is_closed());
}

#[tokio::test]
async fn explicit_stop_stops_shared_engine_and_finishes_after_cancelled_waiter() {
    let (_temp, service) = service();
    let release = Arc::new(tokio::sync::Notify::new());
    let mut engine = MockEngine::new({
        let release = release.clone();
        move |_| {
            let release = release.clone();
            async move {
                release.notified().await;
                reply(Empty {})
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Adopted).await;
    let stop = tokio::spawn({
        let service = service.clone();
        async move { service.stop_engine().await }
    });
    let request = engine.next().await;
    assert_eq!(request.kind, RpcKind::Shutdown as i32);
    assert_eq!(
        ShutdownRequest::decode(request.payload.as_slice())
            .unwrap()
            .owner_token,
        None
    );
    stop.abort();
    let close = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    tokio::task::yield_now().await;
    assert!(!close.is_finished());
    release.notify_one();
    timeout(Duration::from_secs(2), close)
        .await
        .unwrap()
        .unwrap();
    assert!(service.is_closed());
    assert!(engine.client.status().await.is_err());
}

#[tokio::test]
async fn weather_event_is_cached_before_publish_and_removed_station_is_not_recached() {
    let (_temp, service) = service();
    service.configure_cached_stations(&config(&["北京"])).await;
    let mut events = service.subscribe();
    service
        .publish_engine_event(GuiEngineEvent::Weather {
            snapshot: Box::new(snapshot("北京")),
        })
        .await;
    assert!(matches!(
        events.recv().await.unwrap(),
        ServiceEvent::Engine(payload) if matches!(*payload, GuiEngineEvent::Weather { .. })
    ));
    let cached = service
        .inner
        .gui_weather_cache
        .load_today(HashSet::from(["北京".into()]))
        .await
        .unwrap();
    assert_eq!(cached.len(), 1);
    service.configure_cached_stations(&config(&[])).await;
    service
        .inner
        .gui_weather_cache
        .load_today(HashSet::new())
        .await
        .unwrap();
    service
        .publish_engine_event(GuiEngineEvent::Weather {
            snapshot: Box::new(snapshot("北京")),
        })
        .await;
    assert!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["北京".into()]))
            .await
            .unwrap()
            .is_empty()
    );
}

#[tokio::test]
async fn cache_failure_is_reported_before_weather_without_suppressing_weather() {
    let (temp, service) = service();
    std::fs::create_dir(temp.path().join("weather-gui.db")).unwrap();
    service.configure_cached_stations(&config(&["北京"])).await;
    let mut events = service.subscribe();
    service
        .publish_engine_event(GuiEngineEvent::Weather {
            snapshot: Box::new(snapshot("北京")),
        })
        .await;
    assert!(matches!(
        events.recv().await.unwrap(),
        ServiceEvent::Engine(payload) if matches!(*payload, GuiEngineEvent::Log { level: "warning", .. })
    ));
    assert!(matches!(
        events.recv().await.unwrap(),
        ServiceEvent::Engine(payload) if matches!(*payload, GuiEngineEvent::Weather { .. })
    ));
}

#[tokio::test]
async fn event_pump_is_joined_and_subscription_dropped_on_close() {
    let (_temp, service) = service();
    let engine = MockEngine::new(|_| async { reply(Empty {}) }).await;
    let (sender, receiver) = broadcast::channel(8);
    let pump = spawn_event_pump(Arc::downgrade(&service.inner), receiver);
    *service.inner.session.lock().await = Some(RendererSession {
        client: engine.client.clone(),
        ownership: EngineOwnership::Direct,
        events: pump,
    });
    assert_eq!(sender.receiver_count(), 1);
    service.shutdown_owned().await;
    assert_eq!(sender.receiver_count(), 0);
}

#[tokio::test]
async fn event_pump_decodes_caches_and_forwards_weather() {
    let (_temp, service) = service();
    service.configure_cached_stations(&config(&["北京"])).await;
    let mut notifications = service.subscribe();
    let (sender, receiver) = broadcast::channel(8);
    let pump = spawn_event_pump(Arc::downgrade(&service.inner), receiver);
    sender
        .send(EngineEvent {
            topic: "weather".into(),
            envelope: EventEnvelope {
                kind: EventKind::WeatherSnapshot as i32,
                payload: WeatherSnapshotEvent {
                    snapshot: Some(snapshot("北京")),
                }
                .encode_to_vec(),
                ..Default::default()
            },
        })
        .unwrap();
    let notification = timeout(Duration::from_secs(2), notifications.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        notification,
        ServiceEvent::Engine(payload) if matches!(*payload, GuiEngineEvent::Weather { .. })
    ));
    assert_eq!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["北京".into()]))
            .await
            .unwrap()
            .len(),
        1
    );
    pump.abort();
    let _ = pump.await;
}

#[tokio::test]
async fn station_updates_send_complete_config_and_prune_only_after_success() {
    let (_temp, service) = service();
    let mut original = config(&["旧站"]);
    original.config_version = 2;
    original.engine = Some(weather_schema::EngineConfig {
        lock_path: "preserved.lock".into(),
        request_timeout_ms: 42,
        ..Default::default()
    });
    let expected = Arc::new(original.clone());
    let mut engine = MockEngine::new(move |request| {
        let config = expected.clone();
        async move {
            if request.kind == RpcKind::GetConfig as i32 {
                reply(weather_schema::GetConfigResponse {
                    config: Some((*config).clone()),
                })
            } else {
                let updated =
                    weather_schema::UpdateConfigRequest::decode(request.payload.as_slice())
                        .unwrap()
                        .config
                        .unwrap();
                assert_eq!(updated.engine, config.engine);
                assert_eq!(updated.config_version, config.config_version);
                reply(weather_schema::UpdateConfigResponse {
                    config: Some(updated),
                })
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    service.configure_cached_stations(&original).await;
    service.cache_weather_if_configured(&snapshot("旧站")).await;
    let updated = service
        .update_stations(config(&["新站"]).stations)
        .await
        .unwrap();
    assert_eq!(updated.stations[0].name, "新站");
    assert_eq!(engine.next().await.kind, RpcKind::GetConfig as i32);
    assert_eq!(engine.next().await.kind, RpcKind::UpdateConfig as i32);
    assert_eq!(
        *service.inner.cached_station_names.lock().await,
        HashSet::from(["新站".into()])
    );
    assert!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["旧站".into(), "新站".into()]))
            .await
            .unwrap()
            .is_empty()
    );
    service.shutdown_owned().await;
}

#[test]
fn bootstrap_and_event_json_keep_existing_casing() {
    let value = serde_json::to_value(BootstrapPayload {
        config: config(&[]),
        status: EngineStatus::default(),
        initial_weather: None,
        cached_weather: vec![],
    })
    .unwrap();
    assert!(value.get("initialWeather").is_some());
    assert!(value.get("cachedWeather").is_some());
    assert!(value.get("initial_weather").is_none());
    let log = serde_json::to_value(GuiEngineEvent::Log {
        level: "warning",
        message: "test".into(),
    })
    .unwrap();
    assert_eq!(log["type"], "log");
    assert_eq!(log["level"], "warning");
}

#[cfg(unix)]
#[tokio::test]
async fn owned_close_keeps_guard_alive_and_sends_token_once_for_all_waiters() {
    use std::os::unix::fs::PermissionsExt as _;
    use weather_renderer_common::{DaemonProbe, DaemonProbeState};
    let (temp, service) = service();
    let script = temp.path().join("mock-daemon");
    let pid_file = temp.path().join("pid");
    let token_file = temp.path().join("token");
    let exit_file = temp.path().join("exit");
    let release_file = temp.path().join("release");
    std::fs::write(&script, format!(r#"#!/bin/sh
if [ "$1" = run ]; then
    echo "$4" > '{token}'
    echo $$ > '{pid}'
    while [ ! -f '{release}' ]; do sleep 0.01; done
    echo exited > '{exit}'
    exit 0
fi
if [ -f '{pid}' ]; then
    printf '{{"state":"running","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":2000,"lock_metadata":{{"version":1,"pid":%s,"instance_id":"mock","owner_token":"%s","started_at_unix_ms":0,"config_path":"mock"}}}}\n' "$(cat '{pid}')" "$(cat '{token}')"
else
    printf '{{"state":"starting","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":2000}}\n'
fi
"#, token=token_file.display(), pid=pid_file.display(), release=release_file.display(), exit=exit_file.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let supervisor = DaemonSupervisor::new(Some(script), None).unwrap();
    let ready = supervisor
        .ensure_ready(DaemonProbe {
            state: DaemonProbeState::NotRunning,
            rpc_endpoint: "unused".into(),
            pub_endpoint: "unused".into(),
            lock_age_ms: None,
            startup_timeout_ms: 2000,
            lock_metadata: None,
            message: None,
        })
        .await
        .unwrap();
    let EngineOwnership::Owned { owner_token, .. } = &ready.ownership else {
        panic!("fake foreground must be owned")
    };
    let expected_token = owner_token.clone();
    let release = Arc::new(tokio::sync::Notify::new());
    let mut engine = MockEngine::new({
        let release = release.clone();
        move |_| {
            let release = release.clone();
            async move {
                release.notified().await;
                reply(Empty {})
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), ready.ownership).await;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    let request = engine.next().await;
    assert_eq!(request.kind, RpcKind::Shutdown as i32);
    assert_eq!(
        ShutdownRequest::decode(request.payload.as_slice())
            .unwrap()
            .owner_token
            .as_deref(),
        Some(expected_token.as_str())
    );
    first.abort();
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    tokio::task::yield_now().await;
    assert!(!second.is_finished());
    let pid = std::fs::read_to_string(pid_file).unwrap();
    assert!(
        std::process::Command::new("/bin/kill")
            .args(["-0", pid.trim()])
            .status()
            .unwrap()
            .success()
    );
    std::fs::write(release_file, "release").unwrap();
    release.notify_one();
    timeout(Duration::from_secs(3), second)
        .await
        .unwrap()
        .unwrap();
    assert!(service.is_closed());
    assert!(
        exit_file.exists(),
        "owned guard must allow graceful process exit"
    );
    assert!(
        engine.requests.try_recv().is_err(),
        "only one token shutdown request"
    );
}

#[tokio::test]
async fn failed_station_update_preserves_allowlist_and_existing_cache() {
    let (_temp, service) = service();
    let original = config(&["旧站"]);
    let engine = MockEngine::new({
        let original = original.clone();
        move |request| {
            let config = original.clone();
            async move {
                if request.kind == RpcKind::GetConfig as i32 {
                    reply(weather_schema::GetConfigResponse {
                        config: Some(config),
                    })
                } else {
                    RpcResponse {
                        status: ResponseStatus::Error as i32,
                        error: Some(weather_schema::EngineError {
                            code: "CONFIG_WRITE_FAILED".into(),
                            message: "disk full".into(),
                        }),
                        ..Default::default()
                    }
                }
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    service.configure_cached_stations(&original).await;
    service.cache_weather_if_configured(&snapshot("旧站")).await;
    let error = service
        .update_stations(config(&["新站"]).stations)
        .await
        .unwrap_err();
    assert!(error.contains("disk full"));
    assert_eq!(
        *service.inner.cached_station_names.lock().await,
        HashSet::from(["旧站".into()])
    );
    assert_eq!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["旧站".into()]))
            .await
            .unwrap()
            .len(),
        1
    );
    service.shutdown_owned().await;
}

#[tokio::test]
async fn resource_service_preserves_mime_and_raw_bytes() {
    let (_temp, service) = service();
    let mut engine = MockEngine::new(|request| async move {
        let request =
            weather_schema::GetResourceRequest::decode(request.payload.as_slice()).unwrap();
        assert_eq!(request.offset, 0);
        assert_eq!(request.max_bytes, 512 * 1024);
        reply(weather_schema::GetResourceResponse {
            resource_id: request.resource_id,
            content_type: "image/webp".into(),
            data: b"webp-data".to_vec(),
            total_size: 9,
            next_offset: 9,
            complete: true,
            transfer_state: weather_schema::ResourceTransferState::Ready as i32,
            ..Default::default()
        })
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    let resource = service.resource("radar".into()).await.unwrap();
    assert_eq!(resource.bytes, b"webp-data");
    assert_eq!(resource.content_type, "image/webp");
    assert_eq!(engine.next().await.kind, RpcKind::GetResource as i32);
    service.shutdown_owned().await;
}

#[tokio::test]
async fn typed_subscriptions_close_and_cannot_be_reopened_after_shutdown() {
    let (_temp, service) = service();
    let mut events = service.subscribe();
    service.shutdown_owned().await;
    assert!(matches!(
        events.recv().await,
        Err(broadcast::error::RecvError::Closed)
    ));
    assert!(matches!(
        service.subscribe().recv().await,
        Err(broadcast::error::RecvError::Closed)
    ));
}

#[tokio::test]
async fn history_keeps_cursor_page_size_and_uuid_derivation() {
    let (_temp, service) = service();
    let mut engine = MockEngine::new(|request| async move {
        let history = GetTemperatureHistoryRequest::decode(request.payload.as_slice()).unwrap();
        assert_eq!(history.unified_uuid, unified_station_uuid("北京"));
        assert_eq!(history.before_date.as_deref(), Some("2026-11-01"));
        assert_eq!(history.page_size, 31);
        reply(GetTemperatureHistoryResponse::default())
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    service
        .temperature_history(
            "北京".into(),
            Some(String::new()),
            Some("2026-11-01".into()),
            31,
        )
        .await
        .unwrap();
    assert_eq!(
        engine.next().await.kind,
        RpcKind::GetTemperatureHistory as i32
    );
    service.shutdown_owned().await;
}

#[tokio::test]
async fn search_uses_24_item_protocol_pages_and_deduplicates_by_uuid_or_location() {
    let (_temp, service) = service();
    let mut engine = MockEngine::new(|request| async move {
        let page = FuzzyMatchStationsRequest::decode(request.payload.as_slice()).unwrap();
        assert_eq!(page.query, "北京");
        assert_eq!(page.page_size, 24);
        assert_eq!(page.province, None);
        let first = StationRef {
            name: "A".into(),
            unified_uuid: "uuid-A".into(),
            ..Default::default()
        };
        let second = StationRef {
            name: "B".into(),
            city: "北京".into(),
            ..Default::default()
        };
        match page.page_offset {
            0 => reply(weather_schema::FuzzyMatchStationsResponse {
                stations: vec![first, second],
                has_more: true,
                next_offset: 24,
                ..Default::default()
            }),
            24 => reply(weather_schema::FuzzyMatchStationsResponse {
                stations: vec![
                    first,
                    second,
                    StationRef {
                        name: "C".into(),
                        ..Default::default()
                    },
                ],
                has_more: false,
                next_offset: 48,
                ..Default::default()
            }),
            _ => panic!("unexpected search cursor"),
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    let stations = service.search_stations("北京".into()).await.unwrap();
    assert_eq!(
        stations
            .iter()
            .map(|station| station.name.as_str())
            .collect::<Vec<_>>(),
        ["A", "B", "C"]
    );
    assert_eq!(engine.next().await.kind, RpcKind::FuzzyMatchStations as i32);
    assert_eq!(engine.next().await.kind, RpcKind::FuzzyMatchStations as i32);
    service.shutdown_owned().await;
}

#[tokio::test]
async fn weather_cannot_be_published_while_the_cache_write_gate_is_held() {
    let (_temp, service) = service();
    service.configure_cached_stations(&config(&["北京"])).await;
    let mut notifications = service.subscribe();
    let held = service.inner.gui_cache_update.lock().await;
    let (started, wait_started) = tokio::sync::oneshot::channel();
    let publishing = tokio::spawn({
        let service = service.clone();
        async move {
            started.send(()).unwrap();
            service
                .publish_engine_event(GuiEngineEvent::Weather {
                    snapshot: Box::new(snapshot("北京")),
                })
                .await;
        }
    });
    wait_started.await.unwrap();
    assert!(
        timeout(Duration::from_millis(30), notifications.recv())
            .await
            .is_err()
    );
    drop(held);
    let notification = timeout(Duration::from_secs(2), notifications.recv())
        .await
        .unwrap()
        .unwrap();
    assert!(
        matches!(notification, ServiceEvent::Engine(payload) if matches!(*payload, GuiEngineEvent::Weather { .. }))
    );
    assert_eq!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["北京".into()]))
            .await
            .unwrap()
            .len(),
        1
    );
    publishing.await.unwrap();
    service.shutdown_owned().await;
}
