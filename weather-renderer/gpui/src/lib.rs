//! Weather desktop interface and UI integration with the asynchronous service bridge.
mod assets;
mod chart_model;
mod chart_view;
mod diagnostics;
mod fonts;
mod hero_scene;
mod image_model;
mod image_view;
mod license_view;
mod metric_tiles;
mod page_motion;
mod platform;
mod runtime_bridge;
mod settings_view;
mod station_views;
mod style;
mod weather_material;
mod weather_view;

use assets::Assets;
use gpui_kit::component::text::TextViewState;
use gpui_kit::component::{
    ActiveTheme, Theme, ThemeMode, TitleBar, WindowExt as _,
    input::{InputEvent, InputState},
    tooltip::Tooltip,
};
use gpui_kit::{prelude::*, *};
use runtime_bridge::{Bridge, Command, DisplayState, Phase};
use std::collections::HashSet;
use std::time::{Duration, Instant};
use tokio::runtime::Handle;
use weather_gui_core::ThemePreference;
use weather_schema::StationConfig;

gpui_kit::actions!(
    weather_gpui,
    [Quit, RefreshWeather, OpenSearch, OpenSettings]
);

fn titlebar_toolbar_actions() -> Div {
    // Keep toolbar controls in the client area while the remaining title bar stays draggable.
    div().occlude().flex().items_center().gap(px(4.))
}

