//! Apple-inspired visual language: atmospheric sky tinting, frosted glass hierarchy,
//! open-source typography (`LXGW Neo XiHei` + `Noto Sans SC` + `Outfit`), and tactile controls.
use gpui_kit::{component::Icon, prelude::*, *};
use std::sync::Arc;
use weather_gui_core::{ThemePreference, presentation::weather::WeatherAtmosphere};

#[derive(Clone, Copy, Debug)]
pub(crate) struct Layout {
    pub sidebar_width: f32,
    pub main_padding: f32,
    pub location_size: f32,
    pub temperature_size: f32,
    pub weather_size: f32,
    pub metric_columns: u16,
    pub narrow: bool,
    pub compact: bool,
}

impl Layout {
    pub fn at(width: f32) -> Self {
        let narrow = width <= 840.;
        let compact = width <= 580.;
        Self {
            sidebar_width: 256.,
            main_padding: if narrow {
                18.
            } else {
                (width * 0.032).clamp(26., 44.)
            },
            location_size: (width * 0.025).clamp(24., 32.),
            temperature_size: if compact {
                68.
            } else {
                (width * 0.072).clamp(72., 88.)
            },
            weather_size: if compact {
                104.
            } else {
                (width * 0.125).clamp(124., 156.)
            },
            metric_columns: if narrow { 2 } else { 4 },
            narrow,
            compact,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Palette {
    pub bg: Hsla,
    pub sidebar: Hsla,
    pub card: Hsla,
    pub card_elevated: Hsla,
    pub fill_subtle: Hsla,
    pub fill_hover: Hsla,
    pub fill_active: Hsla,
    pub border: Hsla,
    pub border_strong: Hsla,
    pub specular: Hsla,
    pub text: Hsla,
    pub text_secondary: Hsla,
    pub muted: Hsla,
    pub accent: Hsla,
    pub accent_soft: Hsla,
    pub success: Hsla,
    pub warning: Hsla,
    pub danger: Hsla,
    pub temp_warm: Hsla,
    pub temp_cool: Hsla,
    pub sky_top: Hsla,
    pub sky_mid: Hsla,
    pub sky_horizon: Hsla,
    pub sky_glow: Hsla,
    pub sky_secondary_glow: Hsla,
    pub weather_accent: Hsla,
    pub dark: bool,
}

impl Palette {
    pub fn new(dark: bool, weather: WeatherAtmosphere) -> Self {
        let c = |light: u32, night: u32| -> Hsla { rgb(if dark { night } else { light }).into() };
        let (
            sky_top_hex,
            sky_mid_hex,
            sky_horizon_hex,
            glow_hex,
            glow_alpha,
            sec_glow_hex,
            sec_glow_alpha,
            weather_accent_hex,
        ) = match weather {
            WeatherAtmosphere::Clear => {
                if dark {
                    (
                        0x102A4C, 0x0D1D36, 0x15192B, 0xF59E0B, 0.22, 0x38BDF8, 0.12, 0xFBBF24,
                    )
                } else {
                    (
                        0xC8E3FF, 0xE3F0FF, 0xFAF3E8, 0xFBBF24, 0.30, 0x60A5FA, 0.16, 0xEA580C,
                    )
                }
            }
            WeatherAtmosphere::Cloudy => {
                if dark {
                    (
                        0x18283E, 0x121D2D, 0x0E1521, 0x94A3B8, 0.18, 0x64748B, 0.12, 0x94A3B8,
                    )
                } else {
                    (
                        0xD2E0F0, 0xE6EDF6, 0xF4F6FA, 0x94A3B8, 0.24, 0x7DD3FC, 0.14, 0x475569,
                    )
                }
            }
            WeatherAtmosphere::Rain => {
                if dark {
                    (
                        0x0E2744, 0x0D1D33, 0x0B1424, 0x38BDF8, 0.22, 0x0EA5E9, 0.13, 0x38BDF8,
                    )
                } else {
                    (
                        0xC4DCF6, 0xDCEAF8, 0xEEF4FA, 0x3B82F6, 0.25, 0x38BDF8, 0.16, 0x0284C7,
                    )
                }
            }
            WeatherAtmosphere::Storm => {
                if dark {
                    (
                        0x1E1D46, 0x151733, 0x0D1122, 0x818CF8, 0.24, 0xF59E0B, 0.10, 0x818CF8,
                    )
                } else {
                    (
                        0xCDD4F4, 0xE2E6F8, 0xF1F3FA, 0x6366F1, 0.24, 0xF59E0B, 0.12, 0x4F46E5,
                    )
                }
            }
            WeatherAtmosphere::Snow => {
                if dark {
                    (
                        0x112E44, 0x0E2032, 0x0B1522, 0x67E8F9, 0.20, 0xBAE6FD, 0.12, 0x67E8F9,
                    )
                } else {
                    (
                        0xCAF0FA, 0xE4F6FC, 0xF5FAFD, 0x38BDF8, 0.24, 0xA5F3FC, 0.18, 0x0891B2,
                    )
                }
            }
            WeatherAtmosphere::Fog => {
                if dark {
                    (
                        0x1B2733, 0x141D26, 0x0E141B, 0xCBD5E1, 0.16, 0x94A3B8, 0.11, 0x9CA3AF,
                    )
                } else {
                    (
                        0xDAE2EC, 0xEAEFF5, 0xF6F8FA, 0x94A3B8, 0.22, 0xCBD5E1, 0.16, 0x64748B,
                    )
                }
            }
            WeatherAtmosphere::Unknown => {
                if dark {
                    (
                        0x132640, 0x0F1C30, 0x0C1422, 0x3B82F6, 0.19, 0x38BDF8, 0.11, 0x0A84FF,
                    )
                } else {
                    (
                        0xCFE3FA, 0xE5EFFB, 0xF4F7FC, 0x60A5FA, 0.24, 0x93C5FD, 0.15, 0x007AFF,
                    )
                }
            }
        };

        Self {
            bg: c(0xEEF3F9, 0x0B111B),
            sidebar: rgb(if dark { 0x0D1420 } else { 0xEBF1F8 })
                .opacity(if dark { 0.72 } else { 0.74 })
                .into(),
            card: rgb(if dark { 0x162131 } else { 0xFFFFFF })
                .opacity(if dark { 0.66 } else { 0.72 })
                .into(),
            card_elevated: rgb(if dark { 0x1C2738 } else { 0xFFFFFF })
                .opacity(0.96)
                .into(),
            fill_subtle: rgb(if dark { 0xFFFFFF } else { 0x0F172A })
                .opacity(if dark { 0.068 } else { 0.048 })
                .into(),
            fill_hover: rgb(if dark { 0xFFFFFF } else { 0x0F172A })
                .opacity(if dark { 0.11 } else { 0.08 })
                .into(),
            fill_active: rgb(if dark { 0xFFFFFF } else { 0x0F172A })
                .opacity(if dark { 0.16 } else { 0.125 })
                .into(),
            border: rgb(if dark { 0xFFFFFF } else { 0x0F172A })
                .opacity(if dark { 0.085 } else { 0.072 })
                .into(),
            border_strong: rgb(if dark { 0xFFFFFF } else { 0x0F172A })
                .opacity(if dark { 0.15 } else { 0.13 })
                .into(),
            specular: rgb(0xFFFFFF)
                .opacity(if dark { 0.065 } else { 0.76 })
                .into(),
            text: c(0x0F172A, 0xF1F5F9),
            text_secondary: c(0x475569, 0x9FB0C7),
            muted: c(0x64748B, 0x7B8CA4),
            accent: c(0x007AFF, 0x0A84FF),
            accent_soft: rgb(if dark { 0x0A84FF } else { 0x007AFF })
                .opacity(if dark { 0.18 } else { 0.11 })
                .into(),
            success: c(0x16A34A, 0x30D158),
            warning: c(0xD97706, 0xFF9F0A),
            danger: c(0xDC2626, 0xFF453A),
            temp_warm: c(0xEA580C, 0xFF9F0A),
            temp_cool: c(0x0284C7, 0x38BDF8),
            sky_top: rgb(sky_top_hex).into(),
            sky_mid: rgb(sky_mid_hex).into(),
            sky_horizon: rgb(sky_horizon_hex).into(),
            sky_glow: rgb(glow_hex).opacity(glow_alpha).into(),
            sky_secondary_glow: rgb(sec_glow_hex).opacity(sec_glow_alpha).into(),
            weather_accent: rgb(weather_accent_hex).into(),
            dark,
        }
    }

    pub fn interpolate(self, target: Self, progress: f32) -> Self {
        if progress <= 0. {
            return self;
        }
        if progress >= 1. {
            return target;
        }
        let t = progress;
        Self {
            bg: mix(self.bg, target.bg, t),
            sidebar: mix(self.sidebar, target.sidebar, t),
            card: mix(self.card, target.card, t),
            card_elevated: mix(self.card_elevated, target.card_elevated, t),
            fill_subtle: mix(self.fill_subtle, target.fill_subtle, t),
            fill_hover: mix(self.fill_hover, target.fill_hover, t),
            fill_active: mix(self.fill_active, target.fill_active, t),
            border: mix(self.border, target.border, t),
            border_strong: mix(self.border_strong, target.border_strong, t),
            specular: mix(self.specular, target.specular, t),
            text: mix(self.text, target.text, t),
            text_secondary: mix(self.text_secondary, target.text_secondary, t),
            muted: mix(self.muted, target.muted, t),
            accent: mix(self.accent, target.accent, t),
            accent_soft: mix(self.accent_soft, target.accent_soft, t),
            success: mix(self.success, target.success, t),
            warning: mix(self.warning, target.warning, t),
            danger: mix(self.danger, target.danger, t),
            temp_warm: mix(self.temp_warm, target.temp_warm, t),
            temp_cool: mix(self.temp_cool, target.temp_cool, t),
            sky_top: mix(self.sky_top, target.sky_top, t),
            sky_mid: mix(self.sky_mid, target.sky_mid, t),
            sky_horizon: mix(self.sky_horizon, target.sky_horizon, t),
            sky_glow: mix(self.sky_glow, target.sky_glow, t),
            sky_secondary_glow: mix(self.sky_secondary_glow, target.sky_secondary_glow, t),
            weather_accent: mix(self.weather_accent, target.weather_accent, t),
            dark: target.dark,
        }
    }

    pub fn card_shadows(self) -> Vec<BoxShadow> {
        vec![
            BoxShadow {
                inset: false,
                color: rgb(if self.dark { 0x000000 } else { 0x0F172A })
                    .opacity(if self.dark { 0.22 } else { 0.045 })
                    .into(),
                offset: point(px(0.), px(6.)),
                blur_radius: px(22.),
                spread_radius: px(0.),
            },
            BoxShadow {
                inset: true,
                color: self.specular,
                offset: point(px(0.), px(1.)),
                blur_radius: px(0.),
                spread_radius: px(0.),
            },
        ]
    }

    pub fn popover_shadow(self) -> BoxShadow {
        BoxShadow {
            inset: false,
            color: rgb(if self.dark { 0x000000 } else { 0x0F172A })
                .opacity(if self.dark { 0.36 } else { 0.11 })
                .into(),
            offset: point(px(0.), px(8.)),
            blur_radius: px(24.),
            spread_radius: px(0.),
        }
    }
}

/// Premultiplied sRGB interpolation for smooth translucent transitions.
pub(crate) fn mix(first: Hsla, second: Hsla, second_weight: f32) -> Hsla {
    if second_weight <= 0. {
        return first;
    }
    if second_weight >= 1. {
        return second;
    }
    let w = second_weight;
    let a: Rgba = first.into();
    let b: Rgba = second.into();
    let aw = a.a * (1. - w);
    let bw = b.a * w;
    let alpha = aw + bw;
    if alpha <= 1e-6 {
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

pub(crate) fn theme_label(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "跟随系统",
        ThemePreference::Light => "浅色外观",
        ThemePreference::Dark => "深色外观",
    }
}

pub(crate) fn theme_icon(theme: ThemePreference) -> &'static str {
    match theme {
        ThemePreference::System => "sun-moon",
        ThemePreference::Light => "sun",
        ThemePreference::Dark => "moon",
    }
}

/// Primary Chinese UI body font (`LXGW Neo XiHei` / `霞鹜新晰黑`, or `IPAexGothic` when the
/// user opts into original IPA font restoration). Zero proprietary platform font names.
pub(crate) fn body_font() -> Font {
    let primary = if crate::fonts::using_original_ipa_font() {
        crate::fonts::IPA_ORIGINAL_FAMILY
    } else {
        crate::fonts::BODY_FAMILY
    };
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            crate::fonts::HEADING_FAMILY.into(),
            crate::fonts::NUMERIC_FAMILY.into(),
        ])),
        ..font(primary)
    }
}

