# GPUI 迁移基线（P0）

> 以下保留 P0 历史修订及当时的命令/判断。当前分支已按用户授权切换 GPUI；
> 当前入口、构建证据和剩余验收门见 [packaging](gpui-packaging.md) 与 [recovery](gpui-release.md)。

## 恢复检查点更新（2026-11-20，P1a 前）

用户最新指示“不要纠结于 VoiceOver。继续实现”。VoiceOver 明确为 **DEFERRED（用户指示）**，不是 PASS，也不阻塞已授权的 P1a 依赖下沉；完整 gui-core/P2 本轮未实施。下文旧轮次的“禁止进入 P1”及权限 false 描述是历史状态，以本节为准；其余未经验证的门槛没有被改写为通过。

恢复保留既有编译、Metal/模拟输入、双栈链接、headless 隔离与 11 类合成夹具的 PASS。当前执行进程只读实测截图权限 true、AX false，未修改权限。复用现有二进制短运行，按进程窗口 ID 截取合成数据窗口：`evidence/p0/recovery-native-window-synthetic.png`（2360×1586，含标题栏），可见中文、输入框、两条温度线、PNG 图标及 Tokio 回复；退出码 0，清理 begin/end 俱在。SVG 雷达在此系统窗口截图中未见，不能凭此新增 PASS，原离屏样本证据仍保留。日志与 hash 见 `evidence/p0/recovery-native-window.result.json` / `.log`。

真实中文 IME/候选框、原生 Tab/焦点、触控板/鼠标交互仍 **NOT_RUN**；未自动操作或假造人工结果。完整性能对照、生产退出预算仍缺。当前 binary SHA256 `9ab4f7517e22603076130d4341971a639355d440d3e287e94304b43beda16887` 不用于旧 warm 采样归属（准确 hash 见 result）；旧 summary 的采样 hash 为 `60d5bfaab8acde144c40e28a9f33c8181eeccc0a926a80bca41041c303e5eccc`，不可混称。Kit notice/MSRV 与其他平台未验项保持原记录。P0 仅可行性 checkpoint，未宣称全通过；继续实施来自用户最新授权。


日期：2026-11-20。权威 `PLAN.md` 全文已读（686行）；本轮仅P0，整体阶段门 **BLOCKED**。这是当前证据记录，不是已完成迁移或性能收益声明。

## 代码、分支与用户改动

- 初始分支 `master`，HEAD `3e9ba8cda3f75b67742f592d5698e4f9efabf8dc`，应用manifest版本0.1.4。初始工作副本只有 `.gitignore` 用户修改：新增忽略 `/PLAN.md` 与 `.pi/`；根 `PLAN.md` 是未跟踪且被忽略文件。两者原样保留，没有添加进索引。
- 确认 `feat/gpui` 不存在后创建同名新分支；HEAD不变。没有commit、stage、push、merge、tag、release、安装器操作或真实配置/缓存写入。
- 初始状态、用户diff、计划hash与工具链原始输出：`evidence/p0/initial-state.json`。结束状态、用户文件hash保持与根文件未改证明：`evidence/p0/final-state.json`。
- 读取了根 `AGENT.md`（仓库没有 `AGENTS.md`）；按原分层保持Provider/协议/引擎DB/TUI及launcher不变。仅新增独立实验crate、夹具、验证工具与本目录正式文档/证据；未创建P1 gui-core、P2生产renderer或提前改feature。

## 实际环境与安装基线

| 项目 | 本机事实 |
|---|---|
| 系统 | macOS26.6.2，build25G83，ARM64 |
| CPU/GPU | Apple M1 Pro，GPU14核，Metal4 |
| 主显示器 | 内置3024×1964物理，1512×982逻辑，2x Retina |
| 外接显示器 | DELL U2422HX，1920×1080逻辑/物理，1x，60Hz |
| Rust | rustc1.99.1 (58cf8f9c3 2026-10-13)，LLVM23.1.1，stable-aarch64-apple-darwin |
| Cargo | 1.99.1 (5f94df478 2026-08-27) |
| SDK | `/Library/Developer/CommandLineTools`，SDK26.5；未装完整Xcode，metal/metallib CLI均缺 |
| JS工具 | Bun1.3.14；既有Vite解析7.3.6；新实验不需要前端构建 |
| Rust targets | aarch64-apple-darwin、x86_64-pc-windows-gnu、x86_64-unknown-linux-musl已装；不代表后两者实际构建/运行 |
| 现有安装 | `/Applications/Weather.app` plist版本 **0.1.3**，bundle ID `dev.weather.desktop`、可执行文件 `weather.app`、LSMinimumSystemVersion10.13；未启动/修改它 |
| 仓库声明 | manifest0.1.4；macOS CI deployment target11.0（不能把旧安装0.1.3当作已装0.1.4） |
| 原生权限 | AXIsProcessTrusted=false、CGPreflightScreenCaptureAccess=false；只读探针不弹权限请求、不改权限。实际输入法/VoiceOver/设备由用户直接操作验收 |

