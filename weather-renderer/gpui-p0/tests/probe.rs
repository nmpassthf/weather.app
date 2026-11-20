use gpui_kit::{
    AppContext, Bounds, Context, ElementInputHandler, HeadlessAppContext, IntoElement, Render,
    Role, ScrollDelta, Window, WindowBounds, WindowOptions, div, point,
    prelude::*,
    px, rgb, size,
    test::{TestInput, TestWindowExt},
};
use std::{path::PathBuf, sync::Arc};
use weather_gpui_p0::{Assets, Probe};

fn evidence() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/migration/evidence/p0")
}

struct KitChartTrial;
impl Render for KitChartTrial {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use gpui_kit::component::chart::LineChart;
        let points = weather_gpui_p0::fixture_points();
        div()
            .size_full()
            .relative()
            .bg(rgb(0x172231))
            .child(
                div().absolute().size_full().child(
                    LineChart::new(points.clone())
                        .id("kit-high")
                        .x(|p: &weather_gpui_p0::TemperaturePoint| p.date.clone())
                        .y(|p| p.max_temperature.unwrap())
                        .y_domain(-25., 40.)
                        .linear()
                        .stroke(rgb(0xef7459))
                        .x_axis(false)
                        .y_axis(false)
                        .grid(false)
                        .interactive(false)
                        .appear(false),
                ),
            )
            .child(
                div().absolute().size_full().child(
                    LineChart::new(points)
                        .id("kit-low")
                        .x(|p: &weather_gpui_p0::TemperaturePoint| p.date.clone())
                        .y(|p| p.min_temperature.unwrap())
                        .y_domain(-25., 40.)
                        .linear()
                        .stroke(rgb(0x50b5ed))
                        .x_axis(false)
                        .y_axis(false)
                        .grid(false)
                        .interactive(false)
                        .appear(false),
                ),
            )
    }
}

fn main() {
    fixed_corpus_has_all_eleven_required_cases();
    native_metal_probe_input_chart_scroll_and_assets();
    println!(
        "P0 probe: corpus, interactive custom canvas, and Kit LineChart overlay checks passed"
    );
}

