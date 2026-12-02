//! macOS System Settings-inspired grouped configuration, appearance, engine control,
//! and redacted diagnostics sheet. Diagnostics never expose credentials or raw payloads.
use super::*;
use crate::style::{ControlVariant, kit_icon, label, tabular, tactile_button};
use gpui_kit::base::Disableable;
use gpui_kit::component::{
    WindowExt,
    button::{Button, ButtonVariants as _},
    dialog::DialogEntrance,
    switch::Switch,
    text::TextView,
};

impl Preview {
    pub(super) fn open_settings(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.send(Command::Diagnostics, cx);
        let weak = cx.entity().downgrade();
        let quit_weak = weak.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            dialog
                .title("关于与设置")
                .font(style::body_font())
                .entrance(DialogEntrance::FadeSlide)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(620.))
                .children(
                    weak.update(cx, |this, cx| this.settings_content(window, cx))
                        .ok(),
                )
                .footer(
                    div()
                        .w_full()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(Button::new("quit").label("退出 Weather").on_click({
                            let quit_weak = quit_weak.clone();
                            move |_, window, cx| {
                                window.close_dialog(cx);
                                let _ = quit_weak.update(cx, |this, cx| this.close(cx));
                            }
                        }))
                        .child(
                            Button::new("settings-done")
                                .primary()
                                .label("完成")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        ),
                )
        });
    }

    fn confirm_engine(&mut self, stop: bool, window: &mut Window, cx: &mut Context<Self>) {
        let weak = cx.entity().downgrade();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog
                .font(style::body_font())
                .entrance(DialogEntrance::FadeSlide)
                .overlay_closable(true)
                .keyboard(true)
                .w(px(420.))
                .title(if stop {
                    "停止天气引擎？"
                } else {
                    "重启天气引擎？"
                })
                .child(
                    label(
                        if stop {
                            "停止后后台天气服务将立即下线，同时影响共享此守护进程的其他终端或桌面会话。"
                        } else {
                            "重启期间实时查询将短暂中断，完成后可点击刷新重新读取最新数据。"
                        },
                        13.,
                        430.,
                    )
                    .line_height(relative(1.55)),
                )
                .footer(
                    div()
                        .flex()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            Button::new("engine-cancel")
                                .label("取消")
                                .on_click(|_, window, cx| window.close_dialog(cx)),
                        )
                        .child(
                            Button::new("engine-confirm")
                                .primary()
                                .label(if stop { "确认停止" } else { "确认重启" })
                                .on_click({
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
                                }),
                        ),
                )
        });
    }

    pub(super) fn record_copy_feedback(&mut self, tag: &'static str, cx: &mut Context<Self>) {
        self.mark_copied(tag, cx);
    }

    fn mark_copied(&mut self, tag: &'static str, cx: &mut Context<Self>) {
        let stamp = Instant::now();
        self.copied_feedback = Some((tag, stamp));
        cx.notify();
        cx.spawn(async move |weak, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(1800))
                .await;
            let _ = cx.update(|app| {
                weak.update(app, |this, cx| {
                    if this
                        .copied_feedback
                        .is_some_and(|(t, s)| t == tag && s == stamp)
                    {
                        this.copied_feedback = None;
                        cx.notify();
                    }
                })
            });
        })
        .detach();
    }

    fn is_recently_copied(&self, tag: &'static str) -> bool {
        self.copied_feedback
            .is_some_and(|(t, s)| t == tag && s.elapsed() < Duration::from_millis(1800))
    }

    fn settings_content(&self, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let p = style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::weather::WeatherAtmosphere::Unknown,
        );
        let busy = self.display.busy;
        let (conn_label, conn_color, _) = super::connection_status(&self.display, p);
        let engine_mode = self
            .display
            .status
            .as_ref()
            .map(|s| s.mode.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("标准守护进程");
        let engine_ver = self
            .display
            .status
            .as_ref()
            .map(|s| s.engine_version.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("—");
        let schema_ver = self
            .display
            .status
            .as_ref()
            .map(|s| s.schema_version.as_str())
            .filter(|s| !s.is_empty())
            .unwrap_or("—");

        let copied_cfg = self.is_recently_copied("config");
        let copied_diag = self.is_recently_copied("diagnostics");

        let group_box = || {
            div()
                .rounded(px(12.))
                .border_1()
                .border_color(p.border)
                .bg(p.fill_subtle)
                .overflow_hidden()
                .flex()
                .flex_col()
        };

        div()
            .id("diagnostics-scroll")
            .max_h(px(490.))
            .overflow_y_scroll()
            .pr(px(4.))
            .flex()
            .flex_col()
            .gap(px(16.))
            // 1. Identity Banner
            .child(
                div()
                    .p(px(14.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.fill_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .child(img(assets::LOGO).size(px(40.)).rounded(px(10.)))
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.))
                                    .child(label("Weather", 15.5, 650.).text_color(p.text))
                                    .child(
                                        tabular(
                                            format!("版本 {}", crate::diagnostics::APP_VERSION),
                                            11.5,
                                            430.,
                                        )
                                        .text_color(p.muted),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.))
                            .px(px(10.))
                            .py(px(5.))
                            .rounded_full()
                            .bg(conn_color.opacity(0.12))
                            .child(div().size(px(6.5)).rounded_full().bg(conn_color))
                            .child(label(conn_label, 11.5, 600.).text_color(conn_color)),
                    ),
            )
            // 1b. Open-Source Licenses Entry Card (`开源许可`)
            .child({
                let total_items = crate::license_view::total_license_entry_count();
                div()
                    .id("open-source-licenses-entry")
                    .px(px(14.))
                    .py(px(11.))
                    .rounded(px(12.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.fill_subtle)
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(12.))
                    .cursor_pointer()
                    .hover(move |s| s.bg(p.fill_hover).border_color(p.border_strong))
                    .active(move |s| s.bg(p.fill_active))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(12.))
                            .min_w_0()
                            .child(
                                div()
                                    .size(px(34.))
                                    .rounded(px(9.))
                                    .bg(p.accent_soft)
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .flex_shrink_0()
                                    .child(kit_icon("award", 17.).text_color(p.accent)),
                            )
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(px(2.))
                                    .min_w_0()
                                    .child(label("开源许可", 13.5, 600.).text_color(p.text))
                                    .child(
                                        label(
                                            "随附字体资产、GPUI 渲染器依赖与 Core 核心库许可证",
                                            11.5,
                                            420.,
                                        )
                                        .truncate()
                                        .text_color(p.muted),
                                    ),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .flex_shrink_0()
                            .child(
                                div()
                                    .px(px(8.))
                                    .py(px(2.))
                                    .rounded_full()
                                    .bg(p.card_elevated)
                                    .border_1()
                                    .border_color(p.border)
                                    .child(
                                        tabular(total_items.to_string(), 11., 600.)
                                            .text_color(p.text_secondary),
                                    ),
                            )
                            .child(kit_icon("chevron-right", 15.).text_color(p.muted)),
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        window.close_dialog(cx);
                        this.open_licenses(window, cx);
                    }))
            })
            // Error callout if any
            .when_some(
                self.display
                    .preference_error
                    .as_ref()
                    .or(self.display.mutation_error.as_ref())
                    .or(self.display.error.as_ref())
                    .cloned(),
                |d, err| {
                    d.child(
                        div()
                            .px(px(12.))
                            .py(px(9.))
                            .rounded(px(10.))
                            .bg(p.danger.opacity(0.10))
                            .text_color(p.danger)
                            .child(label(err, 12., 450.).line_height(relative(1.45))),
                    )
                },
            )
            // 2. Appearance Group (Segmented Theme Control + Animation Speed Factor)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("外观与动效", 11.5, 600.).px(px(4.)).text_color(p.muted))
                    .child(
                        group_box()
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(label("界面主题", 13., 520.).text_color(p.text))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(2.))
                                            .p(px(3.))
                                            .rounded(px(9.))
                                            .bg(p.fill_subtle)
                                            .border_1()
                                            .border_color(p.border)
                                            .children(
                                                [
                                                    (ThemePreference::System, "跟随系统", "sun-moon"),
                                                    (ThemePreference::Light, "浅色", "sun"),
                                                    (ThemePreference::Dark, "深色", "moon"),
                                                ]
                                                .into_iter()
                                                .enumerate()
                                                .map(|(idx, (pref, text_lbl, icon_name))| {
                                                    let active = self.display.theme == pref;
                                                    tactile_button(
                                                        ("theme-seg", idx),
                                                        if active {
                                                            ControlVariant::Primary
                                                        } else {
                                                            ControlVariant::Ghost
                                                        },
                                                        p,
                                                        window,
                                                        cx,
                                                    )
                                                    .h(px(26.))
                                                    .px(px(10.))
                                                    .rounded(px(6.5))
                                                    .disabled(busy)
                                                    .child(
                                                        div()
                                                            .flex()
                                                            .items_center()
                                                            .gap(px(5.))
                                                            .child(kit_icon(icon_name, 12.5))
                                                            .child(label(
                                                                text_lbl,
                                                                12.,
                                                                if active { 600. } else { 480. },
                                                            )),
                                                    )
                                                    .on_click(cx.listener(move |this, _, _, cx| {
                                                        this.send(Command::Theme(pref), cx)
                                                    }))
                                                }),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .border_t_1()
                                    .border_color(p.border)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .child(label("动画速度", 13., 520.).text_color(p.text))
                                            .child(
                                                label(
                                                    "通过全局速度因子调节切站翻页、图表缩放与卡片微动效节奏",
                                                    11.,
                                                    420.,
                                                )
                                                .text_color(p.muted),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(2.))
                                            .p(px(3.))
                                            .rounded(px(9.))
                                            .bg(p.fill_subtle)
                                            .border_1()
                                            .border_color(p.border)
                                            .children(
                                                weather_gui_core::AnimationSpeed::ALL
                                                    .into_iter()
                                                    .enumerate()
                                                    .map(|(idx, speed)| {
                                                        let active =
                                                            self.display.animation_speed == speed;
                                                        tactile_button(
                                                            ("anim-speed-seg", idx),
                                                            if active {
                                                                ControlVariant::Primary
                                                            } else {
                                                                ControlVariant::Ghost
                                                            },
                                                            p,
                                                            window,
                                                            cx,
                                                        )
                                                        .h(px(26.))
                                                        .px(px(10.))
                                                        .rounded(px(6.5))
                                                        .child(label(
                                                            speed.label(),
                                                            12.,
                                                            if active { 600. } else { 480. },
                                                        ))
                                                        .on_click(cx.listener(
                                                            move |this, _, _, cx| {
                                                                this.send(
                                                                    Command::AnimationSpeed(speed),
                                                                    cx,
                                                                )
                                                            },
                                                        ))
                                                    }),
                                            ),
                                    ),
                            ),
                    ),
            )
            // 3. Weather Engine Group
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("天气服务引擎", 11.5, 600.).px(px(4.)).text_color(p.muted))
                    .child(
                        group_box()
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(label("运行状态", 13., 500.).text_color(p.text))
                                    .child(
                                        label(
                                            format!(
                                                "{} · {}",
                                                if self.display.ready { "就绪" } else { "未就绪" },
                                                engine_mode
                                            ),
                                            12.5,
                                            520.,
                                        )
                                        .text_color(if self.display.ready {
                                            p.text_secondary
                                        } else {
                                            p.warning
                                        }),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .border_t_1()
                                    .border_color(p.border)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .child(label("引擎与协议", 13., 500.).text_color(p.text))
                                    .child(
                                        tabular(
                                            format!("Engine {engine_ver} · Schema {schema_ver}"),
                                            12.,
                                            480.,
                                        )
                                        .text_color(p.muted),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .border_t_1()
                                    .border_color(p.border)
                                    .flex()
                                    .flex_wrap()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(8.))
                                    .child(label("服务控制", 13., 500.).text_color(p.text))
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(6.))
                                            .child(
                                                tactile_button(
                                                    "status-refresh",
                                                    ControlVariant::Subtle,
                                                    p,
                                                    window,
                                                    cx,
                                                )
                                                .h(px(26.))
                                                .px(px(10.))
                                                .disabled(busy)
                                                .child(label("刷新状态", 11.5, 550.))
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    this.send(Command::Diagnostics, cx)
                                                })),
                                            )
                                            .child(
                                                tactile_button(
                                                    "restart",
                                                    ControlVariant::Subtle,
                                                    p,
                                                    window,
                                                    cx,
                                                )
                                                .h(px(26.))
                                                .px(px(10.))
                                                .disabled(busy)
                                                .child(label("重启引擎…", 11.5, 550.))
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.confirm_engine(false, window, cx)
                                                })),
                                            )
                                            .child(
                                                tactile_button(
                                                    "stop",
                                                    ControlVariant::Subtle,
                                                    p,
                                                    window,
                                                    cx,
                                                )
                                                .h(px(26.))
                                                .px(px(10.))
                                                .disabled(busy)
                                                .hover(move |s| {
                                                    s.bg(p.danger.opacity(0.14))
                                                        .text_color(p.danger)
                                                })
                                                .child(
                                                    label("停止引擎…", 11.5, 550.)
                                                        .text_color(p.danger),
                                                )
                                                .on_click(cx.listener(|this, _, window, cx| {
                                                    this.confirm_engine(true, window, cx)
                                                })),
                                            ),
                                    ),
                            )
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .border_t_1()
                                    .border_color(p.border)
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .min_w_0()
                                            .child(
                                                label("系统后台服务", 13., 500.).text_color(p.text),
                                            )
                                            .child(
                                                label(
                                                    self.display
                                                        .service_notice
                                                        .clone()
                                                        .unwrap_or_else(|| {
                                                            crate::platform::service_install_caption()
                                                                .into()
                                                        }),
                                                    11.,
                                                    420.,
                                                )
                                                .text_color(
                                                    if self.display.service_notice.is_some() {
                                                        p.success
                                                    } else {
                                                        p.muted
                                                    },
                                                ),
                                            ),
                                    )
                                    .child(
                                        tactile_button(
                                            "install-service",
                                            if crate::platform::SERVICE_INSTALL_SUPPORTED {
                                                ControlVariant::Primary
                                            } else {
                                                ControlVariant::Subtle
                                            },
                                            p,
                                            window,
                                            cx,
                                        )
                                        .h(px(27.))
                                        .px(px(12.))
                                        .disabled(
                                            busy || !crate::platform::SERVICE_INSTALL_SUPPORTED,
                                        )
                                        .accessibility_label("安装服务")
                                        .child(label("安装服务", 12., 600.))
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.send(Command::InstallService, cx)
                                        })),
                                    ),
                            ),
                    ),
            )
            // 4. Redacted Configuration Viewer
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(
                        div()
                            .px(px(4.))
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                label("当前配置（只读 · 敏感字段已脱敏）", 11.5, 600.)
                                    .text_color(p.muted),
                            )
                            .child(
                                tactile_button(
                                    "copy-config",
                                    ControlVariant::Ghost,
                                    p,
                                    window,
                                    cx,
                                )
                                .h(px(24.))
                                .px(px(8.))
                                .disabled(self.display.config_text.is_empty())
                                .child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .gap(px(4.))
                                        .child(
                                            kit_icon(
                                                if copied_cfg { "copy-check" } else { "copy" },
                                                12.,
                                            )
                                            .text_color(if copied_cfg {
                                                p.success
                                            } else {
                                                p.accent
                                            }),
                                        )
                                        .child(
                                            label(
                                                if copied_cfg { "已复制" } else { "复制配置" },
                                                11.5,
                                                550.,
                                            )
                                            .text_color(if copied_cfg {
                                                p.success
                                            } else {
                                                p.accent
                                            }),
                                        ),
                                )
                                .on_click(cx.listener(|this, _, _, cx| {
                                    cx.write_to_clipboard(ClipboardItem::new_string(
                                        this.display.config_text.clone(),
                                    ));
                                    this.mark_copied("config", cx);
                                })),
                            ),
                    )
                    .child(
                        div()
                            .id("config-scroll")
                            .max_h(px(160.))
                            .overflow_y_scroll()
                            .p(px(10.))
                            .rounded(px(12.))
                            .border_1()
                            .border_color(p.border)
                            .bg(p.fill_subtle)
                            .child(TextView::new(&self.config_document).selectable(true)),
                    ),
            )
            // 5. Diagnostics & Debug Logs
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.))
                    .child(label("诊断与日志", 11.5, 600.).px(px(4.)).text_color(p.muted))
                    .child(
                        group_box()
                            .child(
                                div()
                                    .px(px(14.))
                                    .py(px(10.))
                                    .flex()
                                    .items_center()
                                    .justify_between()
                                    .gap(px(12.))
                                    .child(
                                        div()
                                            .flex()
                                            .flex_col()
                                            .gap(px(2.))
                                            .child(
                                                label("调试诊断模式", 13., 500.).text_color(p.text),
                                            )
                                            .child(
                                                label(
                                                    "显示后台任务队列状态与最近 40 条脱敏活动日志",
                                                    11.,
                                                    420.,
                                                )
                                                .text_color(p.muted),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .gap(px(10.))
                                            .child(
                                                tactile_button(
                                                    "copy-diagnostics",
                                                    ControlVariant::Subtle,
                                                    p,
                                                    window,
                                                    cx,
                                                )
                                                .h(px(26.))
                                                .px(px(10.))
                                                .child(
                                                    div()
                                                        .flex()
                                                        .items_center()
                                                        .gap(px(5.))
                                                        .child(
                                                            kit_icon(
                                                                if copied_diag {
                                                                    "copy-check"
                                                                } else {
                                                                    "copy"
                                                                },
                                                                12.,
                                                            )
                                                            .text_color(if copied_diag {
                                                                p.success
                                                            } else {
                                                                p.text_secondary
                                                            }),
                                                        )
                                                        .child(label(
                                                            if copied_diag {
                                                                "已复制诊断"
                                                            } else {
                                                                "复制脱敏诊断"
                                                            },
                                                            11.5,
                                                            550.,
                                                        )),
                                                )
                                                .on_click(cx.listener(|this, _, _, cx| {
                                                    cx.write_to_clipboard(
                                                        ClipboardItem::new_string(
                                                            crate::diagnostics::copy_payload(
                                                                &this.display,
                                                            ),
                                                        ),
                                                    );
                                                    this.mark_copied("diagnostics", cx);
                                                })),
                                            )
                                            .child(
                                                Switch::new("debug")
                                                    .checked(self.display.debug)
                                                    .disabled(busy)
                                                    .accessibility_label("开启调试诊断")
                                                    .on_click(cx.listener(
                                                        |this, checked, _, cx| {
                                                            this.send(Command::Debug(*checked), cx)
                                                        },
                                                    )),
                                            ),
                                    ),
                            )
                            .when(self.display.debug, |box_div| {
                                box_div
                                    .child(
                                        div()
                                            .px(px(14.))
                                            .py(px(10.))
                                            .border_t_1()
                                            .border_color(p.border)
                                            .flex()
                                            .flex_col()
                                            .gap(px(6.))
                                            .child(
                                                tabular(
                                                    format!(
                                                        "会话快照：状态 {:?} · 当前站点 {} · 缓存标记 {} · 搜索候选 {}",
                                                        self.display.phase,
                                                        self.display
                                                            .station
                                                            .as_deref()
                                                            .unwrap_or("无"),
                                                        self.display
                                                            .weather
                                                            .as_ref()
                                                            .is_some_and(|w| w.stale),
                                                        self.display.search.len()
                                                    ),
                                                    11.5,
                                                    500.,
                                                )
                                                .text_color(p.text_secondary),
                                            )
                                            .child(
                                                div()
                                                    .grid()
                                                    .grid_cols(3)
                                                    .gap(px(4.))
                                                    .children(
                                                        self.display.tasks.lines().into_iter().map(
                                                            |line| {
                                                                tabular(line, 10.5, 430.)
                                                                    .px(px(6.))
                                                                    .py(px(3.))
                                                                    .rounded(px(5.))
                                                                    .bg(p.fill_subtle)
                                                                    .truncate()
                                                                    .text_color(p.muted)
                                                            },
                                                        ),
                                                    ),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .px(px(14.))
                                            .py(px(10.))
                                            .border_t_1()
                                            .border_color(p.border)
                                            .flex()
                                            .flex_col()
                                            .gap(px(5.))
                                            .child(
                                                label("最近活动日志（最多 40 条）", 11., 550.)
                                                    .text_color(p.muted),
                                            )
                                            .when(self.display.logs.is_empty(), |d| {
                                                d.child(
                                                    label("暂无活动日志记录", 11.5, 420.)
                                                        .text_color(p.muted),
                                                )
                                            })
                                            .children(self.display.logs.iter().cloned().map(
                                                |line| {
                                                    tabular(line, 11., 430.)
                                                        .text_color(p.text_secondary)
                                                },
                                            )),
                                    )
                            }),
                    ),
            )
            // 6. Third-Party Open-Source Font & Asset Attribution (IPA §3.1.2 & SIL OFL 1.1)
            .child(
                div()
                    .px(px(12.))
                    .py(px(10.))
                    .rounded(px(10.))
                    .border_1()
                    .border_color(p.border)
                    .bg(p.fill_subtle)
                    .flex()
                    .flex_col()
                    .gap(px(3.))
                    .child(
                        label(
                            "开源字体与第三方资产许可（详见 3rdparty/THIRD_PARTY_NOTICES.txt）",
                            11.,
                            560.,
                        )
                        .text_color(p.text_secondary),
                    )
                    .child(
                        label(
                            "界面正文采用霞鹜新晰黑 LXGW Neo XiHei（IPA Font License 1.0，支持放置 ~/.weather/fonts/ipaexg.ttf 恢复原始 IPAexGothic 字体），标题与数字采用 Noto Sans SC 与 Outfit（SIL OFL 1.1）。",
                            10.5,
                            420.,
                        )
                        .line_height(relative(1.45))
                        .text_color(p.muted),
                    ),
            )
            .into_any_element()
    }
}
