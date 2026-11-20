use gpui_kit::{prelude::*, *};
use std::time::Duration;
use weather_gpui_p0::{Assets, Probe, trace};

fn main() {
    // Retain a real reference to the legacy adapter when testing coexistence.
    // The experiment never calls it: doing so would access user configuration.
    #[cfg(feature = "legacy-tauri")]
    {
        std::hint::black_box(weather_app_lib::run as fn());
        trace("legacy-linked", true);
    }

    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let (tx, rx) = tokio::sync::oneshot::channel();
    runtime.spawn(async move {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let _ = tx.send("Tokio timer → oneshot → GPUI 主线程回复".to_string());
    });
    let auto_quit_ms = std::env::var("WEATHER_P0_QUIT_AFTER_MS")
        .ok()
        .map(|v| v.parse::<u64>().expect("milliseconds"));
    trace("process-start", "GPUI Kit 0.10.0 / synthetic corpus");
    let mut runtime = Some(runtime);
    gpui_kit::application().with_assets(Assets).run(move |cx| {
        gpui_kit::init(cx);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
        // AppKit terminates the process; code after run() is not a cleanup path.
        // Kit/GPUI gives this hook only 200ms. A real service needs a Closing
        // phase before cx.quit(); the P0 timer task has no business cleanup.
        cx.on_app_quit(move |cx| {
            let runtime = runtime.take();
            cx.background_executor().spawn(async move {
                trace(
                    "runtime-shutdown-begin",
                    "100ms timeout within GPUI 200ms quit hook",
                );
                if let Some(runtime) = runtime {
                    runtime.shutdown_timeout(Duration::from_millis(100));
                }
                trace(
                    "runtime-shutdown-end",
                    "P0 timer task only; no engine cleanup",
                );
            })
        })
        .detach();
        let (_, view) = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                    None,
                    size(px(1180.), px(760.)),
                    cx,
                ))),
                window_min_size: Some(size(px(920.), px(620.))),
                titlebar: Some(TitlebarOptions {
                    title: Some("Weather GPUI P0 — synthetic data".into()),
                    ..Default::default()
                }),
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Probe::new(window, cx)),
        )
        .expect("open P0 window");
        view.update(cx, |_, cx| {
            cx.spawn(async move |weak, cx| {
                if let Ok(reply) = rx.await {
                    let _ = weak.update(cx, |this, cx| {
                        trace("runtime-reply", &reply);
                        this.runtime_reply = reply;
                        cx.notify();
                    });
                }
            })
            .detach();
        });
        cx.on_window_closed(|cx, _| {
            trace("window-closed", "normal");
            cx.quit();
        })
        .detach();
        if let Some(ms) = auto_quit_ms {
            cx.spawn(async move |cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(ms))
                    .await;
                trace("quit-request", "automatic P0 smoke timeout");
                cx.update(|cx| cx.quit());
            })
            .detach();
        }
        cx.activate(true);
        trace(
            "window-opened",
            "native window created, not proof of IME or frame presentation",
        );
    });
    trace("event-loop-returned", "not expected on AppKit termination");
}
