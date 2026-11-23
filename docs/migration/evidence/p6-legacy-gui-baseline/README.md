# Original Tauri GUI — internal baseline

**BASELINE_READY means an inspectable real GUI payload exists, not runtime,
installation, rollback, licensing, signing, or P6 acceptance.** No application or
daemon was launched. This is not an official/releasable installer.

## Identity and retention

- Main checkout started clean on `feat/gpui` at
  `60c4384975b5ae0941210d41644374962b2ac1bd`; only this evidence directory is added.
- Built exact original source `3e9ba8cda3f75b67742f592d5698e4f9efabf8dc`, version
  **0.1.4**, using an independent local Git checkout, with no shared object inodes
  or alternates. Source and both Cargo/Bun locks remain unchanged.
- P6b's explicitly retained old target was checked: it is **daemon+tui only**, not
  a GUI baseline. Neither that target nor current-branch renderer/output was reused.
- Retained run (`R`): `/private/tmp/weather-legacy-gui-20261123-TE4ZJK`.
  App: `R/cargo-target/aarch64-apple-darwin/release/bundle/macos/Weather.app`.
  Optional archive: `R/Weather.app.zip`. Preserve this run before external temp
  cleanup; source, assets, full logs, scripts, and outputs are intentionally kept.
- Binary SHA256: `3654f92dae073708f45f09cc489804fb7490220fbdd42ad5cdacd5e76da63ed0`.
  ZIP SHA256: `dd3316c29e5b81d332b802978733eb1cc8f61634c9f6a186003b8bd7c80328fd`.
  Bounded file-level hashes, command exit codes and raw-log hashes: `results.json`.

## Actual chain and checks

Exactly **one** release GUI build ran, 2026-11-23 **12:01:39Z–12:03:09Z**, exit0;
Cargo reports 1m28s. Original `package.json`, `scripts/tauri.mjs`, Tauri config and
`beforeBuildCommand` (`tsc --noEmit && vite build`) supplied the build/bundle chain.
Bun1.3.14, Rust/Cargo1.99.1, macOS26.6.2 ARM64 and SDK26.5 were already installed.

```sh
# In the isolated original checkout's weather-renderer/gui directory:
bun install --frozen-lockfile --ignore-scripts --backend=copyfile
bun run tauri build --target aarch64-apple-darwin --features desktop \
  --bundles app --ci -- --offline --locked -vv
# Original macOS chain's optional archive operation, no new installer:
ditto -c -k --sequesterRsrc --keepParent "$APP" "$R/Weather.app.zip"
```

These commands ran under `R/build.sb`, based on the retained macOS-minimum
sandbox: network denied; writes to real `/Users/rei` (including Cargo/Bun caches)
and retained P6b directories denied. `R/env.sh` supplies isolated HOME/XDG/TMP,
Cargo home and fresh target; only existing Cargo registry cache/src/index are
linked read-only. Frontend packages came from existing cache; no tools, dependency
updates, lock changes, remote fetch, or current artifacts were used. `R/build.sh`
and `R/watch-build.py` preserve the actual invocation and 540s timeout; the owned
process group finished with no members remaining. Reproduction requires a **new**
isolated run/checkout with these same controls, not rebuilding into retained R.

| Static check | Observed result |
| --- | --- |
| Real GUI compile/link | PASS: actual rustc `weather_app` bin and `weather_app_lib` use gui+desktop; Tauri custom-protocol and Wry compiled; WebKit linked |
| Frontend/resources | PASS: original TS/Vite outputs; all three generated compressed HTML/CSS/JS byte sequences occur in the linked binary; original icon bytes match |
| Bundle | PASS: plist lint; Weather / dev.weather.desktop / 0.1.4; executable weather.app; optional ZIP CRC and all archived file hashes match |
| Mach-O/dylibs | PASS: arm64; 14 direct dependencies, all system paths, including WebKit |
| Minimum declarations | **Mismatch retained**: original Tauri plist10.13, actual Mach-O minos11.0/SDK26.5; no old-OS runtime claim |
| Actual signature | Linker ad-hoc only; plist unbound, no sealed resources, no TeamIdentifier; display exit0 |
| Strict bundle signature | **FAIL exit1**: “code has no resources but signature indicates they must be present”; not repaired/re-signed |
| Build warning | rust-objcopy cannot load @rpath/libLLVM.dylib during stripping; warnings recorded, real GUI linking/bundling still exit0; no tool repair/retry |

## Boundaries

GUI/Finder/visual/IME/native smoke, config/database/GUI-cache compatibility,
installation/services, upgrade/rollback, old macOS/Intel/Universal runtime,
DMG, Developer ID and notarization are **NOT_RUN**. Signature failure is an open
input to later authorized execution, not a passed gate. Both old and new source
versions are0.1.4; no higher-semver downgrade is established.

P6b's 11 recorded candidate hashes and retained old CLI hash still match. Current
`.gitignore`, ignored PLAN/.pi, Git configuration, source/locks and real user data
are untouched (apart from the separately requested external handoff artifact).
No license search/generator run: existing strict notices and prior22 gaps are
unchanged, and the current distribution gate remains closed. No binary/large log
is checked in; no push/merge/tag/release or native acceptance was attempted.
