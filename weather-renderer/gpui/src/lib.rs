//! Weather desktop interface and UI integration with the asynchronous service bridge.
mod assets;
mod chart_model;
mod chart_view;
mod diagnostics;
#[cfg(feature = "gui-fixture-profiler")]
mod fixture_journal;
#[cfg(feature = "gui-fixtures")]
mod fixtures;
mod image_model;
mod image_view;
mod legacy_style;
#[cfg(target_os = "macos")]
mod native_motion;
#[cfg(target_os = "macos")]
mod native_quit;
mod runtime_bridge;
mod settings_view;
mod station_views;
mod weather_material;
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
            Self::Production => "Weather",
            #[cfg(feature = "gui-fixtures")]
            Self::Fixture(_) => "Weather · FIXTURE · 合成验证数据，非真实天气",
        }
    }
}

gpui_kit::actions!(weather_gpui, [Quit]);

// Opt-in local diagnostics: render calls are not paint/presentation acknowledgments.
// Never changes scheduling, visibility, weather data or native permissions.
fn trace_ui() -> bool {
    static ENABLED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("WEATHER_GPUI_TRACE").is_some())
}

fn trace_event(event: std::fmt::Arguments<'_>) {
    if !trace_ui() {
        return;
    }
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let elapsed = START.get_or_init(std::time::Instant::now).elapsed();
    // Wall-clock samples allow an external capture controller to align its own
    // monotonic brackets; mono_us is process-relative, not a shared clock epoch.
    let unix_us = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_micros();
    eprintln!(
        "weather-gpui: mono_us={} unix_us={} {event}",
        elapsed.as_micros(),
        unix_us
    );
}

use assets::Assets;

