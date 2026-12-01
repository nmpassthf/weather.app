# GPUI packaging and reproduction

Current build evidence: production-source commit
`31c3a0653202cb95222e0c23b47d6bfd3f9541bd` was fetched into a clean independent
checkout and built from an initially absent target. Offline ARM64 desktop compile
and local-dev app/ZIP/DMG packaging passed (2m29s compile); signature, DMG and
940-file payload/942-entry manifest verification passed. Standalone daemon-only
and TUI-only binaries were actually built in a separate initially absent target;
368 fingerprints and their selected trees contain no graphical packages. No
Weather executable was launched. This addresses the prior corrected empty-target
build evidence gap for this production source; archive byte determinism and
runtime acceptance are not claimed. Exact commands/hashes are in managed report
`69456b87-012b-4b78-82cc-ba2f2f1b39f3/p7/branch-cutover-implementation.md` and
its sibling `evidence/` (including the immutable checkout and build environment).
Later documentation/CI test-host edits do not change the built production inputs.

The `feat/gpui` branch uses GPUI for `gui`/`desktop`, `make bundle` and all platform
CI wrappers. The launcher moved to `weather-app/`. No frontend build or Tauri
adapter remains in the production workspace. `default=daemon` and
`desktop=daemon,tui,gui`; fixtures/profiler are explicit non-production options.
`gui-gpui`/`gui-tauri` Cargo aliases were removed. The CLI still accepts
`gui --renderer gpui`; `tauri` fails with an actionable removal/rollback error.

```sh
make bundle GPUI_PACKAGE_ARGS='--target aarch64-apple-darwin --output /absolute/new/output'
bash scripts/package-macos.sh --target aarch64-apple-darwin --output /absolute/new/output
# Optional development profile:
bash scripts/package-macos.sh --target aarch64-apple-darwin --profile dev \
  --output /absolute/new/bundle
```

All packaging builds use `--locked --offline --no-default-features --features
desktop`. Version comes from workspace Cargo metadata (0.1.4); no version bump or
publication was authorized. Original Weather / dev.weather.desktop / weather.app
identities, ZIP/DMG naming, CI artifact names, manifest fields and SHA256SUMS
semantics are preserved. The package manifest records renderer `gpui`, feature `desktop`, source commit
and artifact hashes. Default outputs are `target/release/bundle` (or the selected
Cargo target directory and profile). macOS bundles embedded assets, records Mach-O/dylib inventories,
rejects private build paths, strips only copied dev debug maps, ad-hoc signs,
and creates app/ZIP/DMG. Kit assets and RustEmbed receive matching embedding cfgs
in dev packages; application assertions remain enabled. No Developer ID/notarization.
Minimum declaration defaults to macOS 14; runtime macOS14 remains NOT RUN.
Universal still builds two real Rust targets, merges with lipo and signs afterward.

Packaging copies the project `LICENSE` into the payload. Dependency license audits,
notice manifests and license-completeness checks are not part of builds or CI.

For a correctly bound fresh build, commit scoped changes first, then use:

```sh
bash scripts/packaging/reproduce-clean-macos.sh /absolute/source/repo FULL_COMMIT \
  /absolute/initially-absent/run
```

The harness fetches the immutable commit through local Git transport into a clean
independent checkout, verifies no alternates/shared object inodes, uses an initially
empty target, records tools/environment/lock/source/artifacts, and statically checks
signature, DMG integrity and build-path leaks. It never executes Weather. Existing
cached dependencies and toolchain are prerequisites; archives are not claimed
byte-deterministic. Source, build, package and runtime acceptance remain separate.

Linux keeps real DEB/AppImage generation, GLIBC<=2.35 enforcement, symbol/dylib
inventories, relative rpaths and desktop/icon integration. Native prerequisites
include C/C++ tools, pkg-config, fontconfig/freetype, X11/XCB/xkbcommon,
Wayland and Vulkan SDK libraries; CI lists them explicitly. Packaging additionally
requires dpkg tools, patchelf, and **existing pinned** `APPIMAGETOOL` plus
`APPIMAGETOOL_SHA256`; no automatic download. The AppImage implementation bundles
resolved non-system libraries; glibc and hardware drivers stay on the host.
Ubuntu22.04, X11/Wayland/FUSE and driver/runtime compatibility remain NOT RUN here;
production distribution remains blocked by these unresolved gates.

Windows keeps MSVC/static CRT request, actual dumpbin inspection, portable tar
layout. `scripts/package-windows.ps1 -Format nsis` fails closed
until attributable old installer identity/InstallDir/MANUFACTURER/registry evidence
is supplied. `packaging/windows/nsis-hooks.nsh` preserves the exact original hook
bytes; its known unchecked preinstall-removal result is not approved for a new
installer. CI requests NSIS and portable; it cannot silently satisfy this contract
with portable alone or fall back to Tauri. Existing offline identity audit reads
pinned historical Git objects and requires an explicit archived CLI directory;
it installs nothing. Windows/SCM/install/upgrade/rollback/uninstall are NOT RUN.

Prior accepted bounded delivery: managed output
`98a0dcd3-4c8a-440b-9def-2e82cb97d1da/delivery/`, reports
`consolidated-closure-implementation.md` and `consolidated-closure-review.md`.
Their successful corrected build used an isolated incremental target; its final
empty-target reproduction was NOT DEMONSTRATED. Current cutover evidence belongs
only to `69456b87-012b-4b78-82cc-ba2f2f1b39f3/p7/` and does not overwrite it.
See [release/recovery](gpui-release.md) and [acceptance](gpui-acceptance.md).
