use std::{
    collections::{BTreeSet, HashSet},
    env, fs,
    io::Write as _,
    path::{Path, PathBuf},
    time::Duration,
};

use anyhow::{Context as _, Result, bail};
use serde::{Deserialize, Serialize};
use tempfile::Builder;

const GUI_CONFIG_FILE_NAME: &str = "weather-gui.toml";
const GUI_CONFIG_VERSION: u32 = 1;

/// User-selectable UI animation playback speed (`weather-gui.toml`), implemented via a
/// multiplicative speed factor (`speed_factor`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnimationSpeed {
    /// Disable UI transitions and ambient animations (`factor = 0.0`).
    None,
    /// Unhurried, graceful motion (`factor = 0.68`, ~1.47× duration).
    Elegant,
    /// Balanced default cadence (`factor = 1.0`).
    #[default]
    Standard,
    /// Crisp, snappy motion (`factor = 1.65`, ~0.61× duration).
    Fast,
}

impl AnimationSpeed {
    pub const ALL: [Self; 4] = [Self::None, Self::Elegant, Self::Standard, Self::Fast];

    /// Playback speed multiplier (`0.0` = off, `< 1.0` = slower, `1.0` = standard, `> 1.0` = faster).
    pub const fn speed_factor(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Elegant => 0.68,
            Self::Standard => 1.0,
            Self::Fast => 1.65,
        }
    }

    pub const fn is_disabled(self) -> bool {
        matches!(self, Self::None)
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::None => "无",
            Self::Elegant => "优雅",
            Self::Standard => "标准",
            Self::Fast => "快速",
        }
    }

    pub fn scale_secs(self, base_secs: f32) -> f32 {
        let factor = self.speed_factor();
        if factor <= 0.0 || base_secs <= 0.0 {
            0.0
        } else {
            base_secs / factor
        }
    }

    pub fn scale_duration(self, base: Duration) -> Duration {
        if matches!(self, Self::Standard) {
            return base;
        }
        let factor = self.speed_factor();
        if factor <= 0.0 || base.is_zero() {
            Duration::ZERO
        } else {
            Duration::from_secs_f64((base.as_secs_f64() / f64::from(factor)).max(0.001))
        }
    }

    fn is_default(&self) -> bool {
        *self == Self::Standard
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct GuiConfigDocument {
    config_version: u32,
    #[serde(default)]
    debug: bool,
    #[serde(default, skip_serializing_if = "AnimationSpeed::is_default")]
    animation_speed: AnimationSpeed,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    hidden_stations: BTreeSet<String>,
}

impl Default for GuiConfigDocument {
    fn default() -> Self {
        Self {
            config_version: GUI_CONFIG_VERSION,
            debug: false,
            animation_speed: AnimationSpeed::default(),
            hidden_stations: BTreeSet::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GuiConfigPayload {
    config_version: u32,
    debug: bool,
    animation_speed: AnimationSpeed,
    hidden_stations: Vec<String>,
    config_path: String,
}

impl GuiConfigPayload {
    /// Native renderers read the validated persisted setting, not a launch fallback.
    pub fn debug(&self) -> bool {
        self.debug
    }

    /// Persisted GUI animation speed multiplier choice (`weather-gui.toml`).
    pub fn animation_speed(&self) -> AnimationSpeed {
        self.animation_speed
    }

    /// Persisted GUI-only station visibility exclusions (`weather-gui.toml`).
    pub fn hidden_stations(&self) -> HashSet<String> {
        self.hidden_stations.iter().cloned().collect()
    }
}

pub struct GuiConfigStore {
    path: PathBuf,
    document: Option<GuiConfigDocument>,
    load_error: Option<String>,
}

impl GuiConfigStore {
    pub fn open(path: PathBuf) -> Self {
        match load_or_create(&path) {
            Ok(document) => Self {
                path,
                document: Some(document),
                load_error: None,
            },
            Err(error) => Self {
                path,
                document: None,
                load_error: Some(format!("{error:#}")),
            },
        }
    }

    pub fn debug_for_launch(&self) -> bool {
        self.document.as_ref().is_some_and(|config| config.debug)
    }

    pub fn animation_speed_for_launch(&self) -> AnimationSpeed {
        self.document
            .as_ref()
            .map(|config| config.animation_speed)
            .unwrap_or_default()
    }

    pub fn hidden_stations_for_launch(&self) -> HashSet<String> {
        self.document
            .as_ref()
            .map(|config| config.hidden_stations.iter().cloned().collect())
            .unwrap_or_default()
    }

    pub fn payload(&self) -> Result<GuiConfigPayload, String> {
        let document = self.document()?;
        Ok(self.payload_for(document))
    }

    pub fn set_debug(&mut self, debug: bool) -> Result<GuiConfigPayload, String> {
        let mut candidate = self.document()?.clone();
        candidate.debug = debug;
        write_atomic(&self.path, &candidate).map_err(|error| format!("{error:#}"))?;
        self.document = Some(candidate);
        self.payload()
    }

    pub fn set_animation_speed(
        &mut self,
        speed: AnimationSpeed,
    ) -> Result<GuiConfigPayload, String> {
        let mut candidate = self.document()?.clone();
        candidate.animation_speed = speed;
        write_atomic(&self.path, &candidate).map_err(|error| format!("{error:#}"))?;
        self.document = Some(candidate);
        self.payload()
    }

    pub fn set_hidden_stations(
        &mut self,
        hidden: impl IntoIterator<Item = String>,
    ) -> Result<GuiConfigPayload, String> {
        let mut candidate = self.document()?.clone();
        candidate.hidden_stations = hidden
            .into_iter()
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
            .collect();
        write_atomic(&self.path, &candidate).map_err(|error| format!("{error:#}"))?;
        self.document = Some(candidate);
        self.payload()
    }

    fn document(&self) -> Result<&GuiConfigDocument, String> {
        self.document.as_ref().ok_or_else(|| {
            format!(
                "GUI 配置 `{}` 无法加载：{}",
                self.path.display(),
                self.load_error.as_deref().unwrap_or("未知错误")
            )
        })
    }

    fn payload_for(&self, document: &GuiConfigDocument) -> GuiConfigPayload {
        GuiConfigPayload {
            config_version: document.config_version,
            debug: document.debug,
            animation_speed: document.animation_speed,
            hidden_stations: document.hidden_stations.iter().cloned().collect(),
            config_path: self.path.display().to_string(),
        }
    }
}

pub fn resolve_gui_config_path() -> Result<PathBuf> {
    let current_dir = env::current_dir().context("failed to resolve current directory")?;
    let explicit_gui = env::var_os("WEATHER_GUI_CONFIG").map(PathBuf::from);
    let engine_config = env::var_os("WEATHER_CONFIG").map(PathBuf::from);
    let home = env::var_os("HOME")
        .or_else(|| env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    derive_gui_config_path(explicit_gui, engine_config, home, &current_dir)
}

fn derive_gui_config_path(
    explicit_gui: Option<PathBuf>,
    engine_config: Option<PathBuf>,
    home: Option<PathBuf>,
    current_dir: &Path,
) -> Result<PathBuf> {
    if let Some(path) = explicit_gui {
        return Ok(absolute_path(path, current_dir));
    }

    let engine_config = match engine_config {
        Some(path) => absolute_path(path, current_dir),
        None => home
            .context("neither HOME nor USERPROFILE is set")?
            .join(".weather")
            .join("config")
            .join("weather.toml"),
    };
    let parent = engine_config.parent().with_context(|| {
        format!(
            "engine config path `{}` has no parent directory",
            engine_config.display()
        )
    })?;
    Ok(parent.join(GUI_CONFIG_FILE_NAME))
}

fn absolute_path(path: PathBuf, current_dir: &Path) -> PathBuf {
    if path.is_absolute() {
        path
    } else {
        current_dir.join(path)
    }
}

fn load_or_create(path: &Path) -> Result<GuiConfigDocument> {
    if !path
        .try_exists()
        .with_context(|| format!("failed to inspect GUI config {}", path.display()))?
    {
        let config = GuiConfigDocument::default();
        write_atomic(path, &config)?;
        return Ok(config);
    }

    let content = fs::read_to_string(path)
        .with_context(|| format!("failed to read GUI config {}", path.display()))?;
    let config: GuiConfigDocument = toml::from_str(&content)
        .with_context(|| format!("failed to parse GUI config {}", path.display()))?;
    validate(&config)?;
    Ok(config)
}

fn validate(config: &GuiConfigDocument) -> Result<()> {
    if config.config_version != GUI_CONFIG_VERSION {
        bail!(
            "GUI config version {} is not supported; expected {}",
            config.config_version,
            GUI_CONFIG_VERSION
        );
    }
    Ok(())
}

fn write_atomic(path: &Path, config: &GuiConfigDocument) -> Result<()> {
    validate(config)?;
    let parent = path.parent().with_context(|| {
        format!(
            "GUI config path `{}` has no parent directory",
            path.display()
        )
    })?;
    fs::create_dir_all(parent)
        .with_context(|| format!("failed to create GUI config directory {}", parent.display()))?;
    let content = toml::to_string_pretty(config).context("failed to serialize GUI config")?;
    let mut temporary = Builder::new()
        .prefix(".weather-gui-")
        .tempfile_in(parent)
        .with_context(|| {
            format!(
                "failed to create temporary GUI config in {}",
                parent.display()
            )
        })?;
    temporary.write_all(content.as_bytes()).with_context(|| {
        format!(
            "failed to write temporary GUI config for {}",
            path.display()
        )
    })?;
    temporary
        .as_file_mut()
        .sync_all()
        .with_context(|| format!("failed to sync temporary GUI config for {}", path.display()))?;
    temporary
        .persist(path)
        .map_err(|error| error.error)
        .with_context(|| format!("failed to persist GUI config {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_next_to_engine_config() {
        let path = derive_gui_config_path(
            None,
            Some(PathBuf::from("profiles/dev/weather.toml")),
            Some(PathBuf::from("/home/test")),
            Path::new("/workspace"),
        )
        .unwrap();

        assert_eq!(path, Path::new("/workspace/profiles/dev/weather-gui.toml"));
    }

    #[test]
    fn explicit_gui_path_takes_precedence() {
        let path = derive_gui_config_path(
            Some(PathBuf::from("gui/custom.toml")),
            Some(PathBuf::from("engine/weather.toml")),
            None,
            Path::new("/workspace"),
        )
        .unwrap();

        assert_eq!(path, Path::new("/workspace/gui/custom.toml"));
    }

    #[test]
    fn missing_config_is_created_with_debug_disabled() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/weather-gui.toml");

        let store = GuiConfigStore::open(path.clone());

        assert!(!store.debug_for_launch());
        assert_eq!(store.payload().unwrap().config_version, GUI_CONFIG_VERSION);
        let persisted = fs::read_to_string(path).unwrap();
        assert!(persisted.contains("debug = false"));
    }

    #[test]
    fn debug_update_is_persisted_and_reloaded() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("weather-gui.toml");
        let mut store = GuiConfigStore::open(path.clone());

        let updated = store.set_debug(true).unwrap();
        let reloaded = GuiConfigStore::open(path);

        assert!(updated.debug);
        assert!(reloaded.debug_for_launch());
    }

    #[test]
    fn malformed_or_unknown_fields_are_not_overwritten() {
        for original in [
            "config_version = [broken\n",
            "config_version = 1\ndebug = true\ntheme = 'dark'\n",
        ] {
            let directory = tempfile::tempdir().unwrap();
            let path = directory.path().join("weather-gui.toml");
            fs::write(&path, original).unwrap();
            let mut store = GuiConfigStore::open(path.clone());

            assert!(!store.debug_for_launch());
            assert!(store.payload().is_err());
            assert!(store.set_debug(false).is_err());
            assert_eq!(fs::read_to_string(path).unwrap(), original);
        }
    }

    #[test]
    fn failed_write_preserves_in_memory_debug_value() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("weather-gui.toml");
        let mut store = GuiConfigStore::open(path.clone());
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();

        assert!(store.set_debug(true).is_err());
        assert!(!store.debug_for_launch());
        assert!(!store.payload().unwrap().debug);
        assert!(path.is_dir());
    }

    #[test]
    fn unsupported_config_is_not_overwritten() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("weather-gui.toml");
        let original = "config_version = 99\ndebug = true\n";
        fs::write(&path, original).unwrap();

        let mut store = GuiConfigStore::open(path.clone());

        assert!(store.payload().is_err());
        assert!(store.set_debug(false).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), original);
    }

    #[test]
    fn hidden_stations_persist_and_reload_without_breaking_legacy_files() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("weather-gui.toml");
        fs::write(&path, "config_version = 1\ndebug = true\n").unwrap();

        let mut store = GuiConfigStore::open(path.clone());
        assert!(store.debug_for_launch());
        assert!(store.hidden_stations_for_launch().is_empty());

        let updated = store
            .set_hidden_stations(["上海".into(), " 北京 ".into(), String::new()])
            .unwrap();
        assert_eq!(
            updated.hidden_stations(),
            HashSet::from(["北京".into(), "上海".into()])
        );
        assert!(updated.debug());

        let reloaded = GuiConfigStore::open(path.clone());
        assert!(reloaded.debug_for_launch());
        assert_eq!(
            reloaded.payload().unwrap().hidden_stations(),
            HashSet::from(["北京".into(), "上海".into()])
        );

        let mut cleared = reloaded;
        cleared.set_hidden_stations(Vec::<String>::new()).unwrap();
        let persisted = fs::read_to_string(&path).unwrap();
        assert!(!persisted.contains("hidden_stations"));
        assert!(
            GuiConfigStore::open(path)
                .hidden_stations_for_launch()
                .is_empty()
        );
    }

    #[test]
    fn animation_speed_factors_scale_durations_and_persist_cleanly() {
        let base = Duration::from_millis(200);
        assert_eq!(AnimationSpeed::None.scale_duration(base), Duration::ZERO);
        assert!(AnimationSpeed::Elegant.scale_duration(base) > base);
        assert_eq!(AnimationSpeed::Standard.scale_duration(base), base);
        assert!(AnimationSpeed::Fast.scale_duration(base) < base);

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("weather-gui.toml");
        let mut store = GuiConfigStore::open(path.clone());
        assert_eq!(store.animation_speed_for_launch(), AnimationSpeed::Standard);

        for speed in AnimationSpeed::ALL {
            let payload = store.set_animation_speed(speed).unwrap();
            assert_eq!(payload.animation_speed(), speed);
            assert_eq!(
                GuiConfigStore::open(path.clone()).animation_speed_for_launch(),
                speed
            );
        }
    }
}
