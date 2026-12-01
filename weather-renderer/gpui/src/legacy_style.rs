//! Application-only CSS logical-pixel adapters from Tauri object 3e9ba8c.
//! No DPI scaling: the viewport is Window::viewport_size, never a card's width.
use gpui_kit::{
    component::{
        Icon,
        button::{Button, ButtonCustomVariant, ButtonVariants},
    },
    prelude::*,
    *,
};
use weather_gui_core::{ThemePreference, presentation::weather::WeatherAtmosphere};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub main_padding: f32,
    pub hero_padding: f32,
    pub location_size: f32,
    pub temperature_size: f32,
    pub weather_size: f32,
    pub metric_columns: u16,
    pub narrow: bool,
    pub compact: bool,
}
impl Layout {
    pub fn at(width: f32) -> Self {
        let narrow = width <= 820.;
        let compact = width <= 560.;
        Self {
            main_padding: if narrow {
                14.
            } else {
                (width * 0.03).clamp(22., 46.)
            },
            hero_padding: if compact {
                22.
            } else {
                (width * 0.04).clamp(24., 42.)
            },
            location_size: (width * 0.023).clamp(21., 31.),
            temperature_size: if compact {
                72.
            } else {
                (width * 0.08).clamp(68., 105.)
            },
            weather_size: if compact {
                112.
            } else {
                (width * 0.17).clamp(145., 220.)
            },
            metric_columns: if narrow {
                2
            } else if width <= 1050. {
                4
            } else {
                8
            },
            narrow,
            compact,
        }
    }
    pub fn metric_starts_row(self, index: usize) -> bool {
        index.is_multiple_of(self.metric_columns as usize)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Palette {
    pub bg: Hsla,
    pub bg_deep: Hsla,
    pub solid: Hsla,
    pub raised: Hsla,
    pub surface_muted: Hsla,
    pub line: Hsla,
    pub line_strong: Hsla,
    pub text: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
    pub weather_accent: Hsla,
    pub weather_wash: Hsla,
    pub weather_line: Hsla,
    pub dark: bool,
}
impl Palette {
    pub fn new(dark: bool, weather: WeatherAtmosphere) -> Self {
        let c = |light, night| rgb(if dark { night } else { light }).into();
        let (a, wash, wash_alpha, line, line_alpha) = match weather {
            WeatherAtmosphere::Clear => (0xd39739, 0xe1a645, 0.20, 0xc6841f, 0.34),
            WeatherAtmosphere::Cloudy => (0x71868a, 0x6f898d, 0.16, 0x657f84, 0.30),
            WeatherAtmosphere::Rain => (0x398cac, 0x358eb2, 0.18, 0x358eb2, 0.34),
            WeatherAtmosphere::Storm => (0x77718e, 0x6f678b, 0.19, 0x6f678b, 0.34),
            WeatherAtmosphere::Snow => (0x789ca9, 0x85b0be, 0.18, 0x74a1b0, 0.32),
            WeatherAtmosphere::Fog => (0x7d8e8e, 0x7f9393, 0.16, 0x728888, 0.29),
            WeatherAtmosphere::Unknown if dark => (0x4f7e83, 0x5f9b9c, 0.12, 0x78b8b8, 0.23),
            WeatherAtmosphere::Unknown => (0x4f7e83, 0x488084, 0.15, 0x488084, 0.28),
        };
        Self {
            bg: c(0xedf1ef, 0x07171b),
            bg_deep: c(0xdce6e1, 0x0b2024),
            solid: c(0xf8faf8, 0x0e2429),
            raised: c(0xffffff, 0x153037),
            surface_muted: c(0xe4ebe7, 0x142d32),
            line: rgb(if dark { 0xceebea } else { 0x102b31 })
                .opacity(if dark { 0.10 } else { 0.11 })
                .into(),
            line_strong: rgb(if dark { 0xceebea } else { 0x102b31 })
                .opacity(if dark { 0.19 } else { 0.20 })
                .into(),
            text: c(0x102b31, 0xe5f0ed),
            muted: c(0x607579, 0x94aaa8),
            accent: c(0x087f86, 0x72d1d0),
            accent_soft: c(0xd6e9e6, 0x173f42),
            success: rgb(0x287d61).into(),
            warning: rgb(0xad681e).into(),
            danger: rgb(0xb94a4e).into(),
            weather_accent: rgb(a).into(),
            weather_wash: rgb(wash).opacity(wash_alpha).into(),
            weather_line: rgb(line).opacity(line_alpha).into(),
            dark,
        }
    }
    pub fn interpolate(self, target: Self, progress: f32) -> Self {
        Self {
            bg: mix(self.bg, target.bg, progress),
            bg_deep: mix(self.bg_deep, target.bg_deep, progress),
            solid: mix(self.solid, target.solid, progress),
            raised: mix(self.raised, target.raised, progress),
            surface_muted: mix(self.surface_muted, target.surface_muted, progress),
            line: mix(self.line, target.line, progress),
            line_strong: mix(self.line_strong, target.line_strong, progress),
            text: mix(self.text, target.text, progress),
            muted: mix(self.muted, target.muted, progress),
            accent: mix(self.accent, target.accent, progress),
            accent_soft: mix(self.accent_soft, target.accent_soft, progress),
            success: mix(self.success, target.success, progress),
            warning: mix(self.warning, target.warning, progress),
            danger: mix(self.danger, target.danger, progress),
            weather_accent: target.weather_accent,
            weather_wash: target.weather_wash,
            weather_line: target.weather_line,
            dark: target.dark,
        }
    }
    pub fn small_shadow(self) -> BoxShadow {
        BoxShadow {
            inset: false,
            color: if self.dark {
                rgb(0).opacity(0.24).into()
            } else {
                rgb(0x2a433e).opacity(0.10).into()
            },
            offset: point(px(0.), px(if self.dark { 12. } else { 10. })),
            blur_radius: px(if self.dark { 32. } else { 28. }),
            spread_radius: px(0.),
        }
    }
    pub fn detail_shadow(self) -> BoxShadow {
        BoxShadow {
            inset: false,
            color: rgb(0x2a433e).opacity(0.07).into(),
            offset: point(px(0.), px(10.)),
            blur_radius: px(34.),
            spread_radius: px(0.),
        }
    }
    pub fn shadow(self) -> BoxShadow {
        BoxShadow {
            inset: false,
            color: if self.dark {
                rgb(0x000000).opacity(0.34).into()
            } else {
                rgb(0x2a433e).opacity(0.12).into()
            },
            offset: point(px(0.), px(if self.dark { 26. } else { 24. })),
            blur_radius: px(if self.dark { 72. } else { 64. }),
            spread_radius: px(0.),
        }
    }
}

/// CSS color-mix(in srgb), including premultiplied alpha for translucent colors.
pub(crate) fn mix(first: Hsla, second: Hsla, second_weight: f32) -> Hsla {
    let a: Rgba = first.into();
    let b: Rgba = second.into();
    let aw = a.a * (1. - second_weight);
    let bw = b.a * second_weight;
    let alpha = aw + bw;
    if alpha == 0. {
        return transparent_black();
    }
    Rgba {
        r: (a.r * aw + b.r * bw) / alpha,
        g: (a.g * aw + b.g * bw) / alpha,
        b: (a.b * aw + b.b * bw) / alpha,
        a: alpha,
    }
    .into()
}
pub(crate) fn next_theme(theme: ThemePreference) -> ThemePreference {
    match theme {
        ThemePreference::System => ThemePreference::Dark,
        ThemePreference::Dark => ThemePreference::Light,
        ThemePreference::Light => ThemePreference::System,
    }
}
pub(crate) fn label(value: impl Into<SharedString>, size: f32, weight: f32) -> Div {
    div()
        .text_size(px(size))
        .font_weight(FontWeight(weight))
        .child(value.into())
}
pub(crate) fn kicker(value: &'static str, palette: Palette) -> Div {
    label(value, 9., 800.).text_color(palette.accent)
}
pub(crate) fn icon(name: &'static str, size: f32) -> Icon {
    // Inline RenderOnce inherits the parent tint; raw Svg needs a local color.
    let icon = Icon::default()
        .path(format!("weather/ui/{name}.svg"))
        .size(px(size))
        .flex_shrink_0();
    // Original symbol geometry is unchanged; CSS context changes stroke width.
    let stroke = match name {
        "comfort" | "air" => Some("1.9"),
        "warning" => Some("1.85"),
        _ => None,
    };
    let icon = if let Some(stroke) = stroke {
        let bytes = crate::assets::Assets
            .load(&format!("weather/ui/{name}.svg"))
            .expect("embedded icon")
            .expect("registered icon");
        let source = std::str::from_utf8(&bytes).expect("SVG UTF-8").replacen(
            "stroke-width=\"1.8\"",
            &format!("stroke-width=\"{stroke}\""),
            1,
        );
        icon.data(source.as_bytes())
    } else {
        icon
    };
    if name == "warning" {
        icon.transform(Transformation::translate(point(px(0.), px(-0.25))))
    } else {
        icon
    }
}
/// Use the same sans-serif face for application content and window-level overlays.
pub(crate) fn body_font() -> Font {
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            "PingFang SC".into(),
            "Microsoft YaHei".into(),
            "Noto Sans CJK SC".into(),
        ])),
        ..font(if cfg!(target_os = "macos") {
            "PingFang SC"
        } else if cfg!(target_os = "windows") {
            "Microsoft YaHei"
        } else {
            ".SystemUIFont"
        })
    }
}
pub(crate) fn weather_shift(description: Option<&str>, side: f32) -> Point<Pixels> {
    use weather_gui_core::presentation::weather::{WeatherAtmosphere::*, weather_atmosphere};
    let (x, y) = match weather_atmosphere(description) {
        Cloudy => (0., -0.01),
        Rain => (-0.04, -0.01),
        Storm => (-0.03, -0.01),
        Snow => (-0.03, -0.03),
        Fog => (0., -0.04),
        _ => (0., 0.),
    };
    point(px(side * x), px(side * y))
}
pub(crate) fn button(id: impl Into<ElementId>, palette: Palette, cx: &App) -> Button {
    Button::new(id)
        .custom(
            ButtonCustomVariant::new(cx)
                .color(palette.surface_muted.opacity(0.84))
                .foreground(palette.text)
                .hover(palette.solid.opacity(0.55))
                .active(palette.accent_soft),
        )
        .h_auto()
        .px(px(14.))
        .py(px(9.))
        .rounded(px(11.))
        .border_1()
        .border_color(palette.line)
        .text_size(px(13.))
        .font_weight(FontWeight(650.))
}