/// Medium/SemiBold Chinese heading font (`Noto Sans SC` static weights) providing genuine
/// optical weight hierarchy above `LXGW Neo XiHei`'s airy Regular strokes.
pub(crate) fn heading_font() -> Font {
    let body_fallback = if crate::fonts::using_original_ipa_font() {
        crate::fonts::IPA_ORIGINAL_FAMILY
    } else {
        crate::fonts::BODY_FAMILY
    };
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            body_fallback.into(),
            crate::fonts::NUMERIC_FAMILY.into(),
        ])),
        ..font(crate::fonts::HEADING_FAMILY)
    }
}

/// Geometric-humanist numeric font (`Outfit` static weights) with tabular figures (`tnum`)
/// for aligned forecast columns, observation tiles, chart ticks, and sidebar temperatures.
pub(crate) fn numeric_font() -> Font {
    let body_fallback = if crate::fonts::using_original_ipa_font() {
        crate::fonts::IPA_ORIGINAL_FAMILY
    } else {
        crate::fonts::BODY_FAMILY
    };
    Font {
        features: FontFeatures(Arc::new(vec![("tnum".into(), 1)])),
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            body_fallback.into(),
            crate::fonts::HEADING_FAMILY.into(),
        ])),
        ..font(crate::fonts::NUMERIC_FAMILY)
    }
}

