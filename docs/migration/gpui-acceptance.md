# GPUI 验收记录（P0）

## 最新交付与人工分页状态（2026-11-28）

用户指示 **“直接标记人工验收通过，后续存在问题再迭代优化”**：最新 human-pagination
slice 记录为 **USER ACCEPTANCE — 通过（用户决定）**。这与实证结论分栏，不把用户
接受改写成原生测试 PASS。原 observation/review `0ce3fd75-3e83-47aa-9595-d5b9b53051e5/ui-parity/`
的 `history-human-observation.md` / `history-human-observation-review.md` 保持不变：
未交付人工提示、零 History traffic、两张图完全相同，约 40.83s 为预定 graceful exit0，
不是已建立的 crash；UI→History 分页成功路径仍 **NOT DEMONSTRATED**。
不再重跑人工分页或开发 cue 工具；IME/a11y、完整生命周期、视觉/性能及安装门仍按原证据 OPEN。
用户已授权当前 `feat/gpui` 分支 P7 切换；生产 `gui`/`desktop` 改为 GPUI，launcher 移至 `weather-app/`，旧 adapter/frontend 移除。当前代码/构建证据入口见 [gpui-packaging.md](gpui-packaging.md) 和 [回退说明](gpui-release.md)。这不是阶段、目标或完整迁移验收通过。源码质量收尾已修复六项既有 production Clippy 诊断、随后显露并获准修复的九项 test-only 诊断及 fixtures.rs 格式问题；本机 workspace fmt 与 all-target/all-feature strict Clippy 均 PASS，无 suppression。完整命令、纯测试及独立复核入口为 managed `21b6e085-f0e8-4418-affa-cd0b4e4cc917/closure/quality-implementation.md`；独立复核待完成。本批不执行应用/helper/daemon/service、权限/PID/窗口/输入查询或真实用户数据访问。

## 当前分支切换的非运行证据

`31c3a0653202cb95222e0c23b47d6bfd3f9541bd` 的干净独立 checkout、初始空 target
完成实际 ARM64 GPUI desktop app/ZIP/DMG 构建；另一个新 target 完成 standalone daemon
与 standalone TUI 构建。workspace all-target/all-feature check 和全 workspace test
编译通过；广域运行/生命周期测试未执行。旧 release 打包曾被许可证检查中止；
当前构建与 CI 已移除这项检查。
43 项 packaging/resource/cutover 与 9 项 CI recorder 单测通过；launcher default/TUI/GUI 各 8 项、fixture+profiler 9 项通过。gui-core 43 项（排除 35 项 service tests）、GPUI 211 项（排除 2 项 process sequence tests）通过；所有执行测试限 CPU/合成临时数据。
这分别是源码/CPU、构建和受限候选包证据，不是原生、安装或完整迁移验收。
该构建后的原 follow-up 仅文档/CI test host 调整；详见 managed cutover report 与 packaging 索引。本次源码质量收尾修改了 Rust，旧 candidate 并非新 HEAD 构建；本批未重建候选包，也未新增运行或打包验收。

## 当前 CI / 原生证据入口

macOS GPUI 专项非图形检查与产物索引见 [macos-ci](evidence/macos-ci/README.md)；
当前本机原生结果从 [native-acceptance.md](evidence/macos-ci/native-acceptance.md) 记录。
Hosted CI、fixture 单测和以下旧修订证据均不等于当前本机原生通过；未满足门保持 OPEN。
以下 P0 记录保留其历史范围，不改写为完整迁移验收。

## 恢复检查点更新（2026-11-20，P1a 前）

用户最新指示“不要纠结于 VoiceOver。继续实现”。VoiceOver 明确为 **DEFERRED（用户指示）**，不是 PASS，也不阻塞已授权的 P1a 依赖下沉；完整 gui-core/P2 本轮未实施。下文旧轮次的“禁止进入 P1”及权限 false 描述是历史状态，以本节为准；其余未经验证的门槛没有被改写为通过。

恢复保留既有编译、Metal/模拟输入、双栈链接、headless 隔离与 11 类合成夹具的 PASS。当前执行进程只读实测截图权限 true、AX false，未修改权限。复用现有二进制短运行，按进程窗口 ID 截取合成数据窗口：`evidence/p0/recovery-native-window-synthetic.png`（2360×1586，含标题栏），可见中文、输入框、两条温度线、PNG 图标及 Tokio 回复；退出码 0，清理 begin/end 俱在。SVG 雷达在此系统窗口截图中未见，不能凭此新增 PASS，原离屏样本证据仍保留。日志与 hash 见 `evidence/p0/recovery-native-window.result.json` / `.log`。