/// Preview topbar, city navigation and hero refresh use this unskinned Kit button.
/// The component Button's custom variant attenuates its idle fill to 20%, and
/// its built-in focus line is not the old CSS 3px outline with a 2px gap.
#[derive(Clone, Copy)]
pub(crate) enum ShellControl {
    Quiet,
    Refresh,
    Station { selected: bool, narrow: bool },
    AddStation,
}

impl ShellControl {
    fn surface(self, p: Palette, hovered: bool) -> Hsla {
        match self {
            Self::Quiet => p.surface_muted.opacity(0.84),
            Self::Refresh => p.raised,
            Self::Station { selected: true, .. } => p.accent_soft.opacity(0.86),
            Self::Station {
                selected: false, ..
            } if hovered => p.solid.opacity(0.55),
            _ => transparent_black(),
        }
    }

    fn hover_style(self, p: Palette) -> StyleRefinement {
        let style = StyleRefinement::default().bg(self.surface(p, true));
        match self {
            Self::Quiet | Self::Refresh => style.top(px(-1.)),
            Self::AddStation => style
                .top(px(-1.))
                .border_color(p.accent)
                .text_color(p.accent),
            Self::Station { .. } => style,
        }
    }

    fn disabled_style(self, s: gpui_kit::base::StateStyle) -> gpui_kit::base::StateStyle {
        if matches!(self, Self::Refresh) {
            // Old .refresh-button:disabled does not share .button opacity.
            // Locked GPUI has no wait cursor; leave that parity gap explicit.
            s.cursor_default()
        } else {
            s.opacity(0.42).cursor_default()
        }
    }