struct Preview {
    mode: RunMode,
    display: DisplayState,
    palette: legacy_style::Palette,
    palette_transition: Option<(legacy_style::Palette, std::time::Instant)>,
    pending_station: Option<String>,
    forecast_scroll: ScrollHandle,
    charts: Entity<chart_view::Charts>,
    page_scroll: ScrollHandle,
    #[cfg(feature = "gui-fixtures")]
    fixture_section: Option<fixtures::DailyPosition>,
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
        trace_event(format_args!(
            "preview-new fixture={}",
            !matches!(mode, RunMode::Production)
        ));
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
        let appearance = cx.observe_window_appearance(window, |this, _window, cx| {
            if this.display.theme == ThemePreference::System {
                this.apply_theme(cx);
            }
        });
        #[cfg(feature = "gui-fixtures")]
        let mut ready_trace = fixtures::FirstReadyTrace::new(&mode, trace_ui());
        #[cfg(feature = "gui-fixture-profiler")]
        let mut journal = fixture_journal::capture_if_enabled(&mode, trace_ui(), || {
            fixture_journal::FixtureJournal::new(
                cx.foreground_journal(),
                window.window_handle().window_id(),
                cx.background_executor().clone(),
            )
        });
        let task = cx.spawn(async move |weak, cx| {
            while let Some(display) = updates.next().await {
                trace_event(format_args!(
                    "watch revision={} phase={:?} fixture={} observed={} error={}",
                    display.trace_revision,
                    display.phase,
                    display.fixture,
                    display.weather.as_ref().is_some_and(|w| w.real.is_some()),
                    display.error.is_some()
                ));
                let closed = display.phase == Phase::Closed;
                #[cfg(feature = "gui-fixture-profiler")]
                if closed && let Some(journal) = &mut journal {
                    journal.closed();
                }
                #[cfg(feature = "gui-fixtures")]
                let ready_completion = ready_trace.take(weak.entity_id(), &display);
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
                        let closing = matches!(display.phase, Phase::Closing | Phase::Closed);
                        if !closing
                            && this
                                .pending_station
                                .as_ref()
                                .is_some_and(|station| display.station.as_ref() != Some(station))
                        {
                            return;
                        }
                        // Keep the last complete station visible until the new read resolves.
                        // The navigation highlight can move while these contents stay mounted.
                        if display.phase == Phase::Loading
                            && (this.pending_station.is_some()
                                || display.station != this.display.station)
                            && this.display.weather.is_some()
                        {
                            cx.notify();
                            return;
                        }
                        if display.phase != Phase::Loading {
                            this.pending_station = None;
                        }
                        this.charts
                            .update(cx, |charts, cx| charts.sync(&display, cx));
                        trace_event(format_args!(
                            "apply id={:?} revision={} phase={:?} fixture={} observed={} error={}",
                            cx.entity_id(),
                            display.trace_revision,
                            display.phase,
                            display.fixture,
                            display.weather.as_ref().is_some_and(|w| w.real.is_some()),
                            display.error.is_some()
                        ));
                        if this.display.station != display.station {
                            this.image_trigger = None;
                        }
                        let radar = display
                            .weather
                            .as_ref()
                            .and_then(|weather| weather.radar.as_ref())
                            .and_then(|radar| radar.image_resource_id.clone())
                            .filter(|id| !id.trim().is_empty());
                        let load_radar = display.phase == Phase::Ready
                            && radar.is_some()
                            && display.image.id != radar
                            && this.image_trigger.is_none();
                        this.display = display;
                        if load_radar {
                            this.send(Command::Image(radar.expect("radar resource")), cx);
                        }
                        if changed_theme {
                            this.apply_theme(cx);
                        }
                        cx.notify();
                        cx.refresh_windows();
                        #[cfg(feature = "gui-fixtures")]
                        if let Some(completion) = &ready_completion {
                            trace_event(format_args!("{}", completion.apply_body_done()));
                        }
                    })
                });
                #[cfg(feature = "gui-fixtures")]
                if let Some(completion) = &ready_completion {
                    // AsyncApp::update returns weak.update's Result<()> unchanged.
                    trace_event(format_args!("{}", completion.update_returned(&applied)));
                }
                #[cfg(feature = "gui-fixture-profiler")]
                if let Some(journal) = &mut journal {
                    journal.returned(ready_completion.as_ref(), &applied);
                }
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
        trace_event(format_args!(
            "preview-initial revision={} phase={:?} fixture={}",
            display.trace_revision, display.phase, display.fixture
        ));
        let page_scroll = ScrollHandle::new();
        #[cfg(feature = "gui-fixtures")]
        let fixture_section = fixtures::DailyPosition::new(&mode, &page_scroll, || {
            std::env::var_os("WEATHER_GPUI_FIXTURE_SECTION")
        });
        let this = Self {
            mode,
            display,
            palette: legacy_style::Palette::new(
                cx.theme().mode.is_dark(),
                weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
            ),
            palette_transition: None,
            pending_station: None,
            forecast_scroll: ScrollHandle::new(),
            charts,
            page_scroll,
            #[cfg(feature = "gui-fixtures")]
            fixture_section,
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
        };
        this.apply_theme(cx);
        this
    }
    fn apply_theme(&self, cx: &mut App) {
        match self.display.theme {
            ThemePreference::System => Theme::sync_system_appearance(None, cx),
            ThemePreference::Light => Theme::change(ThemeMode::Light, None, cx),
            ThemePreference::Dark => Theme::change(ThemeMode::Dark, None, cx),
        }
        let p = legacy_style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        Theme::update(cx, |theme| {
            theme.font_family = legacy_style::body_font().family;
            theme.font_size = px(14.);
            theme.radius = px(10.);
            theme.radius_lg = px(18.);
            theme.background = p.solid;
            theme.foreground = p.text;
            theme.popover = p.raised;
            theme.popover_foreground = p.text;
            theme.border = p.line_strong;
            theme.input = p.line_strong;
            theme.muted = p.surface_muted;
            theme.muted_foreground = p.muted;
            theme.accent = p.accent_soft;
            theme.accent_foreground = p.accent;
            theme.primary = p.accent;
            theme.primary_foreground = p.solid;
            theme.button = p.surface_muted;
            theme.button_foreground = p.text;
            theme.button_hover = p.raised;
            theme.button_active = p.accent_soft;
            theme.button_primary = p.accent;
            theme.button_primary_foreground = p.solid;
            theme.button_primary_hover = legacy_style::mix(p.accent, p.text, 0.12);
            theme.button_primary_active = legacy_style::mix(p.accent, p.text, 0.2);
            theme.secondary = p.surface_muted;
            theme.secondary_foreground = p.text;
            theme.overlay = rgb(0x05181b).opacity(0.28).into();
        });
    }
    #[track_caller]
    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        trace_event(format_args!(
            "preview-command name={} origin={} revision={} same_selected={:?} closing={}",
            command.trace_name(),
            std::panic::Location::caller(),
            self.display.trace_revision,
            command.matches_selection(&self.display),
            matches!(self.display.phase, Phase::Closing | Phase::Closed)
        ));
        if matches!(self.display.phase, Phase::Closing | Phase::Closed) {
            return;
        }
        match &command {
            Command::Select(station) => {
                if self
                    .pending_station
                    .as_ref()
                    .or(self.display.station.as_ref())
                    == Some(station)
                {
                    return;
                }
                self.pending_station = Some(station.clone());
            }
            Command::RestoreSelection(station) => self.pending_station = station.clone(),
            Command::ClearSelection
            | Command::Hidden(_)
            | Command::SaveStations(_)
            | Command::Reload => self.pending_station = None,
            _ => {}
        }
        if let Err(error) = self.bridge.send(command) {
            self.pending_station = None;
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
/// Presentation only: the engine connection and readiness are independent.
fn connection_pill(display: &DisplayState, p: legacy_style::Palette) -> (&'static str, Hsla) {
    match display.phase {
        Phase::Closing => ("正在关闭", p.muted),
        Phase::Closed => ("已关闭", p.muted),
        _ if display.fixture => ("合成夹具 · 非实时", p.muted),
        _ => match display.connection.as_str() {
            "connected" => ("已连接", p.success),
            "failed" => ("连接失败", p.danger),
            // DisplayState starts with this localized value before the first event.
            "connecting" | "连接中" => ("连接中", p.warning),
            _ => ("连接中", p.warning),
        },
    }
}
impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        trace_event(format_args!(
            "render-call id={:?} revision={} phase={:?} fixture={} observed={} error={} visibility={:?}",
            cx.entity_id(),
            self.display.trace_revision,
            self.display.phase,
            self.display.fixture,
            self.display
                .weather
                .as_ref()
                .is_some_and(|w| w.real.is_some()),
            self.display.error.is_some(),
            window.visibility()
        ));
        use legacy_style::{Layout, Palette, ShellControl, button, icon, label, shell_button};
        let closing = matches!(self.display.phase, Phase::Closing | Phase::Closed);
        let loading = self.display.phase == Phase::Loading || self.pending_station.is_some();
        let layout = Layout::at(f32::from(window.viewport_size().width));
        let target_palette = Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::weather_atmosphere(weather_view::description(
                self.display.weather.as_ref(),
            )),
        );
        if self.palette.dark != target_palette.dark {
            self.palette_transition = Some((self.palette, std::time::Instant::now()));
        }
        self.palette = if let Some((from, started)) = self.palette_transition {
            let progress = (started.elapsed().as_secs_f32() / 0.2).min(1.);
            if progress < 1. && !cx.reduce_motion() {
                window.request_animation_frame();
                from.interpolate(target_palette, 1. - (1. - progress).powi(3))
            } else {
                self.palette_transition = None;
                target_palette
            }
        } else {
            target_palette
        };
        let p = self.palette;
        let empty = self.visible_stations().next().is_none();
        let (status_text, status_color) = connection_pill(&self.display, p);
        let refresh = shell_button("retry", p, ShellControl::Refresh, window, cx)
            .disabled(closing || loading)
            .accessibility_label("刷新天气")
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(if loading {
                        icon("refresh", 15.)
                            .with_animation(
                                "refresh-spin",
                                Animation::new(std::time::Duration::from_millis(720)).repeat(),
                                |icon, progress| {
                                    icon.transform(Transformation::rotate(gpui_kit::Radians(
                                        progress * std::f32::consts::TAU,
                                    )))
                                },
                            )
                            .into_any_element()
                    } else {
                        icon("refresh", 15.).into_any_element()
                    })
                    .child(label("刷新", 11., 700.)),
            )
            .on_click(cx.listener(|this, _, _, cx| this.send(Command::Retry, cx)))
            .into_any_element();
        let weather = if empty {
            None
        } else {
            Some(weather_view::render(
                weather_view::RenderInput {
                    snapshot: self.display.weather.as_ref(),
                    station: self.display.station.as_deref(),
                    loading,
                    fixture: self.display.fixture,
                    layout,
                    palette: p,
                },
                refresh,
                self.forecast_scroll.clone(),
                chart_view::RecentChart(self.charts.clone()).into_any_element(),
            ))
        };
        let extras = if empty {
            None
        } else {
            Some(self.image_resources(window, cx))
        };
        let daily = div().min_w_0().mt(px(14.)).child(self.charts.clone());
        #[cfg(feature = "gui-fixtures")]
        let daily = match self
            .fixture_section
            .as_ref()
            .and_then(|section| section.for_display(&self.display))
        {
            Some(section) => section.attach(daily),
            None => daily.id("daily-chart-slot"),
        };
        #[cfg(not(feature = "gui-fixtures"))]
        let daily = daily.id("daily-chart-slot");
        let image_presence = gpui_kit::base::motion::Presence::new(
            "image-viewer-presence",
            self.image_trigger.is_some(),
        )
        .transition(gpui_kit::base::motion::Transition::new(
            std::time::Duration::from_millis(220),
        ))
        .sample(window, cx);
        div().relative().size_full().pt(px(12.)).bg(p.bg).text_color(p.text).font(legacy_style::body_font())
            .flex().flex_col()
            .child(weather_material::layer(weather_material::Material::Shell,p))
            .child(div().relative().flex_shrink_0().h(px(62.)).mx(px(if layout.narrow{10.}else{14.}))
                .pl(px(if layout.narrow{14.}else{18.})).pr(px(if layout.narrow{10.}else{12.}))
                .border_1().border_color(p.line_strong.opacity(0.92)).rounded(px(19.)).bg(p.solid.opacity(0.87))
                .shadow(vec![BoxShadow{inset:false,color:rgb(0x1e3f3a).opacity(0.11).into(),offset:point(px(0.),px(12.)),blur_radius:px(36.),spread_radius:px(0.)},BoxShadow{inset:true,color:rgb(0xffffff).opacity(0.58).into(),offset:point(px(0.),px(1.)),blur_radius:px(0.),spread_radius:px(0.)}])
                .flex().items_center().justify_between()
                .child(div().flex().items_center().gap(px(11.)).child(img(assets::LOGO).size(px(36.)))
                    .child(div().flex().flex_col().gap(px(2.)).child(label("Weather",16.,700.))
                        .when(!layout.compact,|d|d.child(label(if matches!(&self.mode,RunMode::Production){"本地天气服务"}else{self.mode.title()},10.,400.).text_color(p.muted)))))
                .child(div().flex().items_center().gap(px(8.))
                    .when(!layout.compact,|d|d.child(div().flex().items_center().gap(px(7.)).mr(px(3.)).px(px(10.)).py(px(7.)).rounded_full()
                        .bg(p.success.opacity(0.12)).text_color(status_color).child(div().size(px(7.)).rounded_full().bg(status_color).shadow(vec![BoxShadow{inset:false,color:status_color.opacity(0.16),offset:point(px(0.),px(0.)),blur_radius:px(0.),spread_radius:px(4.)}]))
                        .child(label(status_text,11.,700.))))
                    .child(shell_button("theme",p,ShellControl::Quiet,window,cx).disabled(closing).when(closing,|b|b.opacity(0.42)).size(px(36.)).p_0().accessibility_label("切换主题").tooltip(|window,cx|gpui_kit::component::tooltip::Tooltip::new("切换主题").build(window,cx)).aria_description("切换主题")
                        .child(icon("theme",18.)).on_click(cx.listener(|this,_,_,cx|this.send(Command::Theme(legacy_style::next_theme(this.display.theme)),cx))))
                    .when(!layout.narrow,|d|d.child(shell_button("search",p,ShellControl::Quiet,window,cx).disabled(closing).when(closing,|b|b.opacity(0.42)).child(label("搜索城市",13.,650.))
                        .accessibility_label("搜索城市").on_click(cx.listener(|this,_,window,cx|this.open_search(window,cx)))))
                    .child(shell_button("manage",p,ShellControl::Quiet,window,cx).disabled(closing).when(closing,|b|b.opacity(0.42)).child(label("管理站点",13.,650.)).accessibility_label("管理站点")
                        .on_click(cx.listener(|this,_,window,cx|this.open_stations(window,cx))))
                    .child(shell_button("settings",p,ShellControl::Quiet,window,cx).disabled(closing).when(closing,|b|b.opacity(0.42)).size(px(36.)).p_0().accessibility_label("关于与设置").tooltip(|window,cx|gpui_kit::component::tooltip::Tooltip::new("关于与设置").build(window,cx)).aria_description("关于与设置")
                        .child(icon("more",19.)).on_click(cx.listener(|this,_,window,cx|this.open_settings(window,cx))))))
            .when(closing,|d|d.child(label("正在关闭，等待实际会话清理…",11.,400.).p(px(12.))))
            .when_some(self.display.error.clone().filter(|_|self.display.weather.is_none()),|d,e|d.child(div().flex().items_center().gap(px(12.)).p(px(12.))
                .child(label(e,11.,400.).flex_1().text_color(p.danger))
                .child(button("initial-retry",p,cx).disabled(closing||loading).accessibility_label("重试").child(label("重试",11.,650.))
                    .on_click(cx.listener(|this,_,_,cx|this.send(Command::Retry,cx))))))
            .when_some(self.display.mutation_error.clone(),|d,e|d.child(label(format!("操作失败：{e}（刷新 / 重试可确认清除；不会自动重新保存）"),11.,400.).p(px(12.)).text_color(p.danger)))
            .when_some(self.display.preference_error.clone(),|d,e|d.child(label(e,11.,400.).p(px(12.)).text_color(p.danger)))
            .child(div().flex().flex_1().min_h_0().when(layout.narrow,|d|d.flex_col())
                .child(self.sidebar(layout,p,window,cx))
                .child(div().id("weather-scroll").track_scroll(&self.page_scroll).overflow_y_scroll().restrict_scroll_to_axis().flex_1().min_w_0().min_h_0()
                    .pt(px(if layout.narrow{18.}else{22.})).px(px(layout.main_padding)).pb(px(if layout.narrow{45.}else{60.}))
                    .child(div().w_full().max_w(px(1140.)).mx_auto()
                        .when(empty,|d|d.child(div().min_h(window.viewport_size().height-px(150.)).flex().flex_col().items_center().justify_center()
                            .child(img(assets::EMPTY).w(px(240.)).max_w(relative(0.6)))
                            .child(label("添加第一个城市",24.,700.).mt(px(18.)).mb(px(7.)))
                            .child(label("搜索城市或气象站，即可查看实时天气、未来预报与预警。",14.,400.).max_w(px(420.)).mb(px(20.)).text_color(p.muted))
                            .child(button("empty-add",p,cx).disabled(closing).when(closing,|b|b.opacity(0.42)).bg(p.accent).text_color(rgb(0xffffff)).child(label("搜索城市",13.,650.)).accessibility_label("搜索城市")
                                .on_click(cx.listener(|this,_,window,cx|this.open_search(window,cx))))))
                        .children(weather)
                        .when(!empty,|d|d.child(div().mt(px(20.)).grid().grid_cols(if layout.narrow {1} else {2}).gap(px(14.))
                            .child(weather_view::climate(self.display.weather.as_ref(),p)).children(extras)))
                        .when(!empty,|d|d.child(daily)))))
            .when_some(self.display.error.clone().filter(|_|self.display.weather.is_some()),|d,e|d.child(div().absolute().top(px(82.)).left(px((f32::from(window.viewport_size().width)-720.).max(32.)/2.))
                .w(px((f32::from(window.viewport_size().width)-32.).min(720.))).py(px(11.)).pl(px(16.)).pr(px(12.)).rounded(px(14.))
                .shadow(vec![p.small_shadow()]).border_1().border_color(p.warning.opacity(0.52)).bg(legacy_style::mix(p.solid,p.warning,0.09)).flex().gap(px(14.)).items_center()
                .child(label(e,11.,400.).flex_1().line_height(relative(1.45)))
                .child(button("banner-retry",p,cx).disabled(closing||loading).px(px(11.)).py(px(7.)).child(label("重试",10.,650.)).accessibility_label("重试")
                    .on_click(cx.listener(|this,_,_,cx|this.send(Command::Retry,cx))))))
            .when(image_presence.should_render(),|root|root.child(self.image_viewer(image_presence.progress,cx)))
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

