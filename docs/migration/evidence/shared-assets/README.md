# Shared GUI assets — scoped implementation checkpoint

Base: `fe1999aca20ee3093f7ebcd01debfcef7d9ceb7b` on `feat/gpui`.
This evidence and implementation belong to the same local commit (resolve with
`git log -1 --format=%H -- docs/migration/evidence/shared-assets`).
Executed offline on macOS ARM64, 2026-11-23. No GUI/daemon was launched.

## Contract and production paths

Ignored `PLAN.md` anchors: §4.1 line 154 shared `gui-assets`; §4.3 lines 192–210
feature/old-renderer coexistence; §4.4 lines 214–230 dependency ownership;
§7.3 line 363 existing artwork/fonts; P5 lines 447–449 single assets source,
old Vite path migration and cwd-independent embedding; §9.1 lines 495–496
resource/source inventory; §10.2 line 565 daemon/TUI isolation.

- Move 66 existing SVG/PNG/ICNS/ICO/XML files without byte changes into
  `weather-renderer/gui-assets/`, with generated icons in `bundle-icons/`.
  `asset-sha256.json` records old/new paths and base SHA256 values. No copied
  asset directory remains. README preserves ownership and describes sources.
- GPUI `run_with_mode -> application.with_assets(Assets) -> Preview::render ->
  img(assets::LOGO) -> AssetSource::load -> include_bytes!(gui-assets/brand/logo.svg)`.
  Preserve `weather/icon.png` embedding/key; list both project paths. Unknown
  paths retain Kit handling. Kit component SVGs remain dependency-provided;
  fonts remain OS-provided. No new fonts, synthetic weather or fixture enablement.
- Legacy `main.ts -> assets.ts -> static ?url imports -> shared source -> Vite
  fingerprint/inline output -> Tauri frontendDist`; missing files fail bundling.
  Vite dev fs allowlist includes the sibling shared directory.
- Tauri `bundle.icon`, independent macOS/Linux `cp`, P0's isolated include paths,
  and notice inventory all point to the same moved files. macOS layout test
  compares bundled ICNS bytes to this source. Existing inline HTML symbols remain
  markup; no invented external icons. No CI/minOS/default-renderer changes.
- No Cargo manifests/lock or external dependency versions/sources/checksums
  changed. No crate needed for a shared directory plus compile-time embedding.

## Reproduce / results

From repository root, use existing Cargo cache and frontend node_modules:

```sh
python3 -m unittest discover -s scripts/packaging -p test_shared_assets.py
python3 -m unittest discover -s scripts/packaging -p test_package_macos.py
python3 -m unittest discover -s scripts/packaging -p test_generate_notices.py
cargo check --locked --offline -p weather-app --no-default-features --features gui-gpui
cargo test --locked --offline -p weather-gpui --lib assets::tests
cargo check --locked --offline -p weather-app --no-default-features --features gui-tauri
(cd weather-renderer/gui && bun test tests/assets.test.ts && bun run build)
cargo tree --locked --offline -p weather-app --no-default-features --features daemon,tui --prefix none --format '{p}'
cargo tree --locked --offline -p weather-app --no-default-features --features gui-gpui -e features
bash -n scripts/package-macos.sh scripts/package-linux.sh
cargo fmt --all -- --check
git diff --check
```

PASS: shared-source tests 4/4 (all 66 hashes, no old copies, real renderer/bundle
references, Rust include-byte compile success and each missing input fails in
a temporary mirror, Vite actual emitted logo bytes and missing-logo failure).
PASS: mock macOS packaging 5/5; notices 9/9 (no extra sourcing); GPUI assets 2/2;
old frontend assets 3/3; real old frontend TypeScript/Vite build; both renderer
checks; shell syntax, fmt and diff checks. Temporary fixtures never modify or
hide real source assets. Missing-input failures are deliberate assertions.

The built Rust asset test executable was also run from `/tmp`: 2/2 PASS,
37.03 seconds. Reproduce with the test binary reported by `cargo test` and
`(cd /tmp && /absolute/path/to/that/binary assets::tests)`. This is AssetSource
lookup/cwd validation, NOT native display acceptance.

Dependency-tree package-name inspection: daemon,tui enables no `weather-gpui`,
`gpui-*`, `tauri*`, `wry*`, or `weather-gui-core` package. Production gui-gpui
feature tree contains no `feature "gui-fixtures"`. Root Cargo.lock SHA256 is
identical to base. Ignored PLAN.md hash unchanged; index clean before staging.

### Actual failures and fixes

1. Initial ad hoc headless substring assertion falsely matched `tauri` in the
   launcher filesystem path `src-tauri`; switched to `--prefix none --format
   '{p}'` and exact package names. Correct check PASS, no graph change.
2. First temporary Vite test failed because macOS `/var` versus `/private/var`
   aliases made Rollup's emitted file name escape its root. Canonicalized the
   temporary root via `Path.resolve()`; 4/4 tests PASS on rerun. Production build
   had already passed; no product workaround added.
3. First foreign-cwd invocation shared a 30-second tool budget with other checks
   and was timed out (one test printed PASS). Retried alone with a 60-second
   budget: both tests PASS. Do not count the interrupted run as a pass.

## NOT_RUN / limits

NOT_RUN: native window/image appearance, font/CJK fallback, DPI, accessibility,
GUI/daemon launch, permissions/lock-screen checks, Vite dev-server interaction,
real signed/installable packaging, cross-platform runtime/old minimum OS,
P0 native probe, workspace-wide matrix/clippy, CI/release/push/merge/tag.
Packaging tests use mocked tools and are not release-artifact acceptance.
Existing notice completeness gaps are unchanged and are not repaired here.
No network access, external dependency update, or system changes. Independent
review remains required; this checkpoint is not P5-wide visual acceptance.
