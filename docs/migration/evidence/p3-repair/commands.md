# Targeted repair commands — 2026-11-23 (macOS ARM64)

Baseline: feat/gpui@d96a02e5408afc84d598f4f014f652a03a87742f;
status only original user .gitignore (+3), cached empty, no active project writer/build/app.
No PLAN.md/.pi/.gitignore edits; no push/publish/merge, no scheduler/dependency version change.

- `cargo test -p weather-gpui --lib --offline`: 30 passed, 0 failed (final 0.30s).
  New child-isolated actor/RPC fixture runs both remote commit success/failure;
  mutation response is gated by Notify and command processing by observed state.
- `cargo clippy -p weather-gpui --all-targets --offline -- -D warnings`: PASS.
- `cargo build -p weather-app --no-default-features --features daemon,gui-gpui --offline`: PASS, final 4.83s.
- `cargo clippy -p weather-app --no-default-features --features daemon,gui-gpui --offline -- -D warnings`: PASS, 6.62s.
- `cargo fmt --all -- --check`: PASS; `git diff --check`: PASS after removing log trailing blank lines.
- `/tmp/p3-targeted-native.py`: launches `./target/debug/weather-app gui --renderer gpui`
  after stripping inherited WEATHER_*; sets WEATHER_GPUI_TRACE=1, WEATHER_CONFIG,
  WEATHER_GUI_CONFIG and WEATHER_GUI_DB into isolated-path.txt directory. Two bound
  temporary sockets supply unique localhost ports; live NMC Beijing/Shanghai config;
  no reused weather cache, DB injection, demo weather or external provider bypass.
- `swift /tmp/weather-p4-window.swift <own GUI PID>`: filters CGWindowList by that PID
  and layer 0 only; `screencapture -x -l <own window id> weather-window.png`: exit 0.
  The image was visually opened: initial Loading only, zero cities/all 暂无.
- Each live run ends with SIGTERM to its own GUI PID, waits core actualClosed and
  native exit 0; no user daemon receives stop RPC. Final PID/window in adjacent logs.
- CGSession metadata allowlist only: session-state.log. No AX request/change,
  session unlock bypass, unrelated window capture or private window inventory.

Failures during development (resolved unless indicated): initial Rust borrow conflict
from select! reading mutation in two futures; fixed by snapshotting readiness before
select. Test enum named Status instead of GetEngineStatus; corrected. First RPC fixture
aborted replying to a disconnected first-loop client; now ignores expected late send
failure and tests both loop outcomes. Final tests pass. Trial App/window invalidation
and explicit activate did not produce frames while locked; all trial edits reverted.
R1 BLOCKED, not fixed: final same EntityId accepts Ready, actual window stays Hidden
and screenshot Loading. Unlock session manually, rerun trace and inspect image before
claiming Ready. Native search/save/IME/focus/confirm/retry/resize NOT_RUN; VoiceOver
DEFERRED, no stage gate PASS, no chart/image scope added, no broad workspace matrix rerun.

Final cleanup check: no weather-app/cargo/rustc/caffeinate processes remain. The core
lock pathname persists after clean exit (existence alone is not a running daemon);
actual socket-task shutdown, engine stopped, core Closed and NATIVE_EXIT=0 are logged.
