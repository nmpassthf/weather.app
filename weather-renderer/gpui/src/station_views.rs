//! Station drafts are separate from committed engine configuration.
use super::*;
use gpui_kit::component::dialog::DialogButtonProps;
impl Preview {
    pub(super) fn sidebar(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let stations = self
            .display
            .config
            .as_ref()
            .map(|c| c.stations.clone())
            .unwrap_or_default();
        div()
            .id("station-sidebar")
            .w(px(220.))
            .h_full()
            .overflow_y_scroll()
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .child("我的城市")
            .children(
                stations
                    .into_iter()
                    .filter(|s| s.enabled && !self.hidden.contains(&s.name))
                    .enumerate()
                    .map(|(index, station)| {
                        let name = station.name.clone();
                        let hide = name.clone();
                        div()
                            .flex()
                            .flex_col()
                            .gap_1()
                            .child(
                                Button::new(("station", index))
                                    .label(format!(
                                        "{}{}",
                                        if self.display.station.as_deref() == Some(&name) {
                                            "● "
                                        } else {
                                            ""
                                        },
                                        name
                                    ))
                                    .on_click(cx.listener(move |this, _, _, cx| {
                                        this.send(Command::Select(name.clone()), cx)
                                    })),
                            )
                            .child(Button::new(("hide", index)).label("本次隐藏").on_click(
                                cx.listener(move |this, _, _, cx| {
                                    this.hidden.insert(hide.clone());
                                    cx.notify();
                                    cx.refresh_windows();
                                }),
                            ))
                    }),
            )
            .child(
                Button::new("restore-hidden")
                    .label("显示隐藏城市")
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.hidden.clear();
                        cx.notify();
                        cx.refresh_windows();
                    })),
            )
    }
    pub(super) fn open_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            let content = weak.update(cx, |this, cx| this.search_content(cx)).ok();
            dialog.title("搜索城市").w(px(620.)).children(content)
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
                                            || self.preview_station.as_deref() != Some(&name),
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
                |div| div.child(weather_view::render(self.display.weather.as_ref())),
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
                .w(px(640.))
                .children(content)
                .button_props(
                    DialogButtonProps::default()
                        .ok_text("保存站点")
                        .cancel_text("关闭"),
                )
                .on_ok({
                    let save = save.clone();
                    move |_, _, cx| {
                        let _ = save.update(cx, |this, cx| {
                            if !this.display.busy
                                && let Some(stations) = this.draft.clone()
                            {
                                this.send(Command::SaveStations(stations), cx);
                            }
                        });
                        false
                    }
                })
                .child(if busy {
                    "正在保存，请等待…"
                } else {
                    "仅保存成功后更新已配置站点；关闭放弃未保存修改。"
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
            .gap_3()
            .when_some(self.display.error.clone(), |div, error| div.child(error))
            .children(stations.into_iter().enumerate().map(|(index, station)| {
                div()
                    .flex()
                    .gap_2()
                    .items_center()
                    .child(div().flex_1().child(station.name))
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
            }))
            .into_any_element()
    }
}
