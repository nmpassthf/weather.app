# GPUI P0 兼容性与技术验证

> 以下保留 P0 历史修订及当时的命令/判断。当前分支已按用户授权切换 GPUI；
> 当前入口、构建证据和剩余验收门见 [packaging](gpui-packaging.md) 与 [recovery](gpui-release.md)。

## 恢复检查点更新（2026-11-20，P1a 前）

用户最新指示“不要纠结于 VoiceOver。继续实现”。VoiceOver 明确为 **DEFERRED（用户指示）**，不是 PASS，也不阻塞已授权的 P1a 依赖下沉；完整 gui-core/P2 本轮未实施。下文旧轮次的“禁止进入 P1”及权限 false 描述是历史状态，以本节为准；其余未经验证的门槛没有被改写为通过。

恢复保留既有编译、Metal/模拟输入、双栈链接、headless 隔离与 11 类合成夹具的 PASS。当前执行进程只读实测截图权限 true、AX false，未修改权限。复用现有二进制短运行，按进程窗口 ID 截取合成数据窗口：`evidence/p0/recovery-native-window-synthetic.png`（2360×1586，含标题栏），可见中文、输入框、两条温度线、PNG 图标及 Tokio 回复；退出码 0，清理 begin/end 俱在。SVG 雷达在此系统窗口截图中未见，不能凭此新增 PASS，原离屏样本证据仍保留。日志与 hash 见 `evidence/p0/recovery-native-window.result.json` / `.log`。

真实中文 IME/候选框、原生 Tab/焦点、触控板/鼠标交互仍 **NOT_RUN**；未自动操作或假造人工结果。完整性能对照、生产退出预算仍缺。当前 binary SHA256 `9ab4f7517e22603076130d4341971a639355d440d3e287e94304b43beda16887` 不用于旧 warm 采样归属（准确 hash 见 result）；旧 summary 的采样 hash 为 `60d5bfaab8acde144c40e28a9f33c8181eeccc0a926a80bca41041c303e5eccc`，不可混称。Kit notice/MSRV 与其他平台未验项保持原记录。P0 仅可行性 checkpoint，未宣称全通过；继续实施来自用户最新授权。


日期：2026-11-20；范围仅 P0，本机 macOS ARM64。候选结论：**Kit 0.10.0 在本机可以构建、链接并实际启动；P0 整体仍 BLOCKED**。真实 IME/VoiceOver/设备交互和完整性能基线尚缺，不能据此进入 P1 或默认切换。生产 launcher、服务、配置、缓存、Provider、协议、引擎数据库、TUI 与三平台打包未改。

## 锁定依赖与运行环境

- 独立实验：`weather-renderer/gpui-p0/Cargo.toml` 与自身 `Cargo.lock`；不是根 workspace 成员，不改变根锁文件。
- `gpui-kit = "=0.10.0"`；Kit/base/component/assets 都解析为 0.10.0；GPUI/平台/Apple/macOS/macros/util 等匹配 `gpui-pre-* = 0.3.12`（快照 `zed@d2a4fb6ded7c470be25d1541281da3882495b65b`）。只通过 Kit 重导出使用 GPUI API。
- Kit 启用默认 `component,assets`；平台自带 `font-kit,x11,wayland,runtime_shaders`（当前目标仅构建 macOS 实现，features 声明并不等于本机编译 Linux 依赖）。开发测试额外启用 `test-support`；未启用 WebView/speech/JS/WASM/mobile/GPUI Fast/实验后端。metadata/锁文件含可选 `gpui-fast` 包不等于其被构建。
- `candidate-runtime-tree.log` 是仅 normal/build 边的实际依赖树，无 Tauri/Wry/WebView/GPUI Fast；`candidate-features.log` 记录有效 feature 来源。加入 `legacy-tauri` 时 Tauri/Wry 是预期的旧 renderer，见 `coexist-tree.log`。
- macOS 26.6.2 (25G83)，ARM64，Apple M1 Pro / Metal 4，Rust/Cargo 1.99.1，CLT SDK 26.5；未安装完整 Xcode，`xcrun --find metal/metallib` 均失败。**实测 runtime_shaders 在运行期通过系统 Metal 编译源码，原生与离屏实际运行成功，无需本次安装完整 Xcode。** 不推导其他 SDK/系统可用。
- 本轮没有安装系统包、修改 `xcode-select`、切换全局工具链或改变最低系统声明。仅 Cargo/Bun 获取构建依赖。新实验所有运行资源编译内嵌，已从 `/tmp` 实际启动；生产打包资源验证留 P6。

MSRV：Kit/GPUI 家族发布 manifest 未声明 `rust-version`；normal/build 树共 412 包，当前依赖中最高**声明值**为 Rust 1.91，未知值数量见 `dependency-audit.json`。仅 Rust 1.99.1 实测通过，**未测最小 Rust 版本**，不能把 1.91 当作完整实测 MSRV。根 manifest/lock/feature 图未改，所以没有通过本轮实验提高 daemon/TUI 已有构建要求；既有最低 Rust 本来未明确声明。

