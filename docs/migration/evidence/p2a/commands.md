# Commands and exit codes

Run on macOS arm64, 2026-11-23; isolated target directory in this checkout.

## CLI selectors

`cargo test --offline --locked -p weather-app --no-default-features --bin weather-app`

Exit: 0

```text
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.51s
     Running unittests src/main.rs (target/debug/deps/weather_app-eacdda66c744f046)

running 7 tests
test tests::component_argument_lists_have_compatible_argv_zero ... ok
test tests::launch_environment_selects_default_frontend ... ok
test tests::busybox_aliases_select_components ... ok
test tests::renderer_defaults_and_explicit_selection ... ok
test tests::non_gui_arguments_are_not_consumed ... ok
test tests::explicit_selectors_override_launch_environment ... ok
test tests::renderer_errors_are_explicit ... ok

test result: ok. 7 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

## GPUI bridge/native gate tests

`cargo test --offline --locked -p weather-gpui --lib`

Exit: 0

```text
    Blocking waiting for file lock on package cache
    Blocking waiting for file lock on package cache
   Compiling weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.17s
     Running unittests src/lib.rs (target/debug/deps/weather_gpui-33fbe20cacf96e6a)

running 3 tests
test native_quit::tests::native_termination_waits_for_cleanup_and_repeated_requests_are_safe ... ok
test runtime_bridge::tests::closing_is_idempotent_and_not_completion ... ok
test runtime_bridge::tests::events_only_update_the_selected_station ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

## GPUI-only (no daemon/TUI)

`cargo check --offline --locked -p weather-app --no-default-features --features gui-gpui`

Exit: 0

```text
   Compiling weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
    Checking weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.18s
```

## Both renderers, all features

`cargo check --locked -p weather-app --all-features`

Exit: 0

```text
    Checking serialize-to-javascript v0.1.2
    Checking window-vibrancy v0.8.1
    Checking ratatui v0.30.2
    Checking gpui-pre-platform v0.3.12
   Compiling weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
   Compiling tauri-macros v2.7.6
    Checking weather-gui-core v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui-core)
    Checking embed_plist v1.2.2
    Checking mime v0.3.18
    Checking weather-daemon v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/daemon)
    Checking gpui-component v0.10.0
    Checking gpui-kit v0.10.0
    Checking weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 39.50s
```

## Headless daemon/TUI

`cargo check --offline --locked -p weather-app --no-default-features --features daemon,tui`

Exit: 0

```text
    Checking ratatui-crossterm v0.1.2
    Checking zeromq v0.6.0
   Compiling weather-engine v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/engine)
   Compiling weather-tui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/tui)
   Compiling weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
    Checking ratatui-macros v0.7.2
    Checking ratatui v0.30.2
    Checking clap v4.5.61
    Checking weather-renderer-common v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/common)
    Checking weather-configure v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/conf)
    Checking weather-db v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/db)
    Checking weather-updater v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/updater)
    Checking weather-daemon v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 13.98s
```

## Native executable

`cargo build --offline --locked -p weather-app --no-default-features --features daemon,gui-gpui`

Exit: 0

```text
   Compiling weather-engine v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/engine)
   Compiling weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
   Compiling weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
   Compiling weather-daemon v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/daemon)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 3.93s
```

## Clippy launcher and production GPUI incl tests

`cargo clippy --offline --locked -p weather-app -p weather-gpui --all-targets --all-features -- -D warnings`

Exit: 0

```text
    Checking weather-daemon v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/daemon)
    Checking weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Checking weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.17s
```

## Formatting

`cargo fmt --all -- --check`

Exit: 0

```text

```

## Headless dependency closure

`cargo tree --offline --locked -p weather-app --no-default-features --features daemon,tui`

Exit: 0; 641 tree lines inspected; no GPUI/Tauri/wry/WebKit nodes. Validated package-name tokens (not source path strings); full repeated tree intentionally not retained.

## Initial failures, then fixed

- First GUI check: missing Disableable trait import / AsyncApp update return type; corrected.
- Native callback comment formatting exposed a syntax typo; corrected.
- First native test build: test attempted private CloseSignal field construction; replaced by production/test channel constructor.
- Clippy initially flagged items after test module; moved termination helper before tests.
- Offline all-features/build/tree: uncached h2 0.4.20; normal locked Cargo download succeeded.

Final commands above are all exit 0; no failure was relabeled as pass.

## Native runtime integration (real provider, not fixture)

- `python3 docs/migration/evidence/p2a/native-smoke.py` — exit 0, twice (including final binary); actual native window, Beijing 7.1°C, stale=false, provider outcome=success; SIGTERM → Closing → core owned cleanup → Closed → exit 0, own daemon probe `not_running`. See `native-final.log`.
- `python3 docs/migration/evidence/p2a/native-smoke.py --native-quit` — exit 0; NSRunningApplication(pid).terminate() returned true, the native AppKit termination request reached the same cleanup flow and own daemon was no longer running. See `native-appkit-terminate.log`. Swift was the preinstalled system tool, not an installed dependency; its module cache was isolated under the smoke temp directory.
- No original user daemon/config/cache/lock/endpoints were read or stopped by these runtime tests. All process commands used this isolated binary and the smoke's explicit config.
- No screenshot/visual interaction claim. Native window creation + public-provider response + ordered normal cleanup are runtime-log evidence; manual mouse/window-button/Cmd-Q and non-macOS remain unverified.
