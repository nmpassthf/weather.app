# GPUI Third-Party Licensed Assets (`weather-renderer/gpui/3rdparty/`)

All non-WTFPL external assets used by the GPUI desktop renderer (excluding Cargo crates managed via `Cargo.lock`) are consolidated under `weather-renderer/gpui/3rdparty/` with their upstream license texts:

| Asset | Path | License | Upstream | Role in Weather GPUI |
| --- | --- | --- | --- | --- |
| **LXGW Neo XiHei (霞鹜新晰黑)** `v1.309` | `assets/fonts/lxgw-neo-xihei/LXGWNeoXiHei.ttf` | IPA Font License 1.0 (`LICENSE.md`, `LICENSE_CHS.md`) | <https://github.com/lxgw/LxgwNeoXiHei> | Primary Simplified Chinese body, sidebar, caption, and prose typeface |
| **Noto Sans SC** (subsetted static `Medium` / `SemiBold`) | `assets/fonts/noto-sans-sc/NotoSansSC-*.ttf` | SIL Open Font License 1.1 (`OFL.txt`) | <https://github.com/google/fonts/tree/main/ofl/notosanssc> | Medium (`500`) & SemiBold (`600`) Simplified Chinese display/section headings |
| **Outfit** (static `Light` / `Regular` / `Medium` / `SemiBold` / `Bold`) | `assets/fonts/outfit/Outfit-*.ttf` | SIL Open Font License 1.1 (`OFL.txt`) | <https://github.com/google/fonts/tree/main/ofl/outfit> | Display temperature (`Bold` 700), sidebar light temperature (`Light` 300), and `tnum` metrics |
| **Lucide Icons** (via `gpui-kit-assets`) | `licenses/lucide/LICENSE-LUCIDE` | ISC / MIT | <https://lucide.dev> | Toolbar and observation card vector icons |

## IPA Font License 1.0 — Restoring the Original IPA Font (§3.1.2)

`LXGW Neo XiHei` is a Derived Program based on **IPAex Gothic** (`IPAexゴシック`) distributed by the Information-technology Promotion Agency, Japan (IPA) under the [IPA Font License Agreement v1.0](https://moji.or.jp/ipafont/license/).

In accordance with Article 3, Paragraph 1, Item 2 of the IPA Font License Agreement v1.0, any recipient may voluntarily replace `LXGW Neo XiHei` with the original `IPAexGothic` font program (`ipaexg.ttf`) without recompiling:

1. Download the original **IPAexGothic (`ipaexg00401.zip` / `ipaexg.ttf`)** archive from the official IPA page: <https://moji.or.jp/ipafont/ipafontdownload/>.
2. Place `ipaexg.ttf` at `~/.weather/fonts/ipaexg.ttf` (or `%USERPROFILE%\.weather\fonts\ipaexg.ttf` on Windows, or point `WEATHER_IPA_FONT_PATH` to `ipaexg.ttf`).
3. Restart `Weather`: the application automatically detects and registers `IPAexGothic` as the primary UI body font in place of `LXGW Neo XiHei`. Removing that file restores `LXGW Neo XiHei`.
