# P6b — clean build PASS; revision upgrade/rollback CLI PASS; P6 OPEN

- Pinned candidate source: `d57cf7932e2a588208a026cb6cc59d9be40e924b`.
- Original master source: `3e9ba8cda3f75b67742f592d5698e4f9efabf8dc`.
- Both package versions are **0.1.4**. Different immutable source revisions,
  independently compiled executable hashes, and daemon-reported build revisions
  establish real old/new/old execution, **not** a same-package reinstall. This does
  not establish a higher-semver release upgrade or a distributed legacy installer.
- Final ARM64 release app/ZIP/DMG: clean source before/after; offline locked build;
  ad-hoc integrity/DMG checks PASS. Source/target/HOME literal path scan zero matches.
- Isolated daemon/TUI config + catalog-cache reads PASS; GUI/Finder/IME, GUI cache
  reads, GUI owned/shared daemon, and system service migration remain NOT_RUN.

## Exact artifacts and boundaries

Final run directory: `/private/tmp/weather-p6b-final-20261123-141119`.
Old CLI run directory: `/private/tmp/weather-p6b-20261123-140618-old`.
Artifacts are local-only temporary directories, not published releases; retain or
copy them deliberately before temporary storage cleanup. P6a artifacts untouched.

| Artifact | SHA256 |
| --- | --- |
| final `Weather.app/Contents/MacOS/weather.app` | `2d702e97cba4899052c672fdf345f1a2adbf9620fc0e1d82289de8ef28488cf0` |
| final `Weather.app.zip` | `20ea73a1aa5732d7393a733623d5168e65f362b3f6ffb61f825a07d28da6b346` |
| final `Weather_0.1.4_aarch64-apple-darwin.dmg` | `ba84fd1f12f0425cb817fc2860ff31174bd0d7a0a4f90611c5117a89c2c86ae8` |
| old real daemon/TUI executable, dev profile | `72ec13bd2357230003abcfe318f9a1f262484b7f6113215355eab487cd824020` |
| candidate `Cargo.lock` | `3fc557fb1d3b210ab0226faea590de5a64be32d6a1b46b0b2167e893b96fc5f8` |

`daemon --version` reports package `0.1.4`; the actual engine `probe --verbose`
reports **3e9ba8cd → d57cf793 → 3e9ba8cd**, checked against the exact running
owned daemon PID and private HMAC/config/endpoint. Never infer revision from
`daemon --version` alone. Old binary contains original daemon/TUI only, not Tauri
GUI; it is a genuine old CLI/schema reader/runtime, not an old GUI installer.

## Expected versus actual

| Check | Expected | Actual / evidence |
| --- | --- | --- |
| independent source copy | init + local fetch fixed SHA; independent `.git`, no alternates/hardlinks/source target | PASS, `source-isolation.json`, clean statuses, build logs |
| candidate build | offline locked release; no prior target output | exit 0, 2026-11-23 06:11:19Z–06:14:31Z; rustc 1.99.1, Cargo 1.99.1; `clean-release/` |
| ARM64 identity/integrity | arm64, Weather/dev.weather.desktop/0.1.4, min 15.0; only system dylibs | PASS, `clean-release/candidate-audit.json`, dependencies/load commands |
| old runtime build | immutable original master real daemon+tui, independent target/cache-only dependencies | exit 0 in 96s; `old-cli/build.log`, `build.sh`, command/hash/status files |
| config reads | old/new/old RPC reads known version/path/timezone/TTL/disabled station | PASS, 23 actual commands in final `cross-version-result.json` |
| caches | old engine creates schema; seed province/city and both TTL markers; real CLI RPC returns seeded names at all three revisions | PASS, exact logical rows + migration rows preserved; no upstream fetch-log rows |
| unknown fields | old/new reject unknown main-config field without rewriting | both exit 1 with `unknown field`; file hash unchanged |
| unknown-to-old preference sidecar | separate file survives old/new/old/removal unchanged | hash unchanged; **preservation only, no GUI preference read** |
| exit/removal | stop exact owned process, wait exit 0; remove temp prefix only, config/cache survive | PASS for four children; no remaining owned PIDs; SQLite integrity `ok` |
| visible GUI/Finder/IME | unlocked permitted native session | NOT_RUN: locked session, no GUI or permission/lock-screen probing |
| GUI cache/config read; service upgrade | real old GUI payload + permitted interaction/service environment | NOT_RUN: only original CLI reader built; no service mutation allowed |

