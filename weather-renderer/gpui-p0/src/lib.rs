use gpui_kit::{
    component::{
        button::Button,
        input::{Input, InputState},
    },
    prelude::*,
    *,
};
use serde::Deserialize;
use std::{
    borrow::Cow,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
};

pub struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match path {
            "p0/radar.svg" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../gui-assets/illustrations/radar-demo.svg"
            )))),
            "p0/icon.png" => Ok(Some(Cow::Borrowed(include_bytes!(
                "../../gui-assets/bundle-icons/128x128.png"
            )))),
            _ => gpui_kit::assets::Assets.load(path),
        }
    }
    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit::assets::Assets.list(path)
    }
}

#[derive(Clone, Deserialize, Debug)]
pub struct TemperaturePoint {
    pub date: String,
    pub max_temperature: Option<f32>,
    pub min_temperature: Option<f32>,
    pub forecast: bool,
}

pub fn fixture_points() -> Vec<TemperaturePoint> {
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/scenarios.json")).unwrap();
    serde_json::from_value(corpus["cases"][0]["data"]["history"].clone()).unwrap()
}

pub fn trace(event: &str, detail: impl serde::Serialize) {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    let elapsed_ms = START
        .get_or_init(std::time::Instant::now)
        .elapsed()
        .as_secs_f64()
        * 1000.;
    eprintln!(
        "{}",
        serde_json::json!({"event": event, "elapsed_ms": elapsed_ms, "detail": detail})
    );
}

const POINT_WIDTH: f32 = 80.;

pub struct Probe {
    pub input: Entity<InputState>,
    pub scroll: ScrollHandle,
    pub points: Vec<TemperaturePoint>,
    pub selected_date: String,
    pub submitted: String,
    pub focus: FocusHandle,
    pub runtime_reply: String,
    painted: Arc<AtomicBool>,
    _input_subscription: Subscription,
}

impl Probe {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let input =
            cx.new(|cx| InputState::new(window, cx).placeholder("输入北京，验证中文组合输入"));
        let subscription = cx.subscribe(&input, |this, input, event, cx| {
            if let gpui_kit::component::input::InputEvent::PressEnter { .. } = event {
                this.submitted = input.read(cx).value().to_string();
                trace("input-submit", &this.submitted);
                cx.notify();
            }
        });
        let points = fixture_points().split_off(23);
        Self {
            selected_date: points[0].date.clone(),
            points,
            input,
            scroll: ScrollHandle::new(),
            focus: cx.focus_handle(),
            submitted: String::new(),
            runtime_reply: "Tokio 尚未回复".into(),
            painted: Arc::new(AtomicBool::new(false)),
            _input_subscription: subscription,
        }
    }

    pub fn prepend(&mut self, cx: &mut Context<Self>) {
        let all = fixture_points();
        if self.points.len() == all.len() {
            return;
        }
        let anchor = self.anchor();
        let added = all.len() - self.points.len();
        self.points = all;
        self.scroll.set_offset(point(
            self.scroll.offset().x - px(added as f32 * POINT_WIDTH),
            px(0.),
        ));
        trace(
            "prepend",
            serde_json::json!({"before": anchor, "after": self.anchor(), "added": added}),
        );
        cx.notify();
    }

    pub fn anchor(&self) -> (String, f32) {
        let distance = f32::from(-self.scroll.offset().x).max(0.);
        let index = (distance / POINT_WIDTH).floor() as usize;
        (
            self.points[index.min(self.points.len() - 1)].date.clone(),
            distance % POINT_WIDTH,
        )
    }

    fn key(&mut self, key: &str, cx: &mut Context<Self>) {
        let index = self
            .points
            .iter()
            .position(|p| p.date == self.selected_date)
            .unwrap_or(0);
        let next = match key {
            "left" => index.saturating_sub(1),
            "right" => (index + 1).min(self.points.len() - 1),
            "home" => 0,
            "end" => self.points.len() - 1,
            "enter" | "space" => index,
            _ => return,
        };
        self.selected_date = self.points[next].date.clone();
        let left = -self.scroll.offset().x;
        let width = self.scroll.bounds().size.width;
        let selected_x = px(30. + next as f32 * POINT_WIDTH);
        if selected_x < left {
            self.scroll.set_offset(point(-selected_x, px(0.)));
        } else if selected_x > left + width {
            self.scroll
                .set_offset(point(width - selected_x - px(30.), px(0.)));
        }
        trace(
            "chart-key",
            serde_json::json!({"key": key, "date": self.selected_date}),
        );
        cx.notify();
    }
}

