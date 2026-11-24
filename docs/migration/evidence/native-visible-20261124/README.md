# 2026-11-24 本机可见 GPUI — 功能观察，非 1:1 UI 验收

> **停止状态 / reviewer 限制**：用户最新明确要求按原 Tauri UI 一比一复刻，不接受仅功能等价。
> 本轮已停止窗口测试；后续 reviewer **只能只读既有证据和必要源码，不得启动 GUI、重跑弹窗、
> 请求滚动/点击或将本轮观察记为 1:1 视觉通过**。后续由 PM 单独安排无 GUI 的旧版布局/样式对照。
> 不得自行重开窗口补证。无待回复 supervisor request；先前手动操作请求已被停止指令覆盖。
> 最新最低支持要求为 **macOS 14**；11–13不再是必验门槛。本轮实际host为26.6.2，
> 没有macOS14实机证据；旧构建/minos及新声明都不代表14兼容已验。14.0声明/检查对齐由PM后续另行安排，
> 本轮不改PLAN/goal、打包或平台代码，不重编/测旧系统。

## 结论与时间

- 开始 2026-11-24 **10:49:38 +0800**；10:57:14 已落盘 checkpoint；10:59:00 收到停止要求后仅关闭自有窗口。
- 最后一个有效 GUI **10:59:01 exit 0**，owned engine 已消失；10:59:27 清理检查无本轮进程。早于11:05:38 checkpoint/11:07:38硬界。
- **PASS（窄功能观察）**：当前可归因源码实际可见窗口、真实GuiService/owned engine/NMC Ready、北京4.7°C、近期观测曲线、应用图标、异常连接提示、有效运行正常关闭。
- **NOT_RUN / 未通过**：完整每日高低温双线、实际雷达/图片查看器、Tauri一比一视觉、中文IME、完整焦点/键鼠、resize、主题全矩阵、性能、安装/升级、共享daemon生命周期。
- 没有改生产代码、依赖、Cargo.lock、PLAN、.pi、.gitignore；没有构建、安装、签名修改、权限变更、push/merge/tag/release。没有启动旧Tauri基线。

## 源码、宿主、二进制归属

- 当前源码 `feat/gpui@fb12168d63321a038108523b6df2b099bed0466c`，首次检查工作区/index干净；未追溯rebase、未stash/reset。
- macOS **26.6.2 (25G83), arm64**；屏幕1512×982@2x与1920×1080@1x。应用1180×760逻辑内容区，系统窗口1180×793，截图2360×1586。
- 单次无提示宿主预检 `logs/preflight.json`：capture=true、AX=false、login完成、lock键未出现。随后仅枚举本轮PID窗口，实际`kCGWindowIsOnscreen=true`；没有重复锁屏/权限轮询。
- 复用 `/private/tmp/weather-macos11-20261123-bs4ZJp/cargo-target/release/weather-app` 的字节相同副本，**不是当前HEAD重新编译的产物**。
- 原构建修订 `649a9797a8ef814d452d84378c21046d2c3dddbb`；release，`aarch64-apple-darwin`，`--no-default-features --features daemon,tui,gui-gpui`，rustc/cargo 1.99.1。
- SHA256 **`6c65829f84e36d2f2bf1417f57abfcb144171af1f2a4a8c2dd55ef990500f1e9`**。
- [source-binary.json](source-binary.json)保存原构建与当前HEAD的Cargo.toml/Cargo.lock/weather-schema/weather-core/weather-renderer Git对象逐项相同证据，.cargo双方不存在。旧产物hash核对后才运行副本；未借旧源码冒充当前源码。
- 原macos11/P6b/旧Tauri基线目录原样保留；未修改或重建。二进制只是本轮测试程序，不是release交付。

## 原始证据和隔离

专用持久证据根：**`/private/tmp/weather-native-visible-20261124-Ggrfz5`**。
截图不入库；[manifest.json](manifest.json)列出相对路径、SHA256、大小；[results.json](results.json)记录运行/窗口/结果对应。
应用日志、config、PID、window元数据、helper源码、清理记录均保留于该根。
所有截图均先确认本轮PID与窗口ID，再执行`/usr/sbin/screencapture -x -o -l <ID> <文件>`，随后实际用图像工具读取；无桌面/其他应用截图。