实验锁文件独立解析，实际与根锁中同名包的版本差异为 19 条（含 GPUI 新增另一主版本与如 toml 0.8.23 的重解析），详见 audit。它们只属于实验，没有把无关升级带入根 Cargo.lock；P2 合入根图时仍须评审锁文件差异，不能将实验锁直接覆盖根锁。

## 许可证与 notice

`dependency-licenses.csv` 记录当前 macOS normal/build 图每个包的名称、版本、许可证、声明 MSRV 与仓库；`dependency-audit.json` 记录取证方法、GPUI family、各 notice 的 hash。GPUI/Kit/base/component/assets 的发布许可证字段均为 Apache-2.0。`evidence/p0/licenses/` 原样保留 19 个 GPUI 家族包随 crates.io 归档提供的 LICENSE-APACHE/LICENSE 文件；没有复制 Zed 应用代码。

**已发现 FOLLOW_UP：** `gpui-kit` 0.10.0 归档本身没有 LICENSE/NOTICE；根据 `.cargo_vcs_info.json` 的 `f697c3133d55c64fa8a5b67926147fb3dadd276d` 到元数据仓库取根 LICENSE 返回 HTTP 404（`kit-license-fetch.log/result.json`）。已记录 Apache-2.0 元数据，不能声称随包完整归属声明已解决。正式分发前须补核上游版权/notice、所有传递依赖与字体/图标的随包要求。P0 不制作发布安装包，也不把其他包的版权文本冒充 Kit 归属。

现有项目 SVG/PNG 直接 `include_bytes!` 引用原资产；原说明现位于 `weather-renderer/gui-assets/README.md`，未复制成第二套生产资产。旧打包工具/Tauri/平台许可证及安装器替换仍按 P6/P7 审计，本轮没有引入新打包工具。

## 能力实验与实际证据

| 项目 | 已执行层级 / 结果 | 边界 |
|---|---|---|
| 原生窗口 | PASS：真实 AppKit 窗口创建，canvas paint 回调、Tokio 回复、正常 quit、exit=0；20次重复进程运行 | 无系统截屏权限，窗口可见内容仍需用户确认；paint回调不是显示器 presentation 时间 |
| 字体/图片 | PASS：Apple text system + Metal 真像素，2360×1520（1180×760逻辑2x）中文、SVG雷达与PNG图标；截图实际检查 | 仅这两种项目样本，未覆盖JPEG/GIF/WebP/动画/解码预算/真实远端雷达 |
| 标准输入 | PASS：Kit Input TextInput role/中文label/焦点；模拟 preedit `bei`→`北京`，marked-range、commit、Enter、全选删除、最终文本 | 由 ElementInputHandler/TestInput 驱动；不驱动系统IME、候选窗口或平台事件翻译；真IME为BLOCKED |
| Kit 图表 | PASS：实测两个 Kit LineChart 叠加、共同Y域、线性路径，真实Metal像素；`kit-chart-metal-offscreen.png` | 不含共享tooltip、键盘、分页锚点；不能从“两条线可画”推出F09已满足 |
| 自定义图表/滚动 | PASS：局部canvas双线、真实日期键盘选点与入视窗、滚轮事件、23点前插日期+偏移保持；`probe-kit-chart-tests.log` | 最小能力样本，不是最近观测S-G/Hermite或生产历史分页；resize、固定轴、触摸/golden仍待P4 |
| Tokio | PASS：一个launcher持有独立多线程runtime，Tokio timer/oneshot→GPUI弱Entity更新，UI无block_on | 仅最小结果桥，不提前实现P2业务bridge/请求代际/任务取消 |
| 双renderer | PASS：`--all-features` 同一实验可执行文件实际 build/link；black_box保留旧adapter函数地址；nm证实两套平台符号；含旧adapter的进程启动GPUI并退出成功 | 旧adapter从未被调用，不访问用户文件；完整生产feature/选择参数及服务共用归P1/P2 |
| 无头隔离 | PASS：`-p weather-app` default与daemon,tui check；实际tree无GPUI/Tauri/Wry；根workspace检查仍可用 | 实验为独立workspace；不是宣称将来加入根workspace后隔离天然成立 |
| 原生可访问性 | BLOCKED：仅离屏语义和焦点PASS | 本机 VoiceOver/Tab/真实设备与系统IME未测，不以accessibility tree代替读屏 |

Kit 的 `LineChart<T,X,Y>` 每条曲线一个 Y accessor；已验证可叠加同域曲线。源API包括可控Y域/轴/tooltip/Plot底层绘制，不自带本项目的日期分页与键盘模型。P0同时保留现成图表试验与局部canvas证据，**未决定fork或永久改用自制组件库**。P4再据完整语义选择局部绘制/Kit组合。