真实中文 IME/候选框、原生 Tab/焦点、触控板/鼠标交互仍 **NOT_RUN**；未自动操作或假造人工结果。完整性能对照、生产退出预算仍缺。当前 binary SHA256 `9ab4f7517e22603076130d4341971a639355d440d3e287e94304b43beda16887` 不用于旧 warm 采样归属（准确 hash 见 result）；旧 summary 的采样 hash 为 `60d5bfaab8acde144c40e28a9f33c8181eeccc0a926a80bca41041c303e5eccc`，不可混称。Kit notice/MSRV 与其他平台未验项保持原记录。P0 仅可行性 checkpoint，未宣称全通过；继续实施来自用户最新授权。


日期：2026-11-20。权威需求：根 `PLAN.md`（686 行；SHA256 见 `evidence/p0/initial-state.json`）。仅实施 P0。`PASS` 仅适用于描述的测试层级；本机必需项缺失使用 `BLOCKED`，未验证不能算通过。其他平台/硬件可选项用 `NOT_RUN` / `DEFERRED`，已发现问题用 `FOLLOW_UP`。最终功能矩阵目前是验收骨架，不是迁移完成声明。

## P0 本机阶段门

平台统一为 macOS 26.6.2 / Apple M1 Pro / ARM64；工具链及缩放详见 baseline。

| 必需项 | 本轮结果 | 已取得证据 | 仍缺证据/阻塞 |
|---|---|---|---|
| 原生窗口启动、绘制、中文输入、正常退出 | **BLOCKED（部分 PASS）** | `native-cleanup-smoke.log` 与 result：实际窗口创建、canvas paint、Tokio 回复、正常 quit hook、exit=0；20 次进程退出见 warm 原始数据 | 实际系统中文 composition、候选框定位与人工可见窗口确认；离屏截图不能代替 |
| 双 renderer 共存及 headless 隔离 | **PASS（可行性层）** | 实验 `--all-features` 同时 build/link Tauri adapter 与 GPUI；`coexist-final-build.log`、`coexist-tree.log`；生产 workspace all-features check/clippy/test；`headless-tree.log` 无图形框架，daemon+tui/default check 通过 | 生产 launcher features/renderer 分发属于 P2；本轮没有提前加入 |
| 双序列、键盘游标、中文组合、滚动分页锚点 | **BLOCKED（自动化部分 PASS）** | 真实 Metal 离屏截图；模拟输入协议 marked-range/commit/Enter/select/delete；键盘左右/Home/End/Enter/空格；真实控件滚轮派发；23 点前插日期和点内偏移不变；`probe-final-ui-tests.log` | 真实系统 IME 和实际输入设备的交互仍需操作者确认；最小前插不是生产 RPC 分页 |
| 控件语义、焦点、系统读屏、现有设备 | **BLOCKED** | 离屏测试检查 TextInput role/中文 label/focus 及按钮；中文字体和 PNG/SVG 实际 GPU 像素 | VoiceOver 实际朗读、真实 Tab 路径与触控板/鼠标操作未测；权限探针 AX=false、屏幕捕获=false |
| 十一类固定夹具 | **PASS（数据与覆盖骨架）** | `weather-renderer/gpui-p0/fixtures/scenarios.json`；生成器与 corpus 测试 | 夹具行为的全量业务验证归 P1–P5；不能把生成文件当业务 PASS |
| baseline、兼容性、精确候选、锁文件、字体/图片 | **PASS（已测范围）** | 本目录三份正式文档、独立 Cargo.lock、dependency-audit/license 清单、Metal 截图 | Kit 与多数 GPUI 包未声明 MSRV，最低 Rust/旧系统实测仍未知 |
| 完整性能基线与发布预算 | **BLOCKED（部分测量完成）** | 20 次 warm-process 原始事件/CPU/RSS/退出及中位数；见 baseline | 缺旧/新同 profile/同夹具的对照、受控冷启动、实际首个可操作界面/缓存/真实数据/滚动缩放帧耗时；未确定数字发布 SLA |
| 实际退出等待预算 | **BLOCKED（短任务实验 PASS）** | GPUI quit hook 只有 200ms；实验离开 UI 线程用 100ms runtime shutdown，20 次实测见 summary | 没有业务服务/owned daemon 清理；生产预算必须在 P1/P2 清理测量后由 Closing 阶段落实，不能声称 5 秒已验证 |

