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

Validation: 28 GPUI library tests pass (13 new chart model tests, 15 existing).
Minimal daemon + gui-gpui build, strict GPUI all-target clippy, strict minimal root
clippy, fmt check and git diff whitespace check all pass; logs are adjacent.
Final follow-up fixes actual-coordinate tick placement, constant/singleton scales,
vertical page pan forwarding, independent history after weather failure and flushes
async GPUI update effects inside App::update.

Pure model tests are NOT native UI interaction tests. VoiceOver deferred by user.
No 239 TS golden suite rerun is claimed; unchanged audited core functions are reused.

## Native evidence and concrete remaining gate

Isolated config/cache/DB/lock and two unique local endpoints; live Beijing weather
observed=true and history RPC returns 7 real history/forecast records, page_size=7,
has_more=false. native.log records NATIVE_EXIT=0 and actual core cleanup, and the
exact run's owned daemon exits. No user daemon or user config touched. Screenshot
contains only this app window (window.log pins PID/window number).

**FOLLOW_UP / P4 gate NOT PASSED:** captured macOS surface still shows initial
Loading rather than the Ready state/curves, despite successful real RPC responses.
Diagnostic builds confirmed UI reducer received Ready with 7 points but a subsequent
root render was not observed. The P3 evidence screenshot also has an initial-loading
surface; this is not proof that this issue predates P4. Do not claim a real chart
screenshot or successful native chart interaction. Need distinguish frame delivery
from captured-surface behavior in an interactive session, then fix/retest as needed.

AXIsProcessTrusted=false and CGPreflightPostEventAccess=false; no permission prompt
or system setting changed. Pointer/keyboard/resize/touch/pinch native matrix is
NOT_RUN, VoiceOver DEFERRED by user. Live multi-page prepend is NOT_RUN because the
isolated DB has only today's snapshot; multiple pages/races/retries are model tests,
not a native UI or live DB acceptance claim. No performance/FPS claim.


### P3 targeted repair clarification — 2026-11-23

The later isolated R1 investigation found the current macOS session locked
(`CGSSessionScreenIsLocked=true`) and GPUI visibility Hidden while the same entity
accepted real Ready weather. This is an observed frame-delivery blocker, not an
unlocked-window verification or retrospective explanation of every historical run.
All historical P3/P4 Loading images remain failure evidence; no Ready chart, native
interaction or P3/P4 stage gate is passed. The opt-in trace does not change scheduler,
visibility, native permissions or chart implementation. VoiceOver remains DEFERRED.