## 退出：200ms 的实测约束

源快照 `gpui-pre-0.3.12/src/app.rs` 定义 `SHUTDOWN_TIMEOUT = 200ms`，native shutdown只给 `on_app_quit` 这段时间；macOS平台调用 AppKit `terminate:`。首次原生实验 exit=0，却没有执行 `application().run(...)` 后面的日志/runtime回收。这是具体平台行为，不能按“run返回后再回收runtime”假定成立。

P0修正：在 `on_app_quit` 返回的future里，使用GPUI后台executor执行 `runtime.shutdown_timeout(100ms)`，避免UI线程阻塞。20次 warm runs 的 begin/end原始时间见数据；仅合成100ms timer任务，没有引擎/SQLite/RPC/阻塞任务。该结果证明短清理路径可用，**不证明生产清理可在100/200ms完成，也不证明计划示例5秒可直接放入quit hook**。

后续必须在 `Running→Closing→Closed` 的 Closing 中先停止订阅、清理owned session、按实测预算等待，然后调用 `quit()`；异常系统退出/OS terminate 的200ms兜底须单独验证。本轮没有擅自更改产品退出预算，也没有验证真实daemon。预算暂定的判定规则：不允许主线程阻塞、永久等待或关闭外部引擎；生产秒数在P1/P2实测后确定。该约束是P0的未解决架构验证事项，不授权提前实施P2。

## 正常与异常结果

完整命令、退出码和持续时间在各 `*.result.json`；早期四个并行基线命令保留完整日志（无包装器退出码），以其中终止汇总区分证据强度。

- 候选最小 check 通过；首次 build 因 `WindowOptions.title` 不存在失败，按锁定源码改为 `titlebar.title`，后续真正链接及启动通过。
- 初版普通Rust测试线程触发 `Mac platform not created on main thread`，改为上游同样的 `harness=false` 主线程测试后通过。
- 第一次Enter断言在同一外层update内读取订阅结果过早；分开事件update并驱动队列后通过。此修复不向产品增加同步等待。
- 第一张像素断言把逻辑1180宽误作物理像素；读取实际2x scale后验证2360宽，不把缩放差异当绘制失败。
- Clippy发现废弃scroll API、冗余async/let等，改为锁定版本API与直接返回task；最终 `-D warnings` 通过。失败日志仍保留，不掩盖尝试。
- 原生smoke出现过系统 `error messaging the mach port for IMKCFRunLoopWakeUpReliable`（`native-cleanup-smoke.log`），进程exit=0且清理结束；**真实输入尚未确认**，人工IME验证时需观察是否复现，不能先归为无害并标输入PASS。

## 平台状态与后续验收方式

| 平台/能力 | 状态 | 说明 |
|---|---|---|
| 当前macOS ARM64 / Rust1.99.1 / CLT26.5 | 部分PASS，整体BLOCKED | 原生与GPU实验已跑，真实IME/读屏/设备及完整性能缺口见acceptance |
| macOS11 / Intel / Universal / 旧SDK | NOT_RUN / DEFERRED | 原实验Mach-O声明minos11.0，不证明macOS11能运行；保留现有CI deployment target11.0，未提高最低系统 |
| Windows10/MSVC/NSIS/portable | NOT_RUN | 本机虽安装GNU target，不能冒充MSVC或Windows实机验证；现有脚本未改 |
| Linux22.04/X11/Wayland/glibc/AppImage/DEB | NOT_RUN | 未有Linux图形系统；现有CI/脚本/ABI检查未改 |
| musl非GUI | NOT_RUN（可选） | target安装不等于C交叉工具链/链接实测，本机headless graph已PASS |
| 真实触摸/长按、其他DPI | DEFERRED（可选硬件） | 保留原420ms长按和10px移动取消基线，后续仍做模拟逻辑；真实触控板/鼠标是本机必需项 |

主题迁移按PLAN：旧schema不改，P1新增同目录独立 `weather-gui-ui.toml`；桥接版受限导出 `localStorage["weather-theme"]`，已有偏好不覆盖。直接跨版本升级无法保证读WebView私有存储，建议记录桥接版/用户手动选择路线，最终产品选择仍由PM确认；本轮没有写偏好或选择默认迁移方案。

DevTools替代验收：P3/P5提供版本/错误/任务状态及可复制脱敏诊断，验证原debug配置用途、移除失效浏览器入口；P0 stderr只作工程诊断，不冒充产品面板。

读屏/触摸验收：实际VoiceOver逐控件读角色/标签/焦点顺序，真IME记录候选定位/组合/提交，现有设备实操；锁定测试API只作补充。完整人工启动命令、最短步骤和结果位置在 `gpui-acceptance.md`。当前AX与屏幕捕获权限均false，未请求/修改权限；用户直接操作无需给代理这些权限。
