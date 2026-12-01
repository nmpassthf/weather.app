//! Diagnostics never expose credentials or raw provider payloads.
use super::*;
impl Preview {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(Command::Diagnostics, cx);
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, cx| {
            dialog
                .title("关于与设置")
                .font(legacy_style::body_font())
                .entrance(gpui_kit::component::dialog::DialogEntrance::SlideDown)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(720.))
                .children(weak.update(cx, |this, cx| this.settings_content(cx)).ok())
        });
    }
    fn confirm_engine(&mut self, stop: bool, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .font(legacy_style::body_font())
                .entrance(gpui_kit::component::dialog::DialogEntrance::SlideDown)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(420.))
                .title(if stop {
                    "停止引擎？"
                } else {
                    "重启引擎？"
                })
                .child(if stop {
                    "这会停止引擎，也会影响共享此引擎的其他客户端。"
                } else {
                    "天气服务将暂时不可用，稍后可重试重新读取。"
                })
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap_2()
                        .child(
                            Button::new("engine-cancel")
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(Button::new("engine-confirm").label("确认").on_click({
                            let weak = weak.clone();
                            move |_, window, cx| {
                                let _ = weak.update(cx, |this, cx| {
                                    this.send(
                                        if stop {
                                            Command::Stop
                                        } else {
                                            Command::Restart
                                        },
                                        cx,
                                    )
                                });
                                window.close_dialog(cx);
                            }
                        })),
                )
        });
    }
    fn settings_content(&self, cx: &mut Context<Self>) -> AnyElement {
        let busy = self.display.busy;
        div().id("diagnostics-scroll").max_h(px(500.)).overflow_y_scroll().flex().flex_col().gap_3()
            .child(format!("应用版本：{}", crate::diagnostics::APP_VERSION))
            .when(self.display.fixture, |div| div.child("合成验证数据，非真实天气"))
            .when(self.display.debug, |content| content.children(self.display.tasks.lines().into_iter().map(|line| div().child(line))))
            .child(Button::new("copy-diagnostics").label("复制脱敏诊断").on_click(cx.listener(|this, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(crate::diagnostics::copy_payload(&this.display))))))
            .child("主题")
            .child(div().flex().gap_2().children([(ThemePreference::System, "跟随系统"), (ThemePreference::Light, "浅色"), (ThemePreference::Dark, "深色")].into_iter().enumerate().map(|(index, (theme, label))| Button::new(("theme", index)).label(format!("{}{label}", if self.display.theme == theme { "● " } else { "" })).disabled(busy).on_click(cx.listener(move |this, _, _, cx| this.send(Command::Theme(theme), cx))))))
            .when_some(self.display.preference_error.clone(), |div, error| div.child(error))
            .when_some(self.display.error.clone(), |div, error| div.child(error))
            .when_some(self.display.mutation_error.clone(), |div, error| div.child(format!("操作失败：{error}")))
            .child(format!("引擎状态：{} · {}", if self.display.ready { "就绪" } else { "未就绪" }, self.display.status.as_ref().map(|s| s.mode.as_str()).unwrap_or("暂无")))
            .child(format!("引擎版本：{} · 协议：{}", self.display.status.as_ref().map(|s| s.engine_version.as_str()).unwrap_or("暂无"), self.display.status.as_ref().map(|s| s.schema_version.as_str()).unwrap_or("暂无")))
            .child(div().flex().gap_2()
                .child(Button::new("status-refresh").label("刷新状态 / 配置").disabled(busy).on_click(cx.listener(|this, _, _, cx| this.send(Command::Diagnostics, cx))))
                .child(Button::new("debug").label(if self.display.debug { "关闭调试诊断" } else { "开启调试诊断" }).disabled(busy).on_click(cx.listener(|this, _, _, cx| this.send(Command::Debug(!this.display.debug), cx))))
                .child(Button::new("restart").label("重启引擎").disabled(busy).on_click(cx.listener(|this, _, window, cx| this.confirm_engine(false, window, cx))))
                .child(Button::new("stop").label("停止引擎").disabled(busy).on_click(cx.listener(|this, _, window, cx| this.confirm_engine(true, window, cx)))))
            .when(self.display.debug, |div| div.child(format!("原生诊断：状态 {:?} · 站点 {} · 数据过期 {} · 搜索结果 {}（不显示原始敏感载荷）", self.display.phase, self.display.station.as_deref().unwrap_or("暂无"), self.display.weather.as_ref().is_some_and(|w| w.stale), self.display.search.len())))
            .child("配置查看（只读，敏感字段已脱敏）")
            .child(Button::new("copy-config").label("复制配置").disabled(self.display.config_text.is_empty()).on_click(cx.listener(|this, _, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(this.display.config_text.clone())))))
            .child(TextView::new(&self.config_document).selectable(true))
            .when(self.display.debug, |content| content.child("活动日志（最近 40 条）")
                .children(self.display.logs.iter().cloned().map(|line| div().child(line))))
            .child(Button::new("quit").label("退出 Weather").on_click(cx.listener(|this, _, _, cx| this.close(cx))))
            .into_any_element()
    }
}
