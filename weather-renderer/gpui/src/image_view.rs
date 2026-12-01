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
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let radar = self
            .display
            .weather
            .as_ref()
            .and_then(|weather| weather.radar.as_ref());
        let id = radar
            .and_then(|radar| radar.image_resource_id.clone())
            .filter(|id| !id.trim().is_empty());
        let title = radar
            .and_then(|radar| radar.title.clone())
            .unwrap_or_else(|| "暂无雷达图像".into());
        let picture = self
            .display
            .image
            .picture
            .as_ref()
            .filter(|_| self.display.image.id == id);
        let p = legacy_style::Palette::new(
            cx.theme().mode.is_dark(),
            weather_gui_core::presentation::WeatherAtmosphere::Unknown,
        );
        let focus = self
            .image_buttons
            .entry("radar".into())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        div()
            .id("radar-preview")
            .relative()
            .min_w_0()
            .min_h(px(220.))
            .overflow_hidden()
            .rounded(px(16.))
            .rounded_tr(px(5.))
            .bg(p.surface_muted)
            .track_focus(&focus)
            .when(picture.is_some(), |d| d.cursor_pointer())
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .when(picture.is_none(), |d| {
                        d.child(
                            legacy_style::label(
                                if self.display.image.loading {
                                    "正在加载雷达…"
                                } else if self.display.image.error.is_some() {
                                    "雷达图加载失败"
                                } else {
                                    "暂无雷达图像"
                                },
                                12.,
                                400.,
                            )
                            .text_color(p.muted),
                        )
                    })
                    .children(picture.map(|picture| {
                        img(picture.image.clone())
                            .id(("radar-image", self.display.image.generation as usize))
                            .size_full()
                            .rounded(px(16.))
                            .rounded_tr(px(5.))
                            .object_fit(ObjectFit::Cover)
                    })),
            )
            .child(
                legacy_style::label(title, 11., 500.)
                    .absolute()
                    .left(px(12.))
                    .right(px(12.))
                    .bottom(px(12.))
                    .p(px(8.))
                    .rounded(px(8.))
                    .bg(rgba(0x0d2633b3))
                    .text_color(rgb(0xffffff)),
            )
            .on_click(cx.listener(move |this, _, window, cx| {
                if this.display.image.picture.is_some() {
                    this.image_trigger = Some(focus.clone());
                    this.image_scale = 1.;
                    this.image_pan = point(px(0.), px(0.));
                    this.image_drag = None;
                    window.focus(&this.image_focus, cx);
                    cx.notify();
                } else if let Some(id) = id.clone() {
                    this.send(Command::Image(id), cx);
                }
            }))
            .into_any_element()
    }
    fn close_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.image_drag = None;
        if let Some(focus) = self.image_trigger.take() {
            window.focus(&focus, cx);
        }
        let radar = self
            .display
            .weather
            .as_ref()
            .and_then(|weather| weather.radar.as_ref())
            .and_then(|radar| radar.image_resource_id.as_ref());
        if self.display.image.id.as_ref() != radar {
            self.send(Command::CloseImage, cx);
        }
        cx.notify();
    }
    pub(super) fn image_viewer(&mut self, visibility: f32, cx: &mut Context<Self>) -> AnyElement {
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
            .text_color(rgb(0xe5f0ed))
            .opacity(visibility)
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let viewport = this.image_bounds.get();
                    if !viewport.contains(&event.position) {
                        return;
                    }
                    let image = this.display.image.picture.as_ref().map(|p| p.image.size(0));
                    let placement = ImagePlacement::new(
                        image.map(|s| (s.width.0 as f32, s.height.0 as f32)),
                        (
                            f32::from(viewport.size.width),
                            f32::from(viewport.size.height),
                        ),
                        this.image_scale,
                        (f32::from(this.image_pan.x), f32::from(this.image_pan.y)),
                    );
                    let image_bounds = Bounds::new(
                        viewport.origin + point(px(placement.origin.0), px(placement.origin.1)),
                        size(px(placement.size.0), px(placement.size.1)),
                    );
                    if !image_bounds.contains(&event.position) {
                        this.close_image(window, cx);
                    }
                }),
            )
            .p_4()
            .flex()
            .flex_col()
            .gap_3()
            .track_focus(&self.image_focus)
            .capture_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                match event.keystroke.key.as_str() {
                    "tab" => {
                        let count = if this.display.image.error.is_some() {
                            5
                        } else {
                            4
                        };
                        let current = this.image_controls[..count]
                            .iter()
                            .position(|f| f.is_focused(window));
                        let next = focus_step(current, count, event.keystroke.modifiers.shift);
                        window.focus(&this.image_controls[next], cx);
                    }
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
                        Button::new("image-close")
                            .track_focus(&self.image_controls[0])
                            .label("关闭 · Esc")
                            .on_click(
                                cx.listener(|this, _, window, cx| this.close_image(window, cx)),
                            ),
                    )
                    .child(
                        Button::new("image-minus")
                            .track_focus(&self.image_controls[1])
                            .label("−")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.image_scale = (this.image_scale - 0.25).max(0.5);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("image-plus")
                            .track_focus(&self.image_controls[2])
                            .label("+")
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.image_scale = (this.image_scale + 0.25).min(5.);
                                cx.notify();
                            })),
                    )
                    .child(
                        Button::new("image-reset")
                            .track_focus(&self.image_controls[3])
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
                root.child(error).child(
                    Button::new("image-retry")
                        .track_focus(&self.image_controls[4])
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
                    .on_scroll(cx.listener(|this, event: &ScrollEvent, _, cx| {
                        let delta = f32::from(event.delta.pixel_delta(px(30.)).y);
                        if delta == 0. || !delta.is_finite() {
                            return;
                        }
                        let bounds = this.image_bounds.get();
                        let anchor = event.position - bounds.origin;
                        let scale = (this.image_scale + delta.signum() * 0.25).clamp(0.5, 5.);
                        let ratio = scale / this.image_scale;
                        let pan = zoom_pan(
                            (f32::from(this.image_pan.x), f32::from(this.image_pan.y)),
                            (f32::from(anchor.x), f32::from(anchor.y)),
                            (f32::from(bounds.size.width), f32::from(bounds.size.height)),
                            ratio,
                        );
                        this.image_pan = point(px(pan.0), px(pan.1));
                        this.image_scale = scale;
                        cx.stop_propagation();
                        cx.notify();
                    }))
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
                    .children(state.picture.map(|picture| {
                        positioned_image(picture.image, &placement, state.generation)
                    })),
            )
            .into_any_element()
    }
}

