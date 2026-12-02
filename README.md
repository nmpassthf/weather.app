# Weather App

Weather App is a cross-platform weather client written in Rust. It ships as one
BusyBox-style `weather.app` executable with daemon, terminal (TUI), and native
GPUI desktop interfaces.

Weather data comes from the NMC provider and is served through a local engine.
The GUI and TUI share the same configuration, cache, and engine protocol.

![GUI screenshot](docs/README/gui.png)

![TUI screenshot](docs/README/main.png)

## Features

- One executable for native GPUI desktop, TUI, and daemon modes.
- Hardware-accelerated desktop GUI for Linux (Ubuntu 22.04+), macOS 14+, and Windows 10+.
- Interactive TUI and one-shot text or JSON output.
- Station search, visibility management, multi-day forecasts, alerts, radar viewer, and up to 1-year temperature history.
- Local SQLite caching, background refresh, proxy support, and stale-data fallback.
- `systemd` user service on Linux and Windows SCM system service installation.

The executable selects its interface from the launch environment:

```sh
weather.app                  # TUI in a terminal; GUI on desktop launch
weather.app gui              # Explicit native GPUI desktop
weather.app tui              # Explicit interactive TUI
weather.app tui once         # One-shot weather output
weather.app tui --format json once
weather.app tui --about      # Print TUI and Core open-source dependencies
weather.app daemon status    # Control the local engine
```

Renaming or symlinking the executable to `weather-daemon`, `weather-tui`, or
`weather-gui` selects that mode directly.

Engine configuration defaults to `~/.weather/config/weather.toml` (override with
`-c/--config <path>` or `WEATHER_CONFIG`). GUI settings and theme preferences are
stored alongside it in `weather-gui.toml` and `weather-gui-ui.toml`.

## Build

Requirements:

- Stable Rust toolchain (`rustfmt`, `clippy`).
- Platform native SDK / libraries for GPUI builds:
  - **Linux (Ubuntu 22.04+ / `glibc >= 2.35`)**: `build-essential`, `pkg-config`,
    `libfontconfig1-dev`, `libfreetype-dev`, `libxkbcommon-dev`, `libxkbcommon-x11-dev`,
    `libx11-xcb-dev`, `libxcb1-dev`, `libxcb-randr0-dev`, `libxcb-render0-dev`,
    `libxcb-shm0-dev`, `libxcb-xinput-dev`, `libxcb-xkb-dev`, `libxcb-shape0-dev`,
    `libxcb-xfixes0-dev`, `libwayland-dev`, `libvulkan-dev` (plus `dpkg-dev`,
    `patchelf`, `libfuse2`, and `appimagetool` when building `.deb`/`.AppImage` bundles).
  - **macOS (14.0+)**: Xcode Command Line Tools.
  - **Windows (10+)**: MSVC Build Tools (plus NSIS `makensis` for `-Format nsis` installers).
- [Optional] `musl-tools` and `x86_64-unknown-linux-musl` Rust target for static terminal builds.

No Node.js, Bun, Vite, or WebView toolchain is required.

### Default bundle

The default Make target builds an installable desktop bundle (`daemon` + `tui` + `gui`)
for the host platform:

```sh
make
# Equivalent:
make bundle
```

Outputs are written under `target/<profile>/bundle/` (or `target/<target>/<profile>/bundle/`):
- **macOS**: `Weather.app`, `Weather.app.zip`, `Weather_<version>_<target>.dmg`
- **Linux**: `Weather_<version>_<arch>.deb`, `Weather_<version>_<arch>.AppImage`
- **Windows**: `weather-windows-<arch>.tar.gz` (portable) or `Weather_<version>_<arch>-setup.exe` (`-Format nsis`)

### Single-binary variants

Make can also produce optimized single-file releases alongside `LICENSE`,
`THIRD_PARTY_NOTICES.txt`, and `SHA256SUMS` under
`target/release-artifacts/<target-triple>/<variant>/`:

```sh
make gui         # Current platform: daemon + GUI
make tui         # Current platform: daemon + TUI
make musl-tui    # x86_64 Linux musl: static daemon + TUI
```

GitHub Actions publishes the latest installable bundles after a successful
`master` build:

- `weather-linux-x86_64-latest`
- `weather-windows-x86_64-nsis-latest`
- `weather-windows-x86_64-tar-latest`
- `weather-macos-universal-latest`
- `weather-macos-aarch64-latest`

## Development

Use Cargo directly when developing or testing individual features:

```sh
cargo build --locked -p weather-app                    # daemon (default)
cargo build --locked -p weather-app --features tui     # daemon + TUI
cargo build --locked -p weather-app --features gui     # daemon + GPUI
cargo build --locked -p weather-app --features desktop # daemon + TUI + GPUI
cargo run --locked -p weather-app --features desktop -- gui
```

### Checks

Run the workspace and packaging checks before submitting changes:

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
python3 -m unittest discover -s scripts/packaging -p 'test_*.py'
bash scripts/packaging/test-selectors.sh
```

### Background Service

Install the daemon as a Linux `systemd` user service:

```sh
weather.app daemon service install systemd
```

Windows service installation requires an elevated terminal:

```powershell
weather.app.exe daemon service install windows --system
```

## License

WTFPL (see [LICENSE](LICENSE)). Third-party assets and notices specific to the
GPUI desktop renderer are maintained under
[weather-renderer/gpui/3rdparty/](weather-renderer/gpui/3rdparty/README.md).
