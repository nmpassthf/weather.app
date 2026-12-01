//! Station drafts are separate from committed engine configuration.
use super::*;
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
        layout: legacy_style::Layout,
        p: legacy_style::Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        use legacy_style::{ShellControl, icon, kicker, label, mix, shell_button};
        let disabled =
            self.display.busy || matches!(self.display.phase, Phase::Closing | Phase::Closed);
        let selected_station = self
            .pending_station
            .as_ref()
            .or(self.display.station.as_ref());
        let selected_index = self
            .visible_stations()
            .position(|station| selected_station == Some(&station.name));
        let selection = std::rc::Rc::new(std::cell::Cell::new(None::<Bounds<Pixels>>));
        let measured_selection = selection.clone();
        div()
            .id("station-sidebar")
            .w(px(224.))
            .flex_shrink_0()
            .min_h_0()
            .mt(px(8.))
            .overflow_y_scroll()
            .pt(px(23.))
            .pr(px(16.))
            .pb(px(20.))
            .pl(px(22.))
            .border_r_1()
            .border_color(p.line)
            .bg(p.bg_deep.opacity(0.56))
            .flex()
            .flex_col()
            .when(layout.narrow, |d| {
                d.w_full()
                    .h_auto()
                    .mt(px(7.))
                    .border_r_0()
                    .border_b_1()
                    .flex_row()
                    .items_center()
                    .px(px(16.))
                    .py(px(12.))
                    .gap(px(10.))
                    .overflow_x_scroll()
            })
            .when(!layout.narrow, |d| d.child(kicker("我的城市", p)))
            .child(
                div()
                    .relative()
                    .on_children_prepainted(move |children, window, cx| {
                        if let Some(target) =
                            selected_index.and_then(|index| children.get(index + 1))
                        {
                            let local = target.origin - children[0].origin;
                            let motion = gpui_kit::base::motion::Spring::new(
                                std::time::Duration::from_millis(320),
                            )
                            .with_epsilon(0.1);
                            let x = gpui_kit::base::motion::spring(
                                "selection-x",
                                local.x,
                                motion,
                                window,
                                cx,
                            );
                            let y = gpui_kit::base::motion::spring(
                                "selection-y",
                                local.y,
                                motion,
                                window,
                                cx,
                            );
                            let width = gpui_kit::base::motion::spring(
                                "selection-width",
                                target.size.width,
                                motion,
                                window,
                                cx,
                            );
                            let height = gpui_kit::base::motion::spring(
                                "selection-height",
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
                    .gap(px(5.))
                    .my(px(15.))
                    .border_l_1()
                    .border_color(p.line_strong)
                    .when(layout.narrow, |d| d.flex_row().gap(px(7.)).m_0().border_0())
                    .child(
                        canvas(
                            |_, _, _| (),
                            move |bounds, _, window, _| {
                                if let Some(selected) = selection.get() {
                                    let selected =
                                        Bounds::new(bounds.origin + selected.origin, selected.size);
                                    let radii = if layout.narrow {
                                        Corners::all(px(13.))
                                    } else {
                                        Corners {
                                            top_left: px(0.),
                                            bottom_left: px(0.),
                                            top_right: px(14.),
                                            bottom_right: px(14.),
                                        }
                                    };
                                    window.paint_quad(
                                        fill(selected, p.accent_soft.opacity(0.86))
                                            .corner_radii(radii)
                                            .border_widths(px(1.))
                                            .border_color(p.accent.opacity(0.15)),
                                    );
                                    let marker = if layout.narrow {
                                        Bounds::new(
                                            point(
                                                selected.left() + px(14.),
                                                selected.bottom() - px(3.),
                                            ),
                                            size(
                                                (selected.size.width - px(28.)).max(px(0.)),
                                                px(3.),
                                            ),
                                        )
                                    } else {
                                        Bounds::new(
                                            point(selected.left(), selected.top() + px(13.)),
                                            size(
                                                px(3.),
                                                (selected.size.height - px(26.)).max(px(0.)),
                                            ),
                                        )
                                    };
                                    window.paint_quad(fill(marker, p.accent).corner_radii(px(3.)));
                                }
                            },
                        )
                        .absolute()
                        .inset_0(),
                    )
                    .children(self.visible_stations().enumerate().map(|(index, station)| {
                        let name = station.name.clone();
                        let selected = selected_station.map(String::as_str) == Some(&name);
                        let snapshot = self.display.summaries.get(&name);
                        let description = weather_view::description(snapshot)
                            .unwrap_or("—")
                            .to_owned();
                        let temperature = weather_view::value(
                            snapshot
                                .and_then(|s| s.real.as_ref())
                                .and_then(|r| r.temperature),
                            "°",
                            1,
                        );
                        let range = weather_view::high_low(snapshot);
                        let muted = if selected {
                            mix(p.accent, p.muted, 0.48)
                        } else {
                            p.muted
                        };
                        let control = ShellControl::Station {
                            selected,
                            narrow: layout.narrow,
                        };
                        shell_button(("station", index), p, control, window, cx)
                            .disabled(disabled)
                            .when(disabled, |b| b.opacity(0.42))
                            .relative()
                            .w_full()
                            .min_h(px(82.))
                            .ml(px(-1.))
                            .py(px(12.))
                            .pl(px(15.))
                            .pr(px(13.))
                            .rounded(px(14.))
                            .rounded_tl(px(0.))
                            .rounded_bl(px(0.))
                            .border_0()
                            .bg(transparent_black())
                            .when(selected, |b| b.hover(|style| style.bg(transparent_black())))
                            .when(layout.narrow, |b| b.w(px(176.)).ml_0().rounded(px(13.)))
                            .accessibility_label(format!(
                                "{name}，天气 {description}，实时气温 {temperature}，{range}"
                            ))
                            .child(
                                div()
                                    .relative()
                                    .w_full()
                                    .flex()
                                    .flex_col()
                                    .gap(px(7.))
                                    .child(
                                        label(name.clone(), 13., 750.)
                                            .text_color(if selected { p.accent } else { p.text })
                                            .text_ellipsis(),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(4.))
                                            .child(
                                                div()
                                                    .flex()
                                                    .items_baseline()
                                                    .justify_between()
                                                    .gap(px(8.))
                                                    .child(
                                                        label(description, 11., 650.)
                                                            .min_w_0()
                                                            .text_ellipsis()
                                                            .text_color(muted),
                                                    )
                                                    .child(
                                                        label(temperature, 14., 780.)
                                                            .flex_shrink_0()
                                                            .text_color(if selected {
                                                                p.accent
                                                            } else {
                                                                p.text
                                                            }),
                                                    ),
                                            )
                                            .child(
                                                label(range, 10., 400.)
                                                    .text_ellipsis()
                                                    .text_color(muted),
                                            ),
                                    ),
                            )
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.send(Command::Select(name.clone()), cx)
                            }))
                    })),
            )
            .child(
                shell_button("sidebar-add", p, ShellControl::AddStation, window, cx)
                    .disabled(disabled)
                    .when(disabled, |b| b.opacity(0.42))
                    .w_full()
                    .p(px(11.))
                    .rounded(px(13.))
                    .rounded_tl(px(4.))
                    .border_dashed()
                    .border_color(p.line_strong)
                    .bg(transparent_black())
                    .text_color(p.muted)
                    .when(layout.narrow, |b| b.w(px(120.)))
                    .accessibility_label("添加城市")
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(7.))
                            .child(icon("plus", 16.))
                            .child(label("添加城市", 13., 650.)),
                    )
                    .on_click(cx.listener(|this, _, window, cx| this.open_search(window, cx))),
            )
    }
    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(
            Command::Search(self.search_input.read(cx).value().to_string()),
            cx,
        );
        let weak = cx.entity().downgrade();
        let previous = self.display.station.clone();
        window.open_dialog(cx, move |dialog, _, cx| {
            let content = weak.update(cx, |this, cx| this.search_content(cx)).ok();
            dialog
                .title("搜索城市")
                .font(legacy_style::body_font())
                .entrance(gpui_kit::component::dialog::DialogEntrance::SlideDown)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(620.))
                .children(content)
                .on_close({
                    let weak = weak.clone();
                    let previous = previous.clone();
                    move |_, _, cx| {
                        let _ = weak.update(cx, |this, cx| {
                            this.preview_station = None;
                            this.send(Command::Search(String::new()), cx);
                            this.send(Command::RestoreSelection(previous.clone()), cx);
                        });
                    }
                })
        });
        self.search_input
            .update(cx, |input, cx| input.focus(window, cx));
    }
    fn search_content(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let current_query = self.search_input.read(cx).value().as_ref() == self.display.query;
        let configured = self
            .display
            .config
            .as_ref()
            .map(|c| c.stations.clone())
            .unwrap_or_default();
        div()
            .h(px(420.))
            .max_h(px(480.))
            .id("search-results")
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap_3()
            .child(Input::new(&self.search_input))
            .child(if self.display.searching {
                "正在搜索…"
            } else if self.display.search.is_empty() {
                "暂无结果，请输入城市名称"
            } else {
                "选择站点预览，再添加城市"
            })
            .when_some(self.display.error.clone(), |div, error| div.child(error))
            .when_some(self.display.mutation_error.clone(), |div, error| {
                div.child(format!("操作失败：{error}"))
            })
            .children(
                self.display
                    .search
                    .iter()
                    .filter(|_| current_query)
                    .enumerate()
                    .map(|(index, station)| {
                        let name = station.name.clone();
                        let preview_name = name.clone();
                        let exists = configured.iter().any(|s| s.name == name);
                        let mut stations = configured.clone();
                        stations.push(StationConfig {
                            name: name.clone(),
                            enabled: true,
                        });
                        div()
                            .flex()
                            .gap_2()
                            .items_center()
                            .child(
                                div().flex_1().child(format!(
                                    "{} · {} {}",
                                    name, station.province, station.city
                                )),
                            )
                            .child(
                                Button::new(("preview", index))
                                    .label("预览")
                                    .disabled(self.display.busy)
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.preview_station = Some(preview_name.clone());
                                        this.send(Command::Select(preview_name.clone()), cx);
                                    })),
                            )
                            .child(
                                Button::new(("add", index))
                                    .label(if exists { "已添加" } else { "添加" })
                                    .disabled(
                                        exists
                                            || self.display.busy
                                            || self.preview_station.as_deref() != Some(&name)
                                            || self.display.phase != Phase::Ready
                                            || self
                                                .display
                                                .weather
                                                .as_ref()
                                                .and_then(|w| w.station.as_ref())
                                                .is_none_or(|s| s.name != name),
                                    )
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(Command::SaveStations(stations.clone()), cx)
                                    })),
                            )
                    }),
            )
            .when(
                self.preview_station.as_deref() == self.display.station.as_deref()
                    && self.preview_station.is_some(),
                |div| div.child(weather_view::render_preview(self.display.weather.as_ref())),
            )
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
        window.open_dialog(cx, move |dialog, _, cx| {
            let content = weak.update(cx, |this, cx| this.stations_content(cx)).ok();
            let busy = weak
                .upgrade()
                .is_some_and(|view| view.read(cx).display.busy);
            dialog
                .title("管理站点")
                .font(legacy_style::body_font())
                .entrance(gpui_kit::component::dialog::DialogEntrance::SlideDown)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(640.))
                .children(content)
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("stations-close")
                                .label("关闭")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("stations-save")
                                .label("保存站点")
                                .disabled(busy)
                                .on_click({
                                    let save = save.clone();
                                    move |_, _, cx| {
                                        let _ = save.update(cx, |this, cx| {
                                            if !this.display.busy
                                                && let Some(stations) = this.draft.clone()
                                            {
                                                this.send(Command::SaveStations(stations), cx);
                                            }
                                        });
                                    }
                                }),
                        ),
                )
                .child(if busy {
                    "正在保存，请等待…"
                } else {
                    "关闭放弃未保存修改。"
                })
        });
    }
    fn stations_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let stations = self.draft.clone().unwrap_or_default();
        let count = stations.len();
        div()
            .id("station-draft")
            .max_h(px(400.))
            .overflow_y_scroll()
            .flex()
            .flex_col()
            .gap(px(10.))
            .when_some(self.display.error.clone(), |div, error| div.child(error))
            .when_some(self.display.mutation_error.clone(), |div, error| {
                div.child(format!("操作失败：{error}"))
            })
            .child(
                Button::new("restore-hidden")
                    .label("显示隐藏城市")
                    .disabled(self.display.busy)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.hidden.clear();
                        this.send(Command::Hidden(this.hidden.clone()), cx);
                        this.send(Command::Reload, cx);
                    })),
            )
            .children(stations.into_iter().enumerate().map(|(index, station)| {
                let hide = station.name.clone();
                let motion_id = SharedString::from(format!("draft-order-{}", station.name));
                let hidden = self.hidden.contains(&hide);
                div()
                    .h(px(34.))
                    .flex_shrink_0()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(station.name))
                    .child(
                        Button::new(("hide", index))
                            .label(if hidden {
                                "本次显示"
                            } else {
                                "本次隐藏"
                            })
                            .disabled(self.display.busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if !this.hidden.remove(&hide) {
                                    this.hidden.insert(hide.clone());
                                }
                                this.send(Command::Hidden(this.hidden.clone()), cx);
                            })),
                    )
                    .child(
                        Button::new(("enabled", index))
                            .label(if station.enabled {
                                "已启用"
                            } else {
                                "已停用"
                            })
                            .disabled(self.display.busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(draft) = this.draft.as_mut() {
                                    draft[index].enabled = !draft[index].enabled;
                                }
                                cx.notify();
                                cx.refresh_windows();
                            })),
                    )
                    .child(
                        Button::new(("up", index))
                            .label("上移")
                            .disabled(self.display.busy || index == 0)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(draft) = this.draft.as_mut() {
                                    draft.swap(index, index - 1);
                                }
                                cx.notify();
                                cx.refresh_windows();
                            })),
                    )
                    .child(
                        Button::new(("down", index))
                            .label("下移")
                            .disabled(self.display.busy || index + 1 == count)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(draft) = this.draft.as_mut() {
                                    draft.swap(index, index + 1);
                                }
                                cx.notify();
                                cx.refresh_windows();
                            })),
                    )
                    .child(
                        Button::new(("delete", index))
                            .label("删除")
                            .disabled(self.display.busy)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if let Some(draft) = this.draft.as_mut() {
                                    draft.remove(index);
                                }
                                cx.notify();
                                cx.refresh_windows();
                            })),
                    )
                    .with_spring(
                        motion_id,
                        SpringAnimation::new(SpringConfig::new(460., 43., 1.))
                            .to(px(index as f32 * 44.)),
                        move |row, y| row.relative().top(y - px(index as f32 * 44.)),
                    )
            }))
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
