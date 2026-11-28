The GUI and TUI share the same configuration, cache, and engine protocol.

![GUI screenshot](docs/README/gui.png)

![TUI screenshot](docs/README/main.png)

Weather uses one executable for GPUI desktop, TUI and daemon modes. It supports
station search/management, forecasts, alerts, temperature history, radar images,
local caching and background refresh through the existing weather engine.
The screenshots are historical; current native visual acceptance remains open.

```sh
weather.app                  # TUI in a terminal; GUI on desktop launch
weather.app gui              # GPUI
weather.app tui once
weather.app tui --format json once
weather.app daemon status
```

Renaming/symlinking to `weather-daemon`, `weather-tui` or `weather-gui` selects
that mode. `gui --renderer gpui` remains compatible (including `--renderer=gpui`);
`gui --renderer tauri` fails explicitly before initialization. The transitional
Cargo features `gui-tauri` and `gui-gpui` were removed; use `gui` or `desktop`.
Daemon/TUI arguments are forwarded unchanged.

Engine configuration defaults to `~/.weather/config/weather.toml`; TUI/daemon
accept `-c/--config`. Existing GUI config/cache paths and all `WEATHER_*` overrides
retain their semantics. GUI appearance preferences use separate
`weather-gui-ui.toml`. An upgrade directly from an old WebView release requires
manual theme selection; existing exported preferences are retained.

Build with stable Rust and the native SDK/compiler for the platform. GUI uses
GPUI Kit 0.10.0 and its pinned GPUI pre 0.3.12 backend. Bun, Node, Vite and WebView
build tools are no longer needed. On macOS install Xcode Command Line Tools;
current build validation targets Apple Silicon. The minimum declaration is macOS
14, whose runtime remains NOT RUN. Linux X11/Wayland/Vulkan/font dependencies and
Windows MSVC requirements are documented in [packaging](docs/migration/gpui-packaging.md).
Other platform implementations remain available; compatibility is not established
by the macOS build.

```sh
cargo build --locked -p weather-app                    # daemon (default)
cargo build --locked -p weather-app --features tui     # daemon + TUI
cargo build --locked -p weather-app --features gui     # daemon + GPUI
cargo build --locked -p weather-app --features desktop # daemon + TUI + GPUI
cargo run --locked -p weather-app --features desktop -- gui
```

The launcher is [weather-app](weather-app/Cargo.toml). GUI business services,
provider/protocol/database and TUI implementations retain their existing roles.
Fixtures/profiler remain explicit non-production features.

`make` / `make bundle` invokes the platform GPUI packaging script; `make
bundle-gpui` is a compatibility alias. Outputs default to `target/gpui-candidate`.
Strict packaging refuses missing original notices; release/CI currently remains
blocked. An explicitly selected local macOS dev candidate is **DO NOT DISTRIBUTE**;
see the guards and reproduction commands in [packaging](docs/migration/gpui-packaging.md).
`make gui`, `make tui`, `make musl-tui` retain single-binary variants and checksums
under `target/release-artifacts/<target>/<variant>`. musl requires its Rust target
and C compiler (`MUSL_TARGET`/`MUSL_CC`). Raw binaries are not packaged releases.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
python3 -m unittest discover -s scripts/packaging -p 'test_*.py'
```

Known strict-Clippy and formatting failures, runtime/install/upgrade/rollback/
uninstall/visual/performance gates and the user's pagination decision are recorded
in [acceptance](docs/migration/gpui-acceptance.md). The branch cutover is authorized;
complete migration and release acceptance are still open. Local build/test success
does not authorize publication. Roll back using the earlier release or preserved
commit described in [release/recovery notes](docs/migration/gpui-release.md).

License: WTFPL. Dependency originals and unresolved grants are inventoried separately.
