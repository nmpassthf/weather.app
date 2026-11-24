# 当前本机原生验收入口 — NOT_RUN / OPEN

> 2026-11-24 已获本机可见验收新授权，当前独立记录见
> [本机可见 GPUI 验收](../native-visible-20261124/README.md)。下表及“本轮禁止”
> 文字保留为原 CI 接线轮次的历史范围，不代表后续授权无效；未覆盖项目仍 OPEN。

本表是待执行记录，不是原生通过证明。Hosted macos-15 的编译、Rust 单测、
fixture 逻辑与 headless 检查只见同目录 `results.json`，不填写下表 PASS。
本轮禁止 GUI 启动、权限/锁屏探测、桌面截图和安装操作，所有新原生结果 NOT_RUN。
P0/P2 旧证据仍只对应其原修订及测试范围；VoiceOver 已批准 DEFERRED，非 PASS。
本文引用相对仓库源文件 `docs/migration/evidence/macos-ci/native-acceptance.md`；
CI artifact 中的副本不包含这些历史日志，不代表历史证据被重新执行或上传。

## 每次实际执行必填的归属

- 执行日期/操作者：NOT_RUN
- 平台/系统版本/架构：NOT_RUN（硬性范围：当前本机 macOS ARM64，非 hosted runner）
- 源码修订/是否有未提交差异：NOT_RUN（填写实际 `git rev-parse HEAD` 与 `git status --short`）
- 工具链/profile/features、二进制 SHA256/安装包引用：NOT_RUN
- 显示器/DPI/缩放、输入设备、输入法：NOT_RUN
- 隔离目录/清理结果及服务所有权：NOT_RUN（不得使用真实用户配置/数据或操作已有服务）

## 步骤与实际结果

记录 PASS / FAIL / NOT_RUN；缺失或失败的本机必需项保持 OPEN。
PASS/FAIL 必须填写实际观察与可定位的日志或用户提供的应用截图引用，不能只写启动退出码。
未执行项不得填 0 退出码、伪造截图或由编译结果自动改为 PASS。

| 项目 / PLAN | 步骤（由获授权操作者执行） | 期望 | 实际 | 结果 | 日志/截图引用 | 门 |
|---|---|---|---|---|---|---|
| 窗口/资源/退出 §3, F01/F14/F16 | 显式 fixture 启动，观察中文/图标与窗口 resize；正常关闭 | 合成标识、文字/资源可见、窗口正常退出 | 未执行 | NOT_RUN | 无；待填写 | OPEN |
| 中文 IME F06, §10.3 | normal/slow-search 输入北京/上海；组合、候选框、提交、切换查询 | 组合不断裂、候选框定位正确、旧结果不覆盖新查询 | 未执行 | NOT_RUN | 无；待填写 | OPEN |
| 焦点/快捷键 F08/F09/F11/F14 | Tab/Shift-Tab、弹窗/viewer开关、Esc、图表键盘选点 | 焦点可见、返回正确、tooltip 对齐；记录不可用项为 FAIL | 未执行 | NOT_RUN | 无；待填写 | OPEN |
| 布局/图片/输入设备 F11/F14 | 现有鼠标/触控板缩放拖动、窗口resize、主题/DPI/减少动态效果 | 无裁切/丢焦/异常；资源和绘制符合 §7 | 未执行 | NOT_RUN | 无；待填写 | OPEN |
| 状态/诊断 F01/F12/F15 | refresh-failure/engine-disconnected，诊断面板复制 | stale/失败可区分，版本/错误/任务可复制；无失效 DevTools | 未执行 | NOT_RUN | 无；待填写 | OPEN |
| 本机读屏 §3, §13 | 按现有用户批准的延期处理；另获授权后记录朗读/角色/顺序 | 原生语义可操作 | 未执行；既有 DEFERRED 不变 | NOT_RUN | ../p0/README.md；../../gpui-acceptance.md | DEFERRED |
| 安装/升级/回退/移除 P6, §9, F16 | 按 ../../gpui-packaging.md 使用可恢复环境与实际新旧包，逐步保留结果 | 配置兼容、不丢数据、不破坏服务，app/DMG 可运行 | 未执行；不在 fixture 中执行 | NOT_RUN | 无；旧范围见 ../p6a/README.md | OPEN |
| owned/shared daemon F13, P6 | 另获授权后以隔离测试环境验证实际生命周期/退出 | owned 完成清理，shared 不被关闭；不能从 fixture 推断 | 未执行 | NOT_RUN | 无；旧范围见 ../p2-integration/README.md | OPEN |

## 可复用入口（本轮未运行）

在仓库根目录构建 `cargo build --locked -p weather-app --no-default-features --features gui-fixtures`，
然后显式运行 `target/debug/weather-app gui --renderer gpui --fixture normal`。
fixture feature 不自动启用，必须保留 `--fixture` 参数；不要省略参数运行生产路径。
该入口在生产 service 打开之前分流，不接触生产引擎/DB；仅合成内存交互，
不能验证真实 daemon、安装或真实 RPC。11 场景与已成立代码层证据见
`../gui-fixtures/README.md`。图形会话、可见界面与用户输入需另行授权；本文件不授予权限。

F01–F16 完整步骤/夹具与旧 P0 结果继续以 `../../gpui-acceptance.md` 为索引；
该旧文档的阶段描述是历史记录，不应推导为当前生产功能未实现或已验收。
当前新增证据仅覆盖 CI 接线；完整性能、全量功能、其他架构/平台均未在本轮验证。