struct Preview {
    display: DisplayState,
    palette: style::Palette,
    palette_target: style::Palette,
    palette_transition: Option<(style::Palette, Instant)>,
    pending_station: Option<String>,
    pending_since: Option<Instant>,
    page_turn: Option<page_motion::PageTurn>,
    forecast_scroll: ScrollHandle,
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
    license_search_input: Entity<InputState>,
    licenses: license_view::LicenseViewState,
    config_document: Entity<TextViewState>,
    hidden: HashSet<String>,
    draft: Option<Vec<StationConfig>>,
    preview_station: Option<String>,
    copied_feedback: Option<(&'static str, Instant)>,
    _subscriptions: Vec<Subscription>,
    _updates: Task<()>,
    _motion: Task<()>,
}

impl Preview {
    fn new(runtime: Handle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let (bridge, mut updates) = Bridge::start(runtime);
        platform::set_close_signal(bridge.close.clone());

        let charts = cx.new(chart_view::Charts::new);
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("搜索城市、区县或气象站…"));
        let input_subscription =
            cx.subscribe_in(&search_input, window, |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.preview_station = None;
                    this.send(Command::Search(input.read(cx).value().to_string()), cx);
                }
            });
        let license_search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("按名称或许可证搜索"));
        let license_input_subscription = cx.subscribe_in(
            &license_search_input,
            window,
            |this, input, event, _, cx| {
                if matches!(event, InputEvent::Change | InputEvent::PressEnter { .. }) {
                    this.licenses.set_query(input.read(cx).value().to_string());
                    cx.notify();
                }
            },
        );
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

        let task = cx.spawn(async move |weak, cx| {
            // Defer until `cx.new` finishes initializing `Preview` and the window root is mounted.
            cx.background_executor()
                .timer(Duration::from_millis(1))
                .await;
            while let Some(display) = updates.next().await {
                let closed = display.phase == Phase::Closed;
                let applied = cx.update(|app| {
                    weak.update(app, |this, cx| {
                        let changed_theme = this.display.theme != display.theme;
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
                        if display.phase != Phase::Loading {
                            this.pending_station = None;
                            this.pending_since = None;
                        }
                        this.hidden = display.hidden.clone();
                        this.charts
                            .update(cx, |charts, cx| charts.sync(&display, cx));
                        if this.display.station != display.station {
                            let already_turning = this.page_turn.as_ref().is_some_and(|pt| {
                                display.station.as_ref() == Some(&pt.target_station)
                            });
                            if !already_turning {
                                if this.display.station.is_some()
                                    && let Some(next_name) = display.station.clone()
                                {
                                    let outgoing = page_motion::OutgoingStationGhost::capture(
                                        this.display.station.as_deref(),
                                        this.display.weather.as_ref(),
                                    );
                                    this.page_turn = Some(page_motion::PageTurn {
                                        target_station: next_name,
                                        direction: 1.0,
                                        started: Instant::now(),
                                        outgoing,
                                    });
                                }
                                this.image_trigger = None;
                                this.page_scroll.set_offset(point(px(0.), px(0.)));
                            }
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
                        // Preserve optimistic cached snapshot during `Phase::Loading` when incoming `display.weather` is empty
                        let mut merged_display = display;
                        if merged_display.phase == Phase::Loading
                            && merged_display.weather.is_none()
                            && merged_display.station == this.display.station
                        {
                            merged_display.weather = this.display.weather.clone();
                        }
                        this.display = merged_display;
                        if load_radar {
                            this.send(Command::Image(radar.expect("radar resource")), cx);
                        }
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
                    cx.update(platform::finish_quit);
                    break;
                }
            }
        });

        let motion = cx.spawn(async move |weak, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(1)).await;
                if cx
                    .update(|app| {
                        weak.update(app, |_, cx| {
                            cx.set_reduce_motion(platform::reduced_motion());
                        })
                    })
                    .is_err()
                {
                    break;
                }
            }
        });

        Theme::sync_system_appearance(Some(window), cx);
        let display = DisplayState::default();
        let initial_palette = style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        let this = Self {
            display,
            palette: initial_palette,
            palette_target: initial_palette,
            palette_transition: None,
            pending_station: None,
            pending_since: None,
            page_turn: None,
            forecast_scroll: ScrollHandle::new(),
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
            license_search_input,
            licenses: license_view::LicenseViewState::default(),
            config_document,
            hidden: HashSet::new(),
            draft: None,
            preview_station: None,
            copied_feedback: None,
            _subscriptions: vec![
                input_subscription,
                license_input_subscription,
                appearance,
                chart_subscription,
                page_subscription,
            ],
            _updates: task,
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
        let p = style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        Theme::update(cx, |theme| {
            theme.font_family = style::body_font().family;
            theme.font_size = px(14.);
            theme.radius = px(10.);
            theme.radius_lg = px(16.);
            theme.background = p.card_elevated;
            theme.foreground = p.text;
            theme.popover = p.card_elevated;
            theme.popover_foreground = p.text;
            theme.title_bar = p.sidebar;
            theme.title_bar_border = p.border;
            theme.border = p.border_strong;
            theme.input = p.border_strong;
            theme.muted = p.fill_subtle;
            theme.muted_foreground = p.muted;
            theme.accent = p.accent_soft;
            theme.accent_foreground = p.accent;
            theme.primary = p.accent;
            theme.primary_foreground = rgb(0xFFFFFF).into();
            theme.button = p.fill_subtle;
            theme.button_foreground = p.text;
            theme.button_hover = p.fill_hover;
            theme.button_active = p.fill_active;
            theme.button_primary = p.accent;
            theme.button_primary_foreground = rgb(0xFFFFFF).into();
            theme.button_primary_hover = style::mix(p.accent, rgb(0xFFFFFF).into(), 0.12);
            theme.button_primary_active = style::mix(p.accent, rgb(0x000000).into(), 0.16);
            theme.secondary = p.fill_subtle;
            theme.secondary_foreground = p.text;
            theme.overlay = rgb(0x050912)
                .opacity(if p.dark { 0.56 } else { 0.32 })
                .into();
        });
    }

    fn send(&mut self, command: Command, cx: &mut Context<Self>) {
        if matches!(self.display.phase, Phase::Closing | Phase::Closed) {
            return;
        }
        match &command {
            Command::Select(station) => {
                let was_in_licenses = self.licenses.open;
                self.licenses.open = false;
                let current = self
                    .pending_station
                    .as_ref()
                    .or(self.display.station.as_ref());
                if current == Some(station) {
                    if was_in_licenses {
                        cx.notify();
                        cx.refresh_windows();
                    }
                    return;
                }
                let stations_list: Vec<String> =
                    self.visible_stations().map(|s| s.name.clone()).collect();
                let from_idx = current.and_then(|c| stations_list.iter().position(|s| s == c));
                let to_idx = stations_list.iter().position(|s| s == station);
                let direction = match (from_idx, to_idx) {
                    (Some(fi), Some(ti)) if ti < fi => -1.0,
                    _ => 1.0,
                };
                if self.preview_station.is_none() {
                    let outgoing = page_motion::OutgoingStationGhost::capture(
                        self.display.station.as_deref(),
                        self.display.weather.as_ref(),
                    );
                    self.page_turn = Some(page_motion::PageTurn {
                        target_station: station.clone(),
                        direction,
                        started: Instant::now(),
                        outgoing,
                    });
                    self.image_trigger = None;
                    self.charts
                        .update(cx, |charts, cx| charts.set_occluded(false, cx));
                    self.page_scroll.set_offset(point(px(0.), px(0.)));
                    self.display.station = Some(station.clone());
                    if let Some(cached) = self.display.summaries.get(station).cloned() {
                        self.display.weather = Some(cached);
                    }
                }
                self.pending_station = Some(station.clone());
                self.pending_since = Some(Instant::now());
            }
            Command::RestoreSelection(station) => {
                self.pending_station = station.clone();
                self.pending_since = station.as_ref().map(|_| Instant::now());
            }
            Command::ClearSelection
            | Command::Hidden(_)
            | Command::SaveStations(_)
            | Command::Reload => {
                self.pending_station = None;
                self.pending_since = None;
            }
            _ => {}
        }
        if let Err(error) = self.bridge.send(command) {
            self.pending_station = None;
            self.pending_since = None;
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

/// Connection status projection: returns label, semantic color, and whether the state
/// needs visible toolbar attention (nominal connected state stays quiet).
fn connection_status(display: &DisplayState, p: style::Palette) -> (&'static str, Hsla, bool) {
    match display.phase {
        Phase::Closing => ("正在关闭", p.muted, true),
        Phase::Closed => ("已关闭", p.muted, true),
        _ => match display.connection.as_str() {
            "connected" => ("已连接", p.success, false),
            "failed" => ("连接失败", p.danger, true),
            "connecting" | "连接中" => ("连接中", p.warning, true),
            _ => ("连接中", p.warning, true),
        },
    }
}

impl Render for Preview {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        use style::{
            ControlVariant, Layout, Palette, heading_lg, icon_button, kit_icon, label, next_theme,
            tactile_button, theme_icon, theme_label,
        };

        let closing = matches!(self.display.phase, Phase::Closing | Phase::Closed);
        let loading = self.display.phase == Phase::Loading || self.pending_station.is_some();
        let viewport = window.viewport_size();
        let layout = Layout::at(f32::from(viewport.width));
        let anim_speed = self.display.animation_speed;
        let motion_disabled = cx.reduce_motion() || anim_speed.is_disabled();

        // Keep background plots occluded whenever the radar lightbox or any modal dialog is active.
        let charts_occluded = self.image_trigger.is_some() || window.has_active_dialog(cx);
        self.charts
            .update(cx, |charts, cx| charts.set_occluded(charts_occluded, cx));

        let target_palette = Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::weather_atmosphere(weather_view::description(
                self.display.weather.as_ref(),
            )),
        );
        if self.palette_target != target_palette {
            self.palette_target = target_palette;
            self.palette_transition = (!motion_disabled).then_some((self.palette, Instant::now()));
        }
        self.palette = if let Some((from, started)) = self.palette_transition {
            let pal_dur = anim_speed.scale_secs(0.28);
            let progress = if pal_dur > 0. {
                (started.elapsed().as_secs_f32() / pal_dur).min(1.)
            } else {
                1.
            };
            if progress < 1. && !motion_disabled {
                window.request_animation_frame();
                let eased = 1. - (1. - progress).powi(3);
                from.interpolate(target_palette, eased)
            } else {
                self.palette_transition = None;
                target_palette
            }
        } else {
            target_palette
        };

        let p = self.palette;
        let empty = self.visible_stations().next().is_none();
        let (status_text, status_color, show_status_pill) = connection_status(&self.display, p);
        let theme_tip = format!("切换外观（当前：{}）", theme_label(self.display.theme));
        let refresh_tip = format!("刷新天气 ({})", platform::shortcut_hint("R"));
        let search_tip = format!("搜索城市 ({})", platform::shortcut_hint("K"));
        let settings_tip = format!("关于与设置 ({})", platform::shortcut_hint(","));

        // Refresh button (shared in toolbar; gentle spin when loading).
        let spin_dur = anim_speed
            .scale_duration(Duration::from_millis(680))
            .max(Duration::from_millis(240));
        let refresh_btn = tactile_button("toolbar-refresh", ControlVariant::Ghost, p, window, cx)
            .size(px(30.))
            .p_0()
            .disabled(closing || loading)
            .accessibility_label("刷新天气")
            .tooltip(move |window, cx| Tooltip::new(refresh_tip.clone()).build(window, cx))
            .child(if loading && !motion_disabled {
                kit_icon("refresh-cw", 15.)
                    .text_color(p.accent)
                    .with_animation(
                        "refresh-spin",
                        Animation::new(spin_dur).repeat(),
                        |icon, progress| {
                            icon.transform(Transformation::rotate(gpui_kit::Radians(
                                progress * std::f32::consts::TAU,
                            )))
                        },
                    )
                    .into_any_element()
            } else {
                kit_icon("refresh-cw", 15.)
                    .text_color(if loading { p.accent } else { p.text_secondary })
                    .into_any_element()
            })
            .on_click(cx.listener(|this, _, _, cx| this.send(Command::Retry, cx)));

        let toolbar_actions = titlebar_toolbar_actions()
            .when(show_status_pill && !layout.compact, |d| {
                d.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(6.))
                        .mr(px(6.))
                        .px(px(9.))
                        .py(px(4.))
                        .rounded_full()
                        .bg(p.fill_subtle)
                        .border_1()
                        .border_color(p.border)
                        .child(div().size(px(6.)).rounded_full().bg(status_color))
                        .child(label(status_text, 11., 550.).text_color(p.text_secondary)),
                )
            })
            .when(layout.narrow, |d| {
                d.child(
                    icon_button("toolbar-search", "search", 15., p, window, cx)
                        .disabled(closing)
                        .accessibility_label("搜索城市")
                        .tooltip(move |window, cx| {
                            Tooltip::new(search_tip.clone()).build(window, cx)
                        })
                        .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx))),
                )
            })
            .child(refresh_btn)
            .child(
                icon_button(
                    "toolbar-theme",
                    theme_icon(self.display.theme),
                    15.5,
                    p,
                    window,
                    cx,
                )
                .disabled(closing)
                .accessibility_label("切换外观")
                .tooltip(move |window, cx| Tooltip::new(theme_tip.clone()).build(window, cx))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.send(Command::Theme(next_theme(this.display.theme)), cx)
                })),
            )
            .child(
                icon_button("toolbar-settings", "settings-2", 15.5, p, window, cx)
                    .disabled(closing)
                    .accessibility_label("关于与设置")
                    .tooltip(move |window, cx| Tooltip::new(settings_tip.clone()).build(window, cx))
                    .on_click(cx.listener(|this, _, window, cx| this.open_settings(window, cx))),
            );

        let macos_traffic_inset = platform::titlebar_left_inset(window.is_fullscreen());

        let close_weak = cx.entity().downgrade();
        let title_bar = TitleBar::new()
            .h(px(46.))
            .pl(px(0.))
            .bg(transparent_black())
            .border_b_0()
            .on_close_window(move |_, _, cx| {
                let _ = close_weak.update(cx, |this, cx| this.close(cx));
            })
            .child(if layout.narrow {
                div()
                    .size_full()
                    .pl(px(macos_traffic_inset))
                    .pr(px(12.))
                    .bg(p.sidebar)
                    .border_b_1()
                    .border_color(p.border)
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .child(img(assets::LOGO).size(px(20.)).rounded(px(5.)))
                            .child(label("Weather", 13.5, 620.).text_color(p.text)),
                    )
                    .child(toolbar_actions)
                    .into_any_element()
            } else {
                div()
                    .size_full()
                    .flex()
                    .items_center()
                    .child(
                        div()
                            .w(px(layout.sidebar_width))
                            .h_full()
                            .flex_shrink_0()
                            .pl(px(macos_traffic_inset))
                            .pr(px(12.))
                            .bg(p.sidebar)
                            .border_r_1()
                            .border_color(p.border)
                            .flex()
                            .items_center()
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(7.))
                                    .child(img(assets::LOGO).size(px(19.)).rounded(px(5.)))
                                    .child(label("天气", 13., 600.).text_color(p.text_secondary)),
                            ),
                    )
                    .child(
                        div()
                            .flex_1()
                            .h_full()
                            .px(px(20.))
                            .flex()
                            .items_center()
                            .justify_end()
                            .child(toolbar_actions),
                    )
                    .into_any_element()
            });

        // Only dim subtly if a slow network switch takes > 140ms, avoiding fast-switch flicker.
        let slow_pending = self
            .pending_since
            .is_some_and(|t| t.elapsed() >= Duration::from_millis(140))
            && self.display.weather.is_some();
        if self.pending_since.is_some() && !slow_pending {
            window.request_animation_frame();
        }
        let content_dim = gpui_kit::base::motion::transition(
            "station-content-dim",
            if slow_pending { 0.88_f32 } else { 1.0_f32 },
            gpui_kit::base::motion::Transition::new(
                anim_speed.scale_duration(Duration::from_millis(150)),
            )
            .reduced_motion(gpui_kit::base::motion::ReducedMotion::Continue),
            window,
            cx,
        );

        let now = Instant::now();
        let (turn_frame, turn_direction, outgoing_ghost) = if let Some(turn) = &self.page_turn {
            let f = turn.sample(now, anim_speed, cx.reduce_motion());
            if f.running {
                window.request_animation_frame();
                (f, turn.direction, turn.outgoing.clone())
            } else {
                (page_motion::PageTurnFrame::settled(), turn.direction, None)
            }
        } else {
            (page_motion::PageTurnFrame::settled(), 1.0, None)
        };
        if !turn_frame.running {
            self.page_turn = None;
        }
        let enter_opacity = turn_frame.incoming_opacity * content_dim;

        let weather_content = (!empty).then(|| {
            weather_view::render(
                weather_view::RenderInput {
                    snapshot: self.display.weather.as_ref(),
                    station: self.display.station.as_deref(),
                    loading,
                    layout,
                    palette: p,
                    animation_speed: anim_speed,
                },
                self.forecast_scroll.clone(),
                chart_view::RecentChart(self.charts.clone()).into_any_element(),
                window,
                cx,
            )
        });

        let radar_section = (!empty).then(|| self.image_resources(window, cx));
        let daily_section = div()
            .id("daily-chart-slot")
            .min_w_0()
            .mt(px(16.))
            .child(self.charts.clone());

        let banner_error = self
            .display
            .mutation_error
            .as_ref()
            .map(|e| format!("操作未生效：{e}"))
            .or_else(|| self.display.preference_error.clone())
            .or_else(|| {
                self.display
                    .error
                    .clone()
                    .filter(|_| self.display.weather.is_some())
            });
        let banner_presence =
            gpui_kit::base::motion::Presence::new("error-banner-presence", banner_error.is_some())
                .transition(gpui_kit::base::motion::Transition::new(
                    anim_speed.scale_duration(Duration::from_millis(180)),
                ))
                .sample(window, cx);

        let image_presence = gpui_kit::base::motion::Presence::new(
            "image-viewer-presence",
            self.image_trigger.is_some(),
        )
        .transition(gpui_kit::base::motion::Transition::new(
            anim_speed.scale_duration(Duration::from_millis(200)),
        ))
        .sample(window, cx);

        div()
            .relative()
            .size_full()
            .bg(p.bg)
            .text_color(p.text)
            .font(style::body_font())
            .flex()
            .flex_col()
            .child(
                // Full-window multi-stop atmospheric sky wash behind sidebar vibrancy & canvas
                div()
                    .absolute()
                    .inset_0()
                    .child(weather_material::atmosphere(p)),
            )
            .child(title_bar)
            .when(closing, |d| {
                d.child(
                    div()
                        .px(px(16.))
                        .py(px(8.))
                        .bg(p.fill_subtle)
                        .border_b_1()
                        .border_color(p.border)
                        .child(
                            label("正在安全关闭并等待后台任务完成…", 12., 450.)
                                .text_color(p.text_secondary),
                        ),
                )
            })
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .when(layout.narrow, |d| d.flex_col())
                    .child(self.sidebar(layout, p, window, cx))
                    .child(if self.licenses.open {
                        self.render_licenses_page(layout, p, window, cx)
                    } else {
                        div()
                            .id("weather-scroll")
                            .track_scroll(&self.page_scroll)
                            .overflow_y_scroll()
                            .restrict_scroll_to_axis()
                            .flex_1()
                            .min_w_0()
                            .min_h_0()
                            .pt(px(if layout.narrow { 16. } else { 12. }))
                            .px(px(layout.main_padding))
                            .pb(px(if layout.narrow { 40. } else { 56. }))
                            .child(
                                div()
                                    .w_full()
                                    .max_w(px(980.))
                                    .mx_auto()
                                    .when_some(
                                        self.display
                                            .error
                                            .clone()
                                            .filter(|_| self.display.weather.is_none() && !empty),
                                        |d, error| {
                                            d.child(
                                                style::glass_card(p)
                                                    .mb(px(16.))
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(16.))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(10.))
                                                            .flex_1()
                                                            .min_w_0()
                                                            .child(
                                                                kit_icon("triangle-alert", 18.)
                                                                    .text_color(p.danger),
                                                            )
                                                            .child(
                                                                label(error, 13., 450.)
                                                                    .line_height(relative(1.5))
                                                                    .text_color(p.text),
                                                            ),
                                                    )
                                                    .child(
                                                        tactile_button(
                                                            "initial-retry",
                                                            ControlVariant::Primary,
                                                            p,
                                                            window,
                                                            cx,
                                                        )
                                                        .disabled(closing || loading)
                                                        .accessibility_label("重试")
                                                        .child("重试")
                                                        .on_click(cx.listener(
                                                            |this, _, _, cx| {
                                                                this.send(Command::Retry, cx)
                                                            },
                                                        )),
                                                    ),
                                            )
                                        },
                                    )
                                    .when(empty, |d| {
                                        let has_hidden = !self.hidden.is_empty();
                                        d.child(
                                            div()
                                                .min_h(viewport.height - px(160.))
                                                .flex()
                                                .flex_col()
                                                .items_center()
                                                .justify_center()
                                                .text_center()
                                                .child(
                                                    img(assets::EMPTY)
                                                        .w(px(188.))
                                                        .h(px(134.))
                                                        .opacity(0.92),
                                                )
                                                .child(
                                                    heading_lg(
                                                        if has_hidden {
                                                            "所有城市当前已隐藏"
                                                        } else {
                                                            "添加第一个城市"
                                                        },
                                                        24.,
                                                    )
                                                    .mt(px(20.))
                                                    .mb(px(8.)),
                                                )
                                                .child(
                                                    label(
                                                        if has_hidden {
                                                            "你可以恢复已隐藏的城市，或搜索添加新的气象站。"
                                                        } else {
                                                            "搜索全国城市、区县或气象观测站，查看实时气温、逐日趋势、空气质量与气象雷达。"
                                                        },
                                                        13.5,
                                                        420.,
                                                    )
                                                    .max_w(px(400.))
                                                    .line_height(relative(1.55))
                                                    .mb(px(24.))
                                                    .text_color(p.text_secondary),
                                                )
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(10.))
                                                        .child(
                                                            tactile_button(
                                                                "empty-add",
                                                                ControlVariant::Primary,
                                                                p,
                                                                window,
                                                                cx,
                                                            )
                                                            .h(px(36.))
                                                            .px(px(18.))
                                                            .rounded(px(10.))
                                                            .disabled(closing)
                                                            .accessibility_label("搜索城市")
                                                            .child(
                                                                div()
                                                                    .flex()
                                                                    .items_center()
                                                                    .gap(px(6.))
                                                                    .child(kit_icon("search", 14.))
                                                                    .child(label("搜索城市", 13.5, 600.)),
                                                            )
                                                            .on_click(cx.listener(
                                                                |this, _, window, cx| {
                                                                    this.open_search(window, cx)
                                                                },
                                                            )),
                                                        )
                                                        .when(has_hidden, |row| {
                                                            row.child(
                                                                tactile_button(
                                                                    "empty-restore-hidden",
                                                                    ControlVariant::Subtle,
                                                                    p,
                                                                    window,
                                                                    cx,
                                                                )
                                                                .h(px(36.))
                                                                .px(px(16.))
                                                                .rounded(px(10.))
                                                                .disabled(closing)
                                                                .accessibility_label("恢复隐藏城市")
                                                                .child(label("恢复隐藏城市", 13., 550.))
                                                                .on_click(cx.listener(
                                                                    |this, _, _, cx| {
                                                                        this.hidden.clear();
                                                                        this.send(
                                                                            Command::Hidden(
                                                                                this.hidden.clone(),
                                                                            ),
                                                                            cx,
                                                                        );
                                                                        this.send(
                                                                            Command::Reload,
                                                                            cx,
                                                                        );
                                                                    },
                                                                )),
                                                            )
                                                        }),
                                                ),
                                        )
                                    })
                                    .when(!empty, |d| {
                                        d.child(
                                            div()
                                                .relative()
                                                .when_some(
                                                    outgoing_ghost.filter(|_| {
                                                        turn_frame.running
                                                            && turn_frame.outgoing_opacity > 0.01
                                                    }),
                                                    |stage, ghost| {
                                                        stage.child(
                                                            page_motion::render_outgoing_ghost(
                                                                &ghost,
                                                                turn_frame.outgoing_offset_y,
                                                                turn_frame.outgoing_opacity,
                                                                turn_frame.velocity,
                                                                layout,
                                                                p,
                                                            ),
                                                        )
                                                    },
                                                )
                                                .child(
                                                    div()
                                                        .relative()
                                                        .top(px(turn_frame.incoming_offset_y))
                                                        .opacity(enter_opacity)
                                                        .children(weather_content)
                                                        .child(daily_section)
                                                        .child(
                                                            div()
                                                                .mt(px(16.))
                                                                .grid()
                                                                .grid_cols(if layout.narrow {
                                                                    1
                                                                } else {
                                                                    2
                                                                })
                                                                .gap(px(16.))
                                                                .children(radar_section)
                                                                .child(weather_view::climate(
                                                                    self.display.weather.as_ref(),
                                                                    p,
                                                                )),
                                                        ),
                                                )
                                                .when(
                                                    turn_frame.running && turn_frame.velocity > 0.02,
                                                    |stage| {
                                                        stage.child(
                                                            page_motion::render_motion_blur_and_speed_lines(
                                                                turn_direction,
                                                                turn_frame.velocity,
                                                                turn_frame.progress,
                                                                p,
                                                            ),
                                                        )
                                                    },
                                                ),
                                        )
                                    }),
                            )
                            .into_any_element()
                    }),
            )
            .when(banner_presence.should_render(), |root| {
                let text = banner_error.unwrap_or_default();
                let left_offset = if layout.narrow { 0. } else { layout.sidebar_width };
                let area_width = (f32::from(viewport.width) - left_offset).max(280.);
                let toast_width = (area_width - 36.).min(620.);
                let toast_left = left_offset + (area_width - toast_width) / 2.;
                let slide = (1. - banner_presence.progress) * -8.;
                root.child(
                    div()
                        .absolute()
                        .top(px(54. + slide))
                        .left(px(toast_left))
                        .w(px(toast_width))
                        .opacity(banner_presence.progress)
                        .py(px(10.))
                        .pl(px(14.))
                        .pr(px(10.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(p.warning.opacity(0.38))
                        .bg(p.card_elevated)
                        .shadow(vec![p.popover_shadow()])
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(kit_icon("triangle-alert", 15.).text_color(p.warning))
                        .child(
                            label(text, 12., 450.)
                                .flex_1()
                                .min_w_0()
                                .line_height(relative(1.45))
                                .text_color(p.text),
                        )
                        .child(
                            tactile_button("banner-retry", ControlVariant::Subtle, p, window, cx)
                                .h(px(26.))
                                .px(px(10.))
                                .disabled(closing || loading)
                                .accessibility_label("重试")
                                .child(label("重试", 11.5, 600.))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.send(Command::Retry, cx)
                                })),
                        ),
                )
            })
            .when(image_presence.should_render(), |root| {
                root.child(self.image_viewer(image_presence.progress, window, cx))
            })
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
            fonts::register(cx);
            cx.set_reduce_motion(platform::reduced_motion());
            Theme::change(ThemeMode::Light, None, cx);
            platform::install_quit_gate()
                .expect("install native quit gate before starting service");

            let base_options = TitleBar::window_options();
            let (window_handle, view) = gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(Bounds::centered(
                        None,
                        size(px(1200.), px(780.)),
                        cx,
                    ))),
                    window_min_size: Some(size(px(860.), px(600.))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("Weather".into()),
                        appears_transparent: true,
                        traffic_light_position: Some(point(px(16.), px(15.))),
                    }),
                    ..base_options
                },
                cx,
                |window, cx| {
                    let view = cx.new(|cx| Preview::new(runtime, window, cx));
                    let weak = view.downgrade();
                    window.on_window_should_close(cx, move |_, cx| {
                        let _ = weak.update(cx, |this, cx| this.close(cx));
                        false
                    });
                    view
                },
            )
            .expect("open Weather GPUI window");

            let quit_weak = view.downgrade();
            cx.on_action(move |_: &Quit, cx| {
                let _ = quit_weak.update(cx, |this, cx| this.close(cx));
            });

            let refresh_weak = view.downgrade();
            cx.on_action(move |_: &RefreshWeather, cx| {
                let _ = refresh_weak.update(cx, |this, cx| {
                    if !matches!(
                        this.display.phase,
                        Phase::Closing | Phase::Closed | Phase::Loading
                    ) {
                        this.send(Command::Retry, cx);
                    }
                });
            });

            let search_weak = view.downgrade();
            cx.on_action(move |_: &OpenSearch, cx| {
                let _ = window_handle.update(cx, |_, window, cx| {
                    if window.has_active_dialog(cx) {
                        window.close_dialog(cx);
                        return;
                    }
                    let _ = search_weak.update(cx, |this, cx| {
                        if !matches!(this.display.phase, Phase::Closing | Phase::Closed)
                            && this.image_trigger.is_none()
                        {
                            this.open_search(window, cx);
                        }
                    });
                });
            });

            let settings_weak = view.downgrade();
            cx.on_action(move |_: &OpenSettings, cx| {
                let _ = window_handle.update(cx, |_, window, cx| {
                    if window.has_active_dialog(cx) {
                        window.close_dialog(cx);
                        return;
                    }
                    let _ = settings_weak.update(cx, |this, cx| {
                        if !matches!(this.display.phase, Phase::Closing | Phase::Closed)
                            && this.image_trigger.is_none()
                        {
                            this.open_settings(window, cx);
                        }
                    });
                });
            });

            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("ctrl-q", Quit, None),
                KeyBinding::new("cmd-r", RefreshWeather, None),
                KeyBinding::new("ctrl-r", RefreshWeather, None),
                KeyBinding::new("cmd-k", OpenSearch, None),
                KeyBinding::new("ctrl-k", OpenSearch, None),
                KeyBinding::new("cmd-,", OpenSettings, None),
                KeyBinding::new("ctrl-,", OpenSettings, None),
            ]);
            cx.set_menus(vec![Menu::new("Weather").items([
                MenuItem::action("搜索城市…", OpenSearch),
                MenuItem::action("刷新天气", RefreshWeather),
                MenuItem::separator(),
                MenuItem::action("设置…", OpenSettings),
                MenuItem::separator(),
                MenuItem::action("退出 Weather", Quit),
            ])]);
            drop(view);
            cx.activate(true);
        });
    Ok(())
}

