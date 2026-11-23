# P6c — Windows NSIS identity investigation; implementation still OPEN

## Outcome (not an installer acceptance)

Starting source: `feat/gpui` at `140bda89ce325c581b70b05430fac6bd67507a6c`.
Only pre-existing change: user `.gitignore` +3 lines; initial index empty. Parent
confirmed this is its only authorized writer; other processes were not killed or
assumed to be writers. No other branch/index/target edit observed before writing.

**No independent GPUI NSIS installer was implemented or generated.** The task's
explicit missing-evidence fallback applies. The existing `-Format nsis` remains
fail-closed, which is a protection, **not completion of P6/9.3**. No P7/default,
legacy Tauri config/hooks/wrapper, launcher, dependency or lockfile changes.

Added a narrowly scoped offline audit script and 11 controlled tests. The audit
reads only three Git objects at the exact original revision and two known files
inside the project's installed CLI package. It invokes only local `git show`;
never invokes Bun/Tauri/Cargo/NSIS, installs dependencies, contacts the network,
executes an installer, accesses user configuration or mutates SCM.

## Reproducible sources and what they establish

- Original source `3e9ba8cda3f75b67742f592d5698e4f9efabf8dc`:
  `weather-renderer/gui/src-tauri/tauri.conf.json`, `nsis-hooks.nsh`, and
  `weather-renderer/gui/bun.lock`. Hashes are in `identity-audit.json`.
- That lock pins CLI/platform CLI **2.12.6**, matching the local package metadata
  at `weather-renderer/gui/node_modules/@tauri-apps/cli-darwin-arm64/package.json`.
  Its native `.node` embeds NSIS templates. Native SHA256, exact fragment offsets,
  fragment SHA256s and selected original template source are in `identity-audit.json`.
  **Version metadata matching is not independent authentication of native bytes
  against npm integrity or an old distributed installer.**
- The local Cargo registry's known `tauri-bundler-*`/`tauri-cli-*` source paths and
  the known `target/release/bundle/nsis` path were absent. No HOME-wide search or
  history-log reread was used. P6a/P6b README indexes establish only macOS/CLI
  evidence, not a Windows installer. No old Windows installer path was supplied.

Conditional derivation from the embedded generator (not observed installation):

| Rule | Evidence / boundary |
| --- | --- |
| Product | config: Weather; mainBinaryName weather.app; bundle ID dev.weather.desktop; perMachine |
| Uninstall identity | `UNINSTKEY` = `Software\Microsoft\Windows\CurrentVersion\Uninstall\${PRODUCTNAME}`, hence conditional Weather key, **not bundle ID** |
| Root/view | SetContext: perMachine sets shell context all; x64/arm64 on RunningX64 selects 64-bit registry view |
| Directory | default `$PROGRAMFILES64\Weather` for x64/arm64 only when placeholder not overridden; RestorePreviousInstallLocation reads saved manufacturer/product key; `/D` can differ |
| Saved directory | `Software\${MANUFACTURER}\Weather`; config has no publisher; **rendered manufacturer unresolved** |
| Upgrade | reads saved directory and UninstallString, adds `/UPDATE` and `_?=`, executes old uninstaller, checks exit and remaining main binary |
| Install/uninstall hooks | old executable removes system service before replace/delete; postinstall reinstall and preuninstall failure abort; **legacy preinstall ignores service-removal exit** |
| Data protection | hooks use COMMONAPPDATA/Weather and `--with-bin`, not `--all`/`--with-data`; template also has conditional recursive user-data removal; do not blindly invoke old uninstaller to migrate |

## Exact missing pieces / next admissible step

1. Authenticated old Windows **0.1.4 installer EXE**, its SHA256/build provenance
   binding it to the old source and CLI; alternatively attributable generated
   installer.nsi **with rendered definitions**, not an unrendered template.
2. Rendered MANUFACTURER/MANUPRODUCTKEY; installation architecture/registry view;
   actual default/custom InstallLocation, saved-directory key and uninstall
   registry export (UninstallString, MainBinaryName, DisplayVersion, Publisher).
3. A permitted controlled Windows environment for fresh install, real upgrade,
   rollback/uninstall, elevation, occupied executable, repeated install,
   service removal/install failure and interrupted upgrade; verify config/cache
   survive. This is runtime evidence, separate from identity source provenance.

Do not guess a manufacturer, blindly hardcode a default path as actual path,
create a parallel uninstall identity, treat source tests as Windows execution,
or mark fail-closed as a complete standalone installer.

## Actual validation

- `python3 scripts/packaging/audit_windows_identity.py`: exit 0 means **audit
  emitted**, report says `OPEN_NOT_INSTALLER_ACCEPTANCE` and Windows `NOT_RUN`.
- `PYTHONDONTWRITEBYTECODE=1 python3 scripts/packaging/test_windows_identity.py`:
  **11/11 PASS**, `tests.log`. Synthetic controlled extraction/guard tests plus
  **source-contract assertions** on captured upgrade/uninstall ordering and
  abort branches; these do **not** execute those branches on Windows.
- Python AST parsing: both new scripts syntax PASS. No dependency installation.
- `pwsh` and `makensis` unavailable. PowerShell parser, actual package-windows
  execution, NSIS compilation, Windows artifact DLL inspection, installer/SCM,
  upgrade/rollback/uninstall and native GUI all **NOT_RUN**. No runtime PASS.
- `git diff --check` and `git diff --cached --check`: see validation records.
- Protected before/after file hashes, preserved user patch and final boundary
  show .gitignore/PLAN/default wrapper/hooks/config/lock/portable unchanged.

`commands.json` records inspection/validation commands with expectations/results;
`identity-audit.json` contains only task-related source excerpts, no user config.
No network/push/publication/permissions change or P1–P5 matrix rerun. P6 Windows
installer implementation/compatibility remain **OPEN** pending the exact pieces
above. An independent reviewer must review this local evidence-only increment.
