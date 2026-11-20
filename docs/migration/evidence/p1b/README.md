# P1b 首个最小提交：GUI 配置与缓存抽取

基线：`feat/gpui` / `5c138814d2be4c405bf861c01e574c41b19c2e12`。本机 macOS ARM64。本目录只证明 P1 的配置/展示缓存部分完成，不能作为完整 P1 阶段门通过的证据。

## 改动边界

- 新增 `weather-renderer/gui-core`，包名 `weather-gui-core`；配置和缓存实现及原有 5+6 项测试移入 `config.rs` / `cache.rs`。
- 对外仅重导出 `GuiConfigPayload`、`GuiConfigStore`、`GuiWeatherCache` 和两个路径解析函数；必要 `pub(crate)` 改为 `pub`，内部字段仍私有。
- Tauri `lib.rs` 仅删除本地模块声明并替换 import。14 个命令、事件名、参数、错误、连接、资源及退出实现不变。
- launcher 的 chrono/rusqlite 直接依赖移除，由 core 实际使用；tempfile 保留为 launcher 测试依赖。serde_json 的旧 GUI feature 保持。所有依赖仍使用原 workspace 约束，根锁只新增本地 core package 并更新 launcher 依赖边。
- daemon feature 判断仍在 launcher，不搬进 core，因此没有跨 crate feature 上下文变化，也不添加闲置 daemon feature。
- `check-source-lock.py` 验证两个生产实现仅有可见性及 rustfmt 变化，SQLite DDL、protobuf payload、路径、环境变量、配置格式、错误及原子写流程原样保留；其余锁文件 package 块字节不变。

## 验证

命令和退出码见 `checks.json`，全部成功命令均为退出码 0。日志仅裁去末尾空白行以通过 Git whitespace 检查。

| 命令 | 日志 | 结果 |
| --- | --- | --- |
| `cargo test --locked -p weather-gui-core` | `core-tests.log` | 15 passed，原 11 项 + 新增 4 项 |
| `python3 docs/migration/evidence/p1b/check-legacy-compatibility.py` | `legacy-compatibility.log` | 固定基线真实旧源码与 core 共用临时文件，2 项交替读写通过 |
| `cargo test --locked -p weather-app --no-default-features --features gui` | `tauri-tests.log` | lib 6 + main 4 passed |
| `cargo check --locked -p weather-app --no-default-features --features daemon,gui` | `tauri-daemon-check.log` | passed |
| `cargo check --locked -p weather-app --no-default-features --features daemon,tui` | `daemon-tui-check.log` | passed |
| `cargo tree --locked -p weather-gui-core` | `core-tree.log` | 无 Tauri/GPUI/Wry |
| `cargo tree --locked -p weather-app --no-default-features --features daemon,tui` | `daemon-tui-tree.log` | 无 core 或图形依赖 |
| `cargo fmt --all -- --check` | `format.log` | passed，空日志 |
| `cargo clippy --locked -p weather-gui-core --all-targets -- -D warnings` | `core-clippy.log` | passed |
| `cd weather-renderer/gui && bun test` | `frontend-tests.log` | 19 passed |
| `python3 docs/migration/evidence/p1b/check-source-lock.py` | `source-lock-audit.log` | 源码、锁、隔离和 PLAN hash 核对通过 |
| `git diff --check` | `checks.json` | passed |

新增测试覆盖损坏 TOML/未知字段不覆写、持久化失败不提交内存 debug 值、alert 临时资源剥离且不污染调用方快照、未知 SQLite schema 不改版本和原数据。已有测试继续覆盖过日清理、allowlist、损坏 protobuf 行隔离和 stale 不入库。

交替兼容脚本直接从固定提交 `git show` 提取旧源码到临时目录，创建临时 integration test，执行后在 finally 中删除，不保留第二份生产实现。配置验证 old→new→old→new、序列化 payload 一致；缓存验证 old 写/new 读/new 写/old 读/old 写/new 读，schema 始终为 1。此脚本重跑需保留基线 Git 对象。所有测试仅用临时数据，没有读取用户实际配置/缓存。

初次 core 测试退出 101：新增测试误用 `WeatherAlert.title`，已改为真实 schema 的 `alert`，保留 `core-tests-initial.log`。证据脚本初次尝试因 Python 无 tomllib、格式归一化比较过严退出 1，改为原锁文件块比较及 rustfmt 归一化后通过；一次 frontend 日志重定向相对路径错误退出 1，修正为 `../../docs/...` 后通过。均为验证工具/新增测试修正，未改生产语义。

## 明确保留的未验项及后续操作

本次没有启动交互 GUI、操作实际用户文件、测试 Owned/Adopted/Direct 完整关闭、重复 P0 或执行全 workspace 矩阵。VoiceOver 按用户要求延期；其他平台/最低系统仍未验。

后续继续资源 assembler/拥有所有权的 bytes+MIME 结果、事件解码、完整 GuiService 和全部操作迁移、epoch/request/station 失效保护、lag 重同步、共享关闭完成、关闭后拒绝请求、所有权/退出测试、presentation 纯函数及独立 UI 偏好/主题导出。保留 P1a 依赖归属，不扩展 Provider/RPC/Protobuf/引擎 DB/TUI 业务，不宣称本轮完成整个服务或 P1。

保护项：用户 `.gitignore` 三行原改动不暂存；PLAN.md hash 保持 `33b432a82fa1b6377d90653f40c3de29b7e061aa3db7e57c2cbefdc54859b171`；PLAN.md 与 `.pi` 不提交。
