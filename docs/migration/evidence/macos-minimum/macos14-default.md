# GPUI macOS 14 default — narrow update (2026-11-24)

- User requirement: “最低只需要兼容 macOS 14”. This explicitly supersedes the previous macOS 11 default for GPUI packaging; `plan.md` and historical macOS 11 build evidence remain unchanged.
- Base: `feat/gpui` at `2a2e3587547fedd5e4f4a7e8eba6b21faec9d838`, initially clean worktree/index.
- `scripts/package-macos.sh` now exports `MACOSX_DEPLOYMENT_TARGET=14.0` by default. The existing exported value still feeds both the Cargo build environment and `LSMinimumSystemVersion`.
- `.github/scripts/bundle-macos.sh` uses the same default and retains GPUI-specific override > shared override > default. Standalone packaging retains its existing shared-override behavior. No override restrictions were added; existing 12.0/13.0 regression inputs intentionally remain.
- The legacy renderer default, CI runner, dependencies/lockfile, notice overlay/strict behavior, UI, business data and existing artifacts are untouched.

## Targeted validation

All validation used `PYTHONDONTWRITEBYTECODE=1`, `python3 -B`, temporary directories, and existing fake Cargo/host/archive tools. No real Cargo or frontend build, app launch, ZIP/DMG repackaging, network, permission probing or input automation was performed. Temporary files were cleaned; the outer test directory was empty before removal.

| Check | Actual result / exit code |
| --- | --- |
| `python3 -B -m unittest -v scripts.packaging.test_package_macos.PackageMacosTests.test_layout_identity_archives_and_signing_order scripts.packaging.test_package_macos.PackageMacosTests.test_explicit_minimum_reaches_build_and_plist scripts.packaging.test_package_macos.PackageMacosTests.test_ci_minimum_default_and_override_precedence` | 3 tests passed / `0` |
| `bash scripts/packaging/test-selectors.sh`, with temporary `cargo`/`rustc` executables from existing `test_package_macos.FAKE_TOOL` prepended to `PATH`, and `TEST_TARGET`/`TEST_CALLS` pointing inside that temporary directory | PASS / `0` |
| `bash -n scripts/package-macos.sh .github/scripts/bundle-macos.sh scripts/packaging/test-selectors.sh` | PASS / `0` |
| `git diff --check` | PASS / `0` |

The controlled-layout test observes `14.0` in the mocked Cargo build environment and generated test plist; the explicit shared override still reaches both unchanged. CI-boundary coverage checks default, shared-only, GPUI-only, competing overrides and empty overrides; the stub deliberately exits `73` before actual packaging. The selector regression checks `minimum=14.0` with inherited overrides cleared for that invocation.

## Acceptance limits

**NOT_RUN:** real compilation/linking, Mach-O minimum inspection, app/ZIP/DMG production, real macOS 14 execution, native UI/daemon lifecycle, installation/upgrade/rollback, other architectures/platforms, full regression matrix. Neither a deployment declaration nor these mocked tests establishes macOS 14 runtime compatibility. P6, compatibility acceptance and the full migration goal remain OPEN. Historical macOS 11 results are not reinterpreted as macOS 14 evidence.
