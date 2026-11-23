# P2a production launcher / real-site preview

Base: `b8511b9da9a12eff2648312dca4492d22b08c73c`.
Isolated checkout: `/tmp/weather-gpui-launcher-mwoto2yl`, branch `feat/gpui`.
Only this checkout and its own `target/` were written. No source-repository,
other-lane, `.pi`, PLAN, user ignore/config, provider/RPC/DB/TUI-business edits.

## Scope and ownership

- `gui` remains a compatibility alias for `gui-tauri`; default/desktop/release
  packaging are unchanged. `gui-gpui` selects the new optional production crate.
  Both renderers compile together; the selector starts exactly one event loop.
- Only GUI consumes `--renderer tauri|gpui`; alias precedence, terminal default,
  daemon/TUI forwarded argument lists remain unchanged. GUI-only runtime gate works.
- Production `weather-gpui` reuses Kit 0.10.0 init/assets/native window idioms.
  Its only business boundary is `runtime_bridge`: one launcher-owned Tokio runtime,
  one actor, one GuiService, one typed subscription, at most one joined request.
  Initialization/config/cache IO, bootstrap/weather and cleanup run on Tokio.
- UI owns display state and task handles. GPUI receives coalesced typed watch
  snapshots through a weak Entity; entity drop requests cleanup and cannot apply
  a late result. Separate bounded retry commands are never buried in event floods.
  First enabled real configured station is shown, not demo weather. Source labels
  distinguish GUI display cache, engine query and stale data; missing data is not 0°C.
- Retry/bootstrap is serialized, not reconnect/session replacement. There is no
  station switching yet, so there are no overlapping station generations. Core
  session-safety changes can land behind this narrow actor without UI API changes.
- Button/menu/Cmd-Q/window close and SIGTERM request Closing. Actor aborts+joins
  its request, stops subscription, awaits the base `shutdown_owned`, publishes
  Closed; only then GPUI quits. No cleanup in the 200ms quit hook and no assumption
  that AppKit run returns. macOS `applicationShouldTerminate:` gate also handles
  Dock/NSRunningApplication native termination before GPUI's non-cancellable hook;
  it adds a previously absent delegate method, never swizzles/replaces one.
  R1 correction: pending native termination now returns NSTerminateLater; after
  cleanup GPUI main-thread completion replies YES exactly once to that original
  transaction instead of starting a second quit. No pending native request uses
  ordinary quit; repeat requests/completion notifications are idempotent.
  See `native-termination-r1.md`; older native logs predate this protocol fix.

## Validation

See `commands.md`, short logs and `lock-delta.md`. First offline build attempt
found uncached h2 0.4.20; normal Cargo fetching then succeeded with the locked
versions. No unrelated tools installed. Full P1 matrix/performance/VoiceOver were
not rerun. No screenshots/private desktop captures or permission inspection.

Native smoke is opt-in: `python3 docs/migration/evidence/p2a/native-smoke.py`
(or `--native-quit` for NSRunningApplication termination of that exact test PID).
It uses an independent temporary HOME/config/GUI DB/engine DB/lock and ephemeral
loopback endpoints; its daemon is launched by this new binary. Public NMC provider
is used; no fixture or seeded weather. Logs record a real enabled Beijing station,
7.1°C, stale=false, upstream refresh outcome=success, exit=0, then own daemon probe
`not_running`. The native termination test also passed through Closing/Closed,
including the AppKit termination gate, not just the SIGTERM path.

## Deliberate remaining limits

This is P2a, not the whole P2/P7 migration. No business pages/charts/images/prefs,
station switching, fixture feature, VoiceOver, packaging or default switch.
No force-kill/optimistic cleanup timeout is introduced: base core cleanup is
awaited even if slow. A bounded cleanup budget depends on the separately owned
core safety lane, not a renderer timeout that falsely reports cleanup complete.
macOS native window creation/real query/termination were exercised; visual pixel
review, mouse close/Cmd-Q interaction and non-macOS native behavior remain unverified.

Integration touches root Cargo.toml/Cargo.lock, launcher Cargo.toml/build.rs/
src/main.rs/src/lib.rs, and adds weather-renderer/gpui. Compose any other lane's
new production GPUI lib/manifest rather than replacing it. No core-service internal
changes or other lane integration occurred here. Lock has an exact inventory;
regenerate against the integrated workspace if another lane changed dependencies.
