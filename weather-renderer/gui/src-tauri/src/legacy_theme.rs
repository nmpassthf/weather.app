//! One-way bridge from WebView storage; never updates an existing preference file.

use std::path::PathBuf;

use weather_gui_core::{ThemePreference, UiPreferencesStore, ui_preferences_path_for_gui_config};

pub(crate) struct LegacyThemeExporter {
    // Resolved by the launcher, never supplied by IPC.
    gui_config_path: PathBuf,
}

impl LegacyThemeExporter {
    pub(crate) fn new(gui_config_path: PathBuf) -> Self {
        Self { gui_config_path }
    }

    pub(crate) async fn export(&self, theme: String) -> Result<(), String> {
        let theme = ThemePreference::from_legacy_value(&theme)
            .ok_or_else(|| "legacy theme must be system, light or dark".to_string())?;
        let gui_config_path = self.gui_config_path.clone();
        tokio::task::spawn_blocking(move || {
            let path = ui_preferences_path_for_gui_config(&gui_config_path)?;
            // Core owns atomic no-clobber creation and concurrent-launch protection.
            UiPreferencesStore::open_with_legacy_theme(path, Some(theme))?;
            Ok::<_, anyhow::Error>(())
        })
        .await
        .map_err(|error| format!("legacy theme export task failed: {error}"))?
        .map_err(|error| format!("legacy theme export failed: {error:#}"))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    fn exporter(directory: &std::path::Path) -> LegacyThemeExporter {
        LegacyThemeExporter::new(directory.join("custom-gui.toml"))
    }

    #[tokio::test]
    async fn legacy_theme_export_imports_only_when_missing() {
        for (value, theme) in [
            ("system", ThemePreference::System),
            ("light", ThemePreference::Light),
            ("dark", ThemePreference::Dark),
        ] {
            let temp = tempfile::tempdir().unwrap();
            let nested = temp.path().join("profile");
            let exporter = exporter(&nested);
            exporter.export(value.into()).await.unwrap();
            let path = nested.join("weather-gui-ui.toml");
            assert_eq!(
                UiPreferencesStore::open(path.clone())
                    .unwrap()
                    .preferences()
                    .theme,
                theme
            );
            let before = fs::read(&path).unwrap();
            exporter.export("dark".into()).await.unwrap();
            exporter.export("light".into()).await.unwrap();
            assert_eq!(fs::read(path).unwrap(), before);
            assert!(!nested.join("custom-gui.toml").exists());
        }
    }

    #[tokio::test]
    async fn legacy_theme_export_preserves_existing_preferences_byte_for_byte() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("weather-gui-ui.toml");
        let original = "# explicit new UI choice\npreferences_version = 1\ntheme = 'system'\n";
        fs::write(&path, original).unwrap();
        exporter(temp.path()).export("dark".into()).await.unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[tokio::test]
    async fn legacy_theme_export_reports_corrupt_or_unsupported_files_without_overwriting() {
        for original in [
            "not valid TOML",
            "preferences_version = 1\ntheme = 'auto'\n",
            "preferences_version = 2\ntheme = 'dark'\n",
        ] {
            let temp = tempfile::tempdir().unwrap();
            let path = temp.path().join("weather-gui-ui.toml");
            fs::write(&path, original).unwrap();
            let error = exporter(temp.path())
                .export("light".into())
                .await
                .unwrap_err();
            assert!(error.starts_with("legacy theme export failed:"), "{error}");
            assert_eq!(fs::read_to_string(path).unwrap(), original);
        }
    }

    #[tokio::test]
    async fn legacy_theme_export_rejects_invalid_arguments_before_io() {
        let temp = tempfile::tempdir().unwrap();
        let exporter = exporter(temp.path());
        for value in [
            "",
            "Dark",
            "auto",
            " dark ",
            "../weather.toml",
            "theme = 'dark'",
        ] {
            assert_eq!(
                exporter.export(value.into()).await.unwrap_err(),
                "legacy theme must be system, light or dark"
            );
        }
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 0);
    }

    #[tokio::test]
    async fn legacy_theme_export_concurrent_requests_keep_the_winner() {
        let temp = tempfile::tempdir().unwrap();
        let exporter = exporter(temp.path());
        let (light, dark) = tokio::join!(
            exporter.export("light".into()),
            exporter.export("dark".into()),
        );
        light.unwrap();
        dark.unwrap();
        let path = temp.path().join("weather-gui-ui.toml");
        let theme = UiPreferencesStore::open(path.clone())
            .unwrap()
            .preferences()
            .theme;
        assert!(matches!(
            theme,
            ThemePreference::Light | ThemePreference::Dark
        ));
        let before = fs::read(&path).unwrap();
        exporter.export("system".into()).await.unwrap();
        assert_eq!(fs::read(path).unwrap(), before);
        assert_eq!(fs::read_dir(temp.path()).unwrap().count(), 1);
    }

    #[tokio::test]
    async fn legacy_theme_export_reports_io_failure_and_can_retry() {
        let temp = tempfile::tempdir().unwrap();
        let parent = temp.path().join("blocked");
        fs::write(&parent, "not a directory").unwrap();
        let exporter = exporter(&parent);
        let error = exporter.export("dark".into()).await.unwrap_err();
        assert!(error.starts_with("legacy theme export failed:"), "{error}");
        assert_eq!(fs::read_to_string(&parent).unwrap(), "not a directory");
        fs::remove_file(&parent).unwrap();
        exporter.export("dark".into()).await.unwrap();
        assert_eq!(
            UiPreferencesStore::open(parent.join("weather-gui-ui.toml"))
                .unwrap()
                .preferences()
                .theme,
            ThemePreference::Dark
        );
    }
}