#[cfg(test)]
mod titlebar_tests {
    use super::titlebar_toolbar_actions;
    use crate::style::{Palette, icon_button};
    use gpui_kit::{
        Context, Hitbox, HitboxBehavior, InteractiveElement, IntoElement, Modifiers, MouseButton,
        MouseDownEvent, ParentElement, PlatformInput, Render, Styled, TestAppContext,
        VisualTestContext, Window, WindowControlArea, canvas, component::TitleBar, div, point, px,
    };
    use std::{
        cell::{Cell, RefCell},
        rc::Rc,
    };
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    #[gpui_kit::test]
    fn titlebar_toolbar_consumes_press_and_clicks_without_caption_hit(cx: &mut TestAppContext) {
        struct Toolbar {
            clicks: Rc<Cell<usize>>,
            drag_hitbox: Rc<RefCell<Option<Hitbox>>>,
        }

        impl Render for Toolbar {
            fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
                let clicks = self.clicks.clone();
                let drag_hitbox = self.drag_hitbox.clone();
                TitleBar::new().h(px(46.)).child(
                    div()
                        .relative()
                        .size_full()
                        .flex()
                        .items_center()
                        .justify_end()
                        // The platform callback is private. Register an observable native drag
                        // hitbox beneath the actions, in the same drag region as TitleBar's #bar.
                        .child(
                            canvas(
                                |bounds, window, _| {
                                    window.insert_hitbox(bounds, HitboxBehavior::Normal)
                                },
                                move |_, hitbox, window, _| {
                                    window.insert_window_control_hitbox(
                                        WindowControlArea::Drag,
                                        hitbox.clone(),
                                    );
                                    *drag_hitbox.borrow_mut() = Some(hitbox);
                                },
                            )
                            .absolute()
                            .size_full(),
                        )
                        .child(
                            titlebar_toolbar_actions().child(
                                icon_button(
                                    "toolbar-refresh",
                                    "refresh-cw",
                                    15.,
                                    Palette::new(false, WeatherAtmosphere::Unknown),
                                    window,
                                    cx,
                                )
                                .debug_selector(|| "toolbar-button".to_string())
                                .on_click(move |_, _, _| clicks.set(clicks.get() + 1)),
                            ),
                        ),
                )
            }
        }