// An Img cannot contain a label: the positioning box is exactly the
// fitted image, while MIME text belongs to the sibling toolbar.
fn positioned_image(
    image: std::sync::Arc<RenderImage>,
    placement: &ImagePlacement,
    generation: u64,
) -> Stateful<Img> {
    img(image)
        .id(("resource-animation", generation as usize))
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
            let mut element: Stateful<Img> = positioned_image(image.clone(), placement, 0);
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

fn focus_step(current: Option<usize>, count: usize, reverse: bool) -> usize {
    match (current, reverse) {
        (Some(i), true) => (i + count - 1) % count,
        (Some(i), false) => (i + 1) % count,
        (None, true) => count - 1,
        (None, false) => 0,
    }
}
fn zoom_pan(pan: (f32, f32), anchor: (f32, f32), viewport: (f32, f32), ratio: f32) -> (f32, f32) {
    (
        ratio * pan.0 + (1. - ratio) * (anchor.0 - viewport.0 / 2.),
        ratio * pan.1 + (1. - ratio) * (anchor.1 - viewport.1 / 2.),
    )
}
#[cfg(test)]
mod interaction_tests {
    use super::{focus_step, zoom_pan};
    #[test]
    fn tab_wraps_both_ways_and_zoom_keeps_cursor_pixel() {
        assert_eq!(focus_step(None, 4, false), 0);
        assert_eq!(focus_step(None, 4, true), 3);
        assert_eq!(focus_step(Some(3), 4, false), 0);
        assert_eq!(focus_step(Some(0), 4, true), 3);
        assert_eq!(focus_step(Some(4), 5, false), 0);
        let pan = zoom_pan((20., -10.), (350., 150.), (500., 500.), 2.);
        assert_eq!(pan, (-60., 80.));
        assert_eq!((350. - 250. - pan.0) / 2., 350. - 250. - 20.);
        assert_eq!((150. - 250. - pan.1) / 2., 150. - 250. + 10.);
    }
}