每次运行独立 `runs/<scenario>/{home,config,cache,data,tmp}`，清除继承的所有`WEATHER_*`，设置独立HOME、TMPDIR、XDG配置/缓存/数据、WEATHER_CONFIG、WEATHER_GUI_CONFIG、WEATHER_GUI_DB。
成功运行把WEATHER_DAEMON_EXE指向本轮`bin/weather-daemon -> weather-app`别名，RPC/PUB只在独立配置中用随机loopback端口，DB/lock用绝对临时路径。
使用既有 `p2a/native-smoke.py` 授权配置结构：NMC北京真实站点、默认provider公开端点；未找用户配置、复制真实DB或扩大provider网络范围。
`logs/isolation-runtime-live.txt`实际lsof确认GUI cwd和owned engine打开的DB/WAL/SHM/lock均位于本轮目录；`identity.json`记录完整参数与隔离环境。

正常运行命令（**仅记录，不授权重跑**）：

```sh
<root>/bin/weather-app gui --renderer gpui
# cwd=<root>/runs/production-ready-visible；完整环境见该run/identity.json
# daemon实际命令：<root>/bin/weather-daemon run --foreground --owner-token <本轮生成值> --config <独立weather.toml>
# 正常关闭：<root>/tools/host close 58361 → NSRunningApplication(pid).terminate()
```

## 启动次数、失败尝试与清理（不隐去弹窗失误）

**显式GUI启动4次；除此之外，第二次错误配置引发至少21个观察到的递归probe子调用。不能把实际弹窗总数描述为“只有4个”。**
这些额外进程进入GUI分发；未全程逐窗计数，准确窗口总数未知。已记录PID/PGID；18个残留被清理，最终无存活自有进程。实际成功启动owned engine 2次。

| 尝试 | 时间 +0800 | GUI / 窗口 / engine | 期望 → 实际 | 结果 / 退出 |
|---|---|---|---|---|
| `production-ready` | 10:52:45–10:53:07 | 55939 / 7630 / 无 | Ready→harness同时设置WEATHER_RPC/PUB而进入Direct，私有端口无engine；截图为failed、连接等待超时、暂无数据和重试 | Ready **FAIL**；异常呈现观察 **PASS**；AppKit关闭exit0 |
| `production-ready-owned` | 10:53:10–10:54:00 | 56141 / 7644 / 无 | Ready→harness把WEATHER_DAEMON_EXE指向普通weather-app；probe无daemon selector，非终端默认GUI，递归子调用/多窗口 | **FAIL（本轮harness失误）**；主GUI关闭exit0，PGID56141残留18个子进程清理 |
| `production-ready-final` | 10:54:04–10:55:12 | 56809 / 8097 / 56814 | 纠正别名→真实connected、北京4.7°C、observed天气、history7点；截图确认近期曲线；daily下部裁切 | 窄功能 **PASS**；自身走关闭路径exit0，engine消失；具体人机关闭方式未观测 |
| `production-ready-visible` | 10:57:14–10:59:01 | 58361 / 8224 / 58381 | 在请求手动滚动前重开→真实Ready；未取得人工滚动或图片打开证据；停止指令后正常AppKit关闭 | Ready/正常关闭 **PASS**；双线/雷达 **NOT_RUN**；exit0，无fallback，engine消失 |

第二次失败的确定最小定位：`weather-renderer/common/src/daemon.rs:90–115,149–152`自定义exe使用空prefix、直接传`probe`；`weather-renderer/gui/src-tauri/src/main.rs:38–52`未识别alias/selector且无终端时默认GUI。配置普通`weather-app`为daemon exe触发递归；用本轮`weather-daemon`别名后成功。**未修生产代码，不授权再次GUI复现。**

