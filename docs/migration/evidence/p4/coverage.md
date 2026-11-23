# P4 implementation checkpoint

Production charts added to the existing GPUI page; existing cards, settings, theme,
station management and native actualClosed quit gate retained. No provider, protocol,
engine/database or TUI code changed. Runtime bridge owns and joins history jobs.

- Recent observations: audited core filtering/sorting/18-point window, S-G/Hermite
  interpolation and tick helpers reused. Separate original observations and curve
  samples; missing/nonfinite observations excluded, not replaced with zero.
- Daily: real history RPC only, initial 7 / older 31, ordered field-wise legacy
  merge with sticky forecast, two lines, real markers, fixed 36px Y-axis,
  forecast shading/boundary, empty/loading/error/retry/end states.
- Request identity: station + generation + request id + exclusive cursor; one
  history job, cancellation/join on station/config/close, stale result guard.
  Empty, malformed/repeated/backwards/no-progress cursors stop pagination.
- Viewport: date + fraction survives prepend, resize and zoom; real-point keyboard
  Home/End/arrows/Enter/space; selection scrolls into view. Pointer hit testing in
  logical pixels; trackpad horizontal scroll, pinch and explicit zoom controls.
- Touch: GPUI direct-touch stream claimed locally; owned 420ms timer, 10px
  movement cancellation, pan before hold, original-value selection during hold,
  cancellation/close/station change drops the timer. Native touch testing pending.
- Drawing: raw history retained with Arc; extent cached outside render, bounded
  visible slice drawn (max 60 intervals + edge points); no render/paint I/O.

Validation checkpoint: 28 GPUI library tests pass (13 new chart model tests,
15 existing). Minimal daemon + gui-gpui build passes. Strict GPUI clippy passes
before request logging; final rerun and native evidence follow in this directory.

Pure model tests are NOT native UI interaction tests. VoiceOver deferred by user.
No 239 TS golden suite rerun is claimed; unchanged audited core functions are reused.
