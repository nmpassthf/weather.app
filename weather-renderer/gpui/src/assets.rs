//! Project artwork comes from the same files as Vite and platform packaging.
//! Kit owns component icons; fonts remain platform-provided, not embedded here.
use gpui_kit::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub(crate) const LOGO: &str = "weather/brand/logo.svg";
const PROJECT: &[(&str, &[u8])] = &[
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
        let mut paths = gpui_kit::assets::Assets.list(path)?;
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
        let listed = Assets.list("weather/").unwrap();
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
