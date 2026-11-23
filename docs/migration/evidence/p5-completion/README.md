# P5 completion implementation evidence

Base: `feat/gpui` at `d5caaeec48a1dedaad05bd6a3aee4f6d57624997`.
Initial worktree: only user `.gitignore` modification; index empty. Sole writer;
PLAN.md and .pi remain ignored. No dependency upgrades, network fixture fetch,
new tools, permission changes, push, screenshot or lock-screen investigation.

## Scoped code / deterministic coverage

- Synthetic 2×2 APNG fixture and offline RIFF/ANMF WebP constructor: opaque red
  then green, 20/80 ms. Both go through production `image_model::decode`, asserting
  **every BGRA pixel in both frames**, both delays, frame count and retained bytes.
  Provenance: `weather-renderer/gpui/tests/fixtures/README.md`.
- Existing isolated-child actor test uses real `drive`, GuiService, ZMQ RPC and
  production blocking decoder. Notify gates hold radar-A download until station C
  and radar-C are displayed; a subsequent RPC barrier verifies A cannot replace C.
  Separate late-download and held-decoder viewer-close sequences publish no image.
- Animated cache reopen retains the same Arc while increasing production image
  generation; that generation now keys the actual Img element, discarding old
  per-element animation state. No separate app animation timer introduced.
- App close with held production decode reaches Closing with no image, cannot set
  actualClosed before releasing/joining decode, and finishes Closed without image.
  Bounded command queue, LRU/decode budgets and core shutdown ownership preserved.
- Viewer capture-phase Tab/Shift-Tab cycles explicit toolbar handles (including
  retry only when present); Escape uses existing close/trigger-focus restoration.
  ScrollEvent uses measured viewport and cursor-relative zoom-pan math. Existing
  drag end/out/cancel, clamp, resize and fitted-image positioning logic preserved.
- macOS NSWorkspace accessibilityDisplayShouldReduceMotion is sampled at startup
  and by an owned 1-second GPUI task, setting App::set_reduce_motion. No new user
  setting. Locked gpui-pre 0.3.12 Img implementation already gates frame advancement
  and request_animation_frame on !reduce_motion and is_window_active, clearing its
  frame clock while inactive. Production generation identity prevents reopen reuse.

## Final commands / exit codes

All run offline, package-scoped; no P0–P4 matrix rerun.

| Command | Exit | Result |
| --- | --- | --- |
| `cargo test --offline -p weather-gpui image_ -- --nocapture` | 0 | 7 passed |
| `cargo test --offline -p weather-gpui actor_hidden_and_close_during_commit_sequences -- --nocapture` | 0 | 1 parent / isolated real-RPC child passed |
| `cargo check --offline -p weather-gpui` | 0 | passed |
| `cargo clippy --offline -p weather-gpui --all-targets -- -D warnings` | 0 | passed |
| `cargo fmt -p weather-gpui -- --check` | 0 | passed |
| `git diff --check` | 0 | passed |

Development retries initially returned 101 for test macro glob ambiguity, async
update result shape, lock binding and is_multiple_of lint; corrected before the
final commands above. Initial parent-directory find timed out at 20s; replaced
with scoped reads. No source or external dependencies changed by those retries.

## Explicitly unverified / not a phase-gate claim

- Native Tab/Shift-Tab/Escape/focus return, pointer wheel/drag/resize, system toggle
  and inactive-window animation pause require native event acceptance. State/math
  tests plus actual handler/source wiring are **not** native-event PASS evidence.
- VoiceOver DEFERRED. Existing macOS lock-screen acceptance remains OPEN; not rerun.
- Non-macOS system reduce-motion preference integration remains unverified; this
  patch only wires the current macOS acceptance environment.
- Decode/cache thresholds are engineering budgets, **not measured calibration**.
- No P5 stage-gate closure or native accessibility completion claimed. Independent
  reviewer gate remains required after this implementation commit.