#[cfg(test)]
mod projection_fix_tests {
    use super::{DisplayState, Phase, connection_pill};
    use crate::legacy_style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    #[test]
    fn connection_pill_tracks_connection_events_not_engine_readiness() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Unknown);
            for ready in [false, true] {
                for (connection, text, color) in [
                    ("connecting", "连接中", p.warning),
                    ("connected", "已连接", p.success),
                    ("failed", "连接失败", p.danger),
                ] {
                    let state = DisplayState {
                        connection: connection.into(),
                        ready,
                        phase: Phase::Ready,
                        ..Default::default()
                    };
                    assert_eq!(
                        connection_pill(&state, p),
                        (text, color),
                        "connection={connection}, ready={ready}, dark={dark}"
                    );
                }
            }
        }
    }

    #[test]
    fn fixture_connection_pill_is_non_live_without_changing_close_status() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Unknown);
            for connection in ["连接中", "FIXTURE · normal · 无生产连接", "connected"] {
                let mut state = DisplayState {
                    fixture: true,
                    connection: connection.into(),
                    ..Default::default()
                };
                for phase in [Phase::Loading, Phase::Ready, Phase::Failed] {
                    state.phase = phase;
                    assert_eq!(connection_pill(&state, p), ("合成夹具 · 非实时", p.muted));
                }
                for (phase, text) in [(Phase::Closing, "正在关闭"), (Phase::Closed, "已关闭")]
                {
                    state.phase = phase;
                    assert_eq!(connection_pill(&state, p), (text, p.muted));
                }
            }
        }
    }

    #[test]
    fn connection_pill_handles_initial_and_closing_states_without_stale_success() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        assert_eq!(
            connection_pill(&DisplayState::default(), p),
            ("连接中", p.warning)
        );
        for (phase, text) in [(Phase::Closing, "正在关闭"), (Phase::Closed, "已关闭")] {
            let state = DisplayState {
                phase,
                connection: "connected".into(),
                ready: true,
                ..Default::default()
            };
            assert_eq!(connection_pill(&state, p), (text, p.muted));
        }
    }
}
