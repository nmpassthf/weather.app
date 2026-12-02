//! Project artwork comes from the shared files in `gui-assets/` and standalone vector
//! files in `assets/`; embedded open-source fonts are registered separately in `fonts.rs`.
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub(crate) const LOGO: &str = "weather/brand/logo.svg";
pub(crate) const EMPTY: &str = "weather/illustrations/empty-stations.svg";
const PROJECT: &[(&str, &[u8])] = &[
    (
        EMPTY,
        include_bytes!("../../gui-assets/illustrations/empty-stations.svg"),
    ),
    (
        "assets/weather/clear.svg",
        include_bytes!("../../gui-assets/weather/clear.svg"),
    ),
    (
        "assets/weather/cloudy.svg",
        include_bytes!("../../gui-assets/weather/cloudy.svg"),
    ),
    (
        "assets/weather/rain.svg",
        include_bytes!("../../gui-assets/weather/rain.svg"),
    ),
    (
        "assets/weather/storm.svg",
        include_bytes!("../../gui-assets/weather/storm.svg"),
    ),
    (
        "assets/weather/snow.svg",
        include_bytes!("../../gui-assets/weather/snow.svg"),
    ),
    (
        "assets/weather/fog.svg",
        include_bytes!("../../gui-assets/weather/fog.svg"),
    ),
    (
        "assets/weather/unknown.svg",
        include_bytes!("../../gui-assets/weather/unknown.svg"),
    ),
    (
        "weather/ui/theme.svg",
        include_bytes!("../../../assets/ui/theme.svg"),
    ),
    (
        "weather/ui/more.svg",
        include_bytes!("../../../assets/ui/more.svg"),
    ),
    (
        "weather/ui/plus.svg",
        include_bytes!("../../../assets/ui/plus.svg"),
    ),
    (
        "weather/ui/refresh.svg",
        include_bytes!("../../../assets/ui/refresh.svg"),
    ),
    (
        "weather/ui/warning.svg",
        include_bytes!("../../../assets/ui/warning.svg"),
    ),
    (
        "weather/ui/comfort.svg",
        include_bytes!("../../../assets/ui/comfort.svg"),
    ),
    (
        "weather/ui/air.svg",
        include_bytes!("../../../assets/ui/air.svg"),
    ),
    (LOGO, include_bytes!("../../gui-assets/brand/logo.svg")),
    // Keep the existing public asset key for compatibility.
    (
        "weather/icon.png",
        include_bytes!("../../gui-assets/bundle-icons/128x128.png"),
    ),
];

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        Activity,
        CalendarDays,
        CloudRain,
        Compass,
        CopyCheck,
        Droplets,
        Gauge,
        Maximize2,
        Radar,
        Sparkles,
        SunMoon,
        Sunrise,
        Sunset,
        Thermometer,
        ThermometerSun,
        Trash,
        Wind,
        ZoomIn,
        ZoomOut,
    ]
);

pub(crate) struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = PROJECT.iter().find(|(name, _)| *name == path) {
            Ok(Some(Cow::Borrowed(bytes)))
        } else if let Some(bytes) = ExtraIcons.load(path)? {
            Ok(Some(bytes))
        } else {
            gpui_kit::assets::Assets.load(path)
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        // The application owns these namespaces; avoid scanning Kit's debug
        // filesystem bundle once per application artwork key.
        let mut paths = if path.starts_with("weather/") || path.starts_with("assets/weather/") {
            Vec::new()
        } else {
            let mut base = gpui_kit::assets::Assets.list(path)?;
            for extra in ExtraIcons.list(path)? {
                if !base.contains(&extra) {
                    base.push(extra);
                }
            }
            base
        };
        paths.extend(
            PROJECT
                .iter()
                .filter(|(name, _)| name.starts_with(path))
                .map(|(name, _)| (*name).into()),
        );
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn project_assets_are_embedded_and_listed() {
        let mut listed = Assets.list("weather/").unwrap();
        listed.extend(Assets.list("assets/weather/").unwrap());
        assert_eq!(listed.len(), PROJECT.len());
        for (path, bytes) in PROJECT {
            assert!(listed.iter().any(|name| name.as_ref() == *path));
            assert_eq!(Assets.load(path).unwrap().unwrap().as_ref(), *bytes);
        }
        assert_eq!(Assets.list("weather/brand/").unwrap().len(), 1);
    }

    #[test]
    fn kit_icons_remain_available_and_missing_assets_fail() {
        let icons = gpui_kit::assets::Assets.list("icons/").unwrap();
        assert!(!icons.is_empty());
        for path in icons {
            assert_eq!(
                Assets.load(&path).unwrap(),
                gpui_kit::assets::Assets.load(&path).unwrap()
            );
        }
        assert!(Assets.load("weather/missing.svg").is_err());
        assert!(Assets.load("weather/illustrations/radar-demo.svg").is_err());
    }

    #[test]
    fn all_application_ui_icons_are_embedded_and_valid_svg() {
        for name in [
            "activity",
            "arrow-down",
            "arrow-up",
            "calendar-days",
            "check",
            "cloud-rain",
            "compass",
            "copy",
            "copy-check",
            "droplets",
            "eye",
            "eye-off",
            "gauge",
            "maximize-2",
            "moon",
            "plus",
            "radar",
            "refresh-cw",
            "search",
            "settings-2",
            "sparkles",
            "sun",
            "sun-moon",
            "sunrise",
            "sunset",
            "thermometer",
            "thermometer-sun",
            "trash",
            "triangle-alert",
            "wind",
            "zoom-in",
            "zoom-out",
        ] {
            let path = format!("icons/{name}.svg");
            let bytes = Assets
                .load(&path)
                .unwrap_or_else(|e| panic!("missing icon `{path}`: {e}"))
                .unwrap_or_else(|| panic!("empty icon `{path}`"));
            let xml = std::str::from_utf8(&bytes).expect("utf-8 svg");
            let doc = roxmltree::Document::parse(xml).expect("valid svg xml");
            assert_eq!(doc.root_element().tag_name().name(), "svg", "{path}");
        }
    }
}

