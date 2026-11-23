//! Real drive + GuiService + RPC ordering; isolated child environment, no live provider.
use super::*;
use prost::Message;
use std::time::Duration;
use tokio::sync::{Mutex, Notify};
use weather_schema::*;
use zeromq::{PubSocket, RouterSocket, Socket, SocketRecv, SocketSend, ZmqMessage};

#[test]
fn actor_hidden_and_close_during_commit_sequences() {
    let temp = tempfile::tempdir().unwrap();
    let sockets: Vec<_> = (0..2)
        .map(|_| std::net::TcpListener::bind("127.0.0.1:0").unwrap())
        .collect();
    let ports: Vec<_> = sockets
        .iter()
        .map(|s| s.local_addr().unwrap().port())
        .collect();
    drop(sockets);
    let mut child = std::process::Command::new(std::env::current_exe().unwrap());
    for (key, _) in std::env::vars().filter(|(key, _)| key.starts_with("WEATHER_")) {
        child.env_remove(key);
    }
    let output = child
        .args([
            "--exact",
            "runtime_bridge::sequence_tests::actor_sequence_child",
            "--nocapture",
        ])
        .env("WEATHER_P3_SEQUENCE", temp.path())
        .env("WEATHER_GUI_CONFIG", temp.path().join("gui.toml"))
        .env(
            "WEATHER_RPC_ENDPOINT",
            format!("tcp://127.0.0.1:{}", ports[0]),
        )
        .env(
            "WEATHER_PUB_ENDPOINT",
            format!("tcp://127.0.0.1:{}", ports[1]),
        )
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}
fn config(names: &[&str]) -> AppConfig {
    AppConfig {
        config_version: 2,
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
fn reply(payload: impl Message) -> RpcResponse {
    RpcResponse {
        status: ResponseStatus::Ok as i32,
        payload: payload.encode_to_vec(),
        ..Default::default()
    }
}
async fn wait(
    updates: &mut watch::Receiver<DisplayState>,
    condition: impl Fn(&DisplayState) -> bool,
) {
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            if condition(&updates.borrow_and_update()) {
                break;
            }
            updates.changed().await.unwrap();
        }
    })
    .await
    .unwrap_or_else(|_| panic!("actor state: {:?}", updates.borrow()));
}
#[tokio::test]
async fn actor_sequence_child() {
    let Ok(root) = std::env::var("WEATHER_P3_SEQUENCE") else {
        return;
    };
    let mut router = RouterSocket::new();
    router
        .bind(&std::env::var("WEATHER_RPC_ENDPOINT").unwrap())
        .await
        .unwrap();
    let mut publisher = PubSocket::new();
    publisher
        .bind(&std::env::var("WEATHER_PUB_ENDPOINT").unwrap())
        .await
        .unwrap();
    let committed = Arc::new(Mutex::new(config(&["A", "C"])));
    let release = Arc::new(Notify::new());
    let started = Arc::new(Notify::new());
    let reject = Arc::new(AtomicBool::new(false));
    let weather_gate = Arc::new(Mutex::new(None::<String>));
    let weather_started = Arc::new(Notify::new());
    let weather_release = Arc::new(Notify::new());
    let weather_sent = Arc::new(Notify::new());
    let resource_gate = Arc::new(Mutex::new(None::<String>));
    let resource_started = Arc::new(Notify::new());
    let resource_release = Arc::new(Notify::new());
    let resource_sent = Arc::new(Notify::new());
    let server = tokio::spawn({
        let resource_gate = resource_gate.clone();
        let resource_started = resource_started.clone();
        let resource_release = resource_release.clone();
        let resource_sent = resource_sent.clone();
        let committed = committed.clone();
        let release = release.clone();
        let started = started.clone();
        let reject = reject.clone();
        let weather_gate = weather_gate.clone();
        let weather_started = weather_started.clone();
        let weather_release = weather_release.clone();
        let weather_sent = weather_sent.clone();
        async move {
            let mut replies = tokio::task::JoinSet::new();
            loop {
                tokio::select! {
                    message = router.recv() => {
                        let frames = message.unwrap().into_vec();
                        let request = RpcRequest::decode(frames.last().unwrap().as_ref()).unwrap();
                        let committed = committed.clone(); let release = release.clone(); let started = started.clone(); let reject = reject.clone();
                        let weather_gate = weather_gate.clone(); let weather_started = weather_started.clone(); let weather_release = weather_release.clone();
                        let resource_gate = resource_gate.clone(); let resource_started = resource_started.clone(); let resource_release = resource_release.clone();
                        replies.spawn(async move {
                            let mut delayed_resource = false;
                            let mut delayed = false;
                            let mut response = match RpcKind::try_from(request.kind).unwrap() {
                                RpcKind::GetConfig => reply(GetConfigResponse { config: Some(committed.lock().await.clone()) }),
                                RpcKind::GetEngineStatus => reply(EngineStatus { ready: true, ..Default::default() }),
                                RpcKind::UpdateConfig => {
                                    let updated = UpdateConfigRequest::decode(request.payload.as_slice()).unwrap().config.unwrap();
                                    started.notify_one(); release.notified().await;
                                    if reject.load(Ordering::Acquire) { RpcResponse { status: ResponseStatus::Error as i32, ..Default::default() } }
                                    else { *committed.lock().await = updated.clone(); reply(UpdateConfigResponse { config: Some(updated) }) }
                                }
                                RpcKind::GetWeather => {
                                    let query = GetWeatherRequest::decode(request.payload.as_slice()).unwrap();
                                    let name = ["A", "B", "C"].into_iter().find(|name| unified_station_uuid(name) == query.unified_uuid).unwrap();
                                    {
                                        let mut gate = weather_gate.lock().await;
                                        if gate.as_deref() == Some(name) { delayed = true; gate.take(); }
                                    }
                                    if delayed { weather_started.notify_one(); weather_release.notified().await; }
                                    reply(WeatherSnapshot { radar: Some(RadarInfo { image_resource_id: Some(format!("radar-{name}")), ..Default::default() }), station: Some(StationRef { name: name.into(), unified_uuid: query.unified_uuid, ..Default::default() }), real: Some(ObservedWeather { info: Some(if delayed { "late" } else { "fresh" }.into()), ..Default::default() }), ..Default::default() })
                                }
                                RpcKind::GetResource => {
                                    let query = GetResourceRequest::decode(request.payload.as_slice()).unwrap();
                                    {
                                        let mut gate = resource_gate.lock().await;
                                        if gate.as_deref() == Some(&query.resource_id) { delayed_resource = true; gate.take(); }
                                    }
                                    if delayed_resource { resource_started.notify_one(); resource_release.notified().await; }
                                    let data = crate::image_model::tests::animated_webp();
                                    reply(GetResourceResponse { resource_id: query.resource_id, content_type: "image/webp".into(), total_size: data.len() as u64, next_offset: data.len() as u64, data, complete: true, transfer_state: ResourceTransferState::Ready as i32, ..Default::default() })
                                }
                                RpcKind::GetTemperatureHistory => reply(GetTemperatureHistoryResponse::default()),
                                RpcKind::FuzzyMatchStations => reply(FuzzyMatchStationsResponse::default()),
                                kind => panic!("unexpected {kind:?}"),
                            };
                            response.request_id = request.request_id;
                            (ZmqMessage::try_from(vec![frames[0].clone(), response.encode_to_vec().into()]).unwrap(), delayed, delayed_resource)
                        });
                    }
                    response = replies.join_next(), if !replies.is_empty() => {
                        let (response, delayed, delayed_resource) = response.unwrap().unwrap();
                        let sent = router.send(response).await;
                        if delayed { sent.as_ref().unwrap(); weather_sent.notify_one(); }
                        if delayed_resource { sent.unwrap(); resource_sent.notify_one(); }
                    }
                }
            }
        }
    });
    for fail in [false, true] {
        *committed.lock().await = config(&["A", "C"]);
        reject.store(fail, Ordering::Release);
        let path = std::path::Path::new(&root).join(if fail { "fail" } else { "ok" });
        std::fs::create_dir_all(&path).unwrap();
        let service = GuiService::new(
            GuiConfigStore::open(path.join("gui.toml")),
            GuiWeatherCache::new(path.join("gui.db")),
        );
        let (tx, rx) = mpsc::channel(16);
        let (close, closing) = CloseSignal::channel();
        let (states, mut updates) = watch::channel(DisplayState::default());
        let done = close.completed.clone();
        let actor = tokio::spawn(async move {
            drive(service, rx, closing, &states, &done).await.unwrap();
        });
        wait(&mut updates, |s| {
            s.station.as_deref() == Some("A") && s.weather.is_some()
        })
        .await;
        if !fail {
            // Real actor/RPC: A download arrives only after B is displayed.
            *resource_gate.lock().await = Some("radar-A".into());
            tx.send(Command::Image("radar-A".into())).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), resource_started.notified())
                .await
                .unwrap();
            tx.send(Command::Select("C".into())).await.unwrap();
            wait(&mut updates, |s| {
                s.station.as_deref() == Some("C")
                    && s.weather
                        .as_ref()
                        .and_then(|w| w.radar.as_ref())
                        .and_then(|r| r.image_resource_id.as_deref())
                        == Some("radar-C")
            })
            .await;
            tx.send(Command::Image("radar-C".into())).await.unwrap();
            wait(&mut updates, |s| {
                s.image.id.as_deref() == Some("radar-C") && s.image.picture.is_some()
            })
            .await;
            let b = updates
                .borrow()
                .image
                .picture
                .as_ref()
                .unwrap()
                .image
                .clone();
            resource_release.notify_one();
            tokio::time::timeout(Duration::from_secs(5), resource_sent.notified())
                .await
                .unwrap();
            tx.send(Command::Search("image-barrier".into()))
                .await
                .unwrap();
            wait(&mut updates, |s| s.query == "image-barrier" && !s.searching).await;
            assert!(Arc::ptr_eq(
                &b,
                &updates.borrow().image.picture.as_ref().unwrap().image
            ));
            // Decode completion after close is joined, discarded and not cached.
            tx.send(Command::Select("A".into())).await.unwrap();
            wait(&mut updates, |s| {
                s.station.as_deref() == Some("A") && s.phase == Phase::Ready
            })
            .await;
            *resource_gate.lock().await = Some("radar-A".into());
            tx.send(Command::Image("radar-A".into())).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), resource_started.notified())
                .await
                .unwrap();
            tx.send(Command::CloseImage).await.unwrap();
            wait(&mut updates, |s| s.image.id.is_none()).await;
            resource_release.notify_one();
            tokio::time::timeout(Duration::from_secs(5), resource_sent.notified())
                .await
                .unwrap();
            tx.send(Command::Search("closed-download-barrier".into()))
                .await
                .unwrap();
            wait(&mut updates, |s| {
                s.query == "closed-download-barrier" && !s.searching
            })
            .await;
            assert!(updates.borrow().image.picture.is_none());
            let gate = crate::image_model::tests::arm_decode();
            tx.send(Command::Image("radar-A".into())).await.unwrap();
            tokio::time::timeout(Duration::from_secs(5), gate.started.notified())
                .await
                .unwrap();
            tx.send(Command::CloseImage).await.unwrap();
            gate.release();
            wait(&mut updates, |s| s.image.id.is_none()).await;
            tx.send(Command::Search("closed-image-barrier".into()))
                .await
                .unwrap();
            wait(&mut updates, |s| {
                s.query == "closed-image-barrier" && !s.searching
            })
            .await;
            assert!(updates.borrow().image.picture.is_none());
        }
        // P5 production wiring: real GuiService/RPC transfer, decode, close and cache reopen.
        tx.send(Command::Image("radar-A".into())).await.unwrap();
        wait(&mut updates, |s| s.image.picture.is_some()).await;
        let held = updates
            .borrow()
            .image
            .picture
            .as_ref()
            .unwrap()
            .image
            .clone();
        assert_eq!(held.frame_count(), 2);
        let old_generation = updates.borrow().image.generation;
        tx.send(Command::CloseImage).await.unwrap();
        wait(&mut updates, |s| s.image.id.is_none()).await;
        tx.send(Command::Image("radar-A".into())).await.unwrap();
        wait(&mut updates, |s| s.image.picture.is_some()).await;
        assert!(
            updates.borrow().image.generation > old_generation,
            "cached animation gets a fresh element identity"
        );
        assert!(Arc::ptr_eq(
            &held,
            &updates.borrow().image.picture.as_ref().unwrap().image
        ));
        // All hidden -> open/close search -> reload still empty, never resurrect A.
        tx.send(Command::Hidden(HashSet::from(["A".into(), "C".into()])))
            .await
            .unwrap();
        wait(&mut updates, |s| {
            s.station.is_none() && s.phase == Phase::Ready
        })
        .await;
        assert!(
            updates.borrow().image.id.is_none(),
            "selection must invalidate image"
        );
        tx.send(Command::Search("A".into())).await.unwrap();
        tx.send(Command::Search(String::new())).await.unwrap();
        tx.send(Command::RestoreSelection(None)).await.unwrap();
        tx.send(Command::Reload).await.unwrap();
        wait(&mut updates, |s| {
            s.station.is_none() && s.source.contains("没有可见")
        })
        .await;
        // A remains hidden across successful config fallback disabling current C.
        tx.send(Command::Hidden(HashSet::from(["A".into()])))
            .await
            .unwrap();
        tx.send(Command::Reload).await.unwrap();
        wait(&mut updates, |s| {
            s.station.as_deref() == Some("C") && s.weather.is_some()
        })
        .await;
        if !fail {
            // Real RPC reordering: close B preview and finish C before releasing B.
            // Repeat with C -> C: station equality alone cannot guard generations.
            for blocked in ["B", "C"] {
                *weather_gate.lock().await = Some(blocked.into());
                tx.send(Command::Select(blocked.into())).await.unwrap();
                tokio::time::timeout(Duration::from_secs(5), weather_started.notified())
                    .await
                    .unwrap();
                assert_eq!(updates.borrow().phase, Phase::Loading);
                tx.send(Command::Search(String::new())).await.unwrap();
                tx.send(Command::RestoreSelection(Some("C".into())))
                    .await
                    .unwrap();
                wait(&mut updates, |s| {
                    s.phase == Phase::Ready
                        && s.source == "引擎查询"
                        && s.station.as_deref() == Some("C")
                        && s.weather
                            .as_ref()
                            .and_then(|w| w.real.as_ref())
                            .and_then(|w| w.info.as_deref())
                            == Some("fresh")
                })
                .await;
                weather_release.notify_one();
                tokio::time::timeout(Duration::from_secs(5), weather_sent.notified())
                    .await
                    .unwrap();
                // Subsequent RPC response fences receipt of the late weather frame;
                // waiting for actor search completion avoids a pre-delivery assertion.
                let barrier = format!("after-late-{blocked}");
                tx.send(Command::Search(barrier.clone())).await.unwrap();
                wait(&mut updates, |s| s.query == barrier && !s.searching).await;
                let state = updates.borrow();
                assert_eq!(state.station.as_deref(), Some("C"));
                let weather = state.weather.as_ref().unwrap();
                assert_eq!(weather.station.as_ref().unwrap().name, "C");
                assert_eq!(
                    weather.real.as_ref().unwrap().info.as_deref(),
                    Some("fresh")
                );
                assert_eq!(state.phase, Phase::Ready);
            }
        }
        // Preview B, delay remote add; pending close intent B then latest C wins.
        tx.send(Command::Select("B".into())).await.unwrap();
        wait(&mut updates, |s| {
            s.station.as_deref() == Some("B")
                && s.weather
                    .as_ref()
                    .and_then(|w| w.station.as_ref())
                    .is_some_and(|s| s.name == "B")
        })
        .await;
        tx.send(Command::SaveStations(config(&["A", "B", "C"]).stations))
            .await
            .unwrap();
        tokio::time::timeout(Duration::from_secs(5), started.notified())
            .await
            .unwrap();
        tx.send(Command::RestoreSelection(Some("B".into())))
            .await
            .unwrap();
        tx.send(Command::RestoreSelection(Some("C".into())))
            .await
            .unwrap();
        tx.send(Command::Search("barrier".into())).await.unwrap();
        wait(&mut updates, |s| s.query == "barrier" && s.busy).await;
        release.notify_one();
        wait(&mut updates, |s| {
            !s.busy
                && s.phase == Phase::Ready
                && s.source == "引擎查询"
                && s.station.as_deref() == Some("C")
                && s.weather
                    .as_ref()
                    .and_then(|w| w.station.as_ref())
                    .is_some_and(|s| s.name == "C")
        })
        .await;
        assert_eq!(
            updates.borrow().config.as_ref().unwrap().stations.len(),
            if fail { 2 } else { 3 }
        );
        if fail {
            let failure = updates.borrow().mutation_error.clone();
            assert!(
                failure.is_some(),
                "save failure must survive completed C restoration"
            );
            // Bootstrap and its successful weather must not acknowledge a failed save.
            tx.send(Command::Reload).await.unwrap();
            tx.send(Command::Search("reload-barrier".into()))
                .await
                .unwrap();
            wait(&mut updates, |s| {
                s.query == "reload-barrier"
                    && !s.searching
                    && s.phase == Phase::Ready
                    && s.source == "引擎查询"
            })
            .await;
            assert_eq!(updates.borrow().mutation_error, failure);
            tx.send(Command::Retry).await.unwrap();
            tx.send(Command::Search("retry-barrier".into()))
                .await
                .unwrap();
            wait(&mut updates, |s| {
                s.query == "retry-barrier"
                    && !s.searching
                    && s.phase == Phase::Ready
                    && s.source == "引擎查询"
            })
            .await;
            assert!(updates.borrow().mutation_error.is_none());
            assert_eq!(updates.borrow().config.as_ref().unwrap().stations.len(), 2);
        }
        if !fail {
            tx.send(Command::SaveStations(config(&["A"]).stations))
                .await
                .unwrap();
            tokio::time::timeout(Duration::from_secs(5), started.notified())
                .await
                .unwrap();
            release.notify_one();
            wait(&mut updates, |s| {
                !s.busy
                    && s.station.is_none()
                    && s.phase == Phase::Ready
                    && s.config.as_ref().is_some_and(|c| c.stations.len() == 1)
            })
            .await;
        }
        close.request();
        tokio::time::timeout(Duration::from_secs(5), actor)
            .await
            .unwrap()
            .unwrap();
        assert!(close.completed.load(Ordering::Acquire));
    }
    // App close during a real blocking decoder: actualClosed waits for its owner.
    *committed.lock().await = config(&["A"]);
    let path = std::path::Path::new(&root).join("close-decode");
    std::fs::create_dir_all(&path).unwrap();
    let service = GuiService::new(
        GuiConfigStore::open(path.join("gui.toml")),
        GuiWeatherCache::new(path.join("gui.db")),
    );
    let (tx, rx) = mpsc::channel(16);
    let (close, closing) = CloseSignal::channel();
    let (states, mut updates) = watch::channel(DisplayState::default());
    let done = close.completed.clone();
    let actor = tokio::spawn(async move {
        drive(service, rx, closing, &states, &done).await.unwrap();
    });
    wait(&mut updates, |s| {
        s.phase == Phase::Ready && s.weather.is_some()
    })
    .await;
    let gate = crate::image_model::tests::arm_decode();
    tx.send(Command::Image("radar-A".into())).await.unwrap();
    tokio::time::timeout(Duration::from_secs(5), gate.started.notified())
        .await
        .unwrap();
    close.request();
    wait(&mut updates, |s| s.phase == Phase::Closing).await;
    assert!(updates.borrow().image.picture.is_none());
    assert!(!close.completed.load(Ordering::Acquire));
    gate.release();
    tokio::time::timeout(Duration::from_secs(5), actor)
        .await
        .unwrap()
        .unwrap();
    assert!(close.completed.load(Ordering::Acquire));
    assert_eq!(updates.borrow().phase, Phase::Closed);
    assert!(updates.borrow().image.picture.is_none());
    server.abort();
    let _ = server.await;
}
