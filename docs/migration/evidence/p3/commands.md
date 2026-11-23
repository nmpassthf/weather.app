# Commands / results

Executed from repository root, feat/gpui, 2026-11-23. Final run logs are adjacent.

| Command | Exit | Evidence |
|---|---:|---|
| `cargo build -p weather-app --no-default-features --features gui-gpui` | 0 | build-gpui.log |
| `cargo build -p weather-app --no-default-features --features daemon,gui-gpui` | 0 | build-daemon.log |
| `cargo test -p weather-gpui --lib` | 0 | unit-tests.log (final count recorded there) |
| `cargo clippy -p weather-gpui --all-targets -- -D warnings` | 0 | clippy.log |
| `cargo clippy -p weather-app --no-default-features --features daemon,gui-gpui --all-targets -- -D warnings` | 0 | clippy-root.log |
| `cargo test -p weather-gui-core preferences::tests --lib` | 0 | preferences-tests.log: 14 PASS |
| `cargo test -p weather-gui-core station_update --lib` | 0 | station-core-tests.log: 2 PASS |
| `cargo test -p weather-gui-core selection_change_never_cancels_successful_remote_config_commit --lib` | 0 | mutation-core-test.log: 1 PASS |
| `cargo fmt --all -- --check` | 0 | run after final writes |
| `git diff --check` | 0 | run after final writes |
| isolated `target/debug/weather-app gui --renderer gpui`, two real stations | 0 | native.log, weather-window.png, window.log |
| isolated empty stations / malformed UI preferences / malformed GUI config | 0 each | empty.log, bad-preferences.log, bad-config.log; corrupt files unchanged |

Native launch environment (random temporary path and endpoints recorded in logs):

```sh
WEATHER_CONFIG="$TEMP/weather.toml" \
WEATHER_GUI_CONFIG="$TEMP/weather-gui.toml" \
WEATHER_GUI_DB="$TEMP/weather-gui.db" \
./target/debug/weather-app gui --renderer gpui
# Existing endpoint/daemon/HMAC overrides removed for isolated tests.
# Config's lock/db paths and two free localhost ports are unique to this run.
# Terminate only this GUI PID with SIGTERM, then wait for exit 0 and actual Closed.
```

Initial transient compile issues (corrected): plain Div name shadowing, optional child needs children, Rust #[test] macro shadowed by GPUI glob, enum boxing/collapsible-if clippy findings, duplicate consumed sidebar summary. Attempt to enable Kit test-support failed dependency resolution (`gpui-fast-wgpu` pins wgpu 30.0.1 while existing gpui-pre-wgpu selects 30.0.2); feature addition removed, no new dependency version selected. No false headless/native input PASS.

No full 239 golden suite, P1 large matrix, workspace all-feature rebuild, stress test, or actual IME test rerun is claimed.
