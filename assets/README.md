# Project Vector Assets (`assets/`)

This directory stores standalone project-owned (`WTFPL`, see repository `LICENSE`) UI vector graphics loaded via `include_bytes!` in `weather-renderer/gpui/src/assets.rs` instead of embedding raw `<svg>` markup inside Rust source files:

- `ui/`: standalone `24×24` semantic vector icons (`theme.svg`, `more.svg`, `plus.svg`, `refresh.svg`, `warning.svg`, `comfort.svg`, `air.svg`).

Shared platform bundle icons and weather-condition illustrations remain in `weather-renderer/gui-assets/`. All non-WTFPL external assets (open-source fonts and third-party icon licenses) are consolidated under `3rdparty/`.