第一次误设端点与第二次误设exe均由本轮测试harness造成，不能当作正常生产Ready通过；分别保留失败截图与精确环境。
递归进程身份见`logs/attempt2-transient-observed-identities.json`（21个唯一PID，工具输出观察）和`logs/attempt2-processes.txt`、`attempt2-group-cleanup-before.txt`。
第二次主GUI退出后、第三次启动前，仅对已核对本轮exe路径且PGID56141的18个残留先TERM、再KILL并完成清理；现存清理记录落盘于10:54:02–10:54:04（+0800，文件mtime，不是独立信号事件时间戳），早于10:59停止指令。不是无归属进程，也不是停止指令后的新增动作。成功owned engine都经正常协议关闭，无强杀。
Swift预检helper首次编译超时，记录并终止其自有frontend54551，改用同等无提示Objective-C helper；不是第二次宿主预检。

## 截图观察（图像实际读取）

| 文件（证据根下） | 场景 / 窗口 | 实际可见内容 | 不能据此证明 |
|---|---|---|---|
| `screenshots/initial-direct-timeout.png` | Direct失败 / 7630 | failed、引擎连接等待超时、加载失败/重试、缺失历史与图片提示 | Ready、真实连接 |
| `screenshots/production-ready-first.png` | 错误daemon exe / 7644 | failed、timed out waiting for daemon probe、暂无天气 | Ready；名称是历史尝试名而非PASS |
| `screenshots/production-ready.png` | 成功生产 / 8097 | connected、北京4.7°C、实际近期温度曲线、应用PNG图标、“华北”资源按钮；daily仅橙色上部 | 完整双线、实际雷达图、Tauri视觉一致 |
| `screenshots/production-reopened.png` | 成功生产重开 / 8224 | 同上；完整资源尚未打开，daily仍裁切 | 人工滚动、图片、焦点、1:1布局 |

未使用fixture；上述天气不是合成标识截图，也不把fixture算真实引擎。本轮没有完整图像viewer显示证据；应用图标不替代F11资源验收。

## F矩阵增量层级

| 项目 | 新增层级 / 结果 | 仍OPEN |
|---|---|---|
| F01 | 真实Ready可见 **PASS**；私有断连/超时提示可见 **PASS**（来自失败harness场景） | 慢连接、损坏配置、空站点/过期缓存全覆盖未做 |
| F02/F03 | 北京选择/摘要4.7°C可见 **PASS（局部）** | 顺序/管理/完整天气卡逐字段对照 |
| F08 | 真实近期曲线绘制可见 **PASS（仅显示）** | tooltip原值、键盘/触控、交互精度 |
| F09 | 部分橙线可见；**完整双序列 NOT_RUN / 未通过** | 蓝线/完整坐标、滚动锚点、分页与resize |
| F11 | 应用图标可见；**真实资源viewer NOT_RUN** | 雷达/图片解码显示、缩放/平移/关闭 |
| F12 | connected与failed文字可区分 **PASS（局部）** | 面板复制/脱敏/40条日志操作 |
| F13 | 有效生产运行owned正常关闭 **PASS（此两次）**，最终AppKit Later→Closed→YES/exit0/owned PID消失 | shared/direct所有权全矩阵、异常超时、控制确认 |
| F14/F16 | 原生窗口、中文渲染、显式GPUI启动 **PASS（局部）** | **Tauri一比一UI NOT_RUN且不得视为通过**；主题/DPI/安装与回退 |
| 其他F项 | **NOT_RUN** | 未以已有编译/日志代替本轮可见操作 |

## 严格门与交接

notices保持 **530包 / 913原文正文 / 22原文缺件，strict exit1**，依据当前`../p6-notices/README.md`，本轮未重跑或更改该门；没有allow-incomplete、完整分发包或release宣称。
无代码测试新增/大矩阵重跑；本轮验证为原生功能观察、截图读取、进程身份/正常关闭、源码对象/hash归属、JSON/hash核对与`git diff --check`。
Git最终只含本目录新增记录与`../macos-ci/native-acceptance.md`的必要入口链接；没有stage/commit。本轮结果须独立只读review，不等于迁移阶段完成。

**下一步仅限PM另行安排的无GUI旧版布局/样式逐项对照及修正设计。不要要求用户继续滚动/点图，不重开任何测试窗口。**
