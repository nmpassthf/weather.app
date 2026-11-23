# macOS 11 deployment declaration — isolated build validation

## Result and scope

Two GPUI packaging defaults now preserve PLAN's **11.0** target. The CI wrapper
uses `GPUI_MACOSX_DEPLOYMENT_TARGET` > `MACOSX_DEPLOYMENT_TARGET` > `11.0`;
the local entry uses `MACOSX_DEPLOYMENT_TARGET` > `11.0`. The exported value is
already the common source for Cargo's target and `LSMinimumSystemVersion`.
No plist-only compatibility claim is made.

A real ARM64 release binary builds and links successfully with target 11.0;
its Mach-O declares `minos 11.0`, SDK26.5. **Runtime compatibility on macOS11,
including runtime Metal shader compilation, remains UNKNOWN.** No GUI launch.
This is **not** a completed distribution candidate: actual app/ZIP/DMG packaging
was NOT_RUN because strict notice delivery remains blocked.

## Reproducible inputs and provenance

- Actual compiled source/base: `649a9797a8ef814d452d84378c21046d2c3dddbb`.
  Main checkout was `feat/gpui`, worktree/index clean at start. No remote fetch.
- Run: `/private/tmp/weather-macos11-20261123-bs4ZJp` (`R` below).
  `git init R/source; git -C R/source fetch --no-tags <local-repository> <full-SHA>`;
  detached exact SHA; independent Git objects/no hardlinks or alternates;
  isolated source clean before **and after** build.
- Independent `CARGO_HOME=R/cargo-home`, `CARGO_TARGET_DIR=R/cargo-target`,
  `CARGO_BUILD_JOBS=8`, `CARGO_NET_OFFLINE=true`,
  `MACOSX_DEPLOYMENT_TARGET=11.0`. Only existing registry src/cache/index are
  symlinked into the new Cargo home; sandbox denies network and all writes
  beneath the original `/Users/rei/.cargo`. Existing Rust toolchain retained.
- macOS26.6.2 ARM64; rustc/Cargo1.99.1; SDK26.5, Command Line Tools.
  Lock SHA256: `10eb3522e5a07f50548d145e2586454d6a30df77595e0e19c93604738c9799ec`.
- `R/build.sh` sources the **unchanged pinned** `scripts/packaging/common.sh` with
  `--target aarch64-apple-darwin --profile release --output R/validation-only`,
  then calls `build_gpui aarch64-apple-darwin`. Only Cargo verbosity is added.
  Host equals requested target, so existing packaging intentionally omits
  `--target`; this is not a minimum probe or cargo check.

Actual expanded command (in `R/source`):

```sh
cargo build --locked --offline -p weather-app --no-default-features \
  --features daemon,tui,gui-gpui --profile release -vv
```

Encoded rustflags contain only remaps of `R/cargo-target` → `/build-target`,
`R/source` → `/weather`, and `/Users/rei` → `/build-home` (no lint/error suppression).
`R/build.log` holds complete `-vv` compiler commands and diagnostic output;
`R/actual-build-commands.txt` extracts the exact cargo, GPUI Apple/macOS, and
weather-app binary invocations. No successful standalone linker argv trace was
requested from rustc; link completion and Mach-O output are inspected instead.

The commit containing this evidence changes only two shell defaults, the existing
Python test, and this evidence directory. **The binary was built from the base,
not from final HEAD.** No application/dependency/Cargo.lock changes follow that
build; there is no claim of a final-HEAD rebuild. The authoritative run report
records the exact final commit (avoiding self-referential commit hashes here).

## Observed validation

| Check | Actual result |
| --- | --- |
| Real offline locked build | exit0; 11:17:21Z–11:19:37Z, 2026-11-23; Cargo2m14s |
| Actual feature resolution | `runtime_shaders` for gpui-pre-platform/macos/apple0.3.12; confirmed in compiler invocations |
| Binary | arm64; `LC_BUILD_VERSION minos 11.0`, SDK26.5; SHA256 `6c65829f84e36d2f2bf1417f57abfcb144171af1f2a4a8c2dd55ef990500f1e9` |
| Link diagnostics/dependencies | targeted error/deployment/linker-warning scan:0 matches; all21 direct dylibs are system paths; dependency warnings remain in full log |
| New regression against original scripts | exit1; 2 tests/4 expected assertions expose default15 and ignored shared override |
| `python3 -B scripts/packaging/test_package_macos.py` | exit0;7 tests, including default build/plist11, override build/plist12, 5 CI precedence cases |
| `bash scripts/packaging/test-selectors.sh` | exit0; existing selector/syntax checks |
| `python3 -B scripts/packaging/test_generate_notices.py` | exit0;9 tests; strict gate untouched |
| `bash -n scripts/package-macos.sh .github/scripts/bundle-macos.sh`; `git diff --check` | exit0 each |
| Strict original notice generator, exact base/cache | exit1, `license overlay source identity mismatch`; no bypass/overlay update |
| P6b preservation | original binary/plist/ZIP/DMG match existing recorded SHA256; untouched |
| Owned build process group2200 | complete, no remaining members |

The first red-test attempt hit a20s tool timeout (no valid test exit code), then
was rerun with enough time. It is not counted as a pass. There was **one** real
Cargo build, not a series of retries. Tests use the existing fake host/layout
fixture, not native packaging acceptance; wrapper tests stop at a fixture package
entry with intentional exit73 before any CI archive operation.

## API clues, not runtime proof

`R/api-clues.txt` records narrow local dependency/SDK excerpts. The runtime-shader
branch calls `newLibraryWithSource` with default compile options; the offline
Metal compiler's macOS12 flag is in the **other** feature branch, and iOS15 is
not a macOS requirement. `MTLCopyAllDevices`/`MTLCreateSystemDefaultDevice` are
SDK-declared macOS10.11, `hasUnifiedMemory`/`supportsFamily` macOS10.15. GPUI guards
macOS14 `CAMetalDisplayLink` via class availability and falls back to CVDisplayLink;
macOS12 URL-scheme registration has a version guard. This does **not** exhaustively
validate dynamically dispatched selectors, all imported symbols or Metal language
requirements; successful linking on SDK26.5 cannot establish old-system execution.

## Remaining gates and evidence

Known prior notice inventory has22 gaps. At this exact base the unmodified strict
generator fails **earlier**: its overlay binds lock SHA
`3fc557fb1d3b210ab0226faea590de5a64be32d6a1b46b0b2167e893b96fc5f8`, not the current
lock above. Thus22 is prior evidence, **not a fresh successful inventory count**.
No `--allow-incomplete`, injected licenses, dependency patch, or old package rewrite.
Old-macOS execution, GUI/Finder, Intel/Universal real build/runtime, full app/ZIP/DMG
and notarization remain UNKNOWN/NOT_RUN. macos-15 CI runner, old renderer/defaults,
P6b historical reproduction harness (explicit15), notices strict, permissions,
services/configuration, PLAN/.pi ignores and Cargo.lock are unchanged.

`results.json` binds concise outcomes to raw-log SHA256. Full logs, source,
validation-only binary, environment, commands, process status and SDK excerpts
remain local in `R` (temporary storage; retain deliberately before cleanup).
No push/merge/tag/release, tool installation, GUI/daemon launch or network access.