    fn outline_radii(self) -> Corners<Pixels> {
        let (tl, tr, br, bl) = match self {
            Self::Quiet => (11., 11., 11., 11.),
            Self::Refresh => (999., 999., 999., 999.),
            Self::Station { narrow: false, .. } => (0., 14., 14., 0.),
            Self::Station { narrow: true, .. } => (13., 13., 13., 13.),
            Self::AddStation => (4., 13., 13., 13.),
        };
        // CSS outline follows the border radius, expanded by gap + width.
        Corners {
            top_left: px(tl + 5.),
            top_right: px(tr + 5.),
            bottom_right: px(br + 5.),
            bottom_left: px(bl + 5.),
        }
    }
}

/// A keyboard-visible focus survives mouse movement, but not a pointer press
/// or a focus change. Keyboard acquisition is recorded after key dispatch,
/// before another platform event can overwrite GPUI's global input modality.
#[derive(Default)]
struct ShellFocusVisibility(std::cell::Cell<bool>);

impl ShellFocusVisibility {
    fn keyboard_dispatched(&self, focused: bool) {
        self.0.set(focused);
    }

    fn focus_changed(&self, focused: bool, keyboard: bool) {
        // focus_in is delivered at draw end, not when Window::focus changes.
        // Its current modality must not erase the earlier keyboard signal.
        self.outline_visible(focused, keyboard);
    }

