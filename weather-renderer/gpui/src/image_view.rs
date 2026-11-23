use super::*;
use weather_schema::WeatherSnapshot;
pub(crate) fn resources(snapshot: Option<&WeatherSnapshot>) -> Vec<(String, String)> {
    let mut result = Vec::new();
    if let Some(snapshot) = snapshot {
        if let Some(radar) = &snapshot.radar
            && let Some(id) = radar
                .image_resource_id
                .as_ref()
                .filter(|s| !s.trim().is_empty())
        {
            result.push((
                radar.title.clone().unwrap_or_else(|| "雷达图片".into()),
                id.clone(),
            ));
        }
        if let Some(real) = &snapshot.real {
            for alert in &real.alerts {
                if let Some(id) = alert
                    .icon_resource_id
                    .as_ref()
                    .filter(|s| !s.trim().is_empty())
                {
                    result.push((
                        format!(
                            "预警图标 · {}",
                            alert.alert.as_deref().unwrap_or("天气预警")
                        ),
                        id.clone(),
                    ));
                }
            }
        }
    }
    result
}
impl Preview {
    pub(super) fn image_resources(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let entries = resources(self.display.weather.as_ref());
        let _ = window;
        div()
            .flex()
            .flex_col()
            .gap_2()
            .child("图片与雷达")
            .when(entries.is_empty(), |root| {
                root.child("当前站点暂无图片资源")
            })
            .children(entries.into_iter().enumerate().map(|(i, (title, id))| {
                Button::new(("resource", i))
                    .label(title)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.image_trigger = window.focused(cx);
                        this.image_scale = 1.;
                        this.image_pan = point(px(0.), px(0.));
                        this.image_drag = None;
                        window.focus(&this.image_focus, cx);
                        this.send(Command::Image(id.clone()), cx);
                    }))
            }))
            .into_any_element()
    }
    fn close_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.image_drag = None;
        if let Some(focus) = self.image_trigger.take() {
            window.focus(&focus, cx);
        }
        self.send(Command::CloseImage, cx);
    }
    pub(super) fn image_viewer(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let state = self.display.image.clone();
        div()
            .id("image-viewer")
            .absolute()
            .inset_0()
            .bg(rgba(0x07171bf5))
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .track_focus(&self.image_focus)
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => this.close_image(window, cx),
                    "+" | "=" => this.image_scale = (this.image_scale + 0.25).min(5.),
                    "-" => this.image_scale = (this.image_scale - 0.25).max(0.5),
                    "0" => {
                        this.image_scale = 1.;
                        this.image_pan = point(px(0.), px(0.));
                    }
                    _ => return,
                }
                cx.stop_propagation();
                cx.notify();
            }))
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        Button::new("image-close").label("关闭 · Esc").on_click(
                            cx.listener(|this, _, window, cx| this.close_image(window, cx)),
                        ),
                    )
                    .child(Button::new("image-minus").label("−").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.image_scale = (this.image_scale - 0.25).max(0.5);
                            cx.notify();
                        },
                    )))
                    .child(Button::new("image-plus").label("+").on_click(cx.listener(
                        |this, _, _, cx| {
                            this.image_scale = (this.image_scale + 0.25).min(5.);
                            cx.notify();
                        },
                    )))
                    .child(
                        Button::new("image-reset")
                            .label("复位")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.image_scale = 1.;
                                this.image_pan = point(px(0.), px(0.));
                                cx.notify();
                            })),
                    )
                    .child(format!("{}%", (self.image_scale * 100.) as u32)),
            )
            .when(state.loading, |root| root.child("正在下载并解码…"))
            .when_some(state.error, |root, error| {
                root.child(error)
                    .child(
                        Button::new("image-retry")
                            .label("重试")
                            .on_click(cx.listener(|this, _, _, cx| {
                                if let Some(id) = this.display.image.id.clone() {
                                    this.send(Command::Image(id), cx);
                                }
                            })),
                    )
            })
            .child(
                div()
                    .id("image-viewport")
                    .relative()
                    .flex_1()
                    .overflow_hidden()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, event: &MouseDownEvent, _, cx| {
                            if event.click_count == 2 {
                                this.image_scale = if this.image_scale == 1. { 2. } else { 1. };
                                this.image_pan = point(px(0.), px(0.));
                            }
                            this.image_drag = Some(event.position - this.image_pan);
                            cx.notify();
                        }),
                    )
                    .on_mouse_move(cx.listener(|this, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            if let Some(origin) = this.image_drag {
                                this.image_pan = event.position - origin;
                                cx.notify();
                            }
                        } else {
                            this.image_drag = None;
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.image_drag = None),
                    )
                    .children(state.picture.map(|picture| {
                        let size = picture.image.size(0);
                        div()
                            .absolute()
                            .left(self.image_pan.x)
                            .top(self.image_pan.y)
                            .child(div().child(picture.mime))
                            .child(
                                img(picture.image)
                                    .id("resource-animation")
                                    .w(px(size.width.0 as f32 * self.image_scale))
                                    .h(px(size.height.0 as f32 * self.image_scale)),
                            )
                    })),
            )
            .into_any_element()
    }
}
