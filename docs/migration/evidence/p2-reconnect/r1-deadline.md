# R1: Independent connection budget after actual Owned drain

Review: `p2-reconnect/review.md`, R1; baseline `3badf03bd476063f793d2542feea18b0d2da2725` on `feat/gpui`.
PLAN.md:264,267–269,395–396,409,415 require generation isolation, serialized connection/config coordination, Closing cancellation and actual ownership cleanup.

`GuiService::reconnect` now gives discovery and B socket setup separate deadlines of the existing configured duration. B's deadline begins only after `close_session` has actually drained the prior session. No timeout values, guard transfer conditions, retry behavior, or Closing checks changed. Old cleanup is neither cancelled nor skipped.

The existing process-isolated production GuiService fixture adds `expired-drain`: the prior Owned A accepts its original-token shutdown but never replies; its controlled foreground exits, while the RPC cleanup must still consume the full 750ms budget. Discovery reports healthy B with a different token. The test asserts handover exceeds that budget, A is actually reaped, B bootstrap/weather/PUB succeed, B remains Adopted and receives no shutdown, and Closing cancels another blocked probe without reopening the session. Existing adopted/owned/unrelated scenarios run in the same focused driver.

Validation (existing repository `target/`, offline locked cache):
- Before fix, the new scenario fails with `引擎连接等待超时` after old Owned cleanup. Other three driver scenarios pass.
- After fix, `cargo test --offline --locked -p weather-gui-core --lib production_reconnect_rediscovery_and_close_are_process_isolated -- --nocapture`: 1 top-level driver passed, all four child scenarios passed.
- `cargo clippy --offline --locked -p weather-gui-core --lib --tests -- -D warnings`: passed.
- `cargo fmt --all -- --check`, working-tree diff whitespace check: passed.
- Full short before/after/clippy output: `r1-deadline.log`.

No native UI, GUI matrix, workspace-wide tests, common/protocol/dependency changes, or user daemon/config/endpoint access. No extra sleep added: the real pending RPC and production bounded cleanup supply the regression delay. Original review's other evidence limitations and native/P2 OPEN status remain unchanged; original log EOF nits were outside R1 and left untouched.