    fn outline_visible(&self, focused: bool, keyboard: bool) -> bool {
        let visible = focused && (keyboard || self.0.get());
        self.0.set(visible);
        visible
    }

    fn pointer_down(&self) -> bool {
        self.0.replace(false)
    }
}

struct ShellFocus {
    handle: FocusHandle,
    visibility: std::rc::Rc<ShellFocusVisibility>,
    _subscriptions: [Subscription; 3],
}

impl ShellFocus {
    fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let handle = cx.focus_handle();
        let visibility = std::rc::Rc::new(ShellFocusVisibility::default());
        let gained = visibility.clone();
        let lost = visibility.clone();
        let owner_window = window.window_handle().window_id();
        let subscriptions = [
            // Kit's Tab/Shift-Tab actions change Window::focus before this
            // synchronous observer runs. Unlike focus_in, it does not wait
            // for drawing, so a following MouseMove cannot lose acquisition.
            cx.observe_keystrokes(move |this, _, window, _| {
                if window.window_handle().window_id() == owner_window {
                    this.visibility
                        .keyboard_dispatched(this.handle.is_focused(window));
                    window.refresh();
                }
            }),
            window.on_focus_in(&handle, cx, move |window, _| {
                gained.focus_changed(true, window.last_input_was_keyboard());
                window.refresh();
            }),
            window.on_focus_out(&handle, cx, move |_, window, _| {
                lost.focus_changed(false, false);
                window.refresh();
            }),
        ];
        Self {
            handle,
            visibility,
            _subscriptions: subscriptions,
        }
    }
}

// Keep the component Button's exact pointer-focus policy while using its
// unskinned Base implementation. The callbacks make this policy CPU-testable
// without initializing a Window or App; production invokes the same function.
fn shell_pointer_down(
    button: MouseButton,
    prevent_default: impl FnOnce(),
    suppress_text_selection: impl FnOnce(),
) {
    prevent_default();
    if button == MouseButton::Left {
        suppress_text_selection();
    }
}

