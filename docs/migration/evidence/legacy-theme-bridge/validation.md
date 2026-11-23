# Legacy WebView theme export — scoped evidence

- Date: 2026-11-23. Base: `311e02172cef4fe0c9219d0c7781350c8fbf5de1`, branch `feat/gpui`.
- Scope: PLAN §5.4 / P1 theme-export bridge only. No core preference changes, dependency/lockfile changes, permissions, packaging, renderer defaults or business-command changes.
- Initial index empty; the user's existing `.gitignore` +3 lines remain unstaged. `PLAN.md`, `.pi` and user configuration are untouched.

## Production path and guarantees

`main.ts::restoreTheme` reads `localStorage["weather-theme"]`, restores the legacy appearance, and starts `bridge.ts::exportLegacyTheme` without awaiting disk I/O. Absent/unrecognized WebView values retain the existing system fallback; the stored value is never removed or rewritten. Theme toggling still writes only WebView storage, not the new file. Browser demo export is a no-op.

Tauri registers `export_legacy_theme(theme: String)`. Its only user argument is a theme string, validated against exact `system/light/dark` values before I/O. A private managed `LegacyThemeExporter` captures the launcher's already-resolved GUI config path, not any IPC path/config payload. `tokio::task::spawn_blocking` derives the sibling path and calls unchanged `UiPreferencesStore::open_with_legacy_theme`.

Core's atomic `persist_noclobber` decides creation/race priority: existing valid files win byte-for-byte; corrupt/unsupported/unreadable files report errors without replacement. Failures preserve their error chain in the command result, and the WebView records export/read failures in its activity log. No migration-success marker prevents a subsequent startup retry.

## Executed checks

All commands below exited 0 from the repository root unless marked with a directory prefix.

| Command | Short evidence |
| --- | --- |
| `cargo test --locked --offline -p weather-app --no-default-features --features gui --lib legacy_theme::tests` | 6 passed, 0 failed; 1 unrelated exit test filtered out. |
| `(cd weather-renderer/gui && bun test tests/bridge-selection.test.ts)` | 5 passed, 0 failed, 30 assertions; two new export tests and three existing selection tests. |
| `(cd weather-renderer/gui && bun x --no-install tsc --noEmit)` | Exit 0, no diagnostics. |
| `(cd weather-renderer/gui && bun run build)` | TypeScript + Vite production build passed, 16 modules; no GUI launched. |
| `cargo check --locked --offline -p weather-app --no-default-features --features gui` | GUI-enabled launcher/library check passed. |
| `cargo clippy --locked --offline -p weather-app --no-default-features --features gui --lib --tests -- -D warnings` | Passed without warnings. |
| `rustfmt --edition 2024 --check weather-renderer/gui/src-tauri/src/lib.rs weather-renderer/gui/src-tauri/src/legacy_theme.rs` | Passed. |
| `cargo fmt --all -- --check` | Passed. |
| `git diff --check` | Passed. |

Rust tests invoke the exact asynchronous exporter used by the production command, using temporary directories only: all three valid themes/missing parent, existing file priority, malformed/unsupported file protection, illegal strings before I/O, concurrent creation/repeated requests, and deterministic filesystem obstruction with successful retry. Bun tests import the actual bridge and mock Tauri only, checking the exact restricted command/argument shape and error propagation/retry. They do not instantiate a real WebView or exercise Tauri IPC deserialization.

## Not run / open

- Native theme/appearance, WebView startup and OS integration acceptance remain **OPEN**. No GUI, screenshot, screen-lock/permission probe, OS service operation or real user data access.
- No full core-preferences/golden/phase matrix rerun, full workspace test/clippy run, alternate renderer/platform run, actual Tauri IPC transport or injected sync/persist failure. Existing core mechanisms are reused rather than reimplemented.
- A direct upgrade that skips this bridge cannot be claimed to import private WebView storage. Run the bridge version first or choose a theme manually in the new UI.
- Independent reviewer gate remains required; these checks are implementation evidence, not native acceptance.
