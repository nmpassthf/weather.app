# P1/P2 explicit transport rediscovery evidence

Baseline: `feat/gpui`, `45d876c6bcecba17a494181843f80c3afef40175`. Local run 2026-11-23.
All Cargo commands use the existing repository `target/`, `--offline --locked`.
No native GUI, AX, screen capture, external provider, user daemon/config/endpoint, dependency or common implementation changes.

## Requirement anchors (unmodified PLAN.md)
- 252: `操作确认、命令接受与真正重连成功分开` (restart acceptance is not reconnect success).
- 264: `使用 session_epoch + request_id + station_uuid 防止重连、切站、搜索改词后的旧结果覆盖新状态。不能只依靠任务取消保证正确性。`
- 267: `连接与配置更新继续串行`.
- 268: `Running → Closing → Closed；拒绝新请求、停止订阅、清理 owned session，再退出窗口事件循环`.
- 395: `添加 mock engine/类型化结果夹具，覆盖乱序、lag、连接重建、配置写失败、资源异常。`
- 396: `测试 Owned/共享/Direct 会话关闭；保留显式 stop 与正常退出的区别。`
- 409: `实现请求 generation、事件 epoch、重复关闭幂等和有界清理。`
- 415: `连接/切站/关闭压力用例无 panic、无过期结果覆盖、无孤儿 owned daemon。`

## Implemented boundary
Explicit `GuiService::reconnect` rediscovers Direct or daemon readiness using existing rules; serializes with config reconciliation; fences old results before discovery; joins old subscription/socket tasks before committing the new transport. A detached owner retains cleanup through caller cancellation. Ownership transfers only on matching prior pid + token; otherwise the old owned child is cleaned using its original token and the discovered endpoint stays Adopted. Closing cancels discovery and rejects new reconnects.
GPUI existing Retry invokes this path only for failed connection state; healthy refresh and business RPC error semantics remain unchanged. No automatic/timer retries and no command replay. Existing Restart acceptance remains separate from reconnection.

## Commands and results
- `cargo test --offline --locked -p weather-gui-core --lib reconnect -- --nocapture`: 3 passed (one no-op fixture entry; driver runs three isolated real RPC/process scenarios: Adopted, same Owned identity, unrelated identity). Also verifies successful mutation reconciliation before reconnect/Closing.
- `cargo test --offline --locked -p weather-gui-core --lib normal_close_never_stops_direct_or_adopted_engines -- --nocapture`: 1 passed.
- `cargo test --offline --locked -p weather-gpui --lib runtime_bridge::tests -- --nocapture`: 4 passed, no window launched.
- `cargo check --offline --locked -p weather-gpui --lib`: passed.
- `cargo clippy --offline --locked -p weather-gui-core -p weather-gpui --all-targets -- -D warnings`: passed.
- `cargo fmt --all -- --check`: passed (empty log).

Production RPC driver holds discovery at A→B, releases an actual A weather reply after epoch invalidation and asserts stale rejection/no cache pollution, then verifies B bootstrap/weather and PUB. Old event task is joined and one new task remains. It then blocks another real probe, enters Closing, asserts no reopen and waits for probe reap; Owned modes assert actual foreground process exit. An unrelated owner token cannot inherit the guard or receive a shutdown.
All child endpoints and configuration/cache paths live under TempDir. Child environment removes endpoint/HMAC/config overrides; daemon executable is a controlled temp script, not a user service. Tokio kill_on_drop probe reap is awaited with a bounded poll rather than raced.

## Remaining boundaries
This closes only the explicit production transport recovery seam, not native interaction acceptance or the whole P2 gate. No automatic disconnect detection/retry policy added; no provider/P3–P6 matrix repeated. Direct normal-close safety uses the existing focused test; endpoint A→B process tests exercise daemon discovery (Adopted and Owned). Review gate remains the independent reviewer’s decision.
