# P6a evidence only — no P3/P4/P5/P6 acceptance

- `selectors.log`: shell syntax / explicit selectors / arbitrary cwd / no Bun.
- `layout-unit.log`: five **fake-host-tool unit tests**, not runtime acceptance.
- `candidate-build.*`: first real dev app+ZIP+DMG, exact command/status/timestamps.
- `release-build.*`, `release-audit.json`: first real optimized release app+ZIP+DMG.
- `release-path-audit.json`: detected generated-Rust absolute diagnostic paths; this
  first release candidate is not distribution-clean. Corrective remap result is separate.
- `*-isolated.json`: exact private-prefix filesystem and daemon CLI command results;
  neither Finder/GUI nor old-version upgrade/rollback acceptance.
- `initial-interruption.txt` and partial result preserve the initial 30s host-tool
  interruption, not marked passed. Completed bounded rerun is recorded separately.
- `headless-trees.log`: daemon and daemon,tui normal dependency trees, no GUI stack.
- `validation-summary.json`: scope, unavailable tooling, old artifact provenance gap.

Artifacts stay under ignored `target/p6a-macos-arm64-*`; they are local ad-hoc,
not Developer ID signed or notarized, and must not be published. Hashes are specific
to each actual bundle; no reproducibility or native performance assertion is made.

- `remapped-build.*`, `remapped-audit.json`, `remapped-SHA256SUMS`: corrected
  actual release app/ZIP/DMG after compiler remap; zero checkout and HOME path
  occurrences throughout app bundle, ARM64, local ad-hoc and DMG integrity checked.