/// Proportional (`pnum`) display numeric font (`Outfit`) so large Hero temperature digits
/// (`1`, `3`, `.`, `6`) kern naturally at heavy Bold weight without artificial `tnum` gaps.
fn display_numeric_font(weight: f32) -> Font {
    let mut f = Font {
        features: FontFeatures(Arc::new(vec![("pnum".into(), 1)])),
        fallbacks: numeric_font().fallbacks,
        ..font(crate::fonts::NUMERIC_FAMILY)
    };
    f.weight = FontWeight(weight);
    f
}

pub(crate) fn label(value: impl Into<SharedString>, size: f32, weight: f32) -> Div {
    let mut f = if weight >= 540. && !crate::fonts::using_original_ipa_font() {
        heading_font()
    } else {
        body_font()
    };
    f.weight = FontWeight(weight);
    div().font(f).text_size(px(size)).child(value.into())
}

pub(crate) fn tabular(value: impl Into<SharedString>, size: f32, weight: f32) -> Div {
    let mut f = numeric_font();
    f.weight = FontWeight(weight);
    div().font(f).text_size(px(size)).child(value.into())
}

/// Bold, sculptural Hero temperature element (`Outfit Bold` 700) with an optically proportioned
/// degree superscript (`Outfit Medium` 500) and zero glyph-tile edge clipping.
pub(crate) fn display_temp(value: impl Into<SharedString>, size: f32) -> Div {
    let raw: SharedString = value.into();
    let num_f = display_numeric_font(700.);
    if let Some(digits) = raw.as_ref().strip_suffix('°') {
        let deg_f = display_numeric_font(520.);
        div()
            .flex()
            .items_start()
            .flex_shrink_0()
            .child(
                div()
                    .font(num_f)
                    .text_size(px(size))
                    .line_height(relative(1.0))
                    .px(px(1.5))
                    .child(SharedString::from(digits.to_owned())),
            )
            .child(
                div()
                    .font(deg_f)
                    .text_size(px((size * 0.42).max(15.)))
                    .line_height(relative(1.0))
                    .mt(px(size * 0.08))
                    .ml(px(2.))
                    .child("°"),
            )
    } else {
        div()
            .font(num_f)
            .text_size(px(size))
            .line_height(relative(1.0))
            .child(raw)
    }
}

