# GPUI shell / weather application wiring — partial, static only

Base `fab0dcb6d9c05eb6d3a4d03a5c5b9ad046288c29`; authority Tauri object
`3e9ba8cda3f75b67742f592d5698e4f9efabf8dc`. No dependency, launcher,
packaging, service, RPC, database, TUI or retained Tauri edits.

## Production mapping

- `legacy_style.rs`: CSS logical-pixel viewport clamps/1050–820–560 breakpoints,
  light/dark and weather override tokens, sRGB alpha mix, exact font weights,
  weather image offsets, System→Dark→Light→System.
- `lib.rs`: 12/62px shell/topbar, 36px shared logo, two-line brand, connection
  pill, theme/search/manage/more order, existing business callbacks; independent
  sidebar/page scroll, 1140px content cap, visible-station empty state, retry and
  sticky-error paths. Initial 1180×760/minimum 920×620 unchanged.
- `station_views.rs`: 224px navigation, selected indicator, real summary/fallback
  and normalized forecast units, add-city action. Session hide/show moves to
  management without changing save-draft or Hidden/Reload command semantics.
- `weather_view.rs`: DTO-driven hero, eight ordered metrics, pressure fallback,
  alert origin/location deduplication, actual forecast count or six loading
  placeholders, local-day labels, horizontal forecast scroll, AQI/six pollutant
  slots with original units/missing values. Search preview projection retained.
- `assets.rs`: original shared weather/empty artwork and seven exact Tauri symbol
  bodies as standalone SVGs; existing Kit asset fallback retained.
- Existing Charts entity, subscriptions/pagination, full-width chart viewport,
  image resources/viewer and climate data remain. Air is half-width; chart slots
  are deliberately not split/recreated in this batch.

## Verification (offline, no GUI)

All final commands exit 0; raw logs: `target/ui-shell-20261124/` (untracked build output).

- `cargo check --offline --locked -p weather-gpui --lib`
- `cargo check --offline --locked -p weather-gpui --lib --features gui-fixtures` (compile only)
- `cargo clippy --offline --locked -p weather-gpui --lib --tests -- -D warnings`
- `cargo test --offline --locked -p weather-gpui --lib parity_tests`: 6 passed.
- `cargo test --offline --locked -p weather-gpui --lib legacy_style::tests`: 3 passed.
- `cargo test --offline --locked -p weather-gpui --lib weather_view::`: 7 passed,
  including original projection regressions and production pressure/AQI tests.
- `cargo test --offline --locked -p weather-gpui --lib assets::`: 3 passed.
- `cargo test --offline --locked -p weather-gui-core --lib presentation::tests::typescript_goldens_all_94_inputs_and_134_calls`: 1 passed.
- `cargo fmt --all -- --check`; `git diff --check`; static protected-file and
  seven artwork/symbol identity assertions passed.

Bounded failed iterations: parser delimiter; BoxShadow inset/preview call
adaptation; wildcard GPUI `test` macro import; needless test struct update. Fixed.
Asset listing test initially timed out after 180s (no exit code returned by tool):
repeated Kit debug-directory scans; own namespace bypass fixed it, rerun passed.
No GUI/daemon, graphical harness, screenshot, input automation, permissions,
network, real config/cache access, release build or broad matrix run.

## OPEN — not visual acceptance

This is **partial production wiring**, not completion of the full first batch or
1:1 visual acceptance. Missing: layered radial/isobar/masked background;
backdrop blur/saturation; three-stop hero gradient, rotated decoration, clipped
outer ring/drop shadow; exact letter spacing/font-synthesis/fallback metrics;
full hover/press/focus/tooltip choreography, some shadows and disabled states;
complete ≤820 body-scroll/≤560 layout parity and accessibility preferences.
The locked GPUI Background has two stops and TextStyle no letter spacing;
minimal follow-up is app-scoped native drawing/material/text adaptation, reviewed
before replacing those effects, not another generic component library/WebView.
Charts remain together full-width below the half-width air card pending separate
chart-slot work; complete chart/radar/modal skins are later batches.
Native 1:1, macOS14 runtime, F matrix and overall migration gate remain **OPEN**.
