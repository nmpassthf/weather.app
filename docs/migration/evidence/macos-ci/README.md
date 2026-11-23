# macOS GPUI CI 与本机原生证据接线

Base: `c2d481c7154c0583ed6127366ffd007e4c48155a`，`feat/gpui`，开始时 worktree/index 干净。
实现修订以 `git log -1 --format=%H -- .github/scripts/check-gpui-macos.py` 定位。
本轮仅补 CI/证据接线；不代表 P6 或完整迁移完成，不切默认 renderer、不更新依赖。

## 实际缺口与条款映射

| PLAN 条款 | 已有事实 / 本轮最小补线 |
|---|---|
| §4.3 (192–208) feature、单包隔离、双 renderer | manifests 与 fixture 入口已成立，不改 Rust；保留原 macOS desktop/Tauri job，新增独立 `gpui` job |
| P6 (464), §10.1 (535–545) | 旧 macOS 仅 desktop check；新增 default / daemon+tui / daemon+Tauri / daemon+GPUI build / daemon+tui+GPUI / workspace all-features check；launcher+GPUI all-targets/all-features clippy；core/GPUI lib 与生产/fixture launcher 测试 |
| §10.2 (565–568) | `-p weather-app --no-default-features --features daemon,tui` check/tree；按 package 名校验图形包，空树/缺 launcher/图形包均失败；旧 Linux musl job 原样保留 |
| §10.3 (574–581) 分层/不可伪造 smoke | 编译与无窗口测试产物标记 non-graphical；`native_status=NOT_RUN`, `native_gate=OPEN`；原生入口明确需要获授权的当前本机操作 |
| §6 (316), P6 (465–468), §13 (644–659) | `native-acceptance.md` 记录平台/架构/修订、步骤/期望/实际/日志截图引用及 PASS/FAIL/NOT_RUN；未满足门 OPEN，既有 VoiceOver DEFERRED 保留 |

其他现有 CI（Linux fmt / workspace test / frontend / musl，Windows，以及旧 macOS job）
全部保留；未删除、缩小或标记忽略任何检查。新增 job 不改变分支保护设置。
本轮不追加其它平台硬门槛，不调整最低系统、Rust MSRV 或依赖解析。

## 使用与产物

`.github/workflows/ci.yml` 已调用 `ci-macos.yml`，因此无需改上层触发器。
新 job 继续 `macos-15`，运行 `.github/scripts/check-gpui-macos.py`；不调用 `cargo run`、
P0 图形探针、安装器或 GUI，也不把 hosted 平台等同当前本机。

```sh
python3 -m unittest discover -s .github/scripts -p test_check_gpui_macos.py
python3 .github/scripts/check-gpui-macos.py --output target/gpui-ci/checks
# 仅有意执行的窄检查（其余 NOT_RUN），禁止覆盖已有非空证据目录：
CARGO_NET_OFFLINE=true python3 .github/scripts/check-gpui-macos.py \
  --only headless-isolation --output target/gpui-ci/new-headless-run
```

每次 `results.json` 保存真实 OS/架构/源码修订/dirty 状态、时间、CI run/attempt、
Cargo 离线/target 环境、完整命令、实际退出码、日志路径；每条命令单独 `.log`。
命令非零或 tree 断言失败立即令脚本非零，剩余检查 NOT_RUN。工具缺失记录
NOT_RUN/null 退出码与原因，脚本仍非零。运行中的中断不会被预先标 PASS。
部分 `--only` 成功仅表示 selected scope，未执行检查仍 NOT_RUN。

`actions/upload-artifact@v4` 的 `always()` 收集 `target/gpui-ci/checks/`（包括失败时日志、
JSON 与原生记录模板），名称含 run id/attempt，缺产物为 error；没有 continue-on-error、
吞退出码或忽略测试。GitHub 的 workflow 日志另保留 recorder 自测输出。
artifact 只含验证结果，不上传可分发二进制/安装包或生产数据。

## 本轮实际验证（2026-11-23）

环境：macOS 26.6.2 / Darwin arm64。仅使用已安装 Python/Ruby/Cargo，不下载/安装工具。
命令、退出码、摘要见 `validation.txt`；本地完整输出保留于 ignored
`target/gpui-ci/local-validation/` 与 `target/gpui-ci/final-headless/`。

- Recorder 8 个回归测试 PASS：保留真实非零码/日志；空树、图形污染即使退出 0 仍失败；
  精确包名避免 src-tauri 路径误报；缺工具 NOT_RUN；fail-fast/选择范围不抹平未执行项；
  错平台不执行；不覆盖旧结果；native 永远不由脚本变 PASS。
- 实际离线 headless tree PASS，cargo exit 0，无图形包；非 workspace 全构建。
- Ruby 标准库 YAML 解析/旧 job 不变/新 runner/always artifact/缺产物失败结构检查 PASS。
- Python 源码编译、`git diff --check` PASS；保护文件哈希不变。

复用而不重跑：`../gui-fixtures/README.md` 的显式 feature/11 场景/production opener 隔离；
`../shared-assets/README.md` 的 GPUI/Tauri 构建/资产测试；
`../p2-integration/README.md` 的 feature 与关闭逻辑原始范围。
这些历史通过只覆盖各自修订；不伪称本轮执行，也不代替 native 结果。

## NOT_RUN / 保留门

- 远程 workflow、新增完整 CI 命令矩阵及新 job hosted 运行：NOT_RUN。未触发远程流程。
- actionlint/shellcheck 未安装：NOT_RUN；本轮没有 shell 脚本改动，YAML 用已安装 Ruby 校验。
- GUI 窗口/真实 IME/焦点/键鼠/截图/权限/锁屏/安装升级回退/服务生命周期/性能：NOT_RUN。
- 本机原生入口与真实结果填报见 `native-acceptance.md`；已有未满足门继续 OPEN；
  P0/P2 旧 native logs、P6a 旧打包结果不外推为当前修订通过。
- 无用户配置/数据/服务变更，无 PLAN/.pi/.gitignore 修改，无 push/tag/merge/release。
- 独立 reviewer gate 仍待主会话执行；本报告不是自行通过审查。
