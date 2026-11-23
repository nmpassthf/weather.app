# P2 root integration — 2026-11-23

## Scope and commit mapping

Root branch `feat/gpui`; start `c2f3f4c13cd1b578d4703b818b041d7284e0d7ff`.
Both reviewed commits were fetched by exact object from `/tmp/weather-gpui-launcher-mwoto2yl` and cherry-picked in order:

| Source | Integrated |
|---|---|
| `a4aece3af68d63e81e0f561c618bb36c8c35e8cb` | `9d5f6b926e0d7495ba62eee442ff2e0e4d05a40e` |
| `4b5ba9bcc5303a32fe0a3b9c9b230cbdb1fbe1f2` | `9247f3309d49fe7b0891b03bbea1a2f17d805d20` |
| Current-core compatibility adapter | `b43d458f7b4d01fff7ee8fb45c8b2d42c67ec14c` |

Only cherry-pick conflict: `weather-renderer/gui/src-tauri/src/lib.rs` imports/header. Kept the entire current P1 implementation (`Arc`, atomics, selection handshake, nonblocking actual-Closed exits and all existing GUI commands); changed only its file gate from `gui` to `gui-tauri`. Its complete diff against starting HEAD is that one gate line. No changes to core, presentation, preferences, resource, service, or renderer-common. Initially no old TypeScript change; the explicitly requested R4 follow-up below changes only its pre-emission freshness gate and adds bridge regression tests. No repeat of P1d/prefs integration.

Workspace member, feature gates and lock changes are the reviewed P2 changes. `gui = ["gui-tauri"]`, `desktop = ["daemon", "tui", "gui"]`, default `daemon` remain intact; explicit `--renderer gpui` opts in. Necessary existing lock replacements remain exactly the reviewed three: proc-macro-crate 2.0.2→2.0.0, toml 0.8.2→0.8.23 and toml_datetime 0.6.3→0.6.11. 468 new name/version entries; no other existing entries removed; no opportunistic upgrades.

## Narrow actual-Closed adapter

`shutdown_owned().await` is a bounded GUI wait, not the cleanup/reap completion signal. The bridge now observes existing `GuiService::subscribe_closed()`; after the bounded wait, a timeout only updates the Closing diagnostic. It retains the service/owner while asynchronously waiting for actual Closed. Only an observed `true` sets the completion atomic and publishes `Phase::Closed` (the shared GPUI quit / AppKit YES gates). Watch failure remains Closing and never marks success. No core API or implementation changes, no guard cancellation, no main-thread blocking, and no change to the reviewed AppKit Later/one-reply protocol.

Two required current-API adaptations: handle `ServiceEvent::Resynchronized` by scheduling the existing preview refresh when idle, and explicitly call `select_station` before the initial station request. The first compile exposed the new event variant; `bridge.log` preserves that initial failure, superseded by passing `bridge-final.log`.

## Validation

Host: Darwin arm64 / macOS 26.6.2; rustc 1.99.1, Cargo 1.99.1. Work started 11:24 local; P2 validation complete 11:28 and the authorized R4 follow-up complete 11:33, before the 13-minute checkpoint.

All Cargo commands used `CARGO_TARGET_DIR=/tmp/weather-gpui-launcher-mwoto2yl/target`. No active cargo/rustc/weather process was present before cache reuse. Only that ended lane's target cache was reused; no edits to its source or git. Commands and outcomes are recorded in `results.txt`.

- Bridge/native tests: **5 passed**, including the new GUI-timeout-before-actual-Closed test and ordinary-success/lost-watch test. The timeout test keeps both `Phase::Closing` and completion=false until the actual watch becomes true. Existing native gate test checks deferred termination, duplicate requests, exactly one YES, and ordinary active-close quit.
- CLI selectors: **7 passed** (aliases, renderer defaults/errors, non-GUI forwarding).
- Core affected service tests only: **32 passed**, 43 filtered; includes actual cleanup, late SQLite drain, owned reap, cancelled probe/readiness and process-exit fences. Presentation/goldens/preferences were not rerun.
- GPUI-only check, daemon+GPUI build, daemon+TUI check, dual-renderer/all-features check: **passed**.
- Launcher/GPUI all-targets all-features clippy `-D warnings`, final formatting: **passed**.
- Headless dependency closure: 630 lines inspected, no GPUI/Tauri/wry/WebKit packages; retained only compact `headless-isolation.json`, not a duplicate tree.
- Protected core/common paths diff against the starting HEAD: empty. Legacy main.ts, Rust selection semantics, commands and DTOs unchanged; only the authorized bridge.ts R4 gate changed in the follow-up. User `.gitignore` additions `/PLAN.md`, blank separator and `.pi/` remain unstaged; ignored PLAN/.pi untouched. No stash/reset, push/tag/release, system permission change, logout, restart or shutdown.

