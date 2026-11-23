# GPUI diagnostics — narrow implementation evidence

Base: `feat/gpui@7aae050b8d9f2d98ddf45392b5de39c0b04de450` (initial worktree/index clean).
End: the local commit containing this record; exact resolved SHA is recorded in
this run's external implementation report. No push/merge/tag/dependency changes.

## Contract and production seams

PLAN.md:249 (§5.1 native diagnostics: version/errors/tasks/copy), :310 (F12
redaction), :313 (F15), :421 (P3); §5.2 existing runtime ownership/Closing gate.

- `settings_view` shows compiled `CARGO_PKG_VERSION` (GPUI inherits workspace
  package version; current launcher package also 0.1.4), retains engine/protocol
  versions, shows lifecycle and last observed task outcomes, adds explicit copy.
- Existing `Bridge::start` → `drive` job slots → `Tasks::sync_active` and
  `record_result` → `DisplayState` → settings. Includes preferences, bootstrap/
  weather/reconnect, image, history, search, mutation, diagnostics, summaries and
  owned cleanup. Nested image/history and partial-summary errors are failures.
- Existing close path only gains observations: cancellable reads → Cancelling/
  Cancelled; mutation still awaited; cleanup Running until actual closed watch
  permits Completed/Closed. No ownership, reconnect, cancellation coordination,
  polling, timers, telemetry or service initialization added.
- Button → pure `copy_payload` → whole-payload existing `redacted_config` →
  GPUI clipboard. Allowlist exports version, lifecycle, known connection states,
  typed task outcomes and error-presence flags only. No raw error/log/config,
  station/query, arbitrary mode, endpoint or paths collected. Untrusted engine
  versions accept only bounded numeric dotted identifiers; other text redacted.
  Existing config-copy remains; scrubber additionally protects credential keys
  and path/URL-like strings. No raw DisplayState/EngineStatus debug serialization.
- Fixture state carries explicit provenance; export marks synthetic/no production
  connection, suppresses engine readiness/status receipt/versions and task table.
  Diagnostic fixture test supplies a panic production factory and never reaches it.

## Actual validation (offline, no GUI/daemon/network/clipboard invocation)

All final commands exit 0:

- `cargo test --offline --locked -p weather-gpui diagnostic -- --nocapture`: 4 passed.
- `cargo test --offline --locked -p weather-gpui --features gui-fixtures diagnostic -- --nocapture`: 5 passed (40 filtered).
- `cargo check --offline --locked -p weather-gpui`: passed.
- `cargo check --offline --locked -p weather-gpui --features gui-fixtures`: passed.
- `cargo clippy --offline --locked -p weather-gpui --all-targets --features gui-fixtures -- -D warnings`: passed.
- `cargo fmt --all -- --check`: passed.
- `git diff --check`: passed.

New tests: diagnostic payload hostile strings/paths/versions + fixture provenance;
config credential/path regression; real Tokio handles through production result/
cancellation helpers and actual-close watch gate (success, nested failure,
Closing/Closed); fixture entry export with production factory prohibited.
These are deterministic state-transition tests, not a full production RPC actor
integration or native clipboard test. Existing relevant bounded-log/redaction
regression also passes. Tests inspect pure clipboard payload, not OS clipboard.

Execution correction: first edit script used unavailable `python` (127), then
ran successfully with `python3`. The initial check preceding integration was not
counted as final evidence; both package checks were rerun after integration.
An initial inspection used a nonexistent `src/views/settings_view.rs` path (1),
corrected to actual `src/settings_view.rs`. No Rust validation failures occurred.

## OPEN

Reviewer gate required. Native GUI/IME/focus/clipboard E2E and full P3/F12/F15/
phase gates remain OPEN/NOT_RUN. No prior fixture/theme/core/chart/image matrix
rerun; no live engine/provider/DB, permissions, screenshot or service checks.
Diagnostic export deliberately omits raw error details and nonnumeric version
suffixes. Task states describe local bridge ownership, not remote work completion.
