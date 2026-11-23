# gui-fixtures 隔离入口（代码证据，非原生验收）

## 基线与范围

- 已接受 base：`ff2b874251479a0f6e7d84424d607c7ea2cff61f`，分支 `feat/gpui`。用户授权忽略此前历史变化；review 应按此 base→本轮提交，不要求旧 `816d3dc` 祖先关系。
- 初次检查发现 `ba429841`，只读核实期间外部 rebase 至上述 base；报告并获准后才写入。此后 HEAD 稳定。用户 `.gitignore` 三行已在 base 中提交，原样保留；未改 PLAN.md、.pi、打包默认项。
- 窄例外授权：复用 workspace 已锁定的 `serde_json` 作为 GPUI 的可选依赖，仅 `gui-fixtures` 启用。Cargo.lock 仅 `weather-gpui.dependencies` 增加 `serde_json` 一行；无版本、source、checksum 或其他锁变更。
- PLAN 原文锚点：199（非生产 feature）、375–376（11 种本地合成 P0 场景）、410（独立 feature 入口且不访问生产引擎/DB）、206–209（renderer 选择/default 不变）。未改 PLAN 勾选项。

## 使用与生产边界

验证构建：`cargo build --offline --locked -p weather-app --no-default-features --features gui-fixtures`。
显式入口：`weather.app gui --renderer gpui --fixture normal`（也接受 `--fixture=normal`）。本轮没有运行 GUI。
场景名：`normal`、`empty-stations`、`short-history`、`all-missing`、`negative-temperature`、`refresh-failure`、`slow-search`、`duplicate-results`、`inherited-alert`、`corrupt-radar`、`engine-disconnected`。

launcher 在 renderer/runtime 初始化前拒绝无 feature 的 fixture 参数、重复参数、缺值及未知场景；Tauri 不接受 fixture 模式。没有环境变量入口。feature 只编译验证能力，不自动激活：省略参数仍为 Production。普通/default 构建不含 fixture 模块或 P0 corpus。

`run_gui → run_with_mode → Preview::new → Bridge::start → start_with_backend` 将模式显式传递。Bridge 在调用 `open_service` 之前分流到独立内存 runner，后者不构造 GuiService、不解析生产配置/cache/preferences 路径、不发现或启动 daemon、不打开 DB、不下载图片。所有命令只影响内存；正常路径仍调用原 `open_service`/`drive`。保留 default daemon、gui→Tauri、双 renderer 优先 Tauri、原生产 header/log。

复用 `gpui-p0/fixtures/scenarios.json`，不复制语料。标题、页头、connection/source 显示 FIXTURE/合成/非真实天气；退出走原 close/completion 通道。缺测保持 None，负温保持原值，短历史不再翻页，刷新失败保留 stale 快照，预警继承标记不变，雷达损坏使用语料 hex 经现有解码器拒绝；搜索防抖/只保留最新查询、按 identity 去重。

## 定向命令与结果

所有 cargo 命令使用 `--offline --locked`；完整精简日志位于本目录 `validation.txt`。

| 命令（cargo 后） | 实际结果 |
|---|---|
| `test --offline --locked -p weather-app --no-default-features --bin weather-app` | PASS，8 tests |
| `test --offline --locked -p weather-app --bin weather-app` | PASS，8 tests（default daemon，仅测试，无 daemon 启动） |
| `test --offline --locked -p weather-app --no-default-features --features gui-gpui --bin weather-app` | PASS，8 tests，普通 GPUI 拒绝 fixture |
| `test --offline --locked -p weather-app --no-default-features --features gui-fixtures --bin weather-app` | PASS，9 tests，显式选择及错误在 GUI 启动前校验 |
| `test --offline --locked -p weather-gpui --features gui-fixtures fixture_entry_tests` | PASS，2 tests；覆盖 11 场景和关闭、production 分支 |
| `clippy --offline --locked -p weather-app -p weather-gpui --no-default-features --features gui-fixtures --all-targets -- -D warnings` | PASS |
| `fmt --all -- --check` | PASS |
| `git diff --check` | PASS |

`fixture_entry_rejects_before_renderer_startup` 实际调用 dispatch/execute/run_gui，不是无调用方 parser。Bridge 测试注入会 panic 的 production opener，11 个场景均不触及它；同一入口 Production 测试确认仍调用 opener。此 seam 是实际 Preview 使用的入口，不是另建测试 runner。第一次 feature launcher 测试出现 unreachable-pattern 警告，已加 cfg 修正并重跑无警告。

## 边界 / NOT_RUN

- GUI、原生窗口、锁屏/权限检查、截图、真实 daemon/用户数据读写、完整 workspace 大矩阵：NOT_RUN；原生验收门继续 OPEN。
- 此入口是场景快照/内存交互验证，不是生产引擎替身。站点切换明确提示仅展示当前场景；正常图片不下载；保存、主题、debug、重试只在内存中。
- slow-search 覆盖最新查询及防抖，但不据此宣称原生 IME 组合输入通过；engine-disconnected 展示断开/重试，不据此宣称真实 RPC epoch 重连通过。原有生产事件/generation 实现未改。
- 代码测试不能代替实际视图呈现、原生关闭、视觉/输入/辅助功能验收。后续 reviewer 必须独立复核 base→提交差异。
