//! Renderer-independent UI preferences (`weather-gui-ui.toml`).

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
    /// Opens existing preferences or atomically creates defaults when absent.
    /// Unreadable, malformed, or unsupported files return an error untouched.
    pub fn open(path: PathBuf) -> Result<Self> {
        let preferences = match read_preferences(&path) {
            Ok(preferences) => preferences,
            Err(error) if is_not_found(&error) => {
                let candidate = UiPreferences::default();
                let temporary = prepare_atomic_write(&path, &candidate)?;
                match temporary.persist_noclobber(&path) {
                    Ok(_) => candidate,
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
    fn serializes_version_and_theme_preference() {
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
    fn missing_file_defaults_to_system_and_persists_cleanly() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/weather-gui-ui.toml");
        let mut store = UiPreferencesStore::open(path.clone()).unwrap();
        assert_eq!(store.preferences(), &UiPreferences::default());
        store.set_theme(ThemePreference::Dark).unwrap();
        assert_eq!(
            UiPreferencesStore::open(path).unwrap().preferences().theme,
            ThemePreference::Dark
        );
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
            assert_eq!(fs::read_to_string(path).unwrap(), original);
            assert_eq!(fs::read_dir(directory.path()).unwrap().count(), 1);
        }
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
    }
}
