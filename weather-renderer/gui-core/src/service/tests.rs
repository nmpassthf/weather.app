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
    rpc_endpoint: String,
    pub_endpoint: String,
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
        Fut: Future<Output = RpcResponse> + Send + 'static,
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
            let mut responses = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    message = router.recv() => {
                        let Ok(message) = message else { break; };
                        let frames = message.into_vec();
                        let request = RpcRequest::decode(frames.last().unwrap().as_ref()).unwrap();
                        let _ = tx.send(request.clone());
                        let response = respond(request.clone());
                        responses.spawn(async move {
                            let mut response = response.await;
                            response.request_id = request.request_id;
                            ZmqMessage::try_from(vec![frames[0].clone(), response.encode_to_vec().into()]).unwrap()
                        });
                    }
                    response = responses.join_next(), if !responses.is_empty() => {
                        if let Some(Ok(message)) = response
                            && router.send(message).await.is_err() { break; }
                    }
                }
            }
        });
        Self {
            rpc_endpoint: rpc.to_string(),
            pub_endpoint: publisher_endpoint.to_string(),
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
        owner_identity: None,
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
        owner_identity: None,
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

#[tokio::test]
async fn late_weather_is_rejected_after_selection_change_and_close() {
    for close in [false, true] {
        let (_temp, service) = service();
        service.configure_cached_stations(&config(&["北京"])).await;
        let release = Arc::new(tokio::sync::Notify::new());
        let mut engine = MockEngine::new({
            let release = release.clone();
            move |_| {
                let release = release.clone();
                async move {
                    release.notified().await;
                    reply(snapshot("北京"))
                }
            }
        })
        .await;
        attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
        let request = tokio::spawn({
            let service = service.clone();
            async move { service.weather("北京".into(), None, false).await }
        });
        engine.next().await;
        if close {
            service.shutdown_owned().await;
        } else {
            service.select_station("上海".into()).await.unwrap();
        }
        release.notify_one();
        assert!(
            timeout(Duration::from_secs(2), request)
                .await
                .unwrap()
                .unwrap()
                .is_err()
        );
        assert!(
            service
                .inner
                .gui_weather_cache
                .load_today(HashSet::from(["北京".into()]))
                .await
                .unwrap()
                .is_empty()
        );
        service.shutdown_owned().await;
    }
}

#[tokio::test]
async fn same_station_out_of_order_reply_cannot_replace_newer_weather() {
    let (_temp, service) = service();
    service.configure_cached_stations(&config(&["北京"])).await;
    let release = Arc::new(tokio::sync::Notify::new());
    let mut count = 0;
    let mut engine = MockEngine::new({
        let release = release.clone();
        move |_| {
            count += 1;
            let first = count == 1;
            let release = release.clone();
            async move {
                if first {
                    release.notified().await;
                }
                let mut data = snapshot("北京");
                data.real = Some(weather_schema::ObservedWeather {
                    temperature: Some(if first { 1.0 } else { 2.0 }),
                    ..Default::default()
                });
                reply(data)
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.weather("北京".into(), None, false).await }
    });
    engine.next().await;
    let second = service.weather("北京".into(), None, false).await.unwrap();
    assert_eq!(second.real.unwrap().temperature, Some(2.0));
    release.notify_one();
    assert_eq!(first.await.unwrap().unwrap_err(), "GUI 请求已过期");
    let cached = service
        .inner
        .gui_weather_cache
        .load_today(HashSet::from(["北京".into()]))
        .await
        .unwrap();
    assert_eq!(cached[0].real.as_ref().unwrap().temperature, Some(2.0));
    assert!(
        service.inner.requests.lock().unwrap().is_empty(),
        "request identity registry must not grow forever"
    );
    service.shutdown_owned().await;
}

#[tokio::test]
async fn close_timeout_is_shared_but_closed_means_actual_cleanup_finished() {
    let temp = tempfile::tempdir().unwrap();
    let service = GuiService::with_shutdown_timeout(
        GuiConfigStore::open(temp.path().join("config.toml")),
        GuiWeatherCache::new(temp.path().join("cache.db")),
        Duration::from_millis(40),
    );
    let held = service.inner.gui_cache_update.lock().await;
    let start = std::time::Instant::now();
    let first = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    let second = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    timeout(Duration::from_secs(1), async {
        first.await.unwrap();
        second.await.unwrap();
    })
    .await
    .unwrap();
    assert!(service.shutdown_timed_out());
    assert!(!service.is_closed());
    assert!(service.status().await.is_err());
    println!(
        "close timeout policy=40ms observed={:?}; cleanup remains Closing",
        start.elapsed()
    );
    drop(held);
    let mut closed = service.subscribe_closed();
    timeout(Duration::from_secs(1), async {
        while !*closed.borrow_and_update() {
            closed.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    assert!(service.is_closed());
}

#[tokio::test]
async fn cancelled_cache_waiter_keeps_sqlite_work_owned_and_close_drains_it() {
    let temp = tempfile::tempdir().unwrap();
    let started = Arc::new(tokio::sync::Notify::new());
    let mut cache = GuiWeatherCache::new(temp.path().join("weather-gui.db"));
    cache.store_started = Some(started.clone());
    let service = GuiService::new(GuiConfigStore::open(temp.path().join("config.toml")), cache);
    service.configure_cached_stations(&config(&["北京"])).await;
    // Initialize schema, then hold a real SQLite writer to stop an in-flight store.
    service
        .inner
        .gui_weather_cache
        .load_today(HashSet::from(["北京".into()]))
        .await
        .unwrap();
    let database = rusqlite::Connection::open(temp.path().join("weather-gui.db")).unwrap();
    database.execute_batch("BEGIN IMMEDIATE;").unwrap();
    let publishing = tokio::spawn({
        let service = service.clone();
        async move {
            service
                .publish_engine_event(GuiEngineEvent::Weather {
                    snapshot: Box::new(snapshot("北京")),
                })
                .await;
        }
    });
    // This signal originates inside spawn_blocking, not the async cache gate.
    timeout(Duration::from_secs(1), started.notified())
        .await
        .unwrap();
    publishing.abort();
    let start = std::time::Instant::now();
    let close = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_owned().await }
    });
    tokio::time::sleep(Duration::from_millis(30)).await;
    assert!(
        !close.is_finished(),
        "close must drain SQLite even after pump/caller cancellation"
    );
    database.execute_batch("COMMIT;").unwrap();
    timeout(Duration::from_secs(2), close)
        .await
        .unwrap()
        .unwrap();
    println!(
        "real SQLite blocked write drained on close in {:?}",
        start.elapsed()
    );
    assert!(service.is_closed());
    assert!(service.inner.gui_cache_update.try_lock().is_ok());
    // New session/config pruning runs after the old blocking write has actually drained.
    service
        .inner
        .gui_weather_cache
        .load_today(HashSet::new())
        .await
        .unwrap();
    let count: i64 = database
        .query_row("SELECT count(*) FROM weather_snapshot_cache", [], |row| {
            row.get(0)
        })
        .unwrap();
    assert_eq!(count, 0, "old worker must not resurrect a pruned station");
}

#[tokio::test]
async fn raw_lag_resynchronizes_config_selected_weather_and_status() {
    let (_temp, service) = service();
    let mut engine = MockEngine::new(|request| async move {
        match RpcKind::try_from(request.kind).unwrap() {
            RpcKind::GetConfig => reply(weather_schema::GetConfigResponse {
                config: Some(config(&["北京", "上海"])),
            }),
            RpcKind::GetEngineStatus => reply(EngineStatus {
                ready: true,
                ..Default::default()
            }),
            RpcKind::GetWeather => {
                let request = GetWeatherRequest::decode(request.payload.as_slice()).unwrap();
                assert_eq!(request.unified_uuid, unified_station_uuid("上海"));
                reply(snapshot("上海"))
            }
            kind => panic!("unexpected recovery request: {kind:?}"),
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    service.select_station("上海".into()).await.unwrap();
    let mut notifications = service.subscribe();
    let (sender, receiver) = broadcast::channel(1);
    for _ in 0..4 {
        sender
            .send(EngineEvent {
                topic: "overflow".into(),
                envelope: EventEnvelope::default(),
            })
            .unwrap();
    }
    let epoch = service.inner.session_epoch.load(Ordering::Acquire);
    let pump = spawn_event_pump(Arc::downgrade(&service.inner), receiver);
    let mut got_weather = false;
    let mut got_status = false;
    timeout(Duration::from_secs(2), async {
        loop {
            match notifications.recv().await.unwrap() {
                ServiceEvent::Engine(payload) => match *payload {
                    GuiEngineEvent::Weather { snapshot } => {
                        assert_eq!(snapshot.station.unwrap().name, "上海");
                        got_weather = true;
                    }
                    GuiEngineEvent::Status { status } => {
                        assert!(status.ready);
                        got_status = true;
                    }
                    _ => {}
                },
                ServiceEvent::Connection("connected") if got_weather && got_status => break,
                _ => {}
            }
        }
    })
    .await
    .unwrap();
    assert!(service.inner.session_epoch.load(Ordering::Acquire) > epoch);
    for _ in 0..3 {
        engine.next().await;
    }
    pump.abort();
    service.shutdown_owned().await;
}

// The child fixture exercises resolve_direct_endpoints -> connect_client without mutating
// process-global env in parallel tests or reading/writing the real user's configuration.
#[tokio::test]
async fn production_connect_fixture() {
    let Ok(mode) = std::env::var("WEATHER_P1E_FIXTURE") else {
        return;
    };
    let temp = tempfile::tempdir().unwrap();
    let service = GuiService::with_shutdown_timeout(
        GuiConfigStore::open(temp.path().join("config.toml")),
        GuiWeatherCache::new(temp.path().join("cache.db")),
        Duration::from_millis(50),
    );
    if mode == "concurrent" {
        let mut notifications = service.subscribe();
        let mut calls = tokio::task::JoinSet::new();
        for _ in 0..8 {
            let service = service.clone();
            calls.spawn(async move { service.client().await });
        }
        // Real simultaneous production connect requests must all converge on one session.
        while let Some(result) = calls.join_next().await {
            result.unwrap().unwrap();
        }
        let mut connecting = 0;
        let mut connected = 0;
        while let Ok(event) = notifications.try_recv() {
            match event {
                ServiceEvent::Connection("connecting") => connecting += 1,
                ServiceEvent::Connection("connected") => connected += 1,
                _ => {}
            }
        }
        assert_eq!((connecting, connected), (1, 1));
        let client = service.client().await.unwrap();
        let active = service.inner.session.lock().await;
        assert!(active.is_some());
        assert!(!active.as_ref().unwrap().events.is_finished());
        drop(active);
        assert!(client.status().await.unwrap().ready);
        service.shutdown_owned().await;
        assert!(service.is_closed());
    } else {
        let first = tokio::spawn({
            let service = service.clone();
            async move { service.client().await }
        });
        // connect_client holds the session lock while the socket handshake is stalled.
        while service.inner.session.try_lock().is_ok() {
            tokio::task::yield_now().await;
        }
        first.abort();
        timeout(Duration::from_secs(1), service.shutdown_owned())
            .await
            .unwrap();
        assert!(!service.shutdown_timed_out());
        assert!(service.is_closed());
        assert!(service.client().await.is_err());
        assert!(
            service.inner.session.lock().await.is_none(),
            "cancelled connect must not reopen the session"
        );
    }
}

#[tokio::test]
async fn production_direct_connection_and_cancelled_connect_close_are_isolated() {
    let mut engine = MockEngine::new(|_| async {
        reply(EngineStatus {
            ready: true,
            ..Default::default()
        })
    })
    .await;
    // A second endpoint pair for the actual service connection; MockEngine's existing
    // publisher and ROUTER can accept multiple socket peers.
    let rpc = engine.rpc_endpoint.clone();
    let publisher = engine.pub_endpoint.clone();
    async fn child(mode: &str, rpc: String, publisher: String) -> std::process::Output {
        let mode = mode.to_string();
        tokio::task::spawn_blocking(move || {
            std::process::Command::new(std::env::current_exe().unwrap())
                .args([
                    "--exact",
                    "service::tests::production_connect_fixture",
                    "--nocapture",
                ])
                .env("WEATHER_P1E_FIXTURE", mode)
                .env("WEATHER_RPC_ENDPOINT", rpc)
                .env("WEATHER_PUB_ENDPOINT", publisher)
                .env_remove("WEATHER_HMAC_KEY")
                .env_remove("WEATHER_HMAC_ENV_KEY_NAME")
                .output()
                .unwrap()
        })
        .await
        .unwrap()
    }
    let output = timeout(
        Duration::from_secs(3),
        child("concurrent", rpc, publisher.clone()),
    )
    .await
    .unwrap();
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(engine.next().await.kind, RpcKind::GetEngineStatus as i32);
    assert!(
        engine.requests.try_recv().is_err(),
        "normal close must not send shared shutdown"
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let endpoint = format!("tcp://{}", listener.local_addr().unwrap());
    let output = timeout(
        Duration::from_secs(3),
        child("stalled", endpoint, publisher),
    )
    .await
    .unwrap();
    assert!(
        output.status.success(),
        "{} {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    println!(
        "isolated production connect: concurrent/cancelled setup and Closing rejection verified"
    );
}

#[tokio::test]
async fn restart_invalidates_old_requests_and_replaces_only_the_event_pump() {
    let (_temp, service) = service();
    service.configure_cached_stations(&config(&["北京"])).await;
    let release = Arc::new(tokio::sync::Notify::new());
    let mut engine = MockEngine::new({
        let release = release.clone();
        move |request| {
            let release = release.clone();
            async move {
                match RpcKind::try_from(request.kind).unwrap() {
                    RpcKind::GetWeather => {
                        release.notified().await;
                        reply(snapshot("北京"))
                    }
                    RpcKind::RestartEngine => reply(Empty {}),
                    kind => panic!("unexpected request: {kind:?}"),
                }
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    let old_epoch = service.inner.session_epoch.load(Ordering::Acquire);
    let weather = tokio::spawn({
        let service = service.clone();
        async move { service.weather("北京".into(), None, false).await }
    });
    engine.next().await;
    service.restart_engine().await.unwrap();
    assert!(service.inner.session_epoch.load(Ordering::Acquire) > old_epoch);
    assert!(
        service
            .inner
            .session
            .lock()
            .await
            .as_ref()
            .is_some_and(|s| !s.events.is_finished())
    );
    release.notify_one();
    assert_eq!(weather.await.unwrap().unwrap_err(), "GUI 请求已过期");
    assert!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["北京".into()]))
            .await
            .unwrap()
            .is_empty()
    );
    service.shutdown_owned().await;
}

#[tokio::test]
async fn old_epoch_event_cannot_cross_stop_or_station_prune_commit() {
    let (_temp, service) = service();
    service.configure_cached_stations(&config(&["旧站"])).await;
    let engine = MockEngine::new(|_| async { reply(Empty {}) }).await;
    attach(&service, engine.client.clone(), EngineOwnership::Adopted).await;
    let epoch = service.inner.session_epoch.load(Ordering::Acquire);
    service.stop_engine().await.unwrap();
    service.configure_cached_stations(&config(&["新站"])).await;
    let mut events = service.subscribe();
    service
        .publish_for_epoch(
            GuiEngineEvent::Weather {
                snapshot: Box::new(snapshot("旧站")),
            },
            epoch,
        )
        .await;
    assert!(events.try_recv().is_err());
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

#[cfg(unix)]
#[tokio::test]
async fn owned_shutdown_timeout_keeps_guard_and_reaps_only_owned_child_in_background() {
    use std::os::unix::fs::PermissionsExt as _;
    use weather_renderer_common::{DaemonProbe, DaemonProbeState};
    let temp = tempfile::tempdir().unwrap();
    let script = temp.path().join("daemon");
    let pid_file = temp.path().join("pid");
    let token_file = temp.path().join("token");
    let release_file = temp.path().join("release");
    let exited_file = temp.path().join("exited");
    std::fs::write(&script, format!(r#"#!/bin/sh
if [ "$1" = run ]; then
 echo "$4" > '{token}'; echo $$ > '{pid}'
 while [ ! -f '{release}' ]; do sleep 0.01; done
 echo exited > '{exited}'; exit 0
fi
if [ -f '{pid}' ]; then
 printf '{{"state":"running","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":2000,"lock_metadata":{{"version":1,"pid":%s,"instance_id":"mock","owner_token":"%s","started_at_unix_ms":0,"config_path":"mock"}}}}\n' "$(cat '{pid}')" "$(cat '{token}')"
else
 printf '{{"state":"starting","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":2000}}\n'
fi
"#, token=token_file.display(), pid=pid_file.display(), release=release_file.display(), exited=exited_file.display())).unwrap();
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
    let ready = DaemonSupervisor::new(Some(script), None)
        .unwrap()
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
    let service = GuiService::with_shutdown_timeout(
        GuiConfigStore::open(temp.path().join("config.toml")),
        GuiWeatherCache::new(temp.path().join("cache.db")),
        Duration::from_millis(40),
    );
    let mut engine =
        MockEngine::new(|_| async { std::future::pending::<RpcResponse>().await }).await;
    attach(&service, engine.client.clone(), ready.ownership).await;
    let start = std::time::Instant::now();
    timeout(Duration::from_secs(1), service.shutdown_owned())
        .await
        .unwrap();
    assert!(service.shutdown_timed_out());
    assert!(
        !service.is_closed(),
        "guard's graceful wait must still be owned by cleanup"
    );
    let request = engine.next().await;
    assert!(
        ShutdownRequest::decode(request.payload.as_slice())
            .unwrap()
            .owner_token
            .is_some()
    );
    assert!(!exited_file.exists());
    println!(
        "owned nonreply total GUI wait policy=40ms observed={:?}; background guard retained",
        start.elapsed()
    );
    std::fs::write(release_file, "release").unwrap();
    let mut closed = service.subscribe_closed();
    timeout(Duration::from_secs(2), async {
        while !*closed.borrow_and_update() {
            closed.changed().await.unwrap();
        }
    })
    .await
    .unwrap();
    assert!(exited_file.exists());
    assert!(engine.requests.try_recv().is_err());
    println!(
        "owned timeout actual child exit/drain observed={:?}",
        start.elapsed()
    );
}

#[tokio::test]
async fn recovery_handover_replays_updates_received_during_snapshot_rpc() {
    for raw_lag in [false, true] {
        let (_temp, service) = service();
        service.select_station("上海".into()).await.unwrap();
        let release = Arc::new(tokio::sync::Notify::new());
        let mut engine = MockEngine::new({
            let release = release.clone();
            move |request| {
                let release = release.clone();
                async move {
                    match RpcKind::try_from(request.kind).unwrap() {
                        RpcKind::GetConfig => reply(weather_schema::GetConfigResponse {
                            config: Some(config(&["北京", "上海"])),
                        }),
                        RpcKind::GetEngineStatus => reply(EngineStatus {
                            ready: true,
                            ..Default::default()
                        }),
                        RpcKind::GetWeather => {
                            // Authoritative snapshot A is fixed, then update B arrives before reply.
                            let mut a = snapshot("上海");
                            a.real = Some(weather_schema::ObservedWeather {
                                temperature: Some(1.0),
                                ..Default::default()
                            });
                            release.notified().await;
                            reply(a)
                        }
                        kind => panic!("unexpected {kind:?}"),
                    }
                }
            }
        })
        .await;
        attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
        let mut notifications = service.subscribe();
        let recovery = if raw_lag {
            let (sender, receiver) = broadcast::channel(1);
            for _ in 0..4 {
                sender
                    .send(EngineEvent {
                        topic: "lag".into(),
                        envelope: EventEnvelope::default(),
                    })
                    .unwrap();
            }
            // Install the lagged pump in the production ownership slot, not an extra pump.
            let mut session = service.inner.session.lock().await;
            let active = session.as_mut().unwrap();
            active.events.abort();
            let _ = (&mut active.events).await;
            active.events = spawn_event_pump(Arc::downgrade(&service.inner), receiver);
            drop(session);
            None
        } else {
            Some(tokio::spawn({
                let service = service.clone();
                async move { service.resynchronize().await }
            }))
        };
        loop {
            if engine.next().await.kind == RpcKind::GetWeather as i32 {
                break;
            }
        }
        let mut b = snapshot("上海");
        b.real = Some(weather_schema::ObservedWeather {
            temperature: Some(2.0),
            ..Default::default()
        });
        let payload = EventEnvelope {
            kind: EventKind::WeatherSnapshot as i32,
            payload: WeatherSnapshotEvent { snapshot: Some(b) }.encode_to_vec(),
            ..Default::default()
        };
        // Tap the actual EngineClient PUB stream. Retry publication until SUB handshake is
        // established; receiving B proves it was queued before releasing snapshot A.
        let mut tap = engine.client.subscribe_events();
        timeout(Duration::from_secs(2), async {
            loop {
                engine
                    ._publisher
                    .send(
                        ZmqMessage::try_from(vec![
                            prost::bytes::Bytes::from_static(b"weather"),
                            prost::bytes::Bytes::from(payload.encode_to_vec()),
                        ])
                        .unwrap(),
                    )
                    .await
                    .unwrap();
                if timeout(Duration::from_millis(10), tap.recv()).await.is_ok() {
                    break;
                }
            }
        })
        .await
        .unwrap();
        release.notify_one();
        if let Some(recovery) = recovery {
            recovery.await.unwrap().unwrap();
        }
        let mut values = Vec::new();
        timeout(Duration::from_secs(2), async {
            loop {
                if let ServiceEvent::Engine(payload) = notifications.recv().await.unwrap()
                    && let GuiEngineEvent::Weather { snapshot } = *payload
                {
                    let value = snapshot.real.unwrap().temperature.unwrap();
                    values.push(value);
                    if value == 2.0 {
                        break;
                    }
                }
            }
        })
        .await
        .unwrap();
        assert_eq!(
            values.first(),
            Some(&1.0),
            "snapshot before buffered updates (raw={raw_lag})"
        );
        let cached = service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["上海".into()]))
            .await
            .unwrap();
        assert_eq!(cached[0].real.as_ref().unwrap().temperature, Some(2.0));
        service.shutdown_and_wait_closed().await;
    }
}

#[tokio::test]
async fn selection_change_never_cancels_successful_remote_config_commit() {
    for select_before_response in [true, false] {
        let (_temp, service) = service();
        service.configure_cached_stations(&config(&["旧站"])).await;
        service.cache_weather_if_configured(&snapshot("旧站")).await;
        let release = Arc::new(tokio::sync::Notify::new());
        let mut engine = MockEngine::new({
            let release = release.clone();
            move |request| {
                let release = release.clone();
                async move {
                    match RpcKind::try_from(request.kind).unwrap() {
                        RpcKind::GetConfig => reply(weather_schema::GetConfigResponse {
                            config: Some(config(&["旧站"])),
                        }),
                        RpcKind::UpdateConfig => {
                            let updated = weather_schema::UpdateConfigRequest::decode(
                                request.payload.as_slice(),
                            )
                            .unwrap()
                            .config
                            .unwrap();
                            release.notified().await;
                            reply(weather_schema::UpdateConfigResponse {
                                config: Some(updated),
                            })
                        }
                        kind => panic!("unexpected {kind:?}"),
                    }
                }
            }
        })
        .await;
        attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
        let update = tokio::spawn({
            let service = service.clone();
            async move { service.update_stations(config(&["新站"]).stations).await }
        });
        loop {
            if engine.next().await.kind == RpcKind::UpdateConfig as i32 {
                break;
            }
        }
        if select_before_response {
            service.select_station("新站".into()).await.unwrap();
        }
        release.notify_one();
        let updated = update.await.unwrap().unwrap();
        if !select_before_response {
            service.select_station("新站".into()).await.unwrap();
        }
        assert_eq!(updated.stations[0].name, "新站");
        assert_eq!(
            *service.inner.cached_station_names.lock().await,
            HashSet::from(["新站".into()])
        );
        let cached = service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["旧站".into(), "新站".into()]))
            .await
            .unwrap();
        assert!(
            cached.is_empty(),
            "old remote-deleted station must be pruned"
        );
        service.shutdown_and_wait_closed().await;
    }
}

#[cfg(unix)]
#[tokio::test]
async fn production_lifecycle_process_fixture() {
    let Ok(mode) = std::env::var("WEATHER_P1E_LIFECYCLE") else {
        return;
    };
    let path = PathBuf::from(std::env::var_os("WEATHER_P1E_DIR").unwrap());
    if mode == "sqlite" {
        let started = Arc::new(tokio::sync::Notify::new());
        let mut cache = GuiWeatherCache::new(path.join("cache.db"));
        cache.store_started = Some(started.clone());
        let service = GuiService::with_shutdown_timeout(
            GuiConfigStore::open(path.join("gui.toml")),
            cache,
            Duration::from_millis(40),
        );
        service.configure_cached_stations(&config(&["北京"])).await;
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["北京".into()]))
            .await
            .unwrap();
        let db = rusqlite::Connection::open(path.join("cache.db")).unwrap();
        db.execute_batch("BEGIN IMMEDIATE").unwrap();
        let publishing = tokio::spawn({
            let service = service.clone();
            async move {
                service
                    .publish_engine_event(GuiEngineEvent::Weather {
                        snapshot: Box::new(snapshot("北京")),
                    })
                    .await;
            }
        });
        started.notified().await;
        publishing.abort();
        let exit = tokio::spawn({
            let service = service.clone();
            async move { service.shutdown_and_wait_closed().await }
        });
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert!(service.shutdown_timed_out());
        assert!(
            !exit.is_finished(),
            "process exit gate cannot accept diagnostic timeout"
        );
        assert!(!service.is_closed());
        db.execute_batch("COMMIT").unwrap();
        exit.await.unwrap();
        assert!(service.is_closed());
        std::fs::write(path.join("closed"), "SQLite drained before exit").unwrap();
        std::process::exit(0);
    }
    let engine = MockEngine::new(|_| async { std::future::pending::<RpcResponse>().await }).await;
    std::fs::write(path.join("rpc"), &engine.rpc_endpoint).unwrap();
    std::fs::write(path.join("pub"), &engine.pub_endpoint).unwrap();
    let service = GuiService::with_shutdown_timeout(
        GuiConfigStore::open(path.join("gui.toml")),
        GuiWeatherCache::new(path.join("cache.db")),
        Duration::from_secs(2),
    );
    let connecting = tokio::spawn({
        let service = service.clone();
        async move { service.client().await }
    });
    let marker = if mode == "probe" { "probe-pid" } else { "pid" };
    timeout(Duration::from_secs(2), async {
        while !path.join(marker).exists() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    if mode == "owned" {
        connecting.await.unwrap().unwrap();
    }
    // This is the same actual-Closed gate used by all Tauri exit routes. Exit immediately
    // after it returns, so detached-runtime cleanup cannot rescue this test afterward.
    service.shutdown_and_wait_closed().await;
    assert!(service.is_closed());
    std::fs::write(path.join("closed"), "actual closed").unwrap();
    std::process::exit(0);
}

#[cfg(unix)]
#[tokio::test]
async fn process_exit_waits_for_owned_reap_and_cancels_probe_or_readiness() {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in ["probe", "readiness", "owned", "sqlite"] {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("daemon");
        std::fs::write(&script, r#"#!/bin/sh
D="$WEATHER_P1E_DIR"
if [ "$1" = run ]; then
 echo "$4" > "$D/token"; echo $$ > "$D/pid"
 while :; do sleep 0.01; done
fi
if [ "$WEATHER_P1E_LIFECYCLE" = probe ]; then
 echo $$ > "$D/probe-pid"; exec sleep 30
fi
if [ ! -f "$D/pid" ]; then
 printf '{"state":"not_running","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":5000}\n'
elif [ "$WEATHER_P1E_LIFECYCLE" = readiness ]; then
 printf '{"state":"starting","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":5000}\n'
else
 printf '{"state":"running","rpc_endpoint":"%s","pub_endpoint":"%s","startup_timeout_ms":5000,"lock_metadata":{"version":1,"pid":%s,"instance_id":"mock","owner_token":"%s","started_at_unix_ms":0,"config_path":"mock"}}\n' "$(cat "$D/rpc")" "$(cat "$D/pub")" "$(cat "$D/pid")" "$(cat "$D/token")"
fi
"#).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let directory = temp.path().to_path_buf();
        let start = std::time::Instant::now();
        let output = timeout(
            Duration::from_secs(12),
            tokio::task::spawn_blocking(move || {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "service::tests::production_lifecycle_process_fixture",
                        "--nocapture",
                    ])
                    .env("WEATHER_P1E_LIFECYCLE", mode)
                    .env("WEATHER_P1E_DIR", directory)
                    .env("WEATHER_DAEMON_EXE", script)
                    .env_remove("WEATHER_RPC_ENDPOINT")
                    .env_remove("WEATHER_PUB_ENDPOINT")
                    .env_remove("WEATHER_HMAC_KEY")
                    .env_remove("WEATHER_HMAC_ENV_KEY_NAME")
                    .env_remove("WEATHER_CONFIG")
                    .output()
                    .unwrap()
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "mode={mode} stdout={} stderr={}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        assert!(temp.path().join("closed").exists());
        if mode == "sqlite" {
            println!(
                "isolated process exit mode=sqlite: actual blocking write drained across diagnostic deadline; elapsed={:?}",
                start.elapsed()
            );
            continue;
        }
        let marker = if mode == "probe" { "probe-pid" } else { "pid" };
        let pid = std::fs::read_to_string(temp.path().join(marker)).unwrap();
        assert!(
            !std::process::Command::new("/bin/kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success(),
            "child {pid} survived parent process exit ({mode})"
        );
        println!(
            "isolated process exit mode={mode}: actual Closed then process::exit, child gone; elapsed={:?}",
            start.elapsed()
        );
    }
}

#[tokio::test]
async fn compatibility_selection_ack_rejects_delayed_event_order() {
    let (_temp, service) = service();
    service
        .select_station_request("上海".into(), 2)
        .await
        .unwrap();
    assert!(
        service
            .select_station_request("北京".into(), 1)
            .await
            .is_err()
    );
    assert_eq!(
        service.inner.selected_station.lock().unwrap().as_deref(),
        Some("上海")
    );
    service.shutdown_and_wait_closed().await;
}

// Isolated child: all endpoint discovery and socket replacement go through production GuiService.
#[cfg(unix)]
#[tokio::test]
async fn production_reconnect_process_fixture() {
    let Ok(directory) = std::env::var("WEATHER_RECONNECT_DIR") else {
        return;
    };
    let path = PathBuf::from(directory);
    let mode = std::env::var("WEATHER_RECONNECT_MODE").unwrap();
    let release = Arc::new(tokio::sync::Notify::new());
    let mut a = MockEngine::new({
        let release = release.clone();
        let path = path.clone();
        move |request| {
            let release = release.clone();
            let path = path.clone();
            async move {
                match RpcKind::try_from(request.kind).unwrap() {
                    RpcKind::GetWeather => {
                        release.notified().await;
                        reply(snapshot("A"))
                    }
                    RpcKind::GetConfig => reply(weather_schema::GetConfigResponse {
                        config: Some(config(&["A"])),
                    }),
                    RpcKind::GetEngineStatus => reply(EngineStatus {
                        ready: true,
                        ..Default::default()
                    }),
                    RpcKind::Shutdown => {
                        let shutdown = ShutdownRequest::decode(request.payload.as_slice()).unwrap();
                        assert_eq!(
                            shutdown.owner_token.unwrap(),
                            std::fs::read_to_string(path.join("token")).unwrap().trim()
                        );
                        std::fs::write(path.join("exit"), "old owned cleaned").unwrap();
                        if std::env::var("WEATHER_RECONNECT_MODE").unwrap() == "expired-drain" {
                            // The real RPC never replies; close_session must exhaust its budget
                            // and still reap the actual foreground before connecting B.
                            return std::future::pending::<RpcResponse>().await;
                        }
                        reply(Empty {})
                    }
                    kind => panic!("unexpected A request: {kind:?}"),
                }
            }
        }
    })
    .await;
    let mut b = MockEngine::new({
        let path = path.clone();
        move |request| {
            let path = path.clone();
            async move {
                match RpcKind::try_from(request.kind).unwrap() {
                    RpcKind::GetWeather => reply(snapshot("B")),
                    RpcKind::GetConfig => reply(weather_schema::GetConfigResponse {
                        config: Some(config(&["B"])),
                    }),
                    RpcKind::GetEngineStatus => reply(EngineStatus {
                        ready: true,
                        ..Default::default()
                    }),
                    RpcKind::Shutdown => {
                        let shutdown = ShutdownRequest::decode(request.payload.as_slice()).unwrap();
                        assert_eq!(
                            shutdown.owner_token.unwrap(),
                            std::fs::read_to_string(path.join("token")).unwrap().trim()
                        );
                        std::fs::write(path.join("exit"), "graceful").unwrap();
                        reply(Empty {})
                    }
                    kind => panic!("unexpected B request: {kind:?}"),
                }
            }
        }
    })
    .await;
    let endpoints = |engine: &MockEngine| {
        std::fs::write(path.join("rpc"), &engine.rpc_endpoint).unwrap();
        std::fs::write(path.join("pub"), &engine.pub_endpoint).unwrap();
    };
    endpoints(&a);
    let budget = if mode == "expired-drain" {
        Duration::from_millis(750)
    } else {
        Duration::from_secs(2)
    };
    let service = GuiService::with_shutdown_timeout(
        GuiConfigStore::open(path.join("gui.toml")),
        GuiWeatherCache::new(path.join("cache.db")),
        budget,
    );
    assert_eq!(
        service.bootstrap().await.unwrap().config.stations[0].name,
        "A"
    );
    let old_epoch = service.inner.session_epoch.load(Ordering::Acquire);
    let old_pump = service
        .inner
        .session
        .lock()
        .await
        .as_ref()
        .unwrap()
        .events
        .abort_handle();
    let old = tokio::spawn({
        let service = service.clone();
        async move { service.weather("A".into(), None, false).await }
    });
    while a.next().await.kind != RpcKind::GetWeather as i32 {}
    endpoints(&b);
    if mode == "unrelated" || mode == "expired-drain" {
        std::fs::write(path.join("reported-token"), "foreign-owner").unwrap();
    }
    std::fs::write(path.join("hold"), "hold discovery").unwrap();
    let reconnect = tokio::spawn({
        let service = service.clone();
        async move { service.reconnect().await }
    });
    timeout(Duration::from_secs(2), async {
        while !path.join("probe-pid").exists() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    assert!(service.inner.session_epoch.load(Ordering::Acquire) > old_epoch);
    release.notify_one();
    assert_eq!(old.await.unwrap().unwrap_err(), "GUI 请求已过期");
    assert!(
        service
            .inner
            .gui_weather_cache
            .load_today(HashSet::from(["A".into()]))
            .await
            .unwrap()
            .is_empty()
    );
    let handover_started = tokio::time::Instant::now();
    std::fs::remove_file(path.join("hold")).unwrap();
    reconnect.await.unwrap().unwrap();
    if mode == "expired-drain" {
        assert!(
            handover_started.elapsed() >= budget,
            "old RPC drain must exhaust the original connection budget"
        );
        let pid = std::fs::read_to_string(path.join("pid")).unwrap();
        assert!(
            !std::process::Command::new("/bin/kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success(),
            "old Owned must be reaped before B succeeds"
        );
    }
    assert!(
        old_pump.is_finished(),
        "old subscription must be joined before publishing B"
    );
    assert!(
        !service
            .inner
            .session
            .lock()
            .await
            .as_ref()
            .unwrap()
            .events
            .is_finished()
    );
    assert_eq!(
        service.bootstrap().await.unwrap().config.stations[0].name,
        "B"
    );
    assert_eq!(
        service
            .weather("B".into(), None, false)
            .await
            .unwrap()
            .station
            .unwrap()
            .name,
        "B"
    );
    let owned = mode == "owned";
    assert_eq!(
        matches!(
            &service
                .inner
                .session
                .lock()
                .await
                .as_ref()
                .unwrap()
                .ownership,
            EngineOwnership::Owned { .. }
        ),
        owned
    );
    let mut notifications = service.subscribe();
    let old_event = EventEnvelope {
        kind: EventKind::WeatherSnapshot as i32,
        payload: WeatherSnapshotEvent {
            snapshot: Some(snapshot("A")),
        }
        .encode_to_vec(),
        ..Default::default()
    };
    // Old publisher remains live: only B may populate the current cache / event subscription.
    a._publisher
        .send(
            ZmqMessage::try_from(vec![
                prost::bytes::Bytes::from_static(b"weather"),
                old_event.encode_to_vec().into(),
            ])
            .unwrap(),
        )
        .await
        .unwrap();
    let new_event = EventEnvelope {
        kind: EventKind::WeatherSnapshot as i32,
        payload: WeatherSnapshotEvent {
            snapshot: Some(snapshot("B")),
        }
        .encode_to_vec(),
        ..Default::default()
    };
    timeout(Duration::from_secs(2), async {
        loop {
            b._publisher.send(ZmqMessage::try_from(vec![prost::bytes::Bytes::from_static(b"weather"), new_event.encode_to_vec().into()]).unwrap()).await.unwrap();
            tokio::select! {
                event = notifications.recv() => if let ServiceEvent::Engine(payload) = event.unwrap()
                    && let GuiEngineEvent::Weather { snapshot } = *payload { assert_eq!(snapshot.station.unwrap().name, "B"); break; },
                _ = tokio::time::sleep(Duration::from_millis(10)) => {}
            }
        }
    }).await.unwrap();
    std::fs::remove_file(path.join("probe-pid")).unwrap();
    std::fs::write(path.join("hold"), "cancel this probe").unwrap();
    let reconnect = tokio::spawn({
        let service = service.clone();
        async move { service.reconnect().await }
    });
    timeout(Duration::from_secs(2), async {
        while !path.join("probe-pid").exists() {
            tokio::task::yield_now().await;
        }
    })
    .await
    .unwrap();
    service.shutdown_and_wait_closed().await;
    assert!(reconnect.await.unwrap().is_err());
    assert!(service.is_closed());
    assert!(service.reconnect().await.is_err());
    assert!(service.inner.session.lock().await.is_none());
    let probe_pid = std::fs::read_to_string(path.join("probe-pid")).unwrap();
    // Tokio reaps kill_on_drop probe children asynchronously; do not race the reaper.
    timeout(Duration::from_secs(2), async {
        while std::process::Command::new("/bin/kill")
            .args(["-0", probe_pid.trim()])
            .stderr(std::process::Stdio::null())
            .status()
            .unwrap()
            .success()
        {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .unwrap();
    let a_shutdowns = std::iter::from_fn(|| a.requests.try_recv().ok())
        .filter(|r| r.kind == RpcKind::Shutdown as i32)
        .count();
    assert_eq!(
        a_shutdowns,
        usize::from(mode == "unrelated" || mode == "expired-drain")
    );
    if mode != "adopted" {
        let pid = std::fs::read_to_string(path.join("pid")).unwrap();
        assert!(
            !std::process::Command::new("/bin/kill")
                .args(["-0", pid.trim()])
                .stderr(std::process::Stdio::null())
                .status()
                .unwrap()
                .success()
        );
        assert!(path.join("exit").exists());
    }
    if !owned {
        assert!(
            std::iter::from_fn(|| b.requests.try_recv().ok())
                .all(|r| r.kind != RpcKind::Shutdown as i32)
        );
    }
    println!(
        "production A→B reconnect ({mode}): stale RPC rejected, B RPC/PUB active, Closing cancels probe, guard drained"
    );
}

#[cfg(unix)]
#[tokio::test]
async fn production_reconnect_rediscovery_and_close_are_process_isolated() {
    use std::os::unix::fs::PermissionsExt as _;
    for mode in ["adopted", "owned", "unrelated", "expired-drain"] {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("daemon");
        std::fs::write(&script, r#"#!/bin/sh
D="$WEATHER_RECONNECT_DIR"
if [ "$1" = run ]; then
 echo "$4" > "$D/token"; echo $$ > "$D/pid"
 while [ ! -f "$D/exit" ]; do sleep 0.01; done
 exit 0
fi
if [ -f "$D/hold" ]; then
 echo $$ > "$D/probe-pid"
 while [ -f "$D/hold" ]; do sleep 0.01; done
fi
if [ "$WEATHER_RECONNECT_MODE" != adopted ] && [ ! -f "$D/pid" ]; then
 printf '{"state":"not_running","rpc_endpoint":"unused","pub_endpoint":"unused","startup_timeout_ms":2000}\n'
else
 printf '{"state":"running","rpc_endpoint":"%s","pub_endpoint":"%s","startup_timeout_ms":2000,"lock_metadata":{"version":1,"pid":%s,"instance_id":"fixture","owner_token":"%s","started_at_unix_ms":0,"config_path":"fixture"}}\n' "$(cat "$D/rpc")" "$(cat "$D/pub")" "$(cat "$D/pid" 2>/dev/null || echo 1)" "$(cat "$D/reported-token" 2>/dev/null || cat "$D/token" 2>/dev/null || echo adopted)"
fi
"#).unwrap();
        std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o700)).unwrap();
        let directory = temp.path().to_path_buf();
        let output = timeout(
            Duration::from_secs(12),
            tokio::task::spawn_blocking(move || {
                std::process::Command::new(std::env::current_exe().unwrap())
                    .args([
                        "--exact",
                        "service::tests::production_reconnect_process_fixture",
                        "--nocapture",
                    ])
                    .env("WEATHER_RECONNECT_DIR", directory)
                    .env("WEATHER_RECONNECT_MODE", mode)
                    .env("WEATHER_DAEMON_EXE", script)
                    .env_remove("WEATHER_RPC_ENDPOINT")
                    .env_remove("WEATHER_PUB_ENDPOINT")
                    .env_remove("WEATHER_HMAC_KEY")
                    .env_remove("WEATHER_HMAC_ENV_KEY_NAME")
                    .env_remove("WEATHER_CONFIG")
                    .output()
                    .unwrap()
            }),
        )
        .await
        .unwrap()
        .unwrap();
        assert!(
            output.status.success(),
            "{mode}: {} {}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        );
        println!("{}", String::from_utf8_lossy(&output.stdout));
    }
}

#[tokio::test]
async fn reconnect_waits_for_successful_remote_mutation_reconciliation() {
    let (_temp, service) = service();
    let committed = Arc::new(tokio::sync::Notify::new());
    let mut engine = MockEngine::new({
        let committed = committed.clone();
        move |request| {
            let committed = committed.clone();
            async move {
                match RpcKind::try_from(request.kind).unwrap() {
                    RpcKind::GetConfig => reply(weather_schema::GetConfigResponse {
                        config: Some(config(&["A"])),
                    }),
                    RpcKind::UpdateConfig => {
                        committed.notify_one();
                        reply(weather_schema::UpdateConfigResponse {
                            config: Some(config(&["B"])),
                        })
                    }
                    kind => panic!("unexpected mutation request: {kind:?}"),
                }
            }
        }
    })
    .await;
    attach(&service, engine.client.clone(), EngineOwnership::Direct).await;
    let mutation = tokio::spawn({
        let service = service.clone();
        async move { service.update_stations(config(&["B"]).stations).await }
    });
    assert_eq!(engine.next().await.kind, RpcKind::GetConfig as i32);
    let gate = service.inner.gui_cache_update.lock().await;
    committed.notified().await;
    let epoch = service.inner.session_epoch.load(Ordering::Acquire);
    let reconnect = tokio::spawn({
        let service = service.clone();
        async move { service.reconnect().await }
    });
    tokio::task::yield_now().await;
    assert_eq!(service.inner.session_epoch.load(Ordering::Acquire), epoch);
    assert!(!reconnect.is_finished());
    // Hold the transport handover until the real RPC reply has completed reconciliation.
    // This avoids conflating remote reply delivery with a server-side send notification.
    let session = service.inner.session.lock().await;
    drop(gate);
    assert_eq!(mutation.await.unwrap().unwrap().stations[0].name, "B");
    let close = tokio::spawn({
        let service = service.clone();
        async move { service.shutdown_and_wait_closed().await }
    });
    while !service.inner.closing.load(Ordering::Acquire) {
        tokio::task::yield_now().await;
    }
    drop(session);
    assert!(reconnect.await.unwrap().is_err());
    close.await.unwrap();
    assert!(service.is_closed());
}