#[cfg(test)]
mod parity_tests {
    use super::*;

    #[test]
    fn small_icon_embedded_alpha_survives_small_sizes_and_stroke_overrides() {
        use resvg::{tiny_skia, usvg};
        for (name, side, stroke) in [
            ("theme", 18, None),
            ("more", 19, None),
            ("plus", 16, None),
            ("refresh", 15, None),
            ("comfort", 14, Some("1.9")),
            ("air", 14, Some("1.9")),
            ("warning", 21, Some("1.85")),
        ] {
            let bytes = Assets
                .load(&format!("weather/ui/{name}.svg"))
                .unwrap()
                .unwrap();
            let original = std::str::from_utf8(&bytes).unwrap();
            let source = match stroke {
                Some(width) => original.replacen(
                    "stroke-width=\"1.8\"",
                    &format!("stroke-width=\"{width}\""),
                    1,
                ),
                None => original.to_owned(),
            };
            // Embedded path-only assets, default empty font database; no App,
            // Window, system font loading, filesystem resolver or network.
            let tree = usvg::Tree::from_data(source.as_bytes(), &usvg::Options::default()).unwrap();
            assert_eq!((tree.size().width(), tree.size().height()), (24., 24.));
            let original_tree = usvg::Tree::from_data(&bytes, &usvg::Options::default()).unwrap();
            for display_scale in [1, 2] {
                // Check device-sized masks and GPUI's extra 2x SVG smoothing.
                for smoothing in [1, 2] {
                    let pixels = side * display_scale * smoothing;
                    let raster = |tree: &usvg::Tree| {
                        let mut pixmap = tiny_skia::Pixmap::new(pixels, pixels).unwrap();
                        resvg::render(
                            tree,
                            tiny_skia::Transform::from_scale(
                                pixels as f32 / 24.,
                                pixels as f32 / 24.,
                            ),
                            &mut pixmap.as_mut(),
                        );
                        pixmap
                            .pixels()
                            .iter()
                            .map(|p| p.alpha())
                            .collect::<Vec<_>>()
                    };
                    let alpha = raster(&tree);
                    let at = |x: u32, y: u32| alpha[(y * pixels + x) as usize];
                    let sample = |x: f32, y: f32| {
                        at(
                            (x * pixels as f32 / 24.) as u32,
                            (y * pixels as f32 / 24.) as u32,
                        )
                    };
                    assert!(
                        alpha.iter().filter(|a| **a > 0).count() > pixels as usize,
                        "{name}/{pixels}: empty mask"
                    );
                    for edge in 0..pixels {
                        assert_eq!(
                            (
                                at(edge, 0),
                                at(edge, pixels - 1),
                                at(0, edge),
                                at(pixels - 1, edge)
                            ),
                            (0, 0, 0, 0),
                            "{name}/{pixels}: clipped edge"
                        );
                    }
                    match name {
                        "theme" => {
                            assert!((40..100).contains(&sample(8., 12.)), "partial-opacity half");
                            assert_eq!(sample(16., 12.), 0, "unfilled half");
                            assert!(sample(12., 4.) > 0, "circle outline");
                        }
                        "more" => {
                            for x in [5.5, 12., 18.5] {
                                assert!(sample(x, 12.) > 0, "dot {x}");
                            }
                            for x in [8.75, 15.25] {
                                assert_eq!(sample(x, 12.), 0, "dot gap");
                            }
                        }
                        "plus" => {
                            for (x, y) in [(12., 7.), (12., 17.), (7., 12.), (17., 12.)] {
                                assert!(sample(x, y) > 0, "cross arm");
                            }
                            assert_eq!(sample(7., 7.), 0, "cross corner");
                        }
                        _ => {}
                    }
                    if stroke.is_some() {
                        let sum = |mask: &[u8]| mask.iter().map(|a| u64::from(*a)).sum::<u64>();
                        assert!(
                            sum(&alpha) > sum(&raster(&original_tree)),
                            "{name}/{pixels}: thicker stroke adds coverage"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn production_weather_keys_resolve_and_legacy_icons_are_standalone_svg() {
        for description in [
            None,
            Some("晴"),
            Some("阴"),
            Some("雨"),
            Some("雷"),
            Some("雪"),
            Some("雾"),
        ] {
            let key = weather_gui_core::presentation::weather::weather_asset(description);
            let bytes = Assets.load(key).unwrap().unwrap();
            let xml = std::str::from_utf8(&bytes).unwrap();
            assert_eq!(
                roxmltree::Document::parse(xml)
                    .unwrap()
                    .root_element()
                    .tag_name()
                    .name(),
                "svg"
            );
        }
        for key in [
            "theme", "more", "plus", "refresh", "warning", "comfort", "air",
        ] {
            let bytes = Assets
                .load(&format!("weather/ui/{key}.svg"))
                .unwrap()
                .unwrap();
            let doc = roxmltree::Document::parse(std::str::from_utf8(&bytes).unwrap()).unwrap();
            assert_eq!(doc.root_element().attribute("viewBox"), Some("0 0 24 24"));
            assert!(
                !doc.descendants()
                    .any(|n| n.has_tag_name("use") || n.has_tag_name("script"))
            );
        }
    }
}
