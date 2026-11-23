# Shared GUI assets

This directory is the single project-owned image source for both renderers and
platform packaging. Files were moved byte-for-byte from `gui/assets/` and
`gui/src-tauri/icons/`; do not restore copies at those old paths.

- `brand/`: product mark and vector source for bundle icons. GPUI embeds `logo.svg`
  with `include_bytes!` and renders it in its header; Vite imports that same file.
- `weather/`: local weather-condition fallbacks. Provider icon URLs are never
  required for the old UI to render; this move does not change weather logic.
- `icons/`: small semantic UI icons used to label weather measurements.
- `illustrations/`: empty, unavailable, remote-image fallback states, and the
  local radar resource used by the existing browser demo mode. GPUI production
  does not embed the demo radar. P0's isolated probe still uses it explicitly.
- `bundle-icons/`: existing generated platform variants from `brand/app-icon.svg`,
  including retained mobile variants; Tauri's bundle config and the independent
  macOS/Linux packaging scripts now resolve these files directly.

The current SVG files are project-owned placeholders under the repository
`LICENSE` (WTFPL), as are the generated bundle variants. Replace a file in place
to preserve imports. Keep a `viewBox`, meaningful contrast in light and dark
themes, and avoid embedded external resources or scripts.

## Runtime and build ownership

`gui/src/assets.ts` uses static `?url` imports so Vite fingerprints/inlines the
actual shared bytes and a missing input fails the build, rather than leaving a
runtime URL pointing at the source checkout. Vite's dev allowlist includes this
directory. `gpui/src/assets.rs` embeds only its production artwork and retains
`weather/icon.png`; missing embedded inputs fail compilation. Its `AssetSource`
lists project paths and delegates component-icon lookup/listing to the unchanged
Kit source. No source-directory lookup depends on the launch working directory.

Dependency-provided assets are not project assets: pinned `gpui-kit-assets`
0.10.0 `Assets` embeds the default Lucide/component SVG icons (not `AllAssets`).
Its upstream `LICENSE-LUCIDE` remains in the dependency and in the existing
`docs/migration/evidence/p0/licenses/gpui-kit-assets/` inventory. Dependency
Metal/shader handling is unchanged. `scripts/packaging/generate_notices.py`
continues inventorying these sources, original notices and existing gaps; this
move makes no completeness/legal certification and adds no downloaded material.
The old HTML's inline symbol sprite and `gui/src/icons.ts` remain renderer markup,
not duplicated external asset files.

## Fonts (not bundled)

There are no project font files. The old CSS/HTML keeps its system-ui,
-apple-system, BlinkMacSystemFont, SF Pro Text, PingFang SC, Microsoft YaHei,
sans-serif preference stack. GPUI retains Kit/Component's `.SystemUIFont` and
platform monospace defaults with installed-family fallback. These are requests
to the OS text system, not embedded or redistributed fonts; availability and CJK
glyph fallback remain host-dependent. No font license or availability claim is
inferred from a family name. Native font/DPI/visual validation is separate from
compile, hash and asset-source tests.
