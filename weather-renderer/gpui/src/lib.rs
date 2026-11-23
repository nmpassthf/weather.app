//! Minimal production preview. No provider, RPC, database or process ownership here.
mod chart_model;
mod chart_view;
mod diagnostics;
#[cfg(feature = "gui-fixtures")]
mod fixtures;
mod image_model;
mod image_view;
#[cfg(target_os = "macos")]
mod native_motion;
#[cfg(target_os = "macos")]
mod native_quit;
mod runtime_bridge;
mod settings_view;
mod station_views;
mod weather_view;

use gpui_kit::base::Disableable;
use gpui_kit::component::text::{TextView, TextViewState};
use gpui_kit::component::{
    ActiveTheme, Theme, ThemeMode, WindowExt,
    input::{Input, InputEvent, InputState},
};
use gpui_kit::{component::button::Button, prelude::*, *};
use runtime_bridge::{Bridge, Command, DisplayState, Phase};
use std::collections::HashSet;
use tokio::runtime::Handle;
use weather_gui_core::ThemePreference;
use weather_schema::StationConfig;

/// Fixture data is compiled only into explicitly opted-in verification builds.
#[derive(Clone, Default)]
pub enum RunMode {
    #[default]
    Production,
    #[cfg(feature = "gui-fixtures")]
    Fixture(fixtures::Scenario),
}
impl RunMode {
    #[cfg(feature = "gui-fixtures")]
    pub fn fixture(name: &str) -> anyhow::Result<Self> {
        Ok(Self::Fixture(fixtures::Scenario::load(name)?))
    }
    fn title(&self) -> &'static str {
        match self {
            Self::Production => "Weather · GPUI",
            #[cfg(feature = "gui-fixtures")]
            Self::Fixture(_) => "Weather · FIXTURE · 合成验证数据，非真实天气",
        }
    }
}

gpui_kit::actions!(weather_gpui, [Quit]);

