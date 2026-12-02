//! Project artwork embedded from `weather-renderer/gpui/assets/`; open-source fonts are registered in `fonts.rs`.
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub(crate) const LOGO: &str = "weather/brand/logo.svg";
pub(crate) const EMPTY: &str = "weather/illustrations/empty-stations.svg";
const PROJECT: &[(&str, &[u8])] = &[
    (
        EMPTY,
        include_bytes!("../assets/illustrations/empty-stations.svg"),
    ),
    (
        "assets/weather/clear.svg",
        include_bytes!("../assets/weather/clear.svg"),
    ),
    (
        "assets/weather/cloudy.svg",
        include_bytes!("../assets/weather/cloudy.svg"),
    ),
    (
        "assets/weather/rain.svg",
        include_bytes!("../assets/weather/rain.svg"),
    ),
    (
        "assets/weather/storm.svg",
        include_bytes!("../assets/weather/storm.svg"),
    ),
    (
        "assets/weather/snow.svg",
        include_bytes!("../assets/weather/snow.svg"),
    ),
    (
        "assets/weather/fog.svg",
        include_bytes!("../assets/weather/fog.svg"),
    ),
    (
        "assets/weather/unknown.svg",
        include_bytes!("../assets/weather/unknown.svg"),
    ),
    (LOGO, include_bytes!("../assets/brand/logo.svg")),
];

gpui_kit::assets::icon_assets!(
    ExtraIcons,
    [
        Activity,
        Award,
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
    fn project_assets_are_embedded_listed_and_standalone_svg() {
        let mut listed = Assets.list("weather/").unwrap();
        listed.extend(Assets.list("assets/weather/").unwrap());
        assert_eq!(listed.len(), PROJECT.len());
        for (path, bytes) in PROJECT {
            assert!(listed.iter().any(|name| name.as_ref() == *path));
            assert_eq!(Assets.load(path).unwrap().unwrap().as_ref(), *bytes);
            let xml = std::str::from_utf8(bytes).expect("utf-8 svg");
            let doc = roxmltree::Document::parse(xml).expect("valid svg xml");
            assert_eq!(doc.root_element().tag_name().name(), "svg", "{path}");
            assert!(
                !doc.descendants()
                    .any(|n| n.has_tag_name("use") || n.has_tag_name("script")),
                "external reference or script in {path}"
            );
        }
        assert!(Assets.load("weather/missing.svg").is_err());
    }

    #[test]
    fn all_weather_atmosphere_keys_and_ui_icons_resolve_to_valid_svg() {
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
            assert!(Assets.load(key).unwrap().is_some(), "{key}");
        }

        for name in [
            "activity",
            "arrow-down",
            "arrow-up",
            "award",
            "calendar-days",
            "check",
            "chevron-left",
            "chevron-right",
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