        cx.update(gpui_kit::init);
        let clicks = Rc::new(Cell::new(0));
        let drag_hitbox = Rc::new(RefCell::new(None));
        let window = cx.add_window(|_, _| Toolbar {
            clicks: clicks.clone(),
            drag_hitbox: drag_hitbox.clone(),
        });
        let mut cx = VisualTestContext::from_window(window.into(), cx);
        cx.update(|window, cx| window.draw(cx).clear(cx));
        let button = cx.debug_bounds("toolbar-button").unwrap().center();
        for (position, hits_drag) in [
            (point(button.x - px(100.), button.y), true),
            (button, false),
        ] {
            cx.simulate_mouse_move(position, None, Modifiers::default());
            cx.update(|window, _| {
                // This checks the full hit-test ID set used by native window controls,
                // including hits that block_mouse_except_scroll would only hide from hover.
                assert_eq!(
                    drag_hitbox
                        .borrow()
                        .as_ref()
                        .unwrap()
                        .should_handle_scroll(window),
                    hits_drag,
                );
            });
        }
        let result = cx.update(|window, cx| {
            window.dispatch_event(
                PlatformInput::MouseDown(MouseDownEvent {
                    position: button,
                    button: MouseButton::Left,
                    modifiers: Modifiers::default(),
                    click_count: 1,
                    first_mouse: false,
                }),
                cx,
            )
        });
        assert!(!result.propagate);
        assert_eq!(clicks.get(), 0);
        cx.simulate_mouse_up(button, MouseButton::Left, Modifiers::default());
        assert_eq!(clicks.get(), 1);
    }
}