// Opt-in local diagnostics: correlate real bridge delivery with actual render.
// Never changes scheduling, visibility, weather data or native permissions.
fn trace_ui() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("WEATHER_GPUI_TRACE").is_some())
}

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
    mode: RunMode,
    display: DisplayState,
    charts: Entity<chart_view::Charts>,
    page_scroll: ScrollHandle,
    image_buttons: std::collections::HashMap<String, FocusHandle>,
    image_bounds: std::rc::Rc<std::cell::Cell<Bounds<Pixels>>>,
    image_scale: f32,
    image_pan: Point<Pixels>,
    image_drag: Option<Point<Pixels>>,
    image_focus: FocusHandle,
    image_controls: [FocusHandle; 5],
    image_trigger: Option<FocusHandle>,
    bridge: Bridge,
    search_input: Entity<InputState>,
    config_document: Entity<TextViewState>,
    hidden: HashSet<String>,
    draft: Option<Vec<StationConfig>>,
    preview_station: Option<String>,
    _subscriptions: Vec<Subscription>,
    _updates: Task<()>,
    #[cfg(target_os = "macos")]
    _motion: Task<()>,
}
impl Preview {
    fn new(runtime: Handle, mode: RunMode, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (bridge, mut updates) = Bridge::start(runtime, mode.clone());
        #[cfg(target_os = "macos")]
        native_quit::set_close_signal(bridge.close.clone());
        let charts = cx.new(chart_view::Charts::new);
        let search_input = cx.new(|cx| InputState::new(window, cx).placeholder("搜索城市或气象站"));
        let input_subscription =
            cx.subscribe_in(&search_input, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.preview_station = None;
                    this.send(Command::Search(input.read(cx).value().to_string()), cx);
                }
            });
        let config_document = cx.new(|cx| TextViewState::markdown("暂无配置", cx));
        let chart_subscription = cx
            .subscribe(&charts, |this, _, _: &chart_view::LoadHistory, cx| {
                this.send(Command::History, cx)
            });
        let page_subscription =
            cx.subscribe(&charts, |this, _, event: &chart_view::ScrollPage, cx| {
                let offset = this.page_scroll.offset();
                this.page_scroll
                    .set_offset(point(offset.x, offset.y + px(event.0)));
                cx.notify();
            });
        let appearance = cx.observe_window_appearance(window, |this, window, cx| {
            if this.display.theme == ThemePreference::System {
                Theme::sync_system_appearance(Some(window), cx);
            }
        });
        let task = cx.spawn(async move |weak, cx| {
            while let Some(display) = updates.next().await {
                if trace_ui() {
                    eprintln!(
                        "weather-gpui: watch phase={:?} station={:?} observed={}",
                        display.phase,
                        display.station,
                        display.weather.as_ref().is_some_and(|w| w.real.is_some())
                    );
                }
                let closed = display.phase == Phase::Closed;
                // Async entity updates do not flush GPUI effects on their own.
                let applied = cx.update(|app| {
                    weak.update(app, |this, cx| {
                        let changed_theme = this.display.theme != display.theme;
                        // A successful save replaces the draft with authoritative config.
                        if this.display.config != display.config
                            && display.error.is_none()
                            && display.mutation_error.is_none()
                            && let Some(draft) = this.draft.as_mut()
                        {
                            *draft = display
                                .config
                                .as_ref()
                                .map(|c| c.stations.clone())
                                .unwrap_or_default();
                        }
                        if this.display.config_text != display.config_text {
                            let fenced = format!("```toml\n{}\n```", display.config_text);
                            this.config_document
                                .update(cx, |document, cx| document.set_text(&fenced, cx));
                        }
                        this.charts
                            .update(cx, |charts, cx| charts.sync(&display, cx));
                        if trace_ui() {
                            eprintln!(
                                "weather-gpui: apply id={:?} phase={:?} station={:?}",
                                cx.entity_id(),
                                display.phase,
                                display.station
                            );
                        }
                        this.display = display;
                        if changed_theme {
                            this.apply_theme(cx);
                        }
                        cx.notify();
                        cx.refresh_windows();
                    })
                });
                if applied.is_err() {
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
        #[cfg(target_os = "macos")]
        let motion = cx.spawn(async move |weak, cx| {
            loop {
                if cx
                    .update(|app| {
                        weak.update(app, |_, cx| {
                            cx.set_reduce_motion(native_motion::reduced());
                        })
                    })
                    .is_err()
                {
                    break;
                }
                cx.background_executor()
                    .timer(std::time::Duration::from_secs(1))
                    .await;
            }
        });
        Theme::sync_system_appearance(Some(window), cx);
        let display = DisplayState {
            fixture: !matches!(mode, RunMode::Production),
            ..Default::default()
        };
        Self {
            mode,
            display,
            charts,
            page_scroll: ScrollHandle::new(),
            image_buttons: std::collections::HashMap::new(),
            image_bounds: std::rc::Rc::new(std::cell::Cell::new(Bounds::default())),
            image_scale: 1.,
            image_pan: point(px(0.), px(0.)),
            image_drag: None,
            image_focus: cx.focus_handle(),
            image_controls: std::array::from_fn(|_| cx.focus_handle()),
            image_trigger: None,
            bridge,
            search_input,
            config_document,
            hidden: HashSet::new(),
            draft: None,
            preview_station: None,
            _subscriptions: vec![
                input_subscription,
                appearance,
                chart_subscription,
                page_subscription,
            ],
            _updates: task,
            #[cfg(target_os = "macos")]
            _motion: motion,
        }
    }
    fn apply_theme(&self, cx: &mut App) {
        match self.display.theme {
            ThemePreference::System => Theme::sync_system_appearance(None, cx),
            ThemePreference::Light => Theme::change(ThemeMode::Light, None, cx),
            ThemePreference::Dark => Theme::change(ThemeMode::Dark, None, cx),
        }
    }
    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        if matches!(self.display.phase, Phase::Closing | Phase::Closed) {
            return;
        }
        if let Err(error) = self.bridge.send(command) {
            self.display.error = Some(error);
        }
        cx.notify();
        cx.refresh_windows();
    }
    fn close(&mut self, cx: &mut Context<Self>) {
        if matches!(self.display.phase, Phase::Closing | Phase::Closed) {
            return;
        }
        self.display.phase = Phase::Closing;
        self.bridge.close.request();
        cx.notify();
        cx.refresh_windows();
    }
}
impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if trace_ui() {
            eprintln!(
                "weather-gpui: render id={:?} phase={:?} station={:?} observed={} visibility={:?}",
                cx.entity_id(),
                self.display.phase,
                self.display.station,
                self.display
                    .weather
                    .as_ref()
                    .is_some_and(|w| w.real.is_some()),
                window.visibility()
            );
        }
        let closing = matches!(self.display.phase, Phase::Closing | Phase::Closed);
        let dark = cx.theme().mode.is_dark();
        let phase = match self.display.phase {
            Phase::Loading => "正在加载…",
            Phase::Ready => "天气",
            Phase::Failed => "加载失败，请重试",
            Phase::Closing => "正在关闭，等待实际会话清理…",
            Phase::Closed => "已关闭",
        };
        div()
            .size_full()
            .bg(rgb(if dark { 0x07171b } else { 0xedf1ef }))
            .text_color(rgb(if dark { 0xe5f0ed } else { 0x102b31 }))
            .flex()
            .flex_col()
            .child(
                div()
                    .p_4()
                    .flex()
                    .items_center()
                    .gap_3()
                    .child(div().text_xl().flex_1().child(match &self.mode {
                        RunMode::Production => "Weather · 本地天气服务",
                        #[cfg(feature = "gui-fixtures")]
                        RunMode::Fixture(_) => self.mode.title(),
                    }))
                    .child(format!(
                        "{} · {}",
                        self.display.connection,
                        if self.display.ready {
                            "引擎就绪"
                        } else {
                            "引擎未就绪"
                        }
                    ))
                    .child(
                        Button::new("search")
                            .label("搜索城市")
                            .disabled(closing)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_search(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("manage")
                            .label("管理站点")
                            .disabled(closing)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_stations(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("settings")
                            .label("关于与设置")
                            .disabled(closing)
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_settings(window, cx)),
                            ),
                    ),
            )
            .when_some(self.display.error.clone(), |div, error| {
                div.child(gpui_kit::div().p_3().text_color(rgb(0xb94a4e)).child(error))
            })
            .when_some(self.display.mutation_error.clone(), |root, error| {
                root.child(
                    gpui_kit::div()
                        .p_3()
                        .text_color(rgb(0xb94a4e))
                        .child(format!(
                            "操作失败：{error}（刷新 / 重试可确认清除；不会自动重新保存）"
                        )),
                )
            })
            .when_some(self.display.preference_error.clone(), |root, error| {
                root.child(gpui_kit::div().p_3().text_color(rgb(0xb94a4e)).child(error))
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(self.sidebar(cx))
                    .child(
                        div()
                            .id("weather-scroll")
                            .track_scroll(&self.page_scroll)
                            .overflow_y_scroll()
                            .flex_1()
                            .min_w_0()
                            .p_6()
                            .flex()
                            .flex_col()
                            .gap_4()
                            .child(
                                div()
                                    .flex()
                                    .gap_3()
                                    .items_center()
                                    .child(
                                        div().text_2xl().flex_1().child(
                                            self.display
                                                .station
                                                .clone()
                                                .unwrap_or_else(|| "添加第一个城市".into()),
                                        ),
                                    )
                                    .child(
                                        Button::new("retry")
                                            .label("刷新 / 重试")
                                            .disabled(
                                                closing || self.display.phase == Phase::Loading,
                                            )
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.send(Command::Retry, cx)
                                            })),
                                    ),
                            )
                            .child(format!("{phase} · {}", self.display.source))
                            .when(
                                self.display.weather.as_ref().is_some_and(|w| w.stale),
                                |div| div.child("缓存数据：当前显示的可能是过期天气，请重试更新。"),
                            )
                            .when(self.display.station.is_none(), |div| {
                                div.child("搜索城市或气象站，即可查看实时天气、未来预报与预警。")
                            })
                            .child(self.image_resources(window, cx))
                            .child(self.charts.clone())
                            .child(weather_view::render(self.display.weather.as_ref())),
                    ),
            )
            .when(self.display.image.id.is_some(), |root| {
                root.child(self.image_viewer(cx))
            })
    }
}

