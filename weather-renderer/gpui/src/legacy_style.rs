//! Application-only CSS logical-pixel adapters from Tauri object 3e9ba8c.
//! No DPI scaling: the viewport is Window::viewport_size, never a card's width.
use gpui_kit::{
    component::button::{Button, ButtonCustomVariant, ButtonVariants},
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
    pub fn selection_glow(self) -> BoxShadow {
        BoxShadow {
            inset: false,
            color: self.accent.opacity(0.62),
            offset: point(px(0.), px(0.)),
            blur_radius: px(16.),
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
pub(crate) fn icon(name: &'static str, size: f32) -> Svg {
    let icon = svg()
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
        icon.with_transformation(Transformation::translate(point(px(0.), px(-0.25))))
    } else {
        icon
    }
}
/// Native system UI face plus the explicit legacy fallback order.
pub(crate) fn body_font() -> Font {
    Font {
        fallbacks: Some(FontFallbacks::from_fonts(vec![
            "SF Pro Text".into(),
            "PingFang SC".into(),
            "Microsoft YaHei".into(),
            "sans-serif".into(),
        ])),
        ..font(".SystemUIFont")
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

#[cfg(test)]
mod tests {
    use super::{Layout, Palette, mix, next_theme, weather_shift};
    use gpui_kit::{Rgba, rgb, rgba};
    use weather_gui_core::{ThemePreference, presentation::weather::WeatherAtmosphere};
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
