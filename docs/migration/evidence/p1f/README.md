# P1f — independent UI preference storage (core module only)

## Scope and isolation

- Baseline: `3f55c237ae99764d7e074a2ae0233b4066d4f940`.
- Isolated repository: `/tmp/weather-gpui-preferences-mwoto2yl`, branch `feat/gpui`.
- Created with `git init`, local-path `fetch --no-tags` of the exact baseline, and checkout; no clone hardlinks, object alternates, remote, worktree or source index/config changes.
- Every Cargo command uses this repository's own `CARGO_TARGET_DIR="$PWD/target"`; tests/builds use `--offline --locked`.
- Only `src/preferences.rs`, minimal `src/lib.rs` exports, and this evidence directory change. No dependency, lockfile, old TS/Tauri, configuration, cache, service, presentation or resource changes.

## Contract and API

`UiPreferencesStore`, `UiPreferences`, and `ThemePreference` are exported from `weather-gui-core`.

```toml
preferences_version = 1
theme = "system"
```

Only `theme` is a product preference: `system`, `light`, `dark`. Version is required; omitted theme in a v1 document means system. Unknown fields, invalid theme/version, malformed TOML and unreadable files produce errors. No hidden-station persistence, motion toggle, debug duplication, window state or other invented fields.

`resolve_ui_preferences_path()` delegates existing environment/path resolution to `resolve_gui_config_path()`. `ui_preferences_path_for_gui_config()` takes an already-resolved absolute GUI config path and returns sibling `weather-gui-ui.toml`.

Thus `WEATHER_GUI_CONFIG` wins, then the directory of `WEATHER_CONFIG`, then existing `HOME`/`USERPROFILE` default `.weather/config`. Relative overrides resolve via the existing resolver/current-directory rules. The usual default is `$HOME/.weather/config/weather-gui-ui.toml`. No new environment variable is added. A GUI config override already named `weather-gui-ui.toml` is rejected to avoid schema/path collision.

`open_with_legacy_theme(path, Option<ThemePreference>)` prioritizes:

1. Existing valid UI file, including an explicit/default system selection.
2. Explicit validated legacy value, only if the UI file does not exist.
3. System default, only if the UI file does not exist.

`open(path)` is equivalent to no legacy input. It creates the preference file, so future adapters must obtain the legacy input **before** ordinary open; late import does not override existing system preferences. Missing-file creation uses no-clobber persistence; a concurrent creator wins and its file is read rather than overwritten.

All non-not-found load errors return `Err` without a usable default-backed store or write. The caller must surface the error; this module does not silently repair/reset a damaged file. Updates use a same-directory tempfile, `write_all`, `sync_all`, and atomic `persist`, mirroring existing `config.rs` storage mechanics. Memory changes only after successful persistence. Tempfile/parent/create/persist failures propagate. No directory-fsync durability or multiwriter transaction-lock guarantee is added beyond existing storage mechanics; concurrent explicit updates are last-writer-wins.

## Directed compatibility evidence

Read only AGENT.md, PLAN.md §§2.2/4.1/5.3–5.4/P1, old theme functions and current `gui-core/config.rs`; no P0 investigation or system-permission/VoiceOver work.

- PLAN.md §5.4 requires the independent sibling v1 file, existing config paths/schema unchanged, system default, no station-hidden persistence and explicit migration limitations.
- `weather-renderer/gui/src/main.ts` `toggleTheme`/`restoreTheme` (baseline lines 2744–2772): themes cycle `system → dark → light → system`; writes go solely to `localStorage["weather-theme"]`; restore applies only exact `dark`/`light`, otherwise system.
- `weather-renderer/gui/index.html` baseline line 275 explicitly describes hidden stations as session-only. Theme button exists at baseline line 155.
- Existing `config.rs` uses `deny_unknown_fields`, `config_version = 1`, `debug` and independent config resolution. It is untouched.
- `ThemePreference::from_legacy_value(&str)` accepts exact old values, returning `None` for invalid data (the old system fallback). It does not read a WebView profile or localStorage.

## Not complete: renderer/theme migration

This is a reusable core implementation, **not** completed end-to-end theme migration or complete P1. No renderer opens this store yet.

Future Tauri adapter work (separate lane): read `localStorage["weather-theme"]` in the old WebView, validate via a restricted command, resolve the preferences path natively (not from untrusted frontend input), then invoke the explicit import before default initialization. Existing file always wins; error states must be surfaced, not reset. Wire future native theme controls to `set_theme` and apply a successful persisted theme.

PLAN permits either a bridge release/manual theme selection or separately locally verified direct import for users skipping the bridge. This module implements neither a WebView-storage reader nor a product rollout decision. Unbridged direct upgrades cannot be claimed to preserve theme automatically. No visual substitution is selected.

## Validation

Toolchain: `rustc 1.99.1 (58cf8f9c3 2026-10-13)`, `cargo 1.99.1 (5f94df478 2026-08-27)`, native aarch64 macOS. All commands executed inside the isolated repository with its own target:

```sh
CARGO_TARGET_DIR="$PWD/target" cargo fmt -p weather-gui-core -- --check
CARGO_TARGET_DIR="$PWD/target" cargo test --offline --locked -p weather-gui-core preferences:: -- --nocapture
CARGO_TARGET_DIR="$PWD/target" cargo test --offline --locked -p weather-gui-core
CARGO_TARGET_DIR="$PWD/target" cargo clippy --offline --locked -p weather-gui-core --all-targets -- -D warnings
git diff --check
git diff --exit-code -- Cargo.lock Cargo.toml weather-renderer/gui-core/Cargo.toml
```

Results: fmt clean; **14/14 preference tests**, **29/29 total core unit tests**, zero doctests; clippy clean with warnings denied; manifests/lockfile unchanged. See `validation.txt` for actual concise logs.

Tests use `tempfile::tempdir()` exclusively for application state; no real user preferences/config/cache, environment changes, network or shared target. Coverage: exact serialized fields/values; sibling override path and collision guard; system/default initialization; legacy parsing/fallback/all values; existing light/system priority; no-clobber creation race; invalid UTF-8; malformed/unknown/future/missing-version preservation; missing theme; read-directory and parent errors; atomic-update reload; failed-write memory preservation/temp cleanup; byte-preserved legacy config/cache sentinels.

Integration conflict surface: `weather-renderer/gui-core/src/lib.rs` is the sole pre-existing modified source; merge its export additions with other lanes instead of replacing their file. New `preferences.rs` and `docs/migration/evidence/p1f/` are otherwise additive. Independent review remains required; no push/integration into source repository was performed.