/// Called once on the OS main thread. The launcher retains the only Tokio Runtime.
/// All normal close paths await core cleanup before requesting platform termination.
pub fn run(runtime: Handle) -> anyhow::Result<()> {
    run_with_mode(runtime, RunMode::Production)
}

pub fn run_with_mode(runtime: Handle, mode: RunMode) -> anyhow::Result<()> {
    gpui_kit::application()
        .with_assets(Assets)
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            #[cfg(target_os = "macos")]
            cx.set_reduce_motion(native_motion::reduced());
            gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Light, None, cx);
            #[cfg(target_os = "macos")]
            native_quit::install().expect("install native quit gate before starting service");
            let (_, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1180.), px(760.)),
                        cx,
                    ))),
                    window_min_size: Some(size(px(920.), px(620.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some(mode.title().into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                cx,
                |window, cx| {
                    let view = cx.new(|cx| Preview::new(runtime, mode.clone(), window, cx));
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
            match mode {
                RunMode::Production => eprintln!(
                    "weather-gpui: native window opened; real GuiService bootstrap requested"
                ),
                #[cfg(feature = "gui-fixtures")]
                RunMode::Fixture(_) => {
                    eprintln!("weather-gpui: native fixture window opened; no production backend")
                }
            }
        });
    Ok(())
}