## Root-built native evidence

Executable `/tmp/weather-gpui-launcher-mwoto2yl/target/debug/weather-app` was rebuilt **from the root checkout with the final adapter**, not reused as an old lane binary; checksum in `binary.sha256`.

Reused the reviewed `p2a/native-smoke.py` by copying it to `/tmp/weather-p2-root-native-smoke.py` and replacing only its `repo` and `binary` assignments with the root source path and the target path above. Ran it once normally and once with `--native-quit`. Each invocation generated its own HOME, config, GUI cache, DB, lock and loopback endpoints, scrubbed inherited WEATHER variables, and used a real NMC Beijing station (no fixtures). No private desktop screenshots or accessibility operations.

| Mode | GUI PID | Owned daemon PID | Result |
|---|---:|---:|---|
| SIGTERM | 32778 | 32784 | real window, Beijing 7.3°C, provider success, Closing→engine stopped→actual Closed→quit; exit 0; owned PID absent; probe `not_running` |
| AppKit `NSRunningApplication(pid).terminate()` | 32794 | 32802 | real window, Beijing 7.3°C; native Later→engine stopped→actual Closed→exactly one YES on main thread; exit 0; owned PID absent; probe `not_running` |

Raw application-only logs: `native-sigterm.log`, `native-later.log`. PID checks and signal ordering: `owned-reap-sigterm.json`, `owned-reap-native.json`. PID absence was checked with `os.kill(pid, 0)` using only each smoke's own engine.lock metadata. No pre-existing user daemon was probed/stopped.

## Limits / remaining gate

- Native creation/provider/termination are runtime-log evidence, not a visual-design or screenshot claim. Manual failed-loading presentation, window-button/Cmd-Q interaction, IME, and non-macOS remain NOT_RUN. AppKit log has a nonfatal IMKCFRunLoopWakeUpReliable message; no input/IME correctness claim.
- Three original cherry-picked historical p2a logs have trailing blank-line `git diff --check` notices; preserved rather than rewriting historical evidence. Rust/config integration files and new evidence have no whitespace errors.
- Required independent reviewer gate is owned by the parent session; this implementation report does not replace it. No product features or default renderer switch added.

## Authorized follow-up — R4 pre-emission intent freshness

The parent forwarded the remaining R4 finding after P2 was saved. Read only its R4 section. R1/R2/R3 remain CLOSED and presentation/preferences integration remains PASS; none were reopened or modified.

The existing synchronous `requestId = ++selectionRequestId` already captures UI intent before the first await. The `listen(...).then(stop => ...)` continuation now checks `requestId !== selectionRequestId` immediately before any `emit`. An obsolete or already-finished registration is unregistered and its old promise settled, without emitting a selection. Latest-selection acknowledgement tokens and payload shape are unchanged. `main.ts`'s post-ack weather token check and Rust's native-arrival policy are untouched. No new command or DTO.

`tests/bridge-selection.test.ts` imports the **actual bridge module** with controllable mocked listener promises (not a copied function or pure helper):

1. Start Beijing A then Shanghai B; resolve/ack B first; resolve A late. Only Shanghai emits; A settles and all listeners are removed. A cleanup ack is sent only if a regressed implementation erroneously emits, ensuring the baseline fails on the actual event assertion rather than an ack timeout.
2. Normal latest selection emits the exact existing event/payload, ignores a wrong acknowledgement token, and settles/removes its listener only on the matching token.
3. A matching native error acknowledgement still rejects and removes its listener.

Red/green verification temporarily evaluated the test against the exact pre-fix `58992b8:bridge.ts` with guaranteed restoration. Baseline exited 1 with actual emitted array `[Shanghai requestId=2, Beijing requestId=1]`; `r4-before-fix.log`. Restored patched source: `bun test tests/bridge-selection.test.ts tests/recovery.test.ts` **6 passed / 0 failed**, 29 assertions (`r4-selection.log`). `bun x tsc --noEmit` **exit 0** (`results.txt`; its output log is empty). No full frontend build or unrelated tests. The first optional error-ack test harness tried to await a Bun rejects expectation before delivering the acknowledgement; fixed the harness to collect the rejection asynchronously, and retained that initial failure in `r4-selection-initial.log`.

**Next reviewer scope: only verify R4's pre-emission freshness gate/test and P2's actual-Closed bridge/native completion gate. Do not re-review already CLOSED R1–R3 or approved presentation/preferences.** Manual WebView interaction is NOT_RUN; deterministic bridge regression evidence is not represented as a native IPC test.
