//! Project artwork comes from the same files as Vite and platform packaging.
//! Kit owns component icons; fonts remain platform-provided, not embedded here.
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub(crate) const LOGO: &str = "weather/brand/logo.svg";
pub(crate) const EMPTY: &str = "weather/illustrations/empty-stations.svg";
const PROJECT: &[(&str, &[u8])] = &[
    (EMPTY, include_bytes!("../../gui-assets/illustrations/empty-stations.svg")),
    ("assets/weather/clear.svg", include_bytes!("../../gui-assets/weather/clear.svg")),
    ("assets/weather/cloudy.svg", include_bytes!("../../gui-assets/weather/cloudy.svg")),
    ("assets/weather/rain.svg", include_bytes!("../../gui-assets/weather/rain.svg")),
    ("assets/weather/storm.svg", include_bytes!("../../gui-assets/weather/storm.svg")),
    ("assets/weather/snow.svg", include_bytes!("../../gui-assets/weather/snow.svg")),
    ("assets/weather/fog.svg", include_bytes!("../../gui-assets/weather/fog.svg")),
    ("assets/weather/unknown.svg", include_bytes!("../../gui-assets/weather/unknown.svg")),
    ("weather/ui/theme.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.25" />
        <path d="M12 3.75a8.25 8.25 0 0 0 0 16.5Z" fill="currentColor" stroke="none" opacity="0.28" /></svg>"##),
    ("weather/ui/more.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="5.5" cy="12" r="1.35" fill="currentColor" stroke="none" />
        <circle cx="12" cy="12" r="1.35" fill="currentColor" stroke="none" />
        <circle cx="18.5" cy="12" r="1.35" fill="currentColor" stroke="none" /></svg>"##),
    ("weather/ui/plus.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M12 5.25v13.5M5.25 12h13.5" /></svg>"##),
    ("weather/ui/refresh.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M19.25 8.5V4.25M19.25 8.5H15" />
        <path d="M19 8.25a7.75 7.75 0 1 0 .35 6.9" /></svg>"##),
    ("weather/ui/warning.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M10.55 4.35 2.8 18.15a1.65 1.65 0 0 0 1.45 2.45h15.5a1.65 1.65 0 0 0 1.45-2.45L13.45 4.35a1.67 1.67 0 0 0-2.9 0Z" />
        <path d="M12 9v5.1" />
        <circle cx="12" cy="17.45" r="1" fill="currentColor" stroke="none" /></svg>"##),
    ("weather/ui/comfort.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="8.5" />
        <path d="M8.5 10h.01M15.5 10h.01M8.5 14.2c1 1.15 2.17 1.72 3.5 1.72s2.5-.57 3.5-1.72" /></svg>"##),
    ("weather/ui/air.svg", br##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 9.25h10.1a2.3 2.3 0 1 0-2.3-2.3" />
        <path d="M4.5 13.1h13a2.3 2.3 0 1 1-2.3 2.3" />
        <path d="M4.5 16.95h6.2" /></svg>"##),
    (LOGO, include_bytes!("../../gui-assets/brand/logo.svg")),
    // Keep the existing public asset key for compatibility.
    (
        "weather/icon.png",
        include_bytes!("../../gui-assets/bundle-icons/128x128.png"),
    ),
];

pub(crate) struct Assets;
impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        if let Some((_, bytes)) = PROJECT.iter().find(|(name, _)| *name == path) {
            Ok(Some(Cow::Borrowed(bytes)))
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
            gpui_kit::assets::Assets.list(path)?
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
}

#[cfg(test)]
mod parity_tests {
    use super::*;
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