**结论：P0 阶段门 BLOCKED；禁止据本轮结果进入 P1。** PM 已决定真实 IME/VoiceOver/原生焦点和设备交互保持 BLOCKED，待用户实际操作；不修改系统权限，不以离屏自动化降低门槛。

## F01–F16 覆盖/验收骨架

以下表中平台均为当前 macOS ARM64。最终 GPUI 业务尚未实现，结果统一 **BLOCKED（待对应阶段）**。P0 中的 `PASS` 仅说明某项能力或输入数据可用。每行列出可重复测试起点、步骤、预期、证据位置和阻塞点；后续阶段须用实际结果替换，保留失败记录。

| ID / 阶段 | 夹具 | 验收步骤与期望 | 当前结果 / 日志截图位置 / 阻塞 |
|---|---|---|---|
| F01 启动/重试/缓存 P1–P3 | normal、empty-stations、refresh-failure、engine-disconnected；另补损坏配置/空过期缓存 | 启动→缓存回显→慢连接→错误重试；损坏配置不能被覆盖；stale 与失败不同 | BLOCKED；旧配置/缓存测试见 baseline-all-features-tests.log；无 GPUI service |
| F02 侧栏摘要 P3 | normal、empty-stations | 按原顺序选中、启停、隐藏；禁用项不请求；摘要并发≤2；会话隐藏不持久化 | BLOCKED；夹具与旧 TS source；无侧栏 |
| F03 实况 P3 | normal、all-missing、negative-temperature | 逐字段核对温度/体感/风/湿度/气压/日出日落/舒适度；缺失不显示 0 | BLOCKED；scenarios.json；无天气视图 |
| F04 预报预警 P3 | normal、inherited-alert | 对照昼夜日期/等级/来源/防护；继承与本地警报明确区分 | BLOCKED；scenarios.json；无预报视图 |
| F05 AQI P3 | normal、all-missing | 六污染物槽位、单位与缺失显示；不能由 AQI 推算污染物 | BLOCKED；frontend.log 的既有 air 测试；无 Rust presentation |
| F06 搜索预览 P3 | slow-search、duplicate-results | 真 IME composition→220ms debounce→旧词慢结果→新词→预览添加；旧结果不覆盖、重复不增加 | BLOCKED；probe-final-ui-tests.log 仅模拟文本协议；真 IME/服务待测 |
| F07 站点管理 P3 | normal、empty-stations、duplicate-results | 添加/删除/排序/启停；注入写失败，UI/引擎配置一致且原子提交 | BLOCKED；无配置提交服务 |
| F08 观测图 P4 | normal、short-history、all-missing、negative-temperature；补 TS golden | 稳定排序、18真实点、S-G/Hermite/4虚拟点夹限；tooltip只命中真实点；键盘/触摸 | BLOCKED；frontend.log 旧 history tests；P0折线不实现插值 |
| F09 高低温图 P4 | normal、short-history、all-missing、negative-temperature | 初页7/前页31、游标防循环、固定Y轴、双线/预报分界；前插/resize 保留日期+偏移；键盘选点入视窗 | BLOCKED；probe-final-ui-tests.log 和 probe-metal-offscreen.png 仅最小双线/前插验证；无 RPC 分页/resize 完整验收 |
| F10 气候 P3 | normal、all-missing | 月份/单位/缺测/长文本；920×620与窄窗口展示正确 | BLOCKED；无气候视图 |
| F11 图片 P5 | normal、corrupt-radar；后补五格式及动画真实样本 | PNG/JPEG/GIF/WebP/SVG、块校验/解码预算/10项及总内存；0.5–5步0.25、拖动复位/Esc/±/0/双击/resize/焦点返回 | BLOCKED；Metal截图证实 PNG/SVG；其余格式、动画、错误/缩放/资源协议待测 |
| F12 状态日志配置 P3 | engine-disconnected、refresh-failure | not-ready/失败区分；日志40条；配置可复制/选择/脱敏；lag后重新读取状态 | BLOCKED；无 native panel/service |
| F13 引擎退出 P1–P3 | engine-disconnected；补 owned/shared/direct 引擎 | restart/stop确认；普通关闭仅 owned shutdown；重复关闭/长清理/超时/重连 | BLOCKED；native-cleanup-smoke.log 仅无引擎短任务清理 |
| F14 主题布局动效 P5 | normal、empty-stations | light/dark/system；最小尺寸/DPI/减少动态效果/可见焦点；对照既有120/150/200/260、380、180ms基线 | BLOCKED；Metal中文2x截图；无完整主题/动效/原生Tab验收 |
| F15 原生诊断 P3/P5 | refresh-failure、engine-disconnected | 原debug有用途；可复制版本/错误/任务状态；无失效DevTools入口 | BLOCKED；实验stderr不是产品诊断面板 |
| F16 CLI/平台 P2/P6/P7 | 隔离临时目录与打包产物，不能用真实用户文件 | alias/terminal/desktop；任意cwd资源；控制台/身份/升级回退/卸载；headless隔离 | BLOCKED；旧launcher tests、headless tree与/tmp原生运行已测；GPUI生产入口/打包未实现 |

