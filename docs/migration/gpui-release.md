# Branch cutover and recovery

User authorization: “授权 P7 切换， 切换仅限于当前开发分支。” The change is local to
`feat/gpui`; no merge, push, tag, release, installation or deployment is authorized.
The launcher and production GUI/desktop default now use GPUI. Tauri adapters,
HTML/TS/CSS, Vite/Bun/npm manifests and their build steps were removed. Shared
assets, bundle icons, frozen P0 scenarios, Rust pure-logic tests/TypeScript goldens,
config/cache services and Windows service-hook originals are retained. Ignored
old generated frontend directories were left untouched; they are not build inputs.
Guidance/plan/ignore files and historical evidence remain unchanged.

Rollback uses the previous release or preserved pre-cutover commit
`77c85c11ab8ffd90f32f87355b0ed9578377d7f6`; the original 0.1.4 baseline is
`3e9ba8cda3f75b67742f592d5698e4f9efabf8dc`. No irreversible configuration or cache
migration accompanies this switch. Existing weather.toml/weather-gui.toml/
weather-gui.db schemas and WEATHER_* path/connection overrides are unchanged;
appearance stays in weather-gui-ui.toml. Direct old-version theme import requires
manual selection unless a bridge version already exported preferences. Actual
new/old alternating runtime and rollback remain unverified; source availability
alone is not installation acceptance. Preserve existing installers and backups.

[Packaging/reproduction](gpui-packaging.md) documents strict defaults and the
explicit local-dev-only incomplete-notices mode. The final managed implementation
report records exact commits, checks, artifact paths and hashes. No candidate may
be distributed while original grant texts remain missing. New release credentials
and old Windows installer provenance are separate unresolved requirements.

The following gates remain open: broader F01–F16 runtime/error paths, actual native
IME/focus/a11y/input/DPI/visual behavior, owned/shared lifecycle, install/upgrade/
rollback/uninstall, performance comparison, release-license delivery and independent
review. Pagination is USER ACCEPTANCE by explicit user decision; empirical
UI→History success remains NOT DEMONSTRATED. Current host is macOS ARM64;
macOS14/Intel/Universal/Linux/Windows runtime remains NOT RUN, not a new host gate.
Builds and CPU tests do not establish native acceptance or complete migration.
