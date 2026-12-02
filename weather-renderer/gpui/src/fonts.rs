//! Embedded open-source font registration (`3rdparty/assets/fonts/`):
//! - **LXGW Neo XiHei (霞鹜新晰黑)** (`IPA Font License 1.0`): airy, high-legibility Simplified
//!   Chinese Regular (`400`) face for sidebar, body copy, captions, and weather prose, with
//!   automatic voluntary IPA original font (`ipaexg.ttf`) override support per IPA Art. 3(1)(2).
//! - **Noto Sans SC** (`SIL OFL 1.1`): subsetted static `Medium` (`500`) & `SemiBold` (`600`)
//!   faces providing optical weight hierarchy for Chinese headings and section titles.
//! - **Outfit** (`SIL OFL 1.1`): discrete static `Light` (`300`) through `Bold` (`700`) geometric
//!   numerals for bold Hero display temperatures, light sidebar station temperatures, and `tnum` tables.
use gpui_kit::App;
use std::{
    borrow::Cow,
    path::PathBuf,
    sync::atomic::{AtomicBool, Ordering},
};

pub(crate) const BODY_FAMILY: &str = "LXGW Neo XiHei";
pub(crate) const IPA_ORIGINAL_FAMILY: &str = "IPAexGothic";
pub(crate) const HEADING_FAMILY: &str = "Noto Sans SC";
pub(crate) const NUMERIC_FAMILY: &str = "Outfit";

static USING_ORIGINAL_IPA: AtomicBool = AtomicBool::new(false);

const EMBEDDED_FONTS: &[(&str, &[u8])] = &[
    (
        "Outfit-Light.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/outfit/Outfit-Light.ttf"),
    ),
    (
        "Outfit-Regular.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/outfit/Outfit-Regular.ttf"),
    ),
    (
        "Outfit-Medium.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/outfit/Outfit-Medium.ttf"),
    ),
    (
        "Outfit-SemiBold.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/outfit/Outfit-SemiBold.ttf"),
    ),
    (
        "Outfit-Bold.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/outfit/Outfit-Bold.ttf"),
    ),
    (
        "NotoSansSC-Medium.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/noto-sans-sc/NotoSansSC-Medium.ttf"),
    ),
    (
        "NotoSansSC-SemiBold.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/noto-sans-sc/NotoSansSC-SemiBold.ttf"),
    ),
    (
        "LXGWNeoXiHei.ttf",
        include_bytes!("../../../3rdparty/assets/fonts/lxgw-neo-xihei/LXGWNeoXiHei.ttf"),
    ),
];

fn optional_ipa_override_path() -> Option<PathBuf> {
    if let Some(explicit) = std::env::var_os("WEATHER_IPA_FONT_PATH")
        .map(PathBuf::from)
        .filter(|p| !p.as_os_str().is_empty())
    {
        return Some(explicit);
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(
        PathBuf::from(home)
            .join(".weather")
            .join("fonts")
            .join("ipaexg.ttf"),
    )
}

pub(crate) fn using_original_ipa_font() -> bool {
    USING_ORIGINAL_IPA.load(Ordering::Relaxed)
}

pub(crate) fn register(cx: &mut App) {
    let mut payloads: Vec<Cow<'static, [u8]>> = EMBEDDED_FONTS
        .iter()
        .map(|(_, bytes)| Cow::Borrowed(*bytes))
        .collect();

    let mut ipa_override_loaded = false;
    if let Some(path) = optional_ipa_override_path()
        && path.is_file()
    {
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() >= 1024 => {
                payloads.push(Cow::Owned(bytes));
                ipa_override_loaded = true;
                eprintln!(
                    "weather-gpui: loaded user IPA original font override from {}",
                    path.display()
                );
            }
            Ok(_) => eprintln!(
                "weather-gpui: ignored truncated IPA font override at {}",
                path.display()
            ),
            Err(err) => eprintln!(
                "weather-gpui: failed to read IPA font override {}: {err}",
                path.display()
            ),
        }
    }

    if let Err(err) = cx.text_system().add_fonts(payloads) {
        eprintln!("weather-gpui: embedded font registration failed: {err}");
    } else {
        USING_ORIGINAL_IPA.store(ipa_override_loaded, Ordering::Relaxed);
    }
}

#[cfg(test)]
mod tests {
    use super::EMBEDDED_FONTS;

    #[test]
    fn embedded_thirdparty_fonts_and_license_notices_are_valid_truetype_binaries() {
        assert_eq!(EMBEDDED_FONTS.len(), 8);
        for (name, bytes) in EMBEDDED_FONTS {
            assert!(bytes.len() > 20_000, "{name} unexpectedly small");
            // TrueType sfnt version 0x00010000
            assert_eq!(
                &bytes[..4],
                &[0x00, 0x01, 0x00, 0x00],
                "{name} must be a static TrueType sfnt binary"
            );
        }
        let notices = include_str!("../../../3rdparty/THIRD_PARTY_NOTICES.txt");
        assert!(notices.contains("SIL OPEN FONT LICENSE Version 1.1"));
        assert!(notices.contains("IPA Font License Agreement v1.0"));
        assert!(notices.contains("LXGW Neo XiHei"));
        assert!(notices.contains("Outfit"));
        assert!(notices.contains("Noto Sans SC"));
    }
}
