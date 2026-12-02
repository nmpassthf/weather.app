//! Apple Weather-inspired station sidebar, Spotlight-style city search with live preview,
//! and inset-grouped station list management with spring reorder physics.
use super::*;
use gpui_kit::base::Disableable;
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants as _},
    dialog::DialogEntrance,
    input::Input,
    switch::Switch,
    tooltip::Tooltip,
};

fn visible_stations<'a>(
    config: Option<&'a weather_schema::AppConfig>,
    hidden: &'a HashSet<String>,
) -> impl Iterator<Item = &'a StationConfig> {
    config
        .into_iter()
        .flat_map(|c| c.stations.iter())
        .filter(|s| s.enabled && !hidden.contains(&s.name))
}

impl Preview {
    pub(super) fn visible_stations(&self) -> impl Iterator<Item = &StationConfig> {
        visible_stations(self.display.config.as_ref(), &self.hidden)
    }

    pub(super) fn sidebar(
        &self,
        layout: style::Layout,
        p: style::Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use style::{ControlVariant, kit_icon, label, mix, tabular, tactile_button};

        let disabled =
            self.display.busy || matches!(self.display.phase, Phase::Closing | Phase::Closed);
        let selected_station = self
            .pending_station
            .as_ref()
            .or(self.display.station.as_ref());
        let stations_vec: Vec<_> = self.visible_stations().collect();
        let selected_index = stations_vec
            .iter()
            .position(|station| selected_station == Some(&station.name));

        let selection = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
        let measured_selection = selection.clone();
        let pill_speed = self.display.animation_speed;

        div()
            .id("station-sidebar")
            .w(px(layout.sidebar_width))
            .flex_shrink_0()
            .min_h_0()
            .bg(p.sidebar)
            .border_r_1()
            .border_color(p.border)
            .flex()
            .flex_col()
            .when(layout.narrow, |d| {
                d.w_full()
                    .h_auto()
                    .border_r_0()
                    .border_b_1()
                    .px(px(14.))
                    .py(px(10.))
            })
            .when(!layout.narrow, |d| {
                // Recessed Spotlight-like search bar trigger
                d.child(
                    div()
                        .px(px(12.))
                        .pt(px(6.))
                        .pb(px(10.))
                        .child(
                            tactile_button(
                                "sidebar-search-field",
                                ControlVariant::Subtle,
                                p,
                                window,
                                cx,
                            )
                            .w_full()
                            .h(px(32.))
                            .px(px(10.))
                            .rounded(px(8.))
                            .disabled(disabled)
                            .accessibility_label("搜索城市或气象站")
                            .child(
                                div()
                                    .w_full()
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(7.))
                                            .min_w_0()
                                            .child(kit_icon("search", 13.5).text_color(p.muted))
                                            .child(
                                                label("搜索城市或站点", 12.5, 450.)
                                                    .text_color(p.muted)
                                                    .truncate(),
                                            ),
                                    )
                                    .child(
                                        label(crate::platform::shortcut_hint("K"), 10.5, 500.)
                                            .px(px(5.))
                                            .py(px(2.))
                                            .rounded(px(4.))
                                            .bg(p.fill_subtle)
                                            .text_color(p.muted),
                                    ),
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_search(window, cx)),
                            ),
                        ),
                )
            })
            .child(
                div()
                    .id("station-scroll")
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(12.))
                    .pb(px(12.))
                    .when(layout.narrow, |d| {
                        d.flex_none().p_0().overflow_x_scroll().overflow_y_hidden()
                    })
                    .child(
                        div()
                            .relative()
                            .on_children_prepainted(move |children, window, cx| {
                                if let Some(target) =
                                    selected_index.and_then(|index| children.get(index + 1))
                                {
                                    let local = target.origin - children[0].origin;
                                    // Critically damped Apple spring scaled by user animation speed
                                    let pill_travel =
                                        !cx.reduce_motion() && !pill_speed.is_disabled();
                                    let motion = gpui_kit::base::motion::Spring::new(
                                        pill_speed.scale_duration(Duration::from_millis(280)),
                                    )
                                    .with_epsilon(0.5)
                                    .with_travel(pill_travel);
                                    let x = gpui_kit::base::motion::spring(
                                        "station-pill-x",
                                        local.x,
                                        motion,
                                        window,
                                        cx,
                                    );
                                    let y = gpui_kit::base::motion::spring(
                                        "station-pill-y",
                                        local.y,
                                        motion,
                                        window,
                                        cx,
                                    );
                                    let width = gpui_kit::base::motion::spring(
                                        "station-pill-w",
                                        target.size.width,
                                        motion,
                                        window,
                                        cx,
                                    );
                                    let height = gpui_kit::base::motion::spring(
                                        "station-pill-h",
                                        target.size.height,
                                        motion,
                                        window,
                                        cx,
                                    );
                                    measured_selection
                                        .set(Some(Bounds::new(point(x, y), size(width, height))));
                                }
                            })
                            .id("station-list")
                            .flex()
                            .flex_col()
                            .gap(px(4.))
                            .when(layout.narrow, |d| d.flex_row().gap(px(8.)))
                            .child(
                                canvas(
                                    |_, _, _| (),
                                    move |bounds, _, window, _| {
                                        if let Some(selected) = selection.get() {
                                            let rect = Bounds::new(
                                                bounds.origin + selected.origin,
                                                selected.size,
                                            );
                                            let pill_bg = if p.dark {
                                                mix(p.card_elevated, p.accent, 0.16)
                                            } else {
                                                p.card_elevated
                                            };
                                            let pill_border = if p.dark {
                                                p.accent.opacity(0.32)
                                            } else {
                                                p.border_strong
                                            };
                                            window.paint_quad(
                                                fill(rect, pill_bg)
                                                    .corner_radii(Corners::all(px(12.)))
                                                    .border_widths(px(1.))
                                                    .border_color(pill_border),
                                            );
                                        }
                                    },
                                )
                                .absolute()
                                .inset_0(),
                            )
                            .children(stations_vec.iter().enumerate().map(|(index, station)| {
                                let name = station.name.clone();
                                let selected = selected_station.map(String::as_str) == Some(&name);
                                let snapshot = self.display.summaries.get(&name);
                                let desc_raw = weather_view::description(snapshot);
                                let description = desc_raw.unwrap_or("—").to_owned();
                                let temperature = weather_view::value(
                                    snapshot
                                        .and_then(|s| s.real.as_ref())
                                        .and_then(|r| r.temperature),
                                    "°",
                                    0,
                                );
                                let range = weather_view::compact_high_low(snapshot);
                                let asset = weather_gui_core::presentation::weather::weather_asset(
                                    desc_raw,
                                );

                                let focus = window
                                    .use_keyed_state(("station-focus", index), cx, |_, cx| {
                                        cx.focus_handle()
                                    })
                                    .read(cx)
                                    .clone();
                                let kb_focus =
                                    focus.is_focused(window) && window.last_input_was_keyboard();

                                gpui_kit::base::Button::new(("station", index))
                                    .track_focus(&focus)
                                    .disabled(disabled)
                                    .styles(|s| s.disabled(|d| d.opacity(0.42).cursor_default()))
                                    .relative()
                                    .w_full()
                                    .px(px(13.))
                                    .py(px(10.))
                                    .rounded(px(12.))
                                    .bg(transparent_black())
                                    .cursor_pointer()
                                    .when(kb_focus, |b| {
                                        b.border_2().border_color(p.accent.opacity(0.65))
                                    })
                                    .when(!selected, |b| {
                                        b.hover(move |s| s.bg(p.fill_subtle))
                                            .active(move |s| s.bg(p.fill_active))
                                    })
                                    .when(selected, |b| b.active(|s| s.opacity(0.86)))
                                    .when(layout.narrow, |b| b.w(px(172.)).flex_shrink_0())
                                    .accessibility_label(format!(
                                        "{name}，天气 {description}，实时气温 {temperature}，{range}"
                                    ))
                                    .child(
                                        div()
                                            .w_full()
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .items_baseline()
                                                    .justify_between()
                                                    .gap(px(8.))
                                                    .child(
                                                        label(
                                                            name.clone(),
                                                            14.,
                                                            if selected { 510. } else { 430. },
                                                        )
                                                        .min_w_0()
                                                        .text_ellipsis()
                                                        .text_color(p.text),
                                                    )
                                                    .child(
                                                        tabular(temperature, 23., 300.)
                                                            .line_height(relative(1.0))
                                                            .flex_shrink_0()
                                                            .text_color(p.text),
                                                    ),
                                            )
                                            .child(
                                                div()
                                                    .w_full()
                                                    .flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap(px(6.))
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(5.))
                                                            .min_w_0()
                                                            .child(
                                                                img(asset)
                                                                    .size(px(15.))
                                                                    .flex_shrink_0()
                                                                    .object_fit(ObjectFit::Contain),
                                                            )
                                                            .child(
                                                                label(description, 11.5, 450.)
                                                                    .min_w_0()
                                                                    .text_ellipsis()
                                                                    .text_color(p.text_secondary),
                                                            ),
                                                    )
                                                    .child(
                                                        tabular(range, 11., 450.)
                                                            .flex_shrink_0()
                                                            .text_color(p.muted),
                                                    ),
                                            ),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(Command::Select(name.clone()), cx)
                                    }))
                            }))
                            .when(layout.narrow, |row| {
                                row.child(
                                    tactile_button(
                                        "narrow-manage-stations",
                                        ControlVariant::Subtle,
                                        p,
                                        window,
                                        cx,
                                    )
                                    .h(px(56.))
                                    .px(px(14.))
                                    .rounded(px(12.))
                                    .disabled(disabled)
                                    .accessibility_label("编辑城市列表")
                                    .child(label("编辑列表", 12., 580.).text_color(p.accent))
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.open_stations(window, cx)
                                    })),
                                )
                            }),
                    ),
            )
            .when(!layout.narrow, |d| {
                let count = stations_vec.len();
                let hidden_count = self.hidden.len();
                d.child(
                    div()
                        .px(px(14.))
                        .py(px(9.))
                        .border_t_1()
                        .border_color(p.border)
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            label(
                                if hidden_count > 0 {
                                    format!("{count} 个城市 · {hidden_count} 已隐藏")
                                } else {
                                    format!("{count} 个城市")
                                },
                                11.,
                                450.,
                            )
                            .text_color(p.muted),
                        )
                        .child(
                            tactile_button(
                                "sidebar-footer-manage",
                                ControlVariant::Ghost,
                                p,
                                window,
                                cx,
                            )
                            .h(px(24.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .disabled(disabled)
                            .accessibility_label("编辑城市列表")
                            .child(
                                label("编辑列表", 11.5, 550.).text_color(p.accent),
                            )
                            .on_click(
                                cx.listener(|this, _, window, cx| this.open_stations(window, cx)),
                            ),
                        ),
                )
            })
    }

    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(
            Command::Search(self.search_input.read(cx).value().to_string()),
            cx,
        );
        let weak = cx.entity().downgrade();
        let previous = self.display.station.clone();
        let search_input = self.search_input.clone();
        let initial_focus = std::cell::Cell::new(true);
        window.open_dialog(cx, move |dialog, window, cx| {
            if initial_focus.replace(false) {
                search_input.update(cx, |input, cx| input.focus(window, cx));
            }
            let content = weak
                .update(cx, |this, cx| this.search_content(window, cx))
                .ok();
            dialog
                .title("搜索城市")
                .font(style::body_font())
                .entrance(DialogEntrance::FadeSlide)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(560.))
                .children(content)
                .on_close({
                    let weak = weak.clone();
                    let previous = previous.clone();
                    move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            let added_preview = this.preview_station.as_ref().is_some_and(|name| {
                                this.display
                                    .config
                                    .as_ref()
                                    .is_some_and(|c| c.stations.iter().any(|s| &s.name == name))
                            });
                            this.preview_station = None;
                            this.send(Command::Search(String::new()), cx);
                            if !added_preview {
                                this.send(Command::RestoreSelection(previous.clone()), cx);
                            }
                        });
                    }
                })
        });
    }

    fn search_content(&mut self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use style::{ControlVariant, kit_icon, label, tactile_button};

        let p = style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        let current_query = self.search_input.read(cx).value().as_ref() == self.display.query;
        let query_empty = self.search_input.read(cx).value().trim().is_empty();
        let configured = self
            .display
            .config
            .as_ref()
            .map(|c| c.stations.clone())
            .unwrap_or_default();

        let status_hint = if self.display.searching {
            "正在搜索气象站点…".to_owned()
        } else if query_empty {
            "输入城市、区县或气象站名称（如：北京、杭州、徐家汇）".to_owned()
        } else if self.display.search.is_empty() {
            "未找到匹配的站点，请尝试更简短的城市名称".to_owned()
        } else {
            format!(
                "找到 {} 个站点 · 点击行可实时预览天气",
                self.display.search.len()
            )
        };

        div()
            .max_h(px(480.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(Input::new(&self.search_input))
            .child(label(status_hint, 12., 450.).text_color(p.muted))
            .when_some(
                self.display
                    .mutation_error
                    .as_ref()
                    .or(self.display.error.as_ref())
                    .cloned(),
                |d, error| {
                    d.child(
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .bg(p.danger.opacity(0.10))
                            .text_color(p.danger)
                            .child(label(error, 12., 450.)),
                    )
                },
            )
            .child(
                div()
                    .id("search-results")
                    .max_h(px(230.))
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(4.))
                    .children(
                        self.display
                            .search
                            .iter()
                            .filter(|_| current_query)
                            .enumerate()
                            .map(|(index, station)| {
                                let name = station.name.clone();
                                let preview_name = name.clone();
                                let add_name = name.clone();
                                let is_previewing =
                                    self.preview_station.as_deref() == Some(name.as_str());
                                let exists = configured.iter().any(|s| s.name == name);
                                let is_hidden = self.hidden.contains(&name);
                                let unhide_name = name.clone();
                                let mut next_stations = configured.clone();
                                if !exists {
                                    next_stations.push(StationConfig {
                                        name: name.clone(),
                                        enabled: true,
                                    });
                                }
                                let region = [station.province.as_str(), station.city.as_str()]
                                    .into_iter()
                                    .map(str::trim)
                                    .filter(|s| !s.is_empty())
                                    .fold(Vec::<&str>::new(), |mut acc, item| {
                                        if !acc.contains(&item) {
                                            acc.push(item);
                                        }
                                        acc
                                    })
                                    .join(" · ");

                                div()
                                    .px(px(12.))
                                    .py(px(8.))
                                    .rounded(px(10.))
                                    .border_1()
                                    .border_color(if is_previewing {
                                        p.accent.opacity(0.45)
                                    } else {
                                        p.border
                                    })
                                    .bg(if is_previewing {
                                        p.accent_soft
                                    } else {
                                        p.fill_subtle
                                    })
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(10.))
                                    .child(
                                        gpui_kit::base::Button::new(("preview-row", index))
                                            .disabled(self.display.busy)
                                            .flex_1()
                                            .min_w_0()
                                            .justify_start()
                                            .cursor_pointer()
                                            .accessibility_label(format!("预览 {name}"))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_baseline()
                                                    .gap(px(8.))
                                                    .min_w_0()
                                                    .child(
                                                        label(name.clone(), 13.5, 600.)
                                                            .text_color(p.text)
                                                            .truncate(),
                                                    )
                                                    .when(!region.is_empty(), |d| {
                                                        d.child(
                                                            label(region, 11.5, 430.)
                                                                .text_color(p.muted)
                                                                .truncate(),
                                                        )
                                                    }),
                                            )
                                            .on_click(cx.listener(move |this, _, _, cx| {
                                                this.preview_station = Some(preview_name.clone());
                                                this.send(
                                                    Command::Select(preview_name.clone()),
                                                    cx,
                                                );
                                            })),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .flex_shrink_0()
                                            .when(!is_previewing, |d| {
                                                let preview_btn_name = name.clone();
                                                d.child(
                                                    tactile_button(
                                                        ("preview", index),
                                                        ControlVariant::Ghost,
                                                        p,
                                                        window,
                                                        cx,
                                                    )
                                                    .h(px(26.))
                                                    .px(px(9.))
                                                    .disabled(self.display.busy)
                                                    .child(
                                                        label("预览", 11.5, 550.)
                                                            .text_color(p.text_secondary),
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.preview_station =
                                                            Some(preview_btn_name.clone());
                                                        this.send(
                                                            Command::Select(
                                                                preview_btn_name.clone(),
                                                            ),
                                                            cx,
                                                        );
                                                    })),
                                                )
                                            })
                                            .child(if exists && is_hidden {
                                                tactile_button(
                                                    ("unhide-search", index),
                                                    ControlVariant::Subtle,
                                                    p,
                                                    window,
                                                    cx,
                                                )
                                                .h(px(26.))
                                                .px(px(10.))
                                                .disabled(self.display.busy)
                                                .accessibility_label(format!(
                                                    "取消隐藏 {unhide_name}"
                                                ))
                                                .child(
                                                    label("取消隐藏", 11.5, 600.)
                                                        .text_color(p.accent),
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.preview_station =
                                                        Some(unhide_name.clone());
                                                    this.hidden.remove(&unhide_name);
                                                    this.send(
                                                        Command::Hidden(this.hidden.clone()),
                                                        cx,
                                                    );
                                                    this.send(
                                                        Command::Select(unhide_name.clone()),
                                                        cx,
                                                    );
                                                }))
                                                .into_any_element()
                                            } else if exists {
                                                div()
                                                    .flex()
                                                    .items_center()
                                                    .gap(px(4.))
                                                    .px(px(9.))
                                                    .py(px(4.))
                                                    .rounded(px(7.))
                                                    .bg(p.success.opacity(0.12))
                                                    .text_color(p.success)
                                                    .child(kit_icon("check", 12.))
                                                    .child(label("已添加", 11.5, 600.))
                                                    .into_any_element()
                                            } else {
                                                tactile_button(
                                                    ("add", index),
                                                    ControlVariant::Primary,
                                                    p,
                                                    window,
                                                    cx,
                                                )
                                                .h(px(26.))
                                                .px(px(10.))
                                                .disabled(self.display.busy)
                                                .accessibility_label(format!("添加 {add_name}"))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(4.))
                                                        .child(kit_icon("plus", 12.))
                                                        .child(label("添加", 11.5, 600.)),
                                                )
                                                .on_click(cx.listener(move |this, _, _, cx| {
                                                    this.preview_station = Some(add_name.clone());
                                                    if this.hidden.remove(&add_name) {
                                                        this.send(
                                                            Command::Hidden(this.hidden.clone()),
                                                            cx,
                                                        );
                                                    }
                                                    this.send(
                                                        Command::SaveStations(
                                                            next_stations.clone(),
                                                        ),
                                                        cx,
                                                    );
                                                }))
                                                .into_any_element()
                                            }),
                                    )
                            }),
                    ),
            )
            .when(self.preview_station.is_some(), |d| {
                let matching = self.preview_station.as_deref() == self.display.station.as_deref()
                    && self.display.phase == Phase::Ready;
                d.child(weather_view::render_preview(
                    matching.then_some(self.display.weather.as_ref()).flatten(),
                    self.preview_station.as_deref(),
                    !matching || self.display.phase == Phase::Loading,
                    p,
                ))
            })
            .into_any_element()
    }

    pub(super) fn open_stations(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.draft = Some(
            self.display
                .config
                .as_ref()
                .map(|c| c.stations.clone())
                .unwrap_or_default(),
        );
        let weak = cx.entity().downgrade();
        let save = weak.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let content = weak
                .update(cx, |this, cx| this.stations_content(window, cx))
                .ok();
            let busy = weak
                .upgrade()
                .is_some_and(|view| view.read(cx).display.busy);
            dialog
                .title("管理城市列表")
                .font(style::body_font())
                .entrance(DialogEntrance::FadeSlide)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(580.))
                .children(content)
                .footer(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(12.))
                        .child(
                            style::label(
                                if busy {
                                    "正在写入站点配置…"
                                } else {
                                    "排序与启停修改在点击「保存更改」后生效"
                                },
                                11.5,
                                430.,
                            )
                            .text_color(cx.theme().muted_foreground),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .child(
                                    Button::new("stations-close")
                                        .label("取消")
                                        .on_click(|_, window, cx| window.close_dialog(cx)),
                                )
                                .child(
                                    Button::new("stations-save")
                                        .primary()
                                        .label("保存更改")
                                        .disabled(busy)
                                        .on_click({
                                            let save = save.clone();
                                            move |_, window, cx| {
                                                let _ = save.update(cx, |this, cx| {
                                                    if !this.display.busy
                                                        && let Some(stations) = this.draft.clone()
                                                    {
                                                        this.send(
                                                            Command::SaveStations(stations),
                                                            cx,
                                                        );
                                                    }
                                                });
                                                window.close_dialog(cx);
                                            }
                                        }),
                                ),
                        ),
                )
        });
    }

    fn stations_content(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        use style::{ControlVariant, icon_button, kit_icon, label, tactile_button};

        let p = style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        let stations = self.draft.clone().unwrap_or_default();
        let count = stations.len();
        let hidden_count = self.hidden.len();

        div()
            .id("station-draft")
            .max_h(px(420.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(12.))
            .when_some(
                self.display
                    .mutation_error
                    .as_ref()
                    .or(self.display.error.as_ref())
                    .cloned(),
                |d, error| {
                    d.child(
                        div()
                            .px(px(12.))
                            .py(px(8.))
                            .rounded(px(8.))
                            .bg(p.danger.opacity(0.10))
                            .text_color(p.danger)
                            .child(label(format!("操作失败：{error}"), 12., 450.)),
                    )
                },
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(
                        label(format!("共 {count} 个已配置站点"), 12., 500.)
                            .text_color(p.text_secondary),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .when(hidden_count > 0, |d| {
                                d.child(
                                    tactile_button(
                                        "restore-hidden",
                                        ControlVariant::Subtle,
                                        p,
                                        window,
                                        cx,
                                    )
                                    .h(px(26.))
                                    .px(px(10.))
                                    .disabled(self.display.busy)
                                    .child(label(
                                        format!("恢复 {hidden_count} 个已隐藏城市"),
                                        11.5,
                                        550.,
                                    ))
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.hidden.clear();
                                            this.send(Command::Hidden(this.hidden.clone()), cx);
                                            this.send(Command::Reload, cx);
                                        },
                                    )),
                                )
                            })
                            .child(
                                tactile_button(
                                    "stations-jump-add",
                                    ControlVariant::Primary,
                                    p,
                                    window,
                                    cx,
                                )
                                .h(px(26.))
                                .px(px(10.))
                                .disabled(self.display.busy)
                                .accessibility_label("添加城市")
                                .tooltip(|window, cx| {
                                    Tooltip::new("跳转到搜索添加城市").build(window, cx)
                                })
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(kit_icon("plus", 12.5))
                                        .child(label("添加城市", 11.5, 600.)),
                                )
                                .on_click(cx.listener(
                                    |this, _, window, cx| {
                                        this.draft = None;
                                        window.close_dialog(cx);
                                        this.open_search(window, cx);
                                    },
                                )),
                            ),
                    ),
            )
            .when(stations.is_empty(), |d| {
                d.child(
                    div()
                        .py(px(28.))
                        .rounded(px(12.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.fill_subtle)
                        .flex()
                        .flex_col()
                        .items_center()
                        .gap(px(12.))
                        .child(
                            label("当前列表为空，保存后将清空已配置城市", 12.5, 450.)
                                .text_color(p.muted),
                        )
                        .child(
                            tactile_button(
                                "stations-empty-jump-add",
                                ControlVariant::Subtle,
                                p,
                                window,
                                cx,
                            )
                            .h(px(28.))
                            .px(px(12.))
                            .disabled(self.display.busy)
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(5.))
                                    .child(kit_icon("plus", 13.).text_color(p.accent))
                                    .child(label("搜索并添加城市", 12., 580.).text_color(p.accent)),
                            )
                            .on_click(cx.listener(
                                |this, _, window, cx| {
                                    this.draft = None;
                                    window.close_dialog(cx);
                                    this.open_search(window, cx);
                                },
                            )),
                        ),
                )
            })
            .when(!stations.is_empty(), |d| {
                d.child(
                    div()
                        .rounded(px(12.))
                        .border_1()
                        .border_color(p.border)
                        .bg(p.fill_subtle)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .children(stations.into_iter().enumerate().map(|(index, station)| {
                            let name = station.name.clone();
                            let hide_name = name.clone();
                            let motion_id = SharedString::from(format!("draft-order-{name}"));
                            let is_hidden = self.hidden.contains(&name);
                            let enabled = station.enabled;

                            div()
                                .h(px(46.))
                                .px(px(14.))
                                .flex_shrink_0()
                                .when(index > 0, |r| r.border_t_1().border_color(p.border))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(10.))
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .flex_1()
                                        .min_w_0()
                                        .child(
                                            label(name.clone(), 13.5, 580.)
                                                .text_color(if enabled && !is_hidden {
                                                    p.text
                                                } else {
                                                    p.muted
                                                })
                                                .truncate(),
                                        )
                                        .when(is_hidden, |row| {
                                            row.child(
                                                label("已隐藏", 10.5, 550.)
                                                    .px(px(6.))
                                                    .py(px(2.))
                                                    .rounded(px(5.))
                                                    .bg(p.fill_hover)
                                                    .text_color(p.muted),
                                            )
                                        })
                                        .when(!enabled, |row| {
                                            row.child(
                                                label("已停用", 10.5, 550.)
                                                    .px(px(6.))
                                                    .py(px(2.))
                                                    .rounded(px(5.))
                                                    .bg(p.warning.opacity(0.14))
                                                    .text_color(p.warning),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(6.))
                                        .flex_shrink_0()
                                        .child(
                                            Switch::new(("enabled", index))
                                                .checked(enabled)
                                                .disabled(self.display.busy)
                                                .accessibility_label(format!("启用 {name}"))
                                                .tooltip(if enabled {
                                                    "已启用（点击停用）"
                                                } else {
                                                    "已停用（点击启用）"
                                                })
                                                .on_click(cx.listener(
                                                    move |this, checked, _, cx| {
                                                        if let Some(draft) = this.draft.as_mut()
                                                            && let Some(row) = draft.get_mut(index)
                                                        {
                                                            row.enabled = *checked;
                                                        }
                                                        cx.notify();
                                                        cx.refresh_windows();
                                                    },
                                                )),
                                        )
                                        .child(
                                            icon_button(
                                                ("hide", index),
                                                if is_hidden { "eye-off" } else { "eye" },
                                                14.5,
                                                p,
                                                window,
                                                cx,
                                            )
                                            .size(px(28.))
                                            .disabled(self.display.busy)
                                            .accessibility_label(if is_hidden {
                                                "取消隐藏"
                                            } else {
                                                "隐藏"
                                            })
                                            .tooltip(move |window, cx| {
                                                Tooltip::new(if is_hidden {
                                                    "取消隐藏"
                                                } else {
                                                    "隐藏"
                                                })
                                                .build(window, cx)
                                            })
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    if !this.hidden.remove(&hide_name) {
                                                        this.hidden.insert(hide_name.clone());
                                                    }
                                                    this.send(
                                                        Command::Hidden(this.hidden.clone()),
                                                        cx,
                                                    );
                                                }),
                                            ),
                                        )
                                        .child(
                                            icon_button(
                                                ("up", index),
                                                "arrow-up",
                                                14.5,
                                                p,
                                                window,
                                                cx,
                                            )
                                            .size(px(28.))
                                            .disabled(self.display.busy || index == 0)
                                            .accessibility_label("上移")
                                            .tooltip(|window, cx| {
                                                Tooltip::new("上移").build(window, cx)
                                            })
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    if let Some(draft) = this.draft.as_mut() {
                                                        draft.swap(index, index - 1);
                                                    }
                                                    cx.notify();
                                                    cx.refresh_windows();
                                                }),
                                            ),
                                        )
                                        .child(
                                            icon_button(
                                                ("down", index),
                                                "arrow-down",
                                                14.5,
                                                p,
                                                window,
                                                cx,
                                            )
                                            .size(px(28.))
                                            .disabled(self.display.busy || index + 1 == count)
                                            .accessibility_label("下移")
                                            .tooltip(|window, cx| {
                                                Tooltip::new("下移").build(window, cx)
                                            })
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    if let Some(draft) = this.draft.as_mut() {
                                                        draft.swap(index, index + 1);
                                                    }
                                                    cx.notify();
                                                    cx.refresh_windows();
                                                }),
                                            ),
                                        )
                                        .child(
                                            icon_button(
                                                ("delete", index),
                                                "trash",
                                                14.5,
                                                p,
                                                window,
                                                cx,
                                            )
                                            .size(px(28.))
                                            .disabled(self.display.busy)
                                            .hover(move |s| {
                                                s.bg(p.danger.opacity(0.14)).text_color(p.danger)
                                            })
                                            .active(move |s| {
                                                s.bg(p.danger.opacity(0.22)).text_color(p.danger)
                                            })
                                            .accessibility_label("删除站点")
                                            .tooltip(|window, cx| {
                                                Tooltip::new("删除").build(window, cx)
                                            })
                                            .on_click(
                                                cx.listener(move |this, _, _, cx| {
                                                    if let Some(draft) = this.draft.as_mut() {
                                                        draft.remove(index);
                                                    }
                                                    cx.notify();
                                                    cx.refresh_windows();
                                                }),
                                            ),
                                        ),
                                )
                                .with_spring(
                                    motion_id,
                                    SpringAnimation::new(SpringConfig::new(460., 43., 1.))
                                        .to(px(index as f32 * 46.)),
                                    move |row, y| row.relative().top(y - px(index as f32 * 46.)),
                                )
                        })),
                )
            })
            .into_any_element()
    }
}

#[cfg(test)]
mod parity_tests {
    use super::visible_stations;
    use std::collections::HashSet;
    use weather_schema::StationConfig;

    #[test]
    fn production_visibility_drives_empty_state_and_navigation_in_config_order() {
        let config = weather_schema::AppConfig {
            stations: vec![
                StationConfig {
                    name: "北京".into(),
                    enabled: true,
                },
                StationConfig {
                    name: "上海".into(),
                    enabled: false,
                },
                StationConfig {
                    name: "广州".into(),
                    enabled: true,
                },
            ],
            ..Default::default()
        };
        let mut hidden = HashSet::new();
        assert_eq!(
            visible_stations(Some(&config), &hidden)
                .map(|s| s.name.as_str())
                .collect::<Vec<_>>(),
            ["北京", "广州"]
        );
        hidden.insert("北京".into());
        assert_eq!(
            visible_stations(Some(&config), &hidden)
                .next()
                .unwrap()
                .name,
            "广州"
        );
        hidden.insert("广州".into());
        assert!(visible_stations(Some(&config), &hidden).next().is_none());
        assert!(visible_stations(None, &hidden).next().is_none());
        hidden.clear();
        assert_eq!(visible_stations(Some(&config), &hidden).count(), 2);
    }
}
