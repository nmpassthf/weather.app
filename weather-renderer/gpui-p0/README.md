# P0 最小实验

这是独立 Cargo workspace（不加入生产 workspace、不改 launcher/features），锁定 `gpui-kit = "=0.10.0"`。实验只读内嵌合成夹具及项目资产，不调用引擎、不读取或写入用户配置/缓存。`legacy-tauri` 仅把现有 Tauri adapter 链入同一可执行文件以检验冲突，绝不调用它。

从仓库根目录运行：

```sh
cargo build --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml
cargo run --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml
cargo build --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml --all-features
cargo test --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml --test probe
cargo clippy --locked --manifest-path weather-renderer/gpui-p0/Cargo.toml --all-targets --all-features -- -D warnings
```

窗口显示中文输入、温度双序列、历史前插、横向滚动、SVG 雷达和 PNG 图标，以及 Tokio oneshot 回复。图表是最小自绘折线，非 P4 插值、固定轴、生产分页或 tooltip 的实现。`WEATHER_P0_QUIT_AFTER_MS=1500` 可自动正常退出；默认不自动退出。诊断只输出事件和合成输入文本，日志不得用于记录私人输入。

`tests/probe.rs` 使用真实 Apple 字体系统和 Metal 离屏 renderer；`harness=false` 使 AppKit 在进程主线程初始化。模拟 composition 调用控件的文本协议，测试焦点/语义/键盘/滚轮/日期锚点，并保存真实 GPU 像素。该测试不驱动系统输入法、候选窗或 VoiceOver。截图不是屏幕截取，不需要屏幕录制权限。

```sh
bun weather-renderer/gpui-p0/tools/fixtures.ts
swift weather-renderer/gpui-p0/tools/native-permissions.swift
python3 weather-renderer/gpui-p0/tools/record.py NAME COMMAND ARG...
python3 weather-renderer/gpui-p0/tools/measure.py
```

`fixtures.ts` 从基线 `bridge.ts` demo 确定性生成十一类合成数据；不执行它的 IPC 适配代码。它是测试输入，不是真实天气或第二套业务 DTO。`record.py` 将完整 stdout/stderr、命令、退出码和耗时保存到 `docs/migration/evidence/p0/`。`measure.py` 运行 20 次 warm-process 实验，记录代理里程碑、RSS/CPU 样本、退出与清理；不会清空系统缓存。它不满足旧/新同夹具、冷/热分开的完整性能验收，也不应据其数值承诺收益。

实际 P0 结果、失败、人工步骤及未测项见 [baseline](../../docs/migration/gpui-baseline.md)、[compatibility](../../docs/migration/gpui-compatibility.md)、[acceptance](../../docs/migration/gpui-acceptance.md)。P0 完整验收仍有原生人工与性能缺口；恢复更新见上述文档。用户已指示 VoiceOver 延期并继续 P1a 依赖下沉，不代表 P0 全部通过。