#[cfg(test)]
mod status_tests {
    use super::{DisplayState, Phase, connection_status};
    use crate::style::Palette;
    use weather_gui_core::presentation::weather::WeatherAtmosphere;

    #[test]
    fn connection_status_stays_quiet_when_connected_and_surfaces_anomalies() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Unknown);
            let connected = DisplayState {
                connection: "connected".into(),
                ready: true,
                phase: Phase::Ready,
                ..Default::default()
            };
            assert_eq!(
                connection_status(&connected, p),
                ("已连接", p.success, false)
            );

            for (conn, text, color) in [
                ("connecting", "连接中", p.warning),
                ("failed", "连接失败", p.danger),
            ] {
                let s = DisplayState {
                    connection: conn.into(),
                    phase: Phase::Ready,
                    ..Default::default()
                };
                assert_eq!(connection_status(&s, p), (text, color, true));
            }
        }
    }

    #[test]
    fn closing_statuses_remain_explicit() {
        let p = Palette::new(false, WeatherAtmosphere::Unknown);
        let mut s = DisplayState {
            connection: "connected".into(),
            phase: Phase::Closing,
            ..Default::default()
        };
        assert_eq!(connection_status(&s, p), ("正在关闭", p.muted, true));
        s.phase = Phase::Closed;
        assert_eq!(connection_status(&s, p), ("已关闭", p.muted, true));
    }
}
