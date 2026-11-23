# Commands (all exit 0 unless explicitly NOT_RUN)

- `cargo test -p weather-gpui --lib`: 28 passed, 13 new pure chart tests.
- `cargo build -p weather-app --no-default-features --features daemon,gui-gpui`: PASS.
- `cargo clippy -p weather-gpui --all-targets -- -D warnings`: PASS.
- `cargo clippy -p weather-app --no-default-features --features daemon,gui-gpui -- -D warnings`: PASS.
- `cargo fmt --all -- --check`: PASS (empty fmt-check.log).
- `git diff --check`: PASS.
- Isolated actual `./target/debug/weather-app gui --renderer gpui`: NATIVE_EXIT=0.
- `screencapture -x -l <own-window-id> weather-window.png`: CAPTURE_EXIT=0;
  the image is an initial Loading surface, NOT a passed real-chart screenshot.
- AX trust and event posting preflights: false; interaction NOT_RUN; no permission changes.

The exact isolated path, window PID/ID, live RPC dates/cursors/page size, and normal
owned cleanup are in native.log/window.log. GUI_CONFIG/GUI_DB/WEATHER_CONFIG point
to a temporary directory; all inherited WEATHER_* endpoint/daemon/HMAC overrides
removed. No fake provider/data, DB injection, or user daemon shutdown used.

Unchanged core S-G/date helpers reuse prior 239 golden evidence; not rerun.
No all-feature/workspace tests or packaging performed. No push or publication.
