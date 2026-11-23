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
                let focus = self
                    .image_buttons
                    .entry(id.clone())
                    .or_insert_with(|| cx.focus_handle())
                    .clone();
                Button::new(("resource", i))
                    .track_focus(&focus)
                    .label(title)
                    .on_click(cx.listener(move |this, _, window, cx| {
                        this.image_trigger = Some(focus.clone());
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
        let viewport = self.image_bounds.get().size;
        let placement = ImagePlacement::new(
            state.picture.as_ref().map(|p| {
                let size = p.image.size(0);
                (size.width.0 as f32, size.height.0 as f32)
            }),
            (f32::from(viewport.width), f32::from(viewport.height)),
            self.image_scale,
            (f32::from(self.image_pan.x), f32::from(self.image_pan.y)),
        );
        self.image_pan = point(px(placement.pan.0), px(placement.pan.1));
        let bounds_cell = self.image_bounds.clone();
        let view = cx.entity().downgrade();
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
                    .child(format!("{}%", (self.image_scale * 100.) as u32))
                    .children(
                        state
                            .picture
                            .as_ref()
                            .map(|picture| div().child(picture.mime.clone())),
                    ),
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
                    .min_h_0()
                    .overflow_hidden()
                    .child(
                        canvas(
                            move |bounds, _, _| bounds,
                            move |bounds, _, _, cx| {
                                if bounds_cell.replace(bounds) != bounds {
                                    let _ = view.update(cx, |_, cx| cx.notify());
                                }
                            },
                        )
                        .absolute()
                        .size_full(),
                    )
                    .on_mouse_up_out(
                        MouseButton::Left,
                        cx.listener(|this, _, _, _| this.image_drag = None),
                    )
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
                    .children(
                        state
                            .picture
                            .map(|picture| positioned_image(picture.image, &placement)),
                    ),
            )
            .into_any_element()
    }
}

// An Img cannot contain a label: the positioning box is exactly the
// fitted image, while MIME text belongs to the sibling toolbar.
fn positioned_image(
    image: std::sync::Arc<RenderImage>,
    placement: &ImagePlacement,
) -> Stateful<Img> {
    img(image)
        .id("resource-animation")
        .absolute()
        .left(px(placement.origin.0))
        .top(px(placement.origin.1))
        .w(px(placement.size.0))
        .h(px(placement.size.1))
}

/// All fit, centering and pan bounds use the measured image-only viewport.
#[derive(Debug)]
struct ImagePlacement {
    size: (f32, f32),
    pan: (f32, f32),
    origin: (f32, f32),
}
impl ImagePlacement {
    fn new(image: Option<(f32, f32)>, viewport: (f32, f32), scale: f32, pan: (f32, f32)) -> Self {
        let size = image
            .map(|(w, h)| {
                let fit = (viewport.0 / w).min(viewport.1 / h).clamp(0.01, 1.);
                (w * fit * scale, h * fit * scale)
            })
            .unwrap_or((0., 0.));
        let pan = (
            clamp_pan(pan.0, size.0, viewport.0),
            clamp_pan(pan.1, size.1, viewport.1),
        );
        Self {
            size,
            pan,
            origin: (
                (viewport.0 - size.0) / 2. + pan.0,
                (viewport.1 - size.1) / 2. + pan.1,
            ),
        }
    }
}

fn clamp_pan(pan: f32, image: f32, viewport: f32) -> f32 {
    let maximum = ((image - viewport) / 2.).max(0.);
    pan.clamp(-maximum, maximum)
}
#[cfg(test)]
mod tests {
    use super::{ImagePlacement, clamp_pan, positioned_image, resources};
    use gpui_kit::{Img, Length, Position, RenderImage, Stateful, Styled, px};
    use std::sync::Arc;
    #[test]
    fn image_only_viewport_fits_500px_and_zoom_pan_edges() {
        let fit = ImagePlacement::new(Some((500., 500.)), (500., 500.), 1., (80., -80.));
        assert_eq!(fit.size, (500., 500.));
        assert_eq!(fit.origin, (0., 0.));
        assert_eq!(fit.pan, (0., 0.));
        let image = Arc::new(RenderImage::new(smallvec::smallvec![image::Frame::new(
            image::RgbaImage::new(500, 500)
        )]));
        let assert_image_style = |placement: &ImagePlacement| {
            // This is the exact element returned to the production viewport;
            // its concrete Img type has no text children/extra MIME height.
            let mut element: Stateful<Img> = positioned_image(image.clone(), placement);
            let style = element.style();
            assert_eq!(style.position, Some(Position::Absolute));
            assert_eq!(style.size.width, Some(Length::from(px(placement.size.0))));
            assert_eq!(style.size.height, Some(Length::from(px(placement.size.1))));
            assert_eq!(style.inset.left, Some(Length::from(px(placement.origin.0))));
            assert_eq!(style.inset.top, Some(Length::from(px(placement.origin.1))));
        };
        assert_image_style(&fit);
        for pan in [-999., 999.] {
            let zoom = ImagePlacement::new(Some((500., 500.)), (500., 500.), 2., (pan, pan));
            assert_image_style(&zoom);
            assert_eq!(zoom.size, (1000., 1000.));
            assert_eq!(zoom.pan, (pan.signum() * 250., pan.signum() * 250.));
            assert!(zoom.origin.0 <= 0. && zoom.origin.0 + zoom.size.0 >= 500.);
            assert!(zoom.origin.1 <= 0. && zoom.origin.1 + zoom.size.1 >= 500.);
        }
        let resized = ImagePlacement::new(Some((500., 500.)), (300., 500.), 1., (999., 999.));
        assert_eq!(resized.size, (300., 300.));
        assert_eq!(resized.origin, (0., 100.));
    }
    #[test]
    fn pan_limits_follow_zoom_and_resize() {
        assert_eq!(clamp_pan(100., 400., 800.), 0.);
        assert_eq!(clamp_pan(500., 1200., 800.), 200.);
        assert_eq!(clamp_pan(-500., 1200., 800.), -200.);
        assert_eq!(clamp_pan(200., 1200., 1400.), 0.);
        assert!(resources(None).is_empty());
    }
}