impl Render for Probe {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let points = self.points.clone();
        let selected = self.selected_date.clone();
        let painted = self.painted.clone();
        let chart = canvas(
            move |bounds, _, _| bounds,
            move |bounds, _, window, _| {
                let x = |i: usize| bounds.left() + px(30. + i as f32 * POINT_WIDTH);
                let y = |t: f32| bounds.bottom() - px(25. + (t + 25.) / 65. * 190.);
                for (high, color) in [(true, rgb(0xef7459)), (false, rgb(0x50b5ed))] {
                    let mut builder = PathBuilder::stroke(px(3.));
                    let mut started = false;
                    for (i, p) in points.iter().enumerate() {
                        if let Some(t) = if high {
                            p.max_temperature
                        } else {
                            p.min_temperature
                        } {
                            let p = point(x(i), y(t));
                            if started {
                                builder.line_to(p);
                            } else {
                                builder.move_to(p);
                                started = true;
                            }
                        } else {
                            started = false;
                        }
                    }
                    if let Ok(path) = builder.build() {
                        window.paint_path(path, color);
                    }
                }
                if let Some(index) = points.iter().position(|p| p.date == selected) {
                    let mut builder = PathBuilder::stroke(px(1.));
                    builder.move_to(point(x(index), bounds.top()));
                    builder.line_to(point(x(index), bounds.bottom()));
                    window.paint_path(builder.build().unwrap(), rgb(0xffffff));
                }
                if !painted.swap(true, Ordering::Relaxed) {
                    trace(
                        "first-paint-submitted",
                        "two-series canvas; presentation time not measured",
                    );
                }
            },
        )
        .w(px(self.points.len() as f32 * POINT_WIDTH + 60.))
        .h(px(240.));

        let current = self
            .points
            .iter()
            .find(|p| p.date == self.selected_date)
            .unwrap();
        let tooltip = format!(
            "{} 最高 {:.1}℃ / 最低 {:.1}℃ ({})",
            current.date,
            current.max_temperature.unwrap_or(f32::NAN),
            current.min_temperature.unwrap_or(f32::NAN),
            if current.forecast { "预报" } else { "历史" }
        );
        div()
            .size_full()
            .flex()
            .flex_col()
            .p_4()
            .gap_3()
            .bg(rgb(0x172231))
            .text_color(rgb(0xe6edf3))
            .text_size(px(16.))
            .child("P0 天气可行性实验 · 合成数据 · 不访问引擎或用户文件")
            .child(
                Input::new(&self.input)
                    .id("station-input")
                    .aria_label("站点中文输入"),
            )
            .child(
                div()
                    .id("submitted")
                    .role(Role::Status)
                    .test_support()
                    .aria_label(self.submitted.clone())
                    .child(format!("已提交：{}", self.submitted)),
            )
            .child(
                div()
                    .flex()
                    .gap_3()
                    .child(
                        Button::new("prepend")
                            .label("前插历史（保留日期锚点）")
                            .on_click(cx.listener(|this, _, _, cx| this.prepend(cx))),
                    )
                    .child(Button::new("quit").label("正常退出").on_click(|_, _, cx| {
                        trace("quit-request", "button");
                        cx.quit();
                    })),
            )
            .child("最高温（橙） / 最低温（蓝） · 点按绘图区后用 ← → Home End Enter 空格")
            .child(
                div()
                    .id("plot-scroll")
                    .test_support()
                    .role(Role::Group)
                    .aria_label("双序列温度图，可横向滚动")
                    .track_focus(&self.focus)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, window, cx| this.focus.focus(window, cx)),
                    )
                    .on_key_down(
                        cx.listener(|this, e: &KeyDownEvent, _, cx| this.key(&e.keystroke.key, cx)),
                    )
                    .overflow_x_scroll()
                    .h(px(240.))
                    .flex_shrink_0()
                    .track_scroll(&self.scroll)
                    .on_scroll(|e, _, _| trace("scroll-event", format!("{:?}", e.delta)))
                    .child(chart),
            )
            .child(
                div()
                    .id("chart-selection")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(tooltip.clone())
                    .child(tooltip),
            )
            .child(
                div()
                    .flex()
                    .gap_4()
                    .h(px(140.))
                    .child(img("p0/radar.svg").w(px(320.)).h(px(140.)))
                    .child(img("p0/icon.png").w(px(128.)).h(px(128.))),
            )
            .child(
                div()
                    .id("runtime-reply")
                    .test_support()
                    .role(Role::Status)
                    .aria_label(self.runtime_reply.clone())
                    .child(self.runtime_reply.clone()),
            )
    }
}
