//! GUI configuration and display cache shared by renderers.

mod cache;
mod config;

pub use cache::{GuiWeatherCache, resolve_gui_cache_path};
pub use config::{GuiConfigPayload, GuiConfigStore, resolve_gui_config_path};
