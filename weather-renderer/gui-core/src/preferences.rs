//! Renderer-independent UI preferences. This file never extends the legacy GUI config.

use std::{
    fs,
    io::{ErrorKind, Write as _},
    path::{Path, PathBuf},
};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use tempfile::{Builder, NamedTempFile};

const UI_PREFERENCES_FILE_NAME: &str = "weather-gui-ui.toml";
const UI_PREFERENCES_VERSION: u32 = 1;

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

impl ThemePreference {
    /// Parses an explicitly supplied WebView `weather-theme` value; never reads localStorage.
    /// Unrecognized legacy values have the same system fallback as the old renderer.
    pub fn from_legacy_value(value: &str) -> Option<Self> {
        match value {
            "system" => Some(Self::System),
            "light" => Some(Self::Light),
            "dark" => Some(Self::Dark),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UiPreferences {
    pub preferences_version: u32,
    #[serde(default)]
    pub theme: ThemePreference,
}

impl Default for UiPreferences {
    fn default() -> Self {
        Self {
            preferences_version: UI_PREFERENCES_VERSION,
            theme: ThemePreference::System,
        }
    }
}

/// Derives the sibling file from an already resolved GUI config path, including overrides.
/// No preference-specific environment variable or legacy config field is introduced.
pub fn ui_preferences_path_for_gui_config(resolved_gui_config: &Path) -> Result<PathBuf> {
    if !resolved_gui_config.is_absolute() || resolved_gui_config.file_name().is_none() {
        bail!("expected an absolute resolved GUI config file path");
    }
    let path = resolved_gui_config.with_file_name(UI_PREFERENCES_FILE_NAME);
    if path == resolved_gui_config {
        bail!("GUI config override collides with the independent UI preferences path");
    }
    Ok(path)
}

pub fn resolve_ui_preferences_path() -> Result<PathBuf> {
    ui_preferences_path_for_gui_config(&crate::resolve_gui_config_path()?)
}

pub struct UiPreferencesStore {
    path: PathBuf,
    preferences: UiPreferences,
}

impl UiPreferencesStore {
    pub fn open(path: PathBuf) -> Result<Self> {
        Self::open_with_legacy_theme(path, None)
    }

    /// Priority: existing valid file > explicit legacy theme > system default.
    /// Existing unreadable, malformed or unsupported files return an error untouched.
    /// A future renderer adapter must supply the legacy value before ordinary `open`.
    pub fn open_with_legacy_theme(
        path: PathBuf,
        legacy_theme: Option<ThemePreference>,
    ) -> Result<Self> {
        let preferences = match read_preferences(&path) {
            Ok(preferences) => preferences,
            Err(error) if is_not_found(&error) => {
                let candidate = UiPreferences {
                    theme: legacy_theme.unwrap_or_default(),
                    ..UiPreferences::default()
                };
                let temporary = prepare_atomic_write(&path, &candidate)?;
                match temporary.persist_noclobber(&path) {
                    Ok(_) => candidate,
                    // Another launch may have won creation. Never overwrite its preferences.
                    Err(error) if error.error.kind() == ErrorKind::AlreadyExists => {
                        read_preferences(&path)?
                    }
                    Err(error) => {
                        return Err(error.error).with_context(|| {
                            format!("failed to create UI preferences {}", path.display())
                        });
                    }
                }
            }
            Err(error) => return Err(error),
        };
        Ok(Self { path, preferences })
    }

    pub fn preferences(&self) -> &UiPreferences {
        &self.preferences
    }

    /// Persist first; a failed write leaves the in-memory preference unchanged.
    pub fn set_theme(&mut self, theme: ThemePreference) -> Result<&UiPreferences> {
        let candidate = UiPreferences {
            theme,
            ..self.preferences.clone()
        };
        let temporary = prepare_atomic_write(&self.path, &candidate)?;
        temporary
            .persist(&self.path)
            .map_err(|error| error.error)
            .with_context(|| format!("failed to persist UI preferences {}", self.path.display()))?;
        self.preferences = candidate;
        Ok(&self.preferences)
    }
}

fn is_not_found(error: &anyhow::Error) -> bool {
    error
        .downcast_ref::<std::io::Error>()
        .is_some_and(|error| error.kind() == ErrorKind::NotFound)
}

fn read_preferences(path: &Path) -> Result<UiPreferences> {
    let content = fs::read_to_string(path)
        .with_context(|| format!("failed to read UI preferences {}", path.display()))?;
    let preferences: UiPreferences = toml::from_str(&content)
        .with_context(|| format!("failed to parse UI preferences {}", path.display()))?;
    validate(&preferences)?;
    Ok(preferences)
}

fn validate(preferences: &UiPreferences) -> Result<()> {
    if preferences.preferences_version != UI_PREFERENCES_VERSION {
        bail!(
            "UI preferences version {} is not supported; expected {}",
            preferences.preferences_version,
            UI_PREFERENCES_VERSION
        );
    }
    Ok(())
}

// Match config.rs: same-directory temporary file, full write, sync, then atomic persist.
fn prepare_atomic_write(path: &Path, preferences: &UiPreferences) -> Result<NamedTempFile> {
    validate(preferences)?;
    let parent = path
        .parent()
        .with_context(|| format!("UI preferences path `{}` has no parent", path.display()))?;
    fs::create_dir_all(parent).with_context(|| {
        format!(
            "failed to create UI preferences directory {}",
            parent.display()
        )
    })?;
    let content =
        toml::to_string_pretty(preferences).context("failed to serialize UI preferences")?;
    let mut temporary = Builder::new()
        .prefix(".weather-gui-ui-")
        .tempfile_in(parent)
        .context("failed to create temporary UI preferences")?;
    temporary
        .write_all(content.as_bytes())
        .context("failed to write temporary UI preferences")?;
    temporary
        .as_file_mut()
        .sync_all()
        .context("failed to sync temporary UI preferences")?;
    Ok(temporary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_only_version_and_real_theme_control() {
        for (theme, text) in [
            (ThemePreference::System, "system"),
            (ThemePreference::Light, "light"),
            (ThemePreference::Dark, "dark"),
        ] {
            let preferences = UiPreferences {
                theme,
                ..UiPreferences::default()
            };
            let encoded = toml::to_string_pretty(&preferences).unwrap();
            assert_eq!(
                encoded,
                format!("preferences_version = 1\ntheme = \"{text}\"\n")
            );
            assert_eq!(
                toml::from_str::<UiPreferences>(&encoded).unwrap(),
                preferences
            );
        }
    }

    #[test]
    fn path_is_sibling_of_resolved_gui_override() {
        let directory = tempfile::tempdir().unwrap();
        let resolved = directory.path().join("profiles/custom-gui.toml");
        assert_eq!(
            ui_preferences_path_for_gui_config(&resolved).unwrap(),
            directory.path().join("profiles/weather-gui-ui.toml")
        );
        assert!(ui_preferences_path_for_gui_config(Path::new("relative/gui.toml")).is_err());
        assert!(
            ui_preferences_path_for_gui_config(&directory.path().join(UI_PREFERENCES_FILE_NAME))
                .is_err()
        );
    }

    #[test]
    fn missing_file_defaults_to_system_and_creates_parent() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/weather-gui-ui.toml");
        let store = UiPreferencesStore::open(path.clone()).unwrap();
        assert_eq!(store.preferences(), &UiPreferences::default());
        assert_eq!(
            UiPreferencesStore::open(path).unwrap().preferences(),
            store.preferences()
        );
    }

    #[test]
    fn legacy_import_accepts_only_actual_old_values() {
        for value in ["system", "light", "dark"] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
            let theme = ThemePreference::from_legacy_value(value).unwrap();
            let store =
                UiPreferencesStore::open_with_legacy_theme(path.clone(), Some(theme)).unwrap();
            assert_eq!(store.preferences().theme, theme);
            assert_eq!(
                UiPreferencesStore::open(path).unwrap().preferences().theme,
                theme
            );
        }
        for value in ["", "Dark", "auto", " dark ", "corrupt"] {
            assert_eq!(ThemePreference::from_legacy_value(value), None);
        }
    }

    #[test]
    fn invalid_legacy_value_falls_back_to_system() {
        let directory = tempfile::tempdir().unwrap();
        let store = UiPreferencesStore::open_with_legacy_theme(
            directory.path().join(UI_PREFERENCES_FILE_NAME),
            ThemePreference::from_legacy_value("invalid"),
        )
        .unwrap();
        assert_eq!(store.preferences().theme, ThemePreference::System);
    }

    #[test]
    fn existing_preferences_always_win_over_legacy_input() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
        UiPreferencesStore::open(path.clone())
            .unwrap()
            .set_theme(ThemePreference::Light)
            .unwrap();
        let before = fs::read(&path).unwrap();
        let store =
            UiPreferencesStore::open_with_legacy_theme(path.clone(), Some(ThemePreference::Dark))
                .unwrap();
        assert_eq!(store.preferences().theme, ThemePreference::Light);
        assert_eq!(fs::read(path).unwrap(), before);
    }

    #[test]
    fn existing_system_choice_is_not_treated_as_missing_legacy_import() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
        UiPreferencesStore::open(path.clone()).unwrap();
        let before = fs::read(&path).unwrap();
        let store =
            UiPreferencesStore::open_with_legacy_theme(path.clone(), Some(ThemePreference::Dark))
                .unwrap();
        assert_eq!(store.preferences().theme, ThemePreference::System);
        assert_eq!(fs::read(path).unwrap(), before);
    }

