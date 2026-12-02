//! Non-GPUI open-source dependency inventory for `weather-tui --about`,
//! listing TUI-specific dependencies separately from the independent Core inventory.
use std::fmt::Write as _;

use serde::Serialize;
use weather_schema::{OpenSourcePackage, core_packages};

use crate::cli::OutputFormat;

mod data {
    include!(concat!(env!("OUT_DIR"), "/about_data.rs"));
}

const APP_VERSION: &str = env!("CARGO_PKG_VERSION");
const BUILD_VERSION: &str = env!("BUILD_VERSION");

/// External crates used specifically by `weather-tui` (excluding `weather-core` / `weather-schema`).
pub fn tui_packages() -> &'static [OpenSourcePackage] {
    data::TUI_PACKAGES
}

#[derive(Serialize)]
struct AboutPayload<'a> {
    application: &'static str,
    version: &'static str,
    build_version: &'static str,
    license: &'static str,
    tui_package_count: usize,
    core_package_count: usize,
    tui_packages: &'a [OpenSourcePackage],
    core_packages: &'a [OpenSourcePackage],
}

pub(crate) fn render_about(format: OutputFormat) -> String {
    let tui = tui_packages();
    let core = core_packages();

    if matches!(format, OutputFormat::Json) {
        let payload = AboutPayload {
            application: "weather-tui",
            version: APP_VERSION,
            build_version: BUILD_VERSION,
            license: "WTFPL",
            tui_package_count: tui.len(),
            core_package_count: core.len(),
            tui_packages: tui,
            core_packages: core,
        };
        let mut json = serde_json::to_string_pretty(&payload).expect("serialize about payload");
        json.push('\n');
        return json;
    }

    let mut out = String::new();
    let _ = writeln!(
        out,
        "Weather App v{APP_VERSION} ({BUILD_VERSION}) — Terminal Interface (TUI)"
    );
    let _ = writeln!(out, "Project License: WTFPL");
    let _ = writeln!(
        out,
        "Open-Source Dependencies: {} TUI crates + {} Core crates\n",
        tui.len(),
        core.len()
    );

    write_section(&mut out, "TUI Dependencies", tui);
    out.push('\n');
    write_section(&mut out, "Core Dependencies", core);
    out
}

fn write_section(out: &mut String, title: &str, packages: &[OpenSourcePackage]) {
    let _ = writeln!(out, "[{title} ({})]", packages.len());
    let name_w = packages
        .iter()
        .map(|p| p.name.len())
        .max()
        .unwrap_or(16)
        .max(16);
    let ver_w = packages
        .iter()
        .map(|p| p.version.len())
        .max()
        .unwrap_or(8)
        .max(8);
    let lic_w = packages
        .iter()
        .map(|p| p.license.len())
        .max()
        .unwrap_or(16)
        .clamp(16, 42);

    for pkg in packages {
        let _ = writeln!(
            out,
            "  {:<name_w$}  {:<ver_w$}  {:<lic_w$}  {}",
            pkg.name, pkg.version, pkg.license, pkg.repository
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tui_and_core_inventories_are_non_empty_disjoint_and_exclude_gpui() {
        let tui = tui_packages();
        let core = core_packages();
        assert!(!tui.is_empty());
        assert!(!core.is_empty());
        assert!(tui.iter().any(|p| p.name == "ratatui"));
        assert!(tui.iter().any(|p| p.name == "crossterm"));
        assert!(core.iter().any(|p| p.name == "tokio"));
        assert!(core.iter().any(|p| p.name == "rusqlite"));

        for pkg in tui.iter().chain(core.iter()) {
            assert!(
                !pkg.name.starts_with("gpui"),
                "GPUI crate `{}` leaked into non-GPUI inventory",
                pkg.name
            );
        }
        for pkg in tui {
            assert!(
                !core
                    .iter()
                    .any(|c| c.name == pkg.name && c.version == pkg.version),
                "duplicate package `{}` in both TUI and Core inventories",
                pkg.name
            );
        }
    }

    #[test]
    fn about_renders_both_plain_sections_and_json() {
        let text = render_about(OutputFormat::Tui);
        assert!(text.contains("[TUI Dependencies ("));
        assert!(text.contains("[Core Dependencies ("));
        assert!(text.contains("ratatui"));
        assert!(text.contains("tokio"));

        let json = render_about(OutputFormat::Json);
        let parsed: serde_json::Value = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed["license"], "WTFPL");
        assert!(!parsed["tui_packages"].as_array().unwrap().is_empty());
        assert!(!parsed["core_packages"].as_array().unwrap().is_empty());
    }
}