pub(crate) fn shell_button(
    id: impl Into<ElementId>,
    p: Palette,
    control: ShellControl,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::base::Button {
    let id = id.into();
    let state = window.use_keyed_state(id.clone(), cx, ShellFocus::new);
    let state = state.read(cx);
    let focused = state.handle.is_focused(window);
    let visible = state
        .visibility
        .outline_visible(focused, window.last_input_was_keyboard());
    let pressed = state.visibility.clone();
    let outside = state.visibility.clone();
    shell_button_style(id, p, control)
        .track_focus(&state.handle)
        .on_any_mouse_down(move |event, window, cx| {
            shell_pointer_down(
                event.button,
                || window.prevent_default(),
                || gpui_kit::base::GlobalState::suppress_text_selection(cx),
            );
            if pressed.pointer_down() {
                window.refresh();
            }
        })
        .on_mouse_down_out(move |_, window, _| {
            if outside.pointer_down() {
                window.refresh();
            }
        })
        .when(visible, |b| b.child(shell_focus_outline(p, control)))
}

fn shell_button_style(id: ElementId, p: Palette, control: ShellControl) -> gpui_kit::base::Button {
    gpui_kit::base::Button::new(id)
        .relative()
        .flex_shrink_0()
        .h_auto()
        .px(px(14.))
        .py(px(9.))
        .rounded(px(11.))
        .border_1()
        .border_color(p.line)
        .bg(control.surface(p, false))
        .text_color(p.text)
        .text_size(px(13.))
        .font_weight(FontWeight(650.))
        .line_height(relative(1.25))
        .cursor_pointer()
        .styles(|styles| styles.disabled(|s| control.disabled_style(s)))
        .hover(move |_| control.hover_style(p))
        .when(matches!(control, ShellControl::Refresh), |b| {
            b.rounded_full()
                .px(px(11.))
                .py(px(8.))
                .border_color(p.line_strong)
                .text_color(p.accent)
                .text_size(px(11.))
                .font_weight(FontWeight(700.))
                .line_height(relative(1.))
                .shadow(vec![p.small_shadow()])
        })
}

fn shell_focus_outline(p: Palette, control: ShellControl) -> Div {
    let radii = control.outline_radii();
    // Absolute positioning starts inside the parent's border. Stations have
    // no layout border; their selected 1px edge is an inset shadow (old CSS).
    let border = if matches!(control, ShellControl::Station { .. }) {
        0.
    } else {
        1.
    };
    let inset = px(-5. - border);
    div()
        .absolute()
        .top(inset)
        .bottom(inset)
        .left(inset)
        .right(inset)
        .border(px(3.))
        .border_color(p.accent.opacity(0.4))
        .rounded_tl(radii.top_left)
        .rounded_tr(radii.top_right)
        .rounded_br(radii.bottom_right)
        .rounded_bl(radii.bottom_left)
}

#[cfg(test)]
mod tests {
    use super::{
        Layout, Palette, ShellControl, ShellFocusVisibility, mix, next_theme, shell_button_style,
        shell_focus_outline, shell_pointer_down, weather_shift,
    };
    use gpui_kit::{MouseButton, Rgba, Styled, px, rgb, rgba};
    use weather_gui_core::{ThemePreference, presentation::weather::WeatherAtmosphere};
    // These exercise the production style builders without an App, Window,
    // platform initializer, fixture runner, or graphical test harness.
    #[test]
    fn small_icon_inline_render_once_preserves_fixed_layout() {
        fn inline_child<T: gpui_kit::RenderOnce + gpui_kit::IntoElement>(child: T) {
            // Construction only: no App/Window or rendering. Inheritance is
            // resolved by the locked Icon RenderOnce implementation at render.
            let _ = gpui_kit::div().child(child);
        }
        use gpui_kit::ParentElement as _;
        for (name, side) in [
            ("theme", 18.),
            ("more", 19.),
            ("plus", 16.),
            ("refresh", 15.),
            ("comfort", 14.),
            ("air", 14.),
            ("warning", 21.),
        ] {
            let mut icon: gpui_kit::component::Icon = super::icon(name, side);
            assert_eq!(icon.style().size.width, Some(px(side).into()));
            assert_eq!(icon.style().size.height, Some(px(side).into()));
            assert_eq!(icon.style().flex_shrink, Some(0.));
            inline_child(icon);
        }
    }

    #[test]
    fn small_icon_raw_svg_requires_local_color_despite_parent_style() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Unknown);
            for (name, side, control, tint) in [
                ("theme", 18., ShellControl::Quiet, p.text),
                ("more", 19., ShellControl::Quiet, p.text),
                ("plus", 16., ShellControl::AddStation, p.muted),
                ("refresh", 15., ShellControl::Refresh, p.accent),
            ] {
                let mut parent = shell_button_style(name.into(), p, control).text_color(tint);
                assert_eq!(parent.style().text.color, Some(tint));
                let mut raw = gpui_kit::svg()
                    .path(format!("weather/ui/{name}.svg"))
                    .size(px(side))
                    .flex_shrink_0();
                // Svg::paint tests this local option before asset lookup. This
                // reproduces its gate, not native rendering or Icon inheritance.
                assert_eq!(raw.style().text.color, None);
                assert_eq!(raw.text_color(tint).style().text.color, Some(tint));
            }
            assert_eq!(
                ShellControl::AddStation.hover_style(p).text.color,
                Some(p.accent)
            );
        }
    }

    #[test]
    fn hero_refresh_production_style_and_focus_boundary() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Rain);
            let control = ShellControl::Refresh;
            let mut button = shell_button_style("retry".into(), p, control);
            let style = button.style();
            assert_eq!(style.background, Some(p.raised.into()));
            assert_eq!(style.border_color, Some(p.line_strong));
            assert_eq!(style.text.color, Some(p.accent));
            assert_eq!(style.padding.left, Some(px(11.).into()));
            assert_eq!(style.padding.top, Some(px(8.).into()));
            assert_eq!(style.opacity, None);
            let hover = control.hover_style(p);
            assert_eq!(hover.background, Some(p.raised.into()));
            assert_eq!(hover.inset.top, Some(px(-1.).into()));
            let mut disabled = control.disabled_style(gpui_kit::base::StateStyle::default());
            assert_eq!(disabled.style().opacity, None);
            assert_eq!(disabled.style().inset.top, None);
            assert!(button.disabled(true).is_disabled());
            let mut outline = shell_focus_outline(p, control);
            assert_eq!(outline.style().border_widths.top, Some(px(3.).into()));
            assert_eq!(outline.style().inset.top, Some(px(-6.).into()));
            assert_eq!(outline.style().border_color, Some(p.accent.opacity(0.4)));
            assert_eq!(
                outline.style().corner_radii.top_left,
                Some(px(1004.).into())
            );
        }
    }

    #[test]
    fn shell_pointer_down_preserves_keyboard_target_for_every_mouse_button() {
        use std::cell::Cell;
        for button in MouseButton::all() {
            let prevented = Cell::new(false);
            let selection_suppressed = Cell::new(false);
            shell_pointer_down(
                button,
                || prevented.set(true),
                || {
                    assert!(
                        prevented.get(),
                        "focus prevention must precede selection suppression"
                    );
                    selection_suppressed.set(true);
                },
            );
            // Div's automatic focus transfer is gated by default_prevented.
            // A right/middle press on B must leave the keyboard target at A.
            assert!(prevented.get(), "{button:?} must not transfer focus");
            assert_eq!(selection_suppressed.get(), button == MouseButton::Left);
        }
    }

    #[test]
    fn shell_keyboard_acquisition_survives_mouse_move_before_first_paint() {
        let state = ShellFocusVisibility::default();
        assert!(!state.outline_visible(false, false));
        // Tab changes Window::focus; the real post-dispatch keystroke observer
        // records that target synchronously. No focus_in has been delivered.
        state.keyboard_dispatched(true);
        // MouseMove arrives before the first draw and before Tab keyup.
        let first_draw = state.outline_visible(true, false);
        state.focus_changed(true, false); // Delayed focus_in, mouse modality.
        let subsequent_draw = state.outline_visible(true, false);
        assert!(
            first_draw,
            "keyboard acquisition must be visible on its first paint"
        );
        assert!(
            subsequent_draw,
            "delayed focus_in must not erase acquisition"
        );

        let pressed_before_paint = ShellFocusVisibility::default();
        pressed_before_paint.keyboard_dispatched(true);
        assert!(pressed_before_paint.pointer_down());
        assert!(!pressed_before_paint.outline_visible(true, false));
        pressed_before_paint.focus_changed(true, false);
        assert!(
            !pressed_before_paint.outline_visible(true, false),
            "a real pointer press must clear acquisition before the delayed callback"
        );
    }

    #[test]
    fn shell_keyboard_outline_survives_mouse_move_until_press_or_blur() {
        let state = ShellFocusVisibility::default();
        assert!(!state.outline_visible(false, false));
        state.keyboard_dispatched(true); // Tab action and post-dispatch observer.
        assert!(state.outline_visible(true, true));
        state.focus_changed(true, true); // Draw-end notification.
        // MouseMove clears GPUI's keyboard flag, not the FocusHandle.
        assert!(state.outline_visible(true, false));
        assert!(state.outline_visible(true, false));
        assert!(!state.outline_visible(false, false)); // Focus is lost.
        state.focus_changed(true, false); // Pointer-mode programmatic focus.
        assert!(!state.outline_visible(true, false));
        assert!(state.outline_visible(true, true)); // Keyboard resumes.
        assert!(state.pointer_down()); // Actual inside/outside pointer press.
        assert!(!state.outline_visible(true, false));
        assert!(!state.pointer_down());
        state.focus_changed(false, true);
        assert!(!state.outline_visible(false, true));
        state.keyboard_dispatched(true);
        assert!(state.outline_visible(true, false));
        state.focus_changed(false, false); // Delivered blur clears the latch.
        state.focus_changed(true, false);
        assert!(!state.outline_visible(true, false));
        state.keyboard_dispatched(true);
        state.keyboard_dispatched(false); // Next Tab selects a different control.
        assert!(!state.outline_visible(false, false));
    }

    #[test]
    fn shell_controls_use_legacy_surfaces_and_hover_without_kit_tint() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Unknown);
            let quiet = ShellControl::Quiet;
            let mut button = shell_button_style("test-quiet".into(), p, quiet);
            assert_eq!(
                button.style().background,
                Some(p.surface_muted.opacity(0.84).into())
            );
            assert_eq!(quiet.surface(p, false), quiet.surface(p, true));
            assert_eq!(quiet.hover_style(p).inset.top, Some(px(-1.).into()));
            assert_eq!(button.style().border_color, Some(p.line));
            assert_eq!(button.style().padding.left, Some(px(14.).into()));
            assert_eq!(button.style().padding.top, Some(px(9.).into()));
            assert_eq!(button.style().corner_radii.top_left, Some(px(11.).into()));
            assert!(button.disabled(true).is_disabled());

            for selected in [false, true] {
                let station = ShellControl::Station {
                    selected,
                    narrow: false,
                };
                assert_eq!(
                    station.surface(p, false),
                    if selected {
                        p.accent_soft.opacity(0.86)
                    } else {
                        gpui_kit::transparent_black()
                    }
                );
                assert_eq!(
                    station.surface(p, true),
                    if selected {
                        p.accent_soft.opacity(0.86)
                    } else {
                        p.solid.opacity(0.55)
                    }
                );
                assert!(
                    station.hover_style(p).inset.top.is_none(),
                    "station hover never lifts"
                );
            }
            let add = ShellControl::AddStation;
            assert_eq!(add.surface(p, true), gpui_kit::transparent_black());
            assert_eq!(add.hover_style(p).border_color, Some(p.accent));
            assert_eq!(add.hover_style(p).text.color, Some(p.accent));
        }
    }

    #[test]
    fn shell_keyboard_outline_keeps_three_pixel_band_and_two_pixel_gap() {
        for dark in [false, true] {
            let p = Palette::new(dark, WeatherAtmosphere::Unknown);
            for (control, inset, radius) in [
                (ShellControl::Quiet, -6., 16.),
                (
                    ShellControl::Station {
                        selected: false,
                        narrow: false,
                    },
                    -5.,
                    5.,
                ),
                (
                    ShellControl::Station {
                        selected: true,
                        narrow: true,
                    },
                    -5.,
                    18.,
                ),
                (ShellControl::AddStation, -6., 9.),
            ] {
                let mut ring = shell_focus_outline(p, control);
                let style = ring.style();
                assert_eq!(style.border_widths.top, Some(px(3.).into()));
                assert_eq!(style.inset.top, Some(px(inset).into()));
                assert_eq!(style.corner_radii.top_left, Some(px(radius).into()));
                assert_eq!(style.border_color, Some(p.accent.opacity(0.4)));
            }
        }
    }

    #[test]
    fn viewport_breakpoints_drive_production_metric_rows_and_clamps() {
        for (width, cols, narrow, compact) in [
            (1180., 8, false, false),
            (1051., 8, false, false),
            (1050., 4, false, false),
            (920., 4, false, false),
            (821., 4, false, false),
            (820., 2, true, false),
            (561., 2, true, false),
            (560., 2, true, true),
        ] {
            let l = Layout::at(width);
            assert_eq!(
                (l.metric_columns, l.narrow, l.compact),
                (cols, narrow, compact)
            );
            assert_eq!(
                (0..8).filter(|i| l.metric_starts_row(*i)).count(),
                8 / cols as usize
            );
            assert!(l.weather_size * 0.82 < l.weather_size);
        }
        let l = Layout::at(1180.);
        assert!((l.main_padding - 35.4).abs() < 0.001);
        assert_eq!(l.hero_padding, 42.);
        assert!((l.temperature_size - 94.4).abs() < 0.001);
        assert_eq!(Layout::at(3000.).weather_size, 220.);
    }
    #[test]
    fn weather_art_translation_scales_from_the_image_not_dpi() {
        let rain = weather_shift(Some("雨"), 62.);
        assert!((f32::from(rain.x) + 2.48).abs() < 0.001);
        assert!((f32::from(rain.y) + 0.62).abs() < 0.001);
        assert_eq!(
            weather_shift(None, 200.),
            gpui_kit::point(gpui_kit::px(0.), gpui_kit::px(0.))
        );
        let snow = weather_shift(Some("雪"), 200.);
        assert_eq!(snow.x, snow.y);
    }
    #[test]
    fn theme_cycle_and_weather_overrides_preserve_css_order() {
        let mut t = ThemePreference::System;
        for expected in [
            ThemePreference::Dark,
            ThemePreference::Light,
            ThemePreference::System,
        ] {
            t = next_theme(t);
            assert_eq!(t, expected);
        }
        let light = Palette::new(false, WeatherAtmosphere::Rain);
        let dark = Palette::new(true, WeatherAtmosphere::Rain);
        assert_eq!(light.weather_wash, dark.weather_wash);
        assert_ne!(light.solid, dark.solid);
        assert_eq!(light.warning, dark.warning);
        assert_eq!(mix(light.solid, light.weather_wash, 0.), light.solid);
        let mixed: Rgba = mix(rgb(0xffffff).into(), rgba(0x00000000).into(), 0.4).into();
        assert!((mixed.a - 0.6).abs() < 0.001);
        assert!((mixed.r - 1.).abs() < 0.001);
    }
}
