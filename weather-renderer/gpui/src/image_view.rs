//! Meteorological radar Bento card and Quick Look-inspired fullscreen lightbox
//! with 1:1 direct-manipulation panning and critically damped spring zoom.
use super::*;
use crate::style::{
    ControlVariant, glass_card, kit_icon, label, section_header, tabular, tactile_button,
};
use gpui_kit::component::button::Button;
use std::time::Duration;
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
                radar.title.clone().unwrap_or_else(|| "气象雷达拼图".into()),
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
                            alert.alert.as_deref().unwrap_or("气象预警")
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
        let p = self.palette;
        let radar = self
            .display
            .weather
            .as_ref()
            .and_then(|weather| weather.radar.as_ref());
        let id = radar
            .and_then(|r| r.image_resource_id.clone())
            .filter(|id| !id.trim().is_empty());
        let title = radar
            .and_then(|r| r.title.clone())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "全国 / 区域气象雷达回波".into());
        let picture = self
            .display
            .image
            .picture
            .as_ref()
            .filter(|_| self.display.image.id == id);
        let has_picture = picture.is_some();

        let focus = self
            .image_buttons
            .entry("radar".into())
            .or_insert_with(|| cx.focus_handle().tab_stop(true))
            .clone();
        let kb_focused = focus.is_focused(window) && window.last_input_was_keyboard();
        let expand_focus = focus.clone();
        let click_id = id.clone();

        glass_card(p)
            .flex()
            .flex_col()
            .gap(px(12.))
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(10.))
                    .child(section_header("radar", "气象雷达", p))
                    .when(has_picture, |d| {
                        d.child(
                            tactile_button(
                                "radar-expand-btn",
                                ControlVariant::Ghost,
                                p,
                                window,
                                cx,
                            )
                            .h(px(24.))
                            .px(px(8.))
                            .rounded(px(6.))
                            .accessibility_label("全屏查看雷达图")
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(4.))
                                    .child(kit_icon("maximize-2", 12.).text_color(p.accent))
                                    .child(label("放大查看", 11., 550.).text_color(p.accent)),
                            )
                            .on_click(cx.listener(
                                move |this, _, window, cx| {
                                    if this.display.image.picture.is_some() {
                                        this.image_trigger = Some(expand_focus.clone());
                                        this.image_scale = 1.;
                                        this.image_pan = point(px(0.), px(0.));
                                        this.image_drag = None;
                                        this.charts.update(cx, |charts, cx| {
                                            charts.set_occluded(true, cx);
                                        });
                                        window.focus(&this.image_focus, cx);
                                        cx.notify();
                                    }
                                },
                            )),
                        )
                    }),
            )
            .child(
                div()
                    .id("radar-preview")
                    .relative()
                    .flex_1()
                    .min_w_0()
                    .min_h(px(216.))
                    .overflow_hidden()
                    .rounded(px(12.))
                    .border_1()
                    .border_color(if kb_focused {
                        p.accent.opacity(0.65)
                    } else {
                        p.border
                    })
                    .bg(p.fill_subtle)
                    .track_focus(&focus)
                    .when(has_picture || id.is_some(), |d| d.cursor_pointer())
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .flex()
                            .flex_col()
                            .items_center()
                            .justify_center()
                            .gap(px(8.))
                            .when(!has_picture, |d| {
                                let is_loading = self.display.image.loading;
                                let has_err = self.display.image.error.is_some();
                                d.child(
                                    kit_icon(if has_err { "triangle-alert" } else { "radar" }, 22.)
                                        .text_color(if has_err { p.warning } else { p.muted }),
                                )
                                .child(
                                    label(
                                        if is_loading {
                                            "正在加载气象雷达回波图…"
                                        } else if has_err {
                                            "雷达图像暂不可用（点击重试）"
                                        } else {
                                            "当前站点暂无雷达图像"
                                        },
                                        12.,
                                        450.,
                                    )
                                    .text_color(p.muted),
                                )
                            })
                            .children(picture.map(|pic| {
                                img(pic.image.clone())
                                    .id(("radar-image", self.display.image.generation as usize))
                                    .size_full()
                                    .object_fit(ObjectFit::Cover)
                            })),
                    )
                    .when(has_picture, |d| {
                        d.child(
                            div()
                                .absolute()
                                .left(px(10.))
                                .right(px(10.))
                                .bottom(px(10.))
                                .px(px(10.))
                                .py(px(6.))
                                .rounded(px(8.))
                                .bg(rgba(0x0B121ED6))
                                .border_1()
                                .border_color(rgba(0xFFFFFF1F))
                                .flex()
                                .items_center()
                                .justify_between()
                                .gap(px(8.))
                                .child(
                                    label(title, 11.5, 500.)
                                        .min_w_0()
                                        .truncate()
                                        .text_color(rgb(0xF8FAFC)),
                                )
                                .child(kit_icon("maximize-2", 12.).text_color(rgb(0x94A3B8))),
                        )
                    })
                    .on_click(cx.listener(move |this, _, window, cx| {
                        if this.display.image.picture.is_some() {
                            this.image_trigger = Some(focus.clone());
                            this.image_scale = 1.;
                            this.image_pan = point(px(0.), px(0.));
                            this.image_drag = None;
                            this.charts.update(cx, |charts, cx| {
                                charts.set_occluded(true, cx);
                            });
                            window.focus(&this.image_focus, cx);
                            cx.notify();
                        } else if let Some(id) = click_id.clone() {
                            this.send(Command::Image(id), cx);
                        }
                    })),
            )
            .into_any_element()
    }

    fn close_image(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.image_drag = None;
        self.charts
            .update(cx, |charts, cx| charts.set_occluded(false, cx));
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

    pub(super) fn image_viewer(
        &mut self,
        visibility: f32,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let state = self.display.image.clone();
        let viewport = self.image_bounds.get().size;
        let dragging = self.image_drag.is_some();

        // Clamp logical target pan first so bounds never drift infinitely beyond edges
        let target_placement = ImagePlacement::new(
            state.picture.as_ref().map(|p| {
                let s = p.image.size(0);
                (s.width.0 as f32, s.height.0 as f32)
            }),
            (f32::from(viewport.width), f32::from(viewport.height)),
            self.image_scale,
            (f32::from(self.image_pan.x), f32::from(self.image_pan.y)),
        );
        self.image_pan = point(px(target_placement.pan.0), px(target_placement.pan.1));

        // Critically damped spring for zoom; 1:1 tracking (.with_travel(!dragging)) while dragging!
        let anim_speed = self.display.animation_speed;
        let motion_disabled = cx.reduce_motion() || anim_speed.is_disabled();
        let spring_dur = anim_speed.scale_duration(Duration::from_millis(240));
        let scale_spring = gpui_kit::base::motion::Spring::new(spring_dur)
            .with_epsilon(0.002)
            .with_travel(!motion_disabled);
        let pan_spring = gpui_kit::base::motion::Spring::new(spring_dur)
            .with_epsilon(0.5)
            .with_travel(!dragging && !motion_disabled);

        let live_scale = gpui_kit::base::motion::spring(
            "lightbox-scale",
            self.image_scale,
            scale_spring,
            window,
            cx,
        );
        let live_pan_x = gpui_kit::base::motion::spring(
            "lightbox-pan-x",
            self.image_pan.x,
            pan_spring,
            window,
            cx,
        );
        let live_pan_y = gpui_kit::base::motion::spring(
            "lightbox-pan-y",
            self.image_pan.y,
            pan_spring,
            window,
            cx,
        );

        // Subtle entrance scale from 0.96 -> 1.0 (never scale(0)!)
        let entrance_scale = if motion_disabled {
            1.0
        } else {
            0.96 + 0.04 * visibility
        };

        let placement = ImagePlacement::new(
            state.picture.as_ref().map(|p| {
                let s = p.image.size(0);
                (s.width.0 as f32, s.height.0 as f32)
            }),
            (f32::from(viewport.width), f32::from(viewport.height)),
            live_scale * entrance_scale,
            (f32::from(live_pan_x), f32::from(live_pan_y)),
        );

        let radar_title = self
            .display
            .weather
            .as_ref()
            .and_then(|w| w.radar.as_ref())
            .and_then(|r| r.title.clone())
            .unwrap_or_else(|| "气象雷达预览".into());

        let bounds_cell = self.image_bounds.clone();
        let view = cx.entity().downgrade();

        div()
            .id("image-viewer")
            .occlude()
            .absolute()
            .inset_0()
            .bg(rgba(0x080E18EE))
            .text_color(rgb(0xF1F5F9))
            .opacity(visibility)
            .on_any_mouse_down(|_, window, cx| {
                window.prevent_default();
                cx.stop_propagation();
            })
            .on_mouse_move(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_scroll(|_, _, cx| {
                cx.stop_propagation();
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, event: &MouseDownEvent, window, cx| {
                    let viewport = this.image_bounds.get();
                    if !viewport.contains(&event.position) {
                        return;
                    }
                    let image = this.display.image.picture.as_ref().map(|p| p.image.size(0));
                    let p = ImagePlacement::new(
                        image.map(|s| (s.width.0 as f32, s.height.0 as f32)),
                        (
                            f32::from(viewport.size.width),
                            f32::from(viewport.size.height),
                        ),
                        this.image_scale,
                        (f32::from(this.image_pan.x), f32::from(this.image_pan.y)),
                    );
                    let image_bounds = Bounds::new(
                        viewport.origin + point(px(p.origin.0), px(p.origin.1)),
                        size(px(p.size.0), px(p.size.1)),
                    );
                    if !image_bounds.contains(&event.position) {
                        this.close_image(window, cx);
                    }
                }),
            )
            .p(px(20.))
            .flex()
            .flex_col()
            .gap(px(14.))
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
            // Floating Quick Look HUD Bar
            .child(
                div()
                    .w_full()
                    .pt(px(crate::platform::overlay_top_inset(
                        window.is_fullscreen(),
                    )))
                    .flex()
                    .items_center()
                    .justify_between()
                    .gap(px(16.))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .min_w_0()
                            .child(kit_icon("radar", 16.).text_color(rgb(0x38BDF8)))
                            .child(
                                label(radar_title, 14., 600.)
                                    .truncate()
                                    .text_color(rgb(0xF8FAFC)),
                            )
                            .children(state.picture.as_ref().map(|pic| {
                                label(pic.mime.clone(), 11., 450.)
                                    .px(px(7.))
                                    .py(px(2.))
                                    .rounded(px(5.))
                                    .bg(rgba(0xFFFFFF14))
                                    .text_color(rgb(0x94A3B8))
                            })),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.))
                            .px(px(10.))
                            .py(px(6.))
                            .rounded(px(12.))
                            .bg(rgba(0x182232E6))
                            .border_1()
                            .border_color(rgba(0xFFFFFF1F))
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
                                tabular(
                                    format!("{}%", (self.image_scale * 100.).round() as u32),
                                    12.,
                                    600.,
                                )
                                .w(px(46.))
                                .text_center()
                                .text_color(rgb(0xE2E8F0)),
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
                                    .label("1:1 复位")
                                    .on_click(cx.listener(|this, _, _, cx| {
                                        this.image_scale = 1.;
                                        this.image_pan = point(px(0.), px(0.));
                                        cx.notify();
                                    })),
                            )
                            .child(
                                Button::new("image-close")
                                    .track_focus(&self.image_controls[0])
                                    .label("关闭 · Esc")
                                    .on_click(cx.listener(|this, _, window, cx| {
                                        this.close_image(window, cx)
                                    })),
                            ),
                    ),
            )
            .when(state.loading, |root| {
                root.child(label("正在下载并解码高清雷达图…", 12.5, 450.).text_color(rgb(0x94A3B8)))
            })
            .when_some(state.error, |root, error| {
                root.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(label(error, 12.5, 450.).text_color(rgb(0xFCA5A5)))
                        .child(
                            Button::new("image-retry")
                                .track_focus(&self.image_controls[4])
                                .label("重试")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    if let Some(id) = this.display.image.id.clone() {
                                        this.send(Command::Image(id), cx);
                                    }
                                })),
                        ),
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
                                this.image_scale = if (this.image_scale - 1.).abs() < 0.05 {
                                    2.
                                } else {
                                    1.
                                };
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
        .rounded(px(8.))
}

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
mod tests {
    use super::{ImagePlacement, clamp_pan, focus_step, positioned_image, resources, zoom_pan};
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
        let mut element: Stateful<Img> = positioned_image(image, &fit, 0);
        let style = element.style();
        assert_eq!(style.position, Some(Position::Absolute));
        assert_eq!(style.size.width, Some(Length::from(px(fit.size.0))));
        assert_eq!(style.size.height, Some(Length::from(px(fit.size.1))));
    }

    #[test]
    fn pan_limits_and_cursor_anchored_zoom_stay_consistent() {
        assert_eq!(clamp_pan(100., 400., 800.), 0.);
        assert_eq!(clamp_pan(500., 1200., 800.), 200.);
        assert_eq!(clamp_pan(-500., 1200., 800.), -200.);
        assert!(resources(None).is_empty());

        assert_eq!(focus_step(None, 4, false), 0);
        assert_eq!(focus_step(Some(3), 4, false), 0);
        assert_eq!(focus_step(Some(0), 4, true), 3);

        let pan = zoom_pan((20., -10.), (350., 150.), (500., 500.), 2.);
        assert_eq!(pan, (-60., 80.));
    }
}