`initial-state.json` 与 `permissions.log/result.json` 是环境证据。两个显示器的比例均已读取，当前离屏捕获使用2x；没有声称在外接屏完成实际交互测试。

## 现有工程和功能入口

根Cargo workspace覆盖 schema、build-support、core(conf/manifest/utils/db/updater/engine/daemon)、renderer common/gui/src-tauri/tui。唯一公开二进制内名 `weather-app`，分发名 `weather.app`，launcher仍在 `weather-renderer/gui/src-tauri/src/main.rs`。daemon/TUI经Tokio运行；GUI是Tauri/WebView，服务经common的EngineClient/DaemonSupervisor，不直连引擎DB。默认daemon，desktop=daemon+tui+gui；GUI资产/Bun构建仅用于原GUI。

| 入口/文件 | 基线职责与验收范围 |
|---|---|
| gui/src/{main,history,date,air,assets,motion}.ts，index.html/styles.css | 侧栏、实况、预报/预警、空气/气候/雷达；站点搜索预览管理；两类温度图与分页；主题/动画/焦点；已有指针与键盘行为 |
| gui/src/bridge.ts | 14个IPC命令和浏览器DEV demo；demo仅合成测试输入，不是真实引擎 |
| gui/src-tauri/src/lib.rs | 会话、命令、事件、资源分块、引擎所有权退出；资源512KiB块/8MiB压缩/60秒预算；日志最多40条 |
| gui_config.rs / gui_cache.rs | GUI TOML版本1且deny_unknown_fields；GUI SQLite schema1；当日缓存、stale、radar/debug剥离；现有原子写入与测试 |
| gui/src-tauri/src/main.rs | alias/selector、终端默认TUI/桌面默认GUI、Windows控制台；原分发单测保留 |
| .github/workflows/ci-{linux,macos,windows}.yml | Linux feature matrix/fmt/clippy/tests/前端与musl；macOS/Windows现为cargo check，不能代替GUI运行 |
| Makefile | bundle默认经Bun/Tauri；native-all/gui/tui静态profile与校验；musl-tui ELF隔离路径 |
| .github/scripts/bundle-{macos,linux,windows} | 既有app/DMG/Universal、AppImage/DEB、NSIS/portable打包与manifest/checksum语义，本轮不改 |

功能现状按源代码与既有测试确认。**没有运行现有安装包的完整业务UI，没有当前旧renderer功能截图/实际引擎性能基线**；`docs/README/*.png`只是历史说明图，不能作为本机本轮对照截图。F01–F16的逐项夹具/步骤/期望/证据/阻塞在 `gpui-acceptance.md`，每项业务迁移仍待后续阶段。

保留身份与数据契约：Weather / dev.weather.desktop / weather.app；1180×760初始、920×620最小逻辑尺寸。保留 weather.toml、weather-gui.toml、weather-gui.db 的路径/schema/内容语义及全部 PLAN 5.4 环境变量。原主题在WebView localStorage，不能向旧deny_unknown_fields文件写入新字段。本轮不更改配置、缓存或主题存储。

## 固定夹具

`weather-renderer/gpui-p0/fixtures/scenarios.json` 是确定性合成语料，version1；SHA256见warm summary。生成器 `tools/fixtures.ts` 从基线bridge.ts的demo定义提取对象，固定2026-07-17时间轴，避免执行IPC层。包含：normal、empty-stations、short-history、all-missing、negative-temperature、refresh-failure、slow-search、duplicate-results、inherited-alert、corrupt-radar、engine-disconnected共11类。每个case带预期行为；没有真实地址、密钥、用户配置路径或线上天气。

normal含四配置站点（一个禁用）、40点高低温（30历史+10预报）、实况/空气/气候与雷达引用。实验只消费固定正常历史和内嵌项目图片；其他case供后续验收，不能将存在文件称为业务异常测试通过。最近观测黄金插值/并发/资源协议测试属于P1/P4，不在P0机械重写。

## 执行结果与可重复命令

根workspace/旧前端：

```sh
cargo check --locked -p weather-app
cargo check --locked -p weather-app --no-default-features --features daemon,tui
cargo tree --locked -p weather-app --no-default-features --features daemon,tui
cargo fmt --all -- --check
cargo check --locked --workspace --all-targets --all-features
cargo clippy --locked --workspace --all-targets --all-features -- -D warnings
cargo test --locked --workspace --all-features
(cd weather-renderer/gui && bun install --frozen-lockfile && bun test && bun run build)
```

