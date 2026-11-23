//! Framework-independent GUI services, typed events, resources, configuration and display cache.

mod cache;
mod config;

pub use cache::{GuiWeatherCache, resolve_gui_cache_path};
pub use config::{GuiConfigPayload, GuiConfigStore, resolve_gui_config_path};

mod events;
mod resource;
pub use events::{GuiEngineEvent, decode_engine_event};
pub use resource::{ResourceBytes, download_resource};

mod service;
pub use service::{BootstrapPayload, GuiService, ServiceEvent};