Cache assertion is **logical catalog rows**, not SQLite file byte identity; WAL,
locks and engine runtime metadata may change while the data remains intact. It is
not a weather-history/protobuf payload or GUI SQLite-cache reading claim. Core
config/DB/schema sources are unchanged across these revisions (`git diff --stat
3e9ba8c..d57cf793 -- weather-core/conf weather-core/db weather-schema` is empty).

## Reproduce without network or system installation

From a repository retaining the pinned Git objects and the existing locked Cargo
cache (no dependency install/update; no remote installer downloads):

```sh
ROOT="$PWD"
CARGO_BUILD_JOBS=8 bash scripts/packaging/reproduce-clean-macos.sh \
  "$ROOT" d57cf7932e2a588208a026cb6cc59d9be40e924b /private/tmp/weather-p6b-new-unique
bash scripts/packaging/reproduce-old-cli.sh "$ROOT" /private/tmp/weather-p6b-old-unique
python3 scripts/packaging/verify-cross-version-macos.py \
  --old-binary /private/tmp/weather-p6b-old-unique/cargo-target/debug/weather-app \
  --old-source /private/tmp/weather-p6b-old-unique/source \
  --new-candidate /private/tmp/weather-p6b-new-unique/candidate \
  --new-source /private/tmp/weather-p6b-new-unique/source \
  --evidence /private/tmp/weather-p6b-new-unique/cross-version
python3 scripts/packaging/test_cross_version_macos.py
```

The old build's **actual** executed script is `old-cli/build.sh`, after separately
recorded init/local-fetch/checkout; `reproduce-old-cli.sh` combines those same steps
for reuse. A second old build was not run merely to exercise that wrapper.
`reproduce-clean-macos.sh` records tools, env, exact build command, source status,
SHA256 and signature. Existing source packaging remaps checkout/HOME; the harness
also remaps its **external** independent target via `CARGO_ENCODED_RUSTFLAGS`.
No pinned source modification or build-output reuse is needed.

This proves **repeatable successful clean-source build**, not byte determinism.
The old P6a candidate embeds `954e9c11-dirty`; it is not an equal-input byte oracle.
Independent build roots, compiler flags, linker metadata, filesystem/ZIP timestamps,
DMG generation metadata and code signatures may affect bytes. No second identical-
input binary equality experiment, SOURCE_DATE_EPOCH normalization, Developer ID
signature or notarization was performed. Ad-hoc signing is local integrity only.

## Evidence index and failures kept visible

- `clean-release/`: final build command/env/log/toolchain/status/hash/signatures,
  dependency tree/load commands, final zero-path-match audit, `cross-version/`
  report with 23 commands (expected/actual exits and outputs) and four daemon logs.
- `old-cli/`: actual old build script/command/log/clean status/hash, dev profile.
- `initial-toolchain-failure/`: exit 1 before Cargo; optional `xcodebuild -version`
  fails on Command Line Tools-only host. Harness corrected, no Xcode install.
- `initial-clean-release/`: original clean-source build exit 0; audit found **two
  external target-directory diagnostic strings**, so not final distribution-clean
  candidate. Its artifacts retained unchanged. Fixed environment/new independent
  target build is in `clean-release/`; never silently overwrote the first result.
- `initial-clean-release/cross-version-first/`: initial fixture failure exit 1:
  48-byte generated HMAC exceeded real config's 32-byte limit; fixture corrected
  to 32 bytes, exact owned process reaped. Subsequent actual old/new/old passed.
- `guard-tests-initial-python39.log`: initial stdlib `tomllib` assumption failed
  under system Python 3.9; removed dependency and `file_digest` assumption, no pip.
- `guard-tests.log`: 3/3 guard-only tests: same revision, same executable, dirty
  source rejected before any app launch; **not native runtime acceptance**.
- `scope-checkpoint.md`: initial HEAD/index/user-change/process boundary.
- `source-isolation.json`: independent `.git` object inode checks and no shared
  target; `final-boundary.json` records protected hashes, P6a hashes and process exit.

No P1–P5 matrix rerun, NSIS work, default switch, Tauri removal, dependency update,
real HOME/config/cache/endpoints, /Applications install, launchd, sudo, screenshots,
permission probing, push, merge, release or tag. P6 remains OPEN; visible native
acceptance and a real legacy GUI/installer rollback need a later permitted session.