fn native_metal_probe_input_chart_scroll_and_assets() {
    // Uses real Apple text shaping and Metal; it does not drive a native IME.
    let mut cx = HeadlessAppContext::with_platform(
        gpui_kit::platform::current_platform(true).text_system(),
        Arc::new(Assets),
        gpui_kit::platform::current_headless_renderer,
    );
    cx.update(|cx| {
        gpui_kit::init(cx);
        gpui_kit::component::Theme::change(gpui_kit::component::ThemeMode::Dark, None, cx);
    });
    let (handle, view) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(1180.), px(760.)),
                })),
                show: false,
                focus: false,
                ..Default::default()
            },
            cx,
            |window, cx| cx.new(|cx| Probe::new(window, cx)),
        )
        .unwrap()
    });
    cx.update_window(handle, |_, window, cx| {
        window.render_frame(cx);
        assert_eq!(window.find("station-input").role(), Some(Role::TextInput));
        assert_eq!(window.find("station-input").label(), Some("站点中文输入"));
        window.click("station-input", cx);
        assert_eq!(window.find("station-input").focused(), Some(true));
        let state = view.read(cx).input.clone();
        let bounds = window.find("station-input").bounds();
        let handler = ElementInputHandler::new(bounds, state);
        let mut input = TestInput::new(handler, window);
        input.compose_text(None, "bei", Some(3..3), cx);
        assert_eq!(input.marked_text_range(cx), Some(0..3));
        input.compose_text(None, "北京", Some(2..2), cx);
        assert_eq!(input.marked_text_range(cx), Some(0..2));
        input.commit_text("北京", cx);
        assert_eq!(input.marked_text_range(cx), None);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(view.read(cx).submitted, "北京");
        window.press("cmd-a", cx);
        window.press("backspace", cx);
        assert_eq!(view.read(cx).input.read(cx).value().as_ref(), "");
        window.input("北京", cx);
        window.press("enter", cx);
    })
    .unwrap();
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| {
        assert_eq!(view.read(cx).submitted, "北京");
        window.click("plot-scroll", cx);
        let selected = view.read(cx).selected_date.clone();
        window.press("right", cx);
        assert_ne!(view.read(cx).selected_date, selected);
        window.press("home", cx);
        assert_eq!(view.read(cx).selected_date, view.read(cx).points[0].date);
        window.press("end", cx);
        assert_eq!(view.read(cx).selected_date, view.read(cx).points.last().unwrap().date);
        window.press("enter", cx);
        window.press("space", cx);
        window.press("home", cx);
        window.scroll("plot-scroll", ScrollDelta::Pixels(point(px(-150.), px(0.))), cx);
        let before = view.read(cx).anchor();
        assert!(view.read(cx).scroll.offset().x < px(0.));
        window.click("prepend", cx);
        let after = view.read(cx).anchor();
        assert_eq!(before.0, after.0);
        assert!((before.1 - after.1).abs() < 0.1);
        assert_eq!(view.read(cx).points.len(), 40);
        window.click("prepend", cx);
        assert_eq!(view.read(cx).points.len(), 40);
        println!("SIMULATED composition/commit/select/delete/Enter PASS; roles/focus PASS; keyboard cursor PASS; real wheel dispatch + prepend date/offset anchor {:?} == {:?} PASS", before, after);
    }).unwrap();
    // Pump background image decode and foreground completion; capture real GPU pixels.
    cx.run_until_parked();
    cx.update_window(handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let capture = cx
        .capture_screenshot(handle)
        .expect("Metal capture must be available");
    let scale = cx
        .update_window(handle, |_, window, _| window.scale_factor())
        .unwrap();
    assert_eq!(capture.width(), (1180. * scale) as u32);
    let red = capture
        .pixels()
        .filter(|p| p[0] > 150 && p[0] > p[2].saturating_add(40))
        .count();
    let blue = capture
        .pixels()
        .filter(|p| p[2] > 150 && p[2] > p[0].saturating_add(40))
        .count();
    assert!(
        red > 100 && blue > 100,
        "two temperature lines must be painted: red={red} blue={blue}"
    );
    capture
        .save(evidence().join("probe-metal-offscreen.png"))
        .unwrap();
    let (kit_handle, _) = cx.update(|cx| {
        gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds {
                    origin: point(px(0.), px(0.)),
                    size: size(px(800.), px(300.)),
                })),
                show: false,
                focus: false,
                ..Default::default()
            },
            cx,
            |_, cx| cx.new(|_| KitChartTrial),
        )
        .unwrap()
    });
    cx.update_window(kit_handle, |_, window, cx| window.render_frame(cx))
        .unwrap();
    let kit_capture = cx
        .capture_screenshot(kit_handle)
        .expect("real Kit LineChart GPU capture");
    let kit_red = kit_capture
        .pixels()
        .filter(|p| p[0] > 180 && p[2] < 130)
        .count();
    let kit_blue = kit_capture
        .pixels()
        .filter(|p| p[2] > 180 && p[0] < 130)
        .count();
    assert!(
        kit_red > 100 && kit_blue > 100,
        "Kit overlay requires both series, red={kit_red} blue={kit_blue}"
    );
    kit_capture
        .save(evidence().join("kit-chart-metal-offscreen.png"))
        .unwrap();
    println!(
        "Kit LineChart overlay: real shared y-domain rendering PASS, red={kit_red} blue={kit_blue}; shared tooltip, keyboard selection, and pagination integration NOT implemented by this trial"
    );
    println!(
        "REAL Metal capture {}x{}, orange pixels {red}, blue pixels {blue}; screenshot is offscreen, not native-window/VoiceOver/IME proof",
        capture.width(),
        capture.height()
    );
}

fn fixed_corpus_has_all_eleven_required_cases() {
    let corpus: serde_json::Value =
        serde_json::from_str(include_str!("../fixtures/scenarios.json")).unwrap();
    let ids: Vec<_> = corpus["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["id"].as_str().unwrap())
        .collect();
    assert_eq!(
        ids,
        [
            "normal",
            "empty-stations",
            "short-history",
            "all-missing",
            "negative-temperature",
            "refresh-failure",
            "slow-search",
            "duplicate-results",
            "inherited-alert",
            "corrupt-radar",
            "engine-disconnected"
        ]
    );
}