/// Optical heading typography: crisp weight and tight leading for titles.
pub(crate) fn heading_lg(value: impl Into<SharedString>, size: f32) -> Div {
    label(value, size, 650.).line_height(relative(1.14))
}

/// Crisp vector icon from gpui-kit's embedded icon set (`icons/{name}.svg`).
pub(crate) fn kit_icon(name: &'static str, size: f32) -> Icon {
    Icon::default()
        .path(format!("icons/{name}.svg"))
        .size(px(size))
        .flex_shrink_0()
}

/// Quiet, single-line Apple Weather module header — no uppercase kickers or badge clutter.
pub(crate) fn section_header(icon_name: &'static str, title: &'static str, p: Palette) -> Div {
    div()
        .flex()
        .items_center()
        .gap(px(6.))
        .flex_shrink_0()
        .text_color(p.text_secondary)
        .child(kit_icon(icon_name, 14.).text_color(p.muted))
        .child(label(title, 12.5, 600.).whitespace_nowrap())
}

/// Frosted glass Bento module container with concentric 16px radius and specular catchlight.
pub(crate) fn glass_card(p: Palette) -> Div {
    div()
        .min_w_0()
        .p(px(20.))
        .rounded(px(16.))
        .border_1()
        .border_color(p.border)
        .bg(p.card)
        .shadow(p.card_shadows())
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ControlVariant {
    /// Quiet icon or toolbar button: transparent at rest, subtle fill on hover, crisp press.
    Ghost,
    /// Soft translucent pill/control button.
    Subtle,
    /// Primary accent call-to-action.
    Primary,
}

impl ControlVariant {
    fn rest_bg(self, p: Palette) -> Hsla {
        match self {
            Self::Ghost => transparent_black(),
            Self::Subtle => p.fill_subtle,
            Self::Primary => p.accent,
        }
    }

    fn hover_bg(self, p: Palette) -> Hsla {
        match self {
            Self::Ghost => p.fill_subtle,
            Self::Subtle => p.fill_hover,
            Self::Primary => mix(p.accent, rgb(0xFFFFFF).into(), 0.12),
        }
    }

    fn active_bg(self, p: Palette) -> Hsla {
        match self {
            Self::Ghost => p.fill_active,
            Self::Subtle => p.fill_active,
            Self::Primary => mix(p.accent, rgb(0x000000).into(), 0.16),
        }
    }

    fn fg(self, p: Palette) -> Hsla {
        match self {
            Self::Ghost | Self::Subtle => p.text,
            Self::Primary => rgb(0xFFFFFF).into(),
        }
    }
}

/// Tactile, immediate-feedback button: responds on pointer-down (`active`), never floats up
/// on hover, prevents window-drag hijacking inside TitleBar, and shows a clean keyboard ring.
pub(crate) fn tactile_button(
    id: impl Into<ElementId>,
    variant: ControlVariant,
    p: Palette,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::base::Button {
    let id = id.into();
    let focus = window
        .use_keyed_state((id.clone(), "focus"), cx, |_, cx| cx.focus_handle())
        .read(cx)
        .clone();
    let keyboard_focused = focus.is_focused(window) && window.last_input_was_keyboard();

    gpui_kit::base::Button::new(id)
        .track_focus(&focus)
        .relative()
        .flex_shrink_0()
        .h(px(30.))
        .px(px(12.))
        .rounded(px(8.))
        .bg(variant.rest_bg(p))
        .text_color(variant.fg(p))
        .text_size(px(12.5))
        .font_weight(FontWeight(550.))
        .cursor_pointer()
        .when(matches!(variant, ControlVariant::Subtle), |b| {
            b.border_1().border_color(p.border)
        })
        .when(keyboard_focused, |b| {
            b.border_2().border_color(p.accent.opacity(0.65))
        })
        .styles(|s| s.disabled(|d| d.opacity(0.38).cursor_default()))
        .hover(move |s| s.bg(variant.hover_bg(p)))
        .active(move |s| s.bg(variant.active_bg(p)).opacity(0.92))
        .on_any_mouse_down(|event, window, cx| {
            window.prevent_default();
            cx.stop_propagation();
            if event.button == MouseButton::Left {
                gpui_kit::base::GlobalState::suppress_text_selection(cx);
            }
        })
}

pub(crate) fn icon_button(
    id: impl Into<ElementId>,
    icon_name: &'static str,
    icon_size: f32,
    p: Palette,
    window: &mut Window,
    cx: &mut App,
) -> gpui_kit::base::Button {
    tactile_button(id, ControlVariant::Ghost, p, window, cx)
        .size(px(30.))
        .p_0()
        .rounded(px(8.))
        .text_color(p.text_secondary)
        .hover(move |s| s.bg(p.fill_subtle).text_color(p.text))
        .active(move |s| s.bg(p.fill_active).text_color(p.text))
        .child(kit_icon(icon_name, icon_size))
}

#[cfg(test)]
mod tests {
    use super::{Layout, Palette, body_font, next_theme, numeric_font, theme_icon, theme_label};
    use weather_gui_core::{ThemePreference, presentation::weather::WeatherAtmosphere};

    #[test]
    fn layout_breakpoints_scale_smoothly_across_desktop_and_compact_widths() {
        let wide = Layout::at(1280.);
        assert!(!wide.narrow && !wide.compact);
        assert_eq!(wide.metric_columns, 4);
        assert!(wide.temperature_size >= 72. && wide.temperature_size <= 88.);

        let narrow = Layout::at(760.);
        assert!(narrow.narrow && !narrow.compact);
        assert_eq!(narrow.metric_columns, 2);

        let compact = Layout::at(520.);
        assert!(compact.narrow && compact.compact);
        assert_eq!(compact.temperature_size, 68.);
    }

    #[test]
    fn palette_interpolates_all_channels_including_weather_atmosphere() {
        let clear = Palette::new(false, WeatherAtmosphere::Clear);
        let rain = Palette::new(false, WeatherAtmosphere::Rain);
        assert_ne!(clear.sky_top, rain.sky_top);
        assert_ne!(clear.weather_accent, rain.weather_accent);

        let mid = clear.interpolate(rain, 0.5);
        assert_ne!(mid.sky_top, clear.sky_top);
        assert_ne!(mid.sky_top, rain.sky_top);
        assert_eq!(clear.interpolate(rain, 1.0), rain);
        assert_eq!(clear.interpolate(rain, 0.0), clear);

        let dark_rain = Palette::new(true, WeatherAtmosphere::Rain);
        assert!(dark_rain.dark);
        assert_eq!(clear.interpolate(dark_rain, 1.0), dark_rain);
    }

    #[test]
    fn theme_cycle_and_labels_cover_all_preferences() {
        assert_eq!(next_theme(ThemePreference::System), ThemePreference::Dark);
        assert_eq!(next_theme(ThemePreference::Dark), ThemePreference::Light);
        assert_eq!(next_theme(ThemePreference::Light), ThemePreference::System);
        for pref in [
            ThemePreference::System,
            ThemePreference::Light,
            ThemePreference::Dark,
        ] {
            assert!(!theme_label(pref).is_empty());
            assert!(!theme_icon(pref).is_empty());
        }
    }

    #[test]
    fn body_heading_and_numeric_fonts_use_only_open_source_families_without_proprietary_names() {
        let body = body_font();
        let heading = super::heading_font();
        let numeric = numeric_font();
        for f in [&body, &heading, &numeric] {
            assert_ne!(f.family, ".SystemUIFont");
            for forbidden in [
                "PingFang",
                "Avenir",
                "Helvetica",
                "Segoe",
                "YaHei",
                "San Francisco",
            ] {
                assert!(
                    !f.family.contains(forbidden),
                    "proprietary family `{forbidden}` in primary `{}`",
                    f.family
                );
                if let Some(fallbacks) = &f.fallbacks {
                    for fb in fallbacks.fallback_list() {
                        assert!(
                            !fb.contains(forbidden),
                            "proprietary family `{forbidden}` in fallback `{fb}`"
                        );
                    }
                }
            }
        }
        assert_ne!(body.family, heading.family);
        assert_ne!(body.family, numeric.family);
        assert_ne!(heading.family, numeric.family);
        assert_eq!(numeric.features.tag_value_list(), &[("tnum".into(), 1)]);
        assert!(body.features.tag_value_list().is_empty());
    }
}
