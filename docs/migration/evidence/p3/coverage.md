# P3 coverage — partial implementation, not stage acceptance

Platform: macOS 26.6.2 (25G83), Apple Silicon arm64, 2026-11-23.
Base: ce18610f018bc34a281b83aafec387844786ccf8, branch feat/gpui.

| PLAN ID (original meaning) | Implemented | Evidence / remaining acceptance |
|---|---|---|
| F01 启动、重试、缓存回显 | Bootstrap, today's cache, stale/failed/loading/empty, real refresh/retry. Corrupt GUI config surfaced; corrupt preferences preserved. | Unit tests; native.log, empty.log, bad-preferences.log, bad-config.log. Native retry interaction/slow-network matrix NOT_RUN. |
| F02 城市侧栏与摘要 | Config order, enabled list, current selection, session-only hide/restore, cache summaries; at most two concurrent summary reads. | Backend native.log observes real Beijing/Shanghai results; weather-window.png is initial Loading with zero sidebar stations, NOT Ready evidence. Actual pointer switching/hide NOT_RUN. |
| F03 实况与天气卡片 | Real temperature, feels-like, humidity, rain, pressure with historical fallback, wind, sunrise/set, comfort, first-day high/low; missing is 暂无. | DTO tests only; historical weather-window.png contains Loading / 暂无, not Beijing weather. Weather imagery/atmosphere polish still P5, not claimed complete. |
| F04 多日预报与预警 | Real day/night conditions, temperatures, wind, precipitation, publish time; alert level, inherited source/location, content/prevention. | DTO projection test only; no verified rendered alert screenshot. Narrow-window/date-label baseline comparison NOT_RUN; ISO provider dates preserved. |
| F05 AQI 与污染物 | AQI/category/level/primary pollutant/publish time; all six slots from presentation::air, no inferred pollutants. | Normal/missing/NaN/zero DTO tests. Native full-page inspection NOT_RUN. |
| F06 站点搜索/预览 | Real Kit Input, 220ms debounce, query+generation guard, cancel/join old reads, preview before add, duplicates disabled; close restores prior station. | Search ordering tests. Real native IME, search/add pointer and modal keyboard path NOT_RUN. Kit test-support feature attempted but resolver conflicts with optional gpui-fast/wgpu; no dependency/version changes retained. |
| F07 站点管理 | Separate draft; real add/delete/up/down/enable, explicit save; core returns full authoritative config; failures retain committed config. | Renderer mutation tests + targeted existing core tests. Actual native save/confirmation interaction NOT_RUN. |
| F10 气候常年值 | Period, month, average max/min °C, precipitation mm; explicit empties and wrapping text. | Real DTO test. Narrow-window native review NOT_RUN. |
| F12 状态、日志、配置 | Separate ready/connection/error; 40-entry activity; refresh status; read-only selectable/copyable TOML with recursive secret/proxy/endpoint/URL redaction (including multiline values). | Log bound/redaction tests. Native text selection/clipboard NOT_RUN. Raw log text intentionally not exposed; structured fetch/refresh outcomes retained. |
| F13 引擎控制与退出 | Kit alert confirmations for restart/stop, core methods only; ordinary owned-only close; cancel/join reads/summaries/diagnostics; await config mutation before core actualClosed/nativeLater quit. | Existing close gate + cancellation tests; native.log actual cleanup and exit 0. Real native confirm/cancel NOT_RUN; no stress claim. |
| F15 原生诊断 | Persisted debug toggles diagnostic state (not DevTools); no inert WebView menu. | Core setting accessor + real service API. Native toggle NOT_RUN. |

Theme (supporting P3; F14 not claimed): independent reviewed UiPreferencesStore, system/light/dark, system appearance observation; async persistence before UI changes. 14 existing preference tests cover malformed/unknown/future files and save failure. Legacy WebView localStorage is **not imported**; explicit manual selection compatibility boundary is visible in settings. Corrupt preferences are never overwritten. No new product preferences.

## Verification boundaries

- Historical `weather-window.png` captures this application's window only (CGWindow owner PID filter, screencapture -l). Independent visual review found initial Loading, zero sidebar stations and all weather fields 暂无; Beijing/Shanghai/weather/alerts were NOT rendered. Preserve the image as failure evidence. Backend logs alone do not prove UI delivery. R1 and the P3 gate remain OPEN until a new screenshot is visually verified; application size 1180x760 logical (minimum 920x620).
- Native isolated config/cache/DB/lock under a temporary directory, separate random localhost endpoints; own foreground daemon is reaped after SIGTERM -> Closing -> core Closed -> native quit. No user daemon stopped by test commands.
- An accidental `weather-app --help` GUI launch (launcher does not treat it as CLI help) was immediately terminated through its own GUI PID; no stop RPC was sent to any user daemon. Subsequent runs all use explicit gui renderer and isolated paths.
- The earlier accessibility query reported trust=false / AX -25211; that historical observation is not a current permission diagnosis. No permission requests/changes were made. Native button, focus, keyboard, IME and pressure/stress acceptance remain **NOT_RUN**. VoiceOver is explicitly deferred by the user, not PASS.
- Later P4 chart implementation is already committed and preserved; it does not establish P3 acceptance. P5 radar/image interactions are outside this repair.
- No provider/RPC/protobuf/engine DB/TUI business changes, no dependency upgrades, no second runtime. One small core public debug getter exposes existing validated config payload; corrupt config no longer silently uses launch fallback.

Native core builds are real root executable `target/debug/weather-app`, not the stale `target/debug/weather.app` file. Build commands use the existing launcher package name and do not rename/version/publish artifacts. `toml` is reused from the existing workspace version only for safe structured config redaction; lockfile adds the dependency edge, no package versions change. GPUI/native Quit gate source is unchanged.
