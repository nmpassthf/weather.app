# Current-lock overlay revalidation — 2026-11-23

Scope: repair only the stale whole-lock binding in the original-source overlay.
Base: `feat/gpui` at `a65c29fce7d99626544ab344d6d94ab2249318e5`; tracked
worktree and index initially clean. No generator, dependency, lockfile, original
text, selector, strict rule, path guard or hash guard changed. This is not a
migration audit, source search, legal clearance or package-delivery acceptance.

## Binding and independently checked source identity

- Previous lock SHA256: `3fc557fb1d3b210ab0226faea590de5a64be32d6a1b46b0b2167e893b96fc5f8`.
- Current lock SHA256: `10eb3522e5a07f50548d145e2586454d6a30df77595e0e19c93604738c9799ec`.
- Only `scripts/packaging/license-sources/index.json:cargo_lock_sha256` changed.
  The complete parsed index excluding that field is identical before/after.
- Read the **already documented** P6b clean-release lock snapshot at
  `/private/tmp/weather-p6b-final-20261123-141119/source/Cargo.lock`, identified by
  `docs/migration/evidence/p6b/clean-release/lockfile-SHA256`.
  Its bytes hash to the previous binding. Both locks contain 1,108 records,
  including 1,094 source-bearing third parties. Every complete third-party record
  is equal. The sole parsed/text delta is `weather-gpui 0.1.4` adding the existing
  `serde_json` dependency; no package/version/source/checksum changed. No Git
  history/rebase investigation or lock restoration was performed.
- Before changing the binding, rechecked **all 28 entries**, not a sample:
  exact selected name/version/source against current locked/offline metadata;
  current and snapshot lock records equal; `.crate` SHA256 equals both lock
  checksum and overlay `crate_sha256`; archive `Cargo.toml`, `Cargo.toml.orig`
  and `.cargo_vcs_info.json` bytes equal cached files. Parsed manifest name,
  version, repository and manifest SHA256 match the index; full VCS JSON,
  commit and in-repository path match. No cached original texts unexpectedly
  replace these overlay entries. Per-entry raw VCS/original-manifest hashes are
  retained in `verification.json`; canonical package identities and original
  document hashes remain in the unchanged overlay entries.
- Verified **25 unique originals / 50 package copies** against indexed SHA256,
  canonical local path and immutable URL repository/commit/document path.
  The 20 ordinary repository-backed entries use their manifest repository and
  VCS commit. `zune-inflate` uses its archive-verified published homepage plus
  VCS path/commit because repository metadata is absent. The seven protoc
  entries match the existing `../protoc/index.json` identities; wrapper version
  and six descriptor.proto archive/cache bytes match retained evidence hashes.
  Retained vendoring-script/version bytes match their recorded request hashes;
  supplementary Protobuf documents retain their separate repository/commit.
  No document was downloaded, replaced, normalized or newly classified.

## Actual commands and outcomes

Full commands, exit codes, first gap, counts and manifest hash are recorded in
`verification.json`. Run artifacts/logs and one-shot verification programs remain
at `target/p6-notices-lock-binding-20261123/`, separate from historical outputs.

| Check | Actual outcome |
| --- | --- |
| Unmodified real strict CLI | **exit 1**, `license overlay source identity mismatch`; no manifest, before missing-text statistics |
| Independent 28-entry archive/identity check | exit 0, all pass, before binding edit |
| Existing `test_generate_notices.py` before/after | exit 0, **9 tests** each; includes identity/lock/hash/missing/path regressions |
| Real locked/offline `--allow-incomplete` audit | exit 0, **530 packages / 913 original texts / 22 gaps** |
| Real locked/offline strict CLI | **exit 1**, `license delivery OPEN; see output manifest.json gaps (no network fallback)` |
| Output/provenance/negative-check program | exit 0; 915 audit/strict files identical |

Strict now reaches the true missing-original gate. Its first gap is
`block2-0.6.2: no original license/notice text in cached crate`. All 22 gaps remain
OPEN; **strict did not pass delivery**. Features remain `daemon,tui,gui-gpui`,
normal/build edges, no defaults/dev closure, `--locked --offline` for Cargo.

Every one of 913 delivered bodies was SHA256/byte-compared with its cached or
overlay original; every delivered path was checked as normalized, package-local
and contained. All 50 provenance objects equal their complete index-derived
objects. All 112 resource-file hashes were rechecked. All generated files were
scanned for checkout/HOME literals. Two transient wrong-binding indexes (previous
lock hash and all-zero hash) were refused for **each of 28 actual packages** with
`source identity mismatch` (56 negatives); 28 current-index controls passed.
Transient indexes never replaced the production index. No expensive repeat
release build or extra generation matrix was used.

The 530/913/22 figures are measured, not copied targets: complete package and gap
records equal the retained `target/p6-notices-protoc-audit/manifest.json` records.
That older manifest differs only in whole-lock SHA256 and the **existing current
resource inventory**: the current generator uses gui-assets paths and includes
logo.svg (5 project artwork files rather than 4; other four hashes unchanged).
This explains the resource total of 112 versus 111; no resource was edited here.

## Preservation and OPEN boundary

Cargo.lock, plan.md/PLAN.md (same case-insensitive file), .gitignore, generator
and existing tests pass before/after SHA256 checks. No `.pi` file was written or
staged by this work. Its ignored goal snapshot and active-goal file changed
externally during the run; those changes were left intact and reported, not
restored or treated as this patch. Only the index binding and this new evidence
directory are in the commit. Historical results/evidence and artifact directories
were not rewritten. No network, GUI, permission/service changes, build, app/ZIP/DMG,
default switch, stack removal, push, merge or tag. P6 and missing originals remain
OPEN; independent review of this narrow rebind is still required.