    #[test]
    fn creation_does_not_clobber_a_file_created_during_import() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
        let candidate = UiPreferences {
            theme: ThemePreference::Dark,
            ..UiPreferences::default()
        };
        let temporary = prepare_atomic_write(&path, &candidate).unwrap();
        let winner = "preferences_version = 1\ntheme = 'light'\n";
        fs::write(&path, winner).unwrap();
        let error = temporary.persist_noclobber(&path).unwrap_err();
        assert_eq!(error.error.kind(), ErrorKind::AlreadyExists);
        drop(error);
        assert_eq!(fs::read_to_string(&path).unwrap(), winner);
        assert_eq!(
            UiPreferencesStore::open_with_legacy_theme(path, Some(ThemePreference::Dark))
                .unwrap()
                .preferences()
                .theme,
            ThemePreference::Light,
        );
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
    }

    #[test]
    fn unreadable_utf8_is_preserved_instead_of_defaulted() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
        let original = b"\xff\xfe";
        fs::write(&path, original).unwrap();
        assert!(
            UiPreferencesStore::open_with_legacy_theme(path.clone(), Some(ThemePreference::Dark),)
                .is_err()
        );
        assert_eq!(fs::read(path).unwrap(), original);
    }

    #[test]
    fn malformed_unknown_and_future_files_are_never_overwritten() {
        for original in [
            "preferences_version = [broken\n",
            "preferences_version = 99\ntheme = 'dark'\n",
            "preferences_version = 1\ntheme = 'invalid'\n",
            "preferences_version = 1\ntheme = 'dark'\nhidden_stations = []\n",
            "theme = 'dark'\n",
        ] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
            fs::write(&path, original).unwrap();
            assert!(UiPreferencesStore::open(path.clone()).is_err());
            assert!(
                UiPreferencesStore::open_with_legacy_theme(
                    path.clone(),
                    Some(ThemePreference::Light)
                )
                .is_err()
            );
            assert_eq!(fs::read_to_string(path).unwrap(), original);
            assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        }
    }

    #[test]
    fn absent_theme_in_version_one_defaults_to_system() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
        let original = "preferences_version = 1\n";
        fs::write(&path, original).unwrap();
        assert_eq!(
            UiPreferencesStore::open(path.clone())
                .unwrap()
                .preferences()
                .theme,
            ThemePreference::System
        );
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    fn write_persists_and_does_not_change_legacy_files() {
        let directory = tempfile::tempdir().unwrap();
        let config = directory.path().join("weather-gui.toml");
        let cache = directory.path().join("weather-gui.db");
        fs::write(&config, "config_version = 1\ndebug = true\n").unwrap();
        fs::write(&cache, b"legacy-cache-sentinel").unwrap();
        let path = ui_preferences_path_for_gui_config(&config).unwrap();
        let mut store = UiPreferencesStore::open(path.clone()).unwrap();
        store.set_theme(ThemePreference::Dark).unwrap();
        assert_eq!(
            UiPreferencesStore::open(path).unwrap().preferences().theme,
            ThemePreference::Dark
        );
        assert_eq!(
            fs::read_to_string(config).unwrap(),
            "config_version = 1\ndebug = true\n"
        );
        assert_eq!(fs::read(cache).unwrap(), b"legacy-cache-sentinel");
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 3);
    }

    #[test]
    fn persist_failure_does_not_update_memory_or_leave_temporary_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join(UI_PREFERENCES_FILE_NAME);
        let mut store = UiPreferencesStore::open(path.clone()).unwrap();
        store.set_theme(ThemePreference::Light).unwrap();
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        assert!(store.set_theme(ThemePreference::Dark).is_err());
        assert_eq!(store.preferences().theme, ThemePreference::Light);
        assert!(path.is_dir());
        assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        assert!(
            UiPreferencesStore::open_with_legacy_theme(path, Some(ThemePreference::Dark)).is_err()
        );
    }

    #[test]
    fn failed_parent_creation_is_an_error_not_a_default_success() {
        let directory = tempfile::tempdir().unwrap();
        let parent = directory.path().join("not-a-directory");
        fs::write(&parent, b"preserve").unwrap();
        assert!(UiPreferencesStore::open(parent.join(UI_PREFERENCES_FILE_NAME)).is_err());
        assert_eq!(fs::read(parent).unwrap(), b"preserve");
    }
}
