//! Framework-independent GUI services, presentation, preferences and display cache.

mod cache;
mod config;
mod preferences;

/// UI-independent presentation rules shared by GUI renderers.
pub mod presentation;

pub use cache::{GuiWeatherCache, resolve_gui_cache_path};
pub use config::{AnimationSpeed, GuiConfigPayload, GuiConfigStore, resolve_gui_config_path};

mod events;
mod resource;
pub use events::{GuiEngineEvent, decode_engine_event};
pub use resource::{ResourceBytes, download_resource};

mod service;
pub use preferences::{
    ThemePreference, UiPreferences, UiPreferencesStore, resolve_ui_preferences_path,
    ui_preferences_path_for_gui_config,
};
pub use service::{BootstrapPayload, GuiService, ServiceEvent};
