# P1a renderer dependency ownership evidence

Scope: declaration ownership only, on `feat/gpui`, after the independent P0 feasibility checkpoint `8c56a41`. No gui-core extraction, GPUI production renderer, version upgrade, or business-code change.

The pre-edit audit covers all 12 production workspace members and all ordinary, build, development and target-specific dependency declarations (`before-dependency-users.json`). Only the launcher consumes `tauri` / `tauri-build`; only TUI consumes `ratatui` / `crossterm`. No remaining root dependency is exclusive to renderers. `windows-sys` stays shared because both daemon and launcher consume it under `cfg(windows)`.

| Dependency | New declaration owner | Preserved semantics |
|---|---|---|
| tauri | gui/src-tauri `[dependencies]` | `~2.12`, `devtools`, optional, default features enabled |
| tauri-build | gui/src-tauri `[build-dependencies]` | `~2.7.4`, optional, default features enabled |
| ratatui | tui `[dependencies]` | `~0.30.0`, nonoptional, default features enabled |
| crossterm | tui `[dependencies]` | `~0.29.0`, nonoptional, default features enabled |

The existing `gui`, `tui`, `daemon`, `desktop`, default features and target conditions are untouched. The isolated P0 crate already owns its GPUI dependencies directly and is unchanged by P1a.

## Comparison

`before-state.json` captures the original HEAD, branch, plan hash and both lock hashes before the manifest edit. `before-metadata.json` and `after-metadata.json` come from `cargo metadata --locked --no-deps --format-version 1`. Parsed JSON equality passes for the entire output: 12 packages, 124 dependency declarations, including requirements, features, defaults, optional flags, kinds and targets. This is stronger than a projection of selected dependency fields.

`before-tree-*.log` / `after-tree-*.log` capture `cargo tree --locked -p weather-app -e features` with the same five configurations: default, `--no-default-features --features tui`, `gui`, `daemon,tui`, and `--all-features`. Every pair is byte-identical. Default / tui / daemon,tui trees contain no Tauri, Wry or GPUI packages. `comparison.json` records commands, equality results and hashes.

Both lock files are byte-unchanged from the pre-edit baseline and the P0 checkpoint:

- Root Cargo.lock SHA256: `94bca01487e01fef9305035f20c4c359fa572bde62ce2f6064b35f5a75df216e`.
- Isolated P0 Cargo.lock SHA256: `8870a677ce329c7f4475edcebf368d15b0458b1966ddb84f4d8bdb1f0d130e3c`.

For independent equality verification from the repository root:

```sh
python3 - <<'PY'
import json, pathlib
p = pathlib.Path('docs/migration/evidence/p1a')
assert json.loads((p/'before-metadata.json').read_text()) == json.loads((p/'after-metadata.json').read_text())
for mode in ['default', 'tui', 'gui', 'daemon-tui', 'all']:
    assert (p/f'before-tree-{mode}.log').read_bytes() == (p/f'after-tree-{mode}.log').read_bytes()
print('metadata and five trees match')
PY
```

## Build and existing tests

All logs have adjacent `.result.json` with exact argv, exit code and elapsed time. All exit codes are zero:

- `check-default`: `cargo check --locked -p weather-app`.
- `check-tui`: same with `--no-default-features --features tui`.
- `check-gui`: same with `--no-default-features --features gui`.
- `check-daemon-tui`: same with `--no-default-features --features daemon,tui`.
- `test-renderers`: `cargo test --locked -p weather-app -p weather-tui --all-features`: GUI library 17, launcher 4, TUI 71 tests passed (92 total); 0 failures, doc tests 0.
- `fmt`: `cargo fmt --all -- --check`.

No manifest-mirroring tests were added. Prior P0 workspace tests/clippy/front-end and performance measurements were reused, not repeated. The production manifest diff passes `git diff --check`.

Two inspection-script issues were corrected before recording successful comparison: system Python 3.9 has no tomllib, so the audit used installed Python 3.14; an initial lock diff mistakenly compared the newly checkpointed P0 lock against the pre-P0 commit, then was corrected to checkpoint HEAD. Baseline and final lock hashes were always equal. The P0 checkpoint retains original raw log whitespace and CSV CRLF; its raw `git diff --check` reports whitespace, which does not affect this manifest-only change.

P0 native manual status remains separate: VoiceOver DEFERRED by user instruction; real IME, Tab/focus and device interaction NOT_RUN; performance comparison, service shutdown budget, upstream notice/MSRV follow-ups remain open. The recovery screenshot is synthetic window evidence, not manual/native input acceptance or production GUI acceptance.
