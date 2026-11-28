# P6a local GPUI candidates (not phase acceptance)

## Delivery checkpoint — 2026-11-28

- Managed evidence root: `98a0dcd3-4c8a-440b-9def-2e82cb97d1da/delivery/` under
  the current session's `subagent-artifacts/outputs`; sole report:
  `consolidated-closure-implementation.md` (artifact paths/hashes and commands).
- Actual ARM64 dev app/ZIP/DMG: `candidate/`, source
  `a3053c353b9238d940eb587c940a79b11cfb72e7`, clean independent Git checkout,
  isolated build output. Ad-hoc signature, DMG integrity, file hashes, embedded
  106 Kit icons + 10 project inputs and private-path scans PASS. Two failed
  build attempts remain in evidence; corrected candidate reuses only this
  batch's isolated target, not a previous accepted binary. No byte-determinism claim.
- License inventory: 530 packages; 913 original documents plus 19 exact upstream
  declarations; **22 gaps remain OPEN**. Strict CLI and strict release packaging
  both exit 1 before build; only explicit local/dev mode creates this candidate.
  Modern objc2 grants remain absent; exact mac/seahash source archives also lack
  grant files; pathfinder_geometry exact commit returned 422/404. No substitutes.
- 41 packaging/resource tests and 8 non-native launcher dispatch tests PASS.
  Standalone daemon and standalone TUI builds PASS in a separate target; selected
  trees and 430 build fingerprints contain no GPUI/Tauri/Wry. Neither was launched.
- Six pre-existing strict-clippy diagnostics remain (daily/recent/chart/weather
  view); baseline fmt fails only at fixtures.rs:424. Optional renderer lint cleanup
  deferred rather than widening this delivery patch. Application Rust is unchanged.
- Runtime/install/upgrade/rollback/uninstall, broader IME/a11y/lifecycle/visual/
  performance and release-license gates remain OPEN; other platforms NOT RUN.
  Windows NSIS remains fail-closed. Human-pagination USER ACCEPTANCE is separately
  recorded in gpui-acceptance.md; empirical pagination is NOT DEMONSTRATED.
  No P7/default switch, Tauri deletion, signing credentials or publication.

Keep `make bundle` / legacy CI Tauri defaults. Explicit GPUI entry (no Bun):

```sh
make bundle-gpui GPUI_PACKAGE_ARGS='--target aarch64-apple-darwin --output /tmp/weather-candidate'
# Development-layout candidate, not a release/performance measurement:
./scripts/package-macos.sh --target aarch64-apple-darwin --profile dev --output /tmp/weather-dev-candidate
./scripts/packaging/test-selectors.sh
```

All builds use existing dependencies with `--locked --offline`. Version is Cargo
metadata's `weather-app` version. macOS preserves Weather/dev.weather.desktop/
weather.app, bundles icon, candidate notice and license, audits system-only dylibs,
records Mach-O commands, remaps build paths and rejects checkout-path leaks, locally ad-hoc signs the completed app, then creates ZIP
and DMG with checksums. No Developer ID, notarization, certificate installation or
publication. Minimum declaration defaults to macOS 14; older-system runtime is OPEN.
Universal builds two real Rust targets, lipo merges, then signs. No Cargo pseudo-target.
Kit icons and Metal shaders are embedded by locked upstream code; the dev package
build disables debug assertions only for `gpui-kit-assets` and its `rust-embed`
runtime (their cfg-gated iterator types must agree) so RustEmbed includes icon
bytes instead of consulting a registry checkout. Copied dev payloads have
debug-map information stripped before signing, not the original Cargo binary.
Text uses platform font fallback. No cwd adjustment or launcher wrapper is needed
for these resources.
No daemon or service hooks are added to macOS packaging; executable dispatch stays intact.

Linux entry: `scripts/package-linux.sh --target x86_64-unknown-linux-gnu`. Requires
existing dpkg tools plus pinned local `APPIMAGETOOL` and `APPIMAGETOOL_SHA256`; no
network/download bootstrap. Builds actual AppDir/AppImage and DEB with desktop/icon,
GLIBC <=2.35 check, GLIBCXX inventory and resolved DEB library dependencies. AppImage
bundles resolved non-system libraries with relative rpaths, excluding libc and
hardware-specific Vulkan/OpenGL/DRM drivers. AppImage
system dependencies remain explicit in dependencies.txt; clean-host execution,
X11/Wayland/FUSE and Vulkan driver compatibility remain OPEN, not portable-certified.

Windows entry (PowerShell 7): `scripts/package-windows.ps1 -Format portable`.
MSVC only, static CRT request plus dumpbin inventory; no service mutation. `-Format
nsis` intentionally fails: actual legacy InstallDir and uninstall registry identity
have not been verified from an old installer. Product name/bundle ID alone cannot
establish those values. Existing `.github/scripts/bundle-windows.ps1` and Tauri NSIS
per-machine configuration/hooks stay untouched. Independent NSIS migration, hook
failure semantics and real upgrade compatibility are OPEN, not permanently waived.

Do not install to real /Applications or modify LaunchAgents/system services for this
bounded candidate check. Safe copy/remove testing under a temporary installation
prefix is filesystem-layout regression only, not Finder/GUI/install acceptance.
A real pre-GPUI build is necessary for old-version config/cache rollback claims.
P3/P4/P5/P6 native visibility, IME, focus, performance and daemon ownership gates stay
OPEN; CLI or package-creation success cannot satisfy them. Do not publish this candidate.

Dependency license/notice completeness must be reviewed before release; the
strict default refuses missing original texts. An explicitly authorized isolated
**local development candidate only** may be generated while gaps remain:

```sh
CARGO_TARGET_DIR=/absolute/fresh/build-target ./scripts/package-macos.sh \
  --target aarch64-apple-darwin --profile dev --allow-incomplete-notices \
  --output /absolute/fresh/local-candidate
```

This opt-in is rejected for release profiles, non-macOS targets and CI. It does
not waive license delivery: bundled notices and top-level `manifest.json` retain
all gaps and `notices_complete=false`; `CANDIDATE.txt` prominently prohibits
distribution/publication. The CI wrapper additionally rejects incomplete or
non-release manifests. Exact objc2 declarations (including upstream SDK caveats)
are delivered as declarations only, never represented as recovered grants.
Notice generation remains entirely offline; acquisition is separate and explicit.
The manifest records version/target/features, source commit/dirty state, lock,
per-file/artifact hashes and unexecuted runtime gates; SHA256SUMS covers it too.

`reproduce-clean-macos.sh SOURCE FULL_COMMIT NEW_DIRECTORY` retains strict release
behavior. Its optional fourth `--allow-incomplete-notices` argument selects this
local dev path from an independent immutable checkout/fresh target. It no longer
executes the application even for `--version`; provenance uses static metadata.
Neither reproducible build steps nor ZIP/DMG creation prove byte-determinism,
license clearance, runtime compatibility, installation or stage acceptance.

CI wrappers accept `WEATHER_RENDERER=gpui` explicitly on macOS/Linux, retain the
existing manifest fields and checksum semantics, and default to Tauri. Windows CI
rejects GPUI explicitly until independent NSIS identity migration is implemented;
it must not silently produce a Tauri bundle for an explicit GPUI request.
