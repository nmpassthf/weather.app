//! Minimal production preview. No provider, RPC, database or process ownership here.
#[cfg(target_os = "macos")]
mod native_quit;
mod runtime_bridge;

use gpui_kit::base::Disableable;
use gpui_kit::{component::button::Button, prelude::*, *};
use runtime_bridge::{Bridge, DisplayState, Phase};
use tokio::runtime::Handle;

gpui_kit::actions!(weather_gpui, [Quit]);

// Ship Kit component assets plus the existing application icon; no demo weather/assets.
struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<std::borrow::Cow<'static, [u8]>>> {
        if path == "weather/icon.png" {
            Ok(Some(std::borrow::Cow::Borrowed(include_bytes!(
                "../../gui/src-tauri/icons/128x128.png"
            ))))
        } else {
            gpui_kit::assets::Assets.load(path)
        }
    }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

struct Preview {
    display: DisplayState,
    bridge: Bridge,
    _updates: Task<()>,
}
impl Preview {
    fn new(runtime: Handle, cx: &mut Context<Self>) -> Self {
        let (bridge, mut updates) = Bridge::start(runtime);
        #[cfg(target_os = "macos")]
        native_quit::set_close_signal(bridge.close.clone());
        let task = cx.spawn(async move |weak, cx| {
            while let Some(display) = updates.next().await {
                let closed = display.phase == Phase::Closed;
                if weak
                    .update(cx, |this, cx| {
                        this.display = display;
                        cx.notify();
                    })
                    .is_err()
                {
                    break;
                }
                if closed {
                    cx.update(|cx| {
                        #[cfg(target_os = "macos")]
                        native_quit::cleanup_finished(cx);
                        #[cfg(not(target_os = "macos"))]
                        cx.quit();
                    });
                    break;
                }
            }
        });
        Self {
            display: DisplayState::default(),
            bridge,
            _updates: task,
        }
    }
    fn close(&mut self, cx: &mut Context<Self>) {
        if matches!(self.display.phase, Phase::Closing | Phase::Closed) {
            return;
        }
        self.display.phase = Phase::Closing;
        self.bridge.close.request();
        cx.notify();
    }
}
impl Render for Preview {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let state = &self.display;
        let phase = match state.phase {
            Phase::Loading => "加载真实站点…",
            Phase::Ready => "站点预览",
            Phase::Failed => "连接 / 加载失败",
            Phase::Closing => "正在关闭，请等待会话清理…",
            Phase::Closed => "已关闭",
        };
        let weather = state.weather.as_ref();
        let observed = weather.and_then(|weather| weather.real.as_ref());
        let temperature = observed
            .and_then(|real| real.temperature)
            .map(|temperature| format!("{temperature:.1} °C"))
            .unwrap_or_else(|| "暂无当前温度".into());
        let closing = matches!(state.phase, Phase::Closing | Phase::Closed);
        div()
            .size_full()
            .bg(rgb(0x17212d))
            .text_color(rgb(0xecf1f7))
            .p_8()
            .flex()
            .flex_col()
            .gap_4()
            .child(div().text_xl().child("Weather · GPUI"))
            .child(phase)
            .child(format!(
                "连接：{} · 引擎就绪：{}",
                state.connection, state.ready
            ))
            .child(format!(
                "站点：{}",
                state.station.as_deref().unwrap_or("尚未读取")
            ))
            .child(div().text_3xl().child(temperature))
            .child(
                observed
                    .and_then(|real| real.info.clone())
                    .unwrap_or_default(),
            )
            .child(format!(
                "观测时间：{}",
                observed
                    .and_then(|real| real.publish_time.as_deref())
                    .unwrap_or("—")
            ))
            .child(format!("来源：{}", state.source))
            .child(state.error.clone().unwrap_or_default())
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        Button::new("retry")
                            .label("重试 / 重新读取")
                            .disabled(closing || state.phase == Phase::Loading)
                            .on_click(cx.listener(|this, _, _, _| this.bridge.retry())),
                    )
                    .child(
                        Button::new("close")
                            .label("退出")
                            .disabled(closing)
                            .on_click(cx.listener(|this, _, _, cx| this.close(cx))),
                    ),
            )
    }
}

/// Called once on the OS main thread. The launcher retains the only Tokio Runtime.
/// All normal close paths await core cleanup before requesting platform termination.
pub fn run(runtime: Handle) -> anyhow::Result<()> {
    gpui_kit::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
            #[cfg(target_os = "macos")]
            native_quit::install().expect("install native quit gate before starting service");
            let (_, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(760.), px(560.)),
                        cx,
                    ))),
                    window_min_size: Some(size(px(580.), px(420.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Weather · GPUI".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    let view = cx.new(|cx| Preview::new(runtime, cx));
                    let weak = view.downgrade();
                    window.on_window_should_close(cx, move |_, cx| {
                        let _ = weak.update(cx, |this, cx| this.close(cx));
                        false
                    });
                    view
                },
            )
            .expect("open Weather GPUI window");
            let weak = view.downgrade();
            cx.on_action(move |_: &Quit, cx| {
                let _ = weak.update(cx, |this, cx| this.close(cx));
            });
            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("ctrl-q", Quit, None),
            ]);
            cx.set_menus(vec![
                Menu::new("Weather").items([MenuItem::action("Quit Weather", Quit)]),
            ]);
            // The window/root retains the view; background work never owns this Entity.
            drop(view);
            cx.activate(true);
            eprintln!("weather-gpui: native window opened; real GuiService bootstrap requested");
        });
    Ok(())
}
