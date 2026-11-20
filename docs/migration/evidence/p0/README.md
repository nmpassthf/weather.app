# P0 证据索引

所有路径相对此目录。命令日志为原始stdout/stderr；`*.result.json` 是 `weather-renderer/gpui-p0/tools/record.py` 保存的参数、退出码、耗时与UTC结束时间。`command-results.json` 汇总这些结果，含早期失败，不能将含fail文件名当成最终状态。初始四个并行命令早于包装器，只有日志，其末尾编译/测试汇总是证据，未伪造退出码。

| 证据 | 用途 / 强度 |
|---|---|
| initial-state.json | master基线HEAD、用户.gitignore diff、PLAN hash、系统/工具链/安装版本 |
| final-state.json | 最终分支/HEAD、git状态、无暂存、用户改动保持、生产文件不变 |
| command-results.json | 实际命令及退出结果索引，历史失败保留 |
| permissions.log/result.json | 只读AX与屏幕捕获权限、两屏逻辑尺寸/缩放；没有请求权限 |
| baseline-headless-check.log、default-check.*、headless-tree.* | 实际-p weather-app默认/daemon+tui编译与无图形依赖检查 |
| baseline-tests.log、baseline-all-features-tests.* | 现有Rust474/491项测试通过；后者含GUI缓存配置测试 |
| baseline-all-features-check.*、baseline-clippy.*、root-fmt.*、final-root-fmt.* | 原workspace全部features/targets检查与格式/Clippy |
| frontend.log | Bun冻结安装、19既有测试、tsc/Vite生产构建；没有运行旧native UI |
| candidate-check.log | 第一次候选最小check通过；不是运行证据 |
| candidate-runtime-tree.*、candidate-features.* | 当前macOS正常/构建依赖及feature来源；无Tauri/Wry/GPUI Fast |
| candidate-tree.*、candidate-metadata.* | 元数据/含开发依赖取证；metadata包含未启用可选包，不代表已构建 |
| dependency-audit.*、dependency-licenses.csv、licenses/ | 412包许可/MSRV、19份GPUI归档license及hash、独立锁版本差异 |
| kit-license-fetch.* | Kit归档无license后的固定上游SHA取证HTTP404；分发前FOLLOW_UP |
| coexist-tree.*、coexist-build-retained.*、coexist-symbols.* | 同一实验包含GPUI与现有Tauri adapter，真实构建/链接和符号证明 |
| coexist-native-smoke.* | 同时链接两栈的原生进程只启动GPUI、收到Tokio回复、正常清理并退出0 |
| probe-current-build.*、probe-final-fmt.*、probe-final-clippy-current.* | 当前独立实验真正构建、格式和all-targets/all-features Clippy |
| probe-kit-chart-tests.* | 当前最终主线程测试：11类corpus、真实Metal下输入协议/角色/焦点/键盘/滚轮/前插锚点、Kit LineChart双线像素 |
| probe-metal-offscreen.png | 真实Metal离屏2360×1520像素；中文字体、输入、两线、SVG/PNG；不是系统窗口截图 |
| kit-chart-metal-offscreen.png | 两个Kit LineChart共同Y域的真实离屏像素；无共享tooltip/键盘/分页声明 |
| native-smoke.*、native-cleanup-smoke.* | 实际AppKit窗口绘制/正常退出与修复前后清理；前者发现run后不执行，后者出现系统IMK日志，均据实保留 |
| probe-warm-raw.json、probe-warm-summary.json、probe-current-warm-measure.* | 最终同一GPUI二进制20次warm-process事件、CPU/RSS、短runtime清理与退出；非旧新对照/受控冷启动/帧呈现或完整性能验收 |
| probe-warm-measure.* | 较早一轮20次实验的命令成功记录，原始数据随后被当前轮重采覆盖；最终统计只看current命令与summary里的binary hash，不混用两轮数字 |
| final-production-unchanged.*、final-no-staged.* | git diff验证既有生产文件/root锁不变、无暂存 |

以下是**历史失败尝试**，后续修复已保存，不能删除失败后假称首次成功：

- `probe-build.*`：窗口title API错误；`probe-build-fixed.*` 后链接通过。
- `probe-tests.*`：AppKit在普通test线程初始化失败；`probe-main-thread-tests.*` 修正主线程后发现订阅事件需flush。
- `probe-ui-tests-fixed.*`：输入事件通过后遇逻辑像素/2x物理像素断言差异；后续真实Metal通过。
- `probe-final-clippy.*`、`probe-clippy-fixed.*`：Rust1.99新增lint；`probe-final-clippy-current.*` 为最终PASS。

`*.pid` 和未完成的重复权限输出已从本轮产物移除，不将过期PID当运行状态。没有录制真实IME/VoiceOver，也没有创建人工结果的虚假PASS。人工最短步骤和目标结果文件路径见 `../../gpui-acceptance.md`；P0整体仍BLOCKED。

恢复更新：`recovery-native-window-synthetic.png` 是本轮按窗口 ID 截取的真实合成数据系统窗口；`.result.json` / `.log` 记录权限只读探针、二进制 hash 与退出结果。VoiceOver 按用户指示 DEFERRED；其他原生人工项目 NOT_RUN。旧 warm summary hash 与当前 binary 不同，不混用归属；详细边界见三份文档的恢复更新。