结果：上述PASS。默认workspace测试474项PASS；all-features版本491项PASS（包含GUI配置/缓存测试）；旧前端19项PASS，tsc/Vite build PASS。日志 `baseline-*.log`、`default-check.*`、`headless-tree.*`、`root-fmt.*`、`frontend.log`；有包装器的命令带result JSON。无头树实际没有GPUI/Tauri/Wry，根 Cargo.lock 未改。执行 `cargo test -p weather-gui-core` 或新gui-gpui features目前不适用：它们到P1/P2才创建，未将不存在的目标当作旧工程缺陷。

独立实验：

```sh
cargo build --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml
cargo build --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml --all-features
cargo test --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml --test probe
cargo clippy --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml --all-targets --all-features -- -D warnings
WEATHER_P0_QUIT_AFTER_MS=1500 weather-renderer/gpui-p0/target/debug/weather-gpui-p0
```

结果：真实构建、双renderer链接、离屏Metal交互、原生窗口运行/短任务清理均有PASS证据。主线程test harness、2x物理像素、API/Clippy修复与历史失败记录见 compatibility。截图 `probe-metal-offscreen.png`、`kit-chart-metal-offscreen.png` 是真实GPU离屏图，不是系统屏幕截图。正常native运行日志与异常IMK日志均保留。最终证据索引在 `evidence/p0/README.md`，结果JSON汇总在 `command-results.json`。

## 性能原始数据与预算边界

已执行 `python3 weather-renderer/gpui-p0/tools/measure.py`，**20次GPUI独立进程warm-process运行**，每次同一dev profile、同一内嵌合成夹具、从`/tmp`启动、自动1.5秒quit。原始事件、进程样本、退出值在 `probe-warm-raw.json`，中位数和二进制/夹具hash在 `probe-warm-summary.json`。这些数据没有旧renderer对照，不是冷/热分离的完整基线。

| 已测代理值 | n / 中位数 | 解释 |
|---|---|---|
| spawn→首次canvas绘制回调 | 20 / 495.40ms | CPU提交绘图，不是显示器首帧presentation |
| spawn→window-opened | 20 / 501.33ms | 窗口创建，不是实测首个可操作界面 |
| spawn→Tokio回复 | 20 / 565.63ms | 合成100ms timer，不是缓存显示或真实数据完成 |
| runtime清理begin→end | 20 / 0.132ms，max0.194ms | 无引擎/阻塞任务；实验shutdown_timeout100ms，仅在GPUI200ms hook内清理短任务 |
| quit请求→观察到进程结束 | 20 / 113.75ms | 外部0.2秒轮询，含测量误差，不能用于细粒度退出SLA |
| 回复后空闲RSS样本 | 120 / 113912KiB | ps样本，非生产应用内存基线 |
| 进程退出 | 20 / 全部0 | 原始日志含begin/end，无未关闭实验进程 |

CPU每个样本保留`ps %cpu`，其为进程生命周期平均值，不是帧级或独立idle利用率。图形会话没有冻结其他应用或用户输入，系统负载/OS文件页与shader cache不受控；warm-process不等于严格的热缓存实验。

**BLOCKED / 尚未测：** 相同机器/profile/夹具/缓存状态下旧Tauri与GPUI的20次对照；受控冷启动20次与热启动20次；真实首帧presentation、首个可操作界面、缓存显示、真实数据完成；idle/图表滚动/图片缩放的分阶段CPU/GPU/帧耗时、资源释放增长、包体与完整图表流畅度。旧renderer没有独立安全同夹具native性能harness，真实安装0.1.3也不是源基线0.1.4；本轮不通过启动真实配置、清空OS cache或拿不同场景比较补造数据。新实验也未实现P5缩放viewer。不存在数字性能收益结论或已达成发布SLA。

因此P0要求的完整性能基线与**生产数值预算未完成**。保留PLAN硬失败原则：明显卡顿、长时间UI阻塞、持续内存增长必须调查；数字回归阈值和真实owned服务退出预算在取得可比数据后确定。当前实验100ms清理预算不是生产5秒预算的替代，GPUI200ms quit hook约束和Closing阶段要求见 compatibility。不能把本表代理里程碑当作PLAN10.4全部通过。

## 后续约束

继续保留Tauri默认路径。PM/独立评审判定P0前，需完成本机人工IME/VoiceOver/焦点/设备核验并补齐性能/退出预算证据或明确批准需求调整；本轮没有降级硬门槛。其他平台/架构/最低系统实测缺失仅是可选NOT_RUN/DEFERRED，不因此篡改现有三平台实现。P1服务抽离、依赖下沉独立提交、P2生产features与bridge、P3–P7功能/打包/最终清理均未开始。