## 最短本机人工核验

不需要授予此宿主辅助功能或屏幕录制权限。由用户直接键鼠操作即可完成 IME/焦点/VoiceOver/设备验证；权限只影响代理自动化、AX 读取和系统截屏。VoiceOver 可由用户自行通过系统快捷键启停；不得由代理擅自改系统偏好。

在终端执行（仓库已经构建好的独立实验，不启动真实 Weather）：

```sh
cd /Users/rei/workspace/rei/weather-app
cargo build --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml
weather-renderer/gpui-p0/target/debug/weather-gpui-p0 2> docs/migration/evidence/p0/manual-native.log
```

若要从任意目录直接运行：`/Users/rei/workspace/rei/weather-app/weather-renderer/gpui-p0/target/debug/weather-gpui-p0`。默认不自动关闭。就绪标记：标题 `Weather GPUI P0 — synthetic data`，中文输入框、橙/蓝两线、雷达/图标、底部 `Tokio timer → oneshot → GPUI 主线程回复`。终端应有 `window-opened`、`first-paint-submitted`、`runtime-reply`。这些标记不能代替看见正常界面。

1. 选择现有中文拼音输入法，点输入框输入 `beijing`。候选框应贴合输入位置，组合文本不中断；选择“北京”，Enter 后“已提交：北京”。再选中/删除/粘贴“上海”，Escape不应导致异常。记录候选窗定位、字体、最终文本。
2. Tab/Shift-Tab 经过输入框和两按钮，焦点应可见；记录真实路径与任何卡住/丢焦。点绘图区，左右/Home/End 应改变下方日期及真实高低温、游标；选点应进入可视区。
3. 用现有触控板或鼠标横滚，记住可见线段；点“前插历史”，应保持同一日期与点内偏移。`manual-native.log` 的 prepend before/after 应一致；不要只凭线条相似验收。改变窗口大小后也观察并记录（完整 resize 锚点仍属后续实现）。
4. 确认 PNG 图标和 SVG 雷达可见、中文字无方块；报告显示器/缩放和输入设备种类。
5. 用户自行启用 VoiceOver，读输入框及“前插历史”“正常退出”按钮；记录实际读出文本、角色、顺序和操作结果。自绘图表只有组/状态语义，完整可访问图表尚未实现，发现缺口记录 FAIL/FOLLOW_UP。
6. 点“正常退出”。窗口应关闭，shell恢复，`echo $?` 应为0；日志出现 runtime-shutdown-begin/end。不要启动真实天气服务或使用真实配置来补测。

结果填写到 `docs/migration/evidence/p0/manual-native-results.md`，按下列空表逐项填写；可由 PM 在取得真实用户反馈后写入，**当前尚未创建结果文件，也没有假定用户执行过**。

| 时间/OS/显示器缩放/输入设备/输入法 | 步骤 | 预期 | 实际观察/实际朗读内容 | PASS/FAIL/BLOCKED | 日志/用户自行截图路径 |
|---|---|---|---|---|---|

真实触摸/长按硬件、其他OS/架构/旧系统为可选 NOT_RUN；现有触控板/鼠标属于本机必需验证，不能因权限不足被误列可选。
