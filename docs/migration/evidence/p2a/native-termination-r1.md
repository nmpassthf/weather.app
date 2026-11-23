# R1: preserve the original AppKit termination transaction

Parent: a4aece3af68d63e81e0f561c618bb36c8c35e8cb. Scope: native termination
protocol only; no launcher/core/runtime/dependency changes or other-lane merge.

## SDK contract and state transitions

Read local `xcrun --show-sdk-path` AppKit.framework/Headers/NSApplication.h:
`NSTerminateLater = 2`; its documented contract requires calling
`replyToApplicationShouldTerminate:YES/NO` once the decision is known.
Do not return Cancel and issue a fresh terminate: that loses the original
system logout/shutdown transaction. No actual system logout/reboot was attempted.

State is main-thread TLS, separate from the existing core completion atomic:
- First native request before cleanup: mark pending, request existing cleanup,
  return Later. Repeated native requests return Later, without resending cleanup.
- Pending request even after core atomic completion: remain Later until the UI
  completion callback replies. Completion takes pending and marks handled before
  dispatching exactly one YES reply on the asserted AppKit main thread.
- No pending native request: UI completion requests ordinary GPUI quit exactly
  once. Native callbacks after cleanup return Now. Repeated completion does
  nothing; native reply and active quit are mutually exclusive.
- Delegate/selector installation remains add-only, rejects pre-existing method;
  macOS cfg, weak Entity, Tokio ownership and core cleanup boundary unchanged.

## Focused validation (all exit 0)

`cargo test --offline --locked -p weather-gpui --lib`

```text
   Compiling weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 2.89s
     Running unittests src/lib.rs (target/debug/deps/weather_gpui-33fbe20cacf96e6a)

running 3 tests
test runtime_bridge::tests::events_only_update_the_selected_station ... ok
test runtime_bridge::tests::closing_is_idempotent_and_not_completion ... ok
test native_quit::tests::native_termination_defers_then_replies_once_and_active_close_quits ... ok

test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

```

`cargo clippy --offline --locked -p weather-gpui --all-targets --features daemon -- -D warnings`

```text
   Compiling weather-schema v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-schema)
    Checking weather-renderer-common v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/common)
    Checking weather-gui-core v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui-core)
    Checking weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 5.81s
```

`cargo check --offline --locked -p weather-app --no-default-features --features gui-gpui`

```text
    Checking weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
    Checking weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 1.58s
```

`cargo build --offline --locked -p weather-app --no-default-features --features daemon,gui-gpui`

```text
   Compiling weather-engine v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/engine)
   Compiling weather-gpui v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gpui)
   Compiling weather-daemon v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-core/daemon)
   Compiling weather-app v0.1.4 (/private/tmp/weather-gpui-launcher-mwoto2yl/weather-renderer/gui/src-tauri)
    Finished `dev` profile [unoptimized + debuginfo] target(s) in 4.17s
```

`cargo fmt --all -- --check` and `git diff --check`: exit 0 on this fix.
The three existing bridge/exit tests were run; native test now verifies first
Later, repeated request with no second close-watch notification, completion
racing UI notification still Later, exactly one reply and zero quits, active
close exactly one quit and zero replies, already-complete and repeat notifications.
Reply/quit counts in this unit test use dispatch callbacks (state/mock evidence),
not an AppKit framework invocation. No P0/P1/launcher/full matrix rerun.

## Actual native path, not system logout certification

`python3 docs/migration/evidence/p2a/native-smoke.py --native-quit`: exit 0.
Existing harness targeted only its own isolated app PID 14516 via
NSRunningApplication.terminate(), which returned true. Actual runtime log:
Later -> Closing -> core-owned engine stopped -> Closed -> exactly one YES reply
with main-thread assertion passing. No new active quit logged in this branch.
Process exit 0; its explicit-config daemon probe returned not_running. Real NMC
preview still worked (Beijing 7.1C/stale=false); no fixture/user daemon touched.
See `native-termination-r1.log` (one concise application log).

This verifies actual AppKit registration/deferred reply/normal exit for one
application, not user logout/restart/shutdown. Never issued any system session or
power operation. Repeated native requests/completion are state tests, not claimed
as an actual multi-request AppKit integration stress run. Non-macOS not rebuilt.

Active-close integration: the same smoke without `--native-quit` targeted only
its isolated PID 15654 with SIGTERM. Exit 0 and own daemon not_running; exactly
one `active cleanup complete; quit`, no native reply/deferred transaction.
This exercises the real no-pending UI completion branch; mouse/menu clicks
were not simulated. Both logs are in the short R1 log file.
