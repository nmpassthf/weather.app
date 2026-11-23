# P6 notices: delivery implementation, source gaps OPEN

`python3 scripts/packaging/generate_notices.py --target aarch64-apple-darwin
--output target/notices` selects weather-app normal/build edges with the candidate's
`daemon,tui,gui-gpui` features, no defaults, locked/offline Cargo tree. Metadata only
maps those selected exact names/versions to cached source, upstream and SPDX fields.
No dev edges or optional Tauri closure. The generator performs no downloads; no
dependency or lock changes. Verified original-source overlay details follow.
Original LICENSE/COPYING/COPYRIGHT/NOTICE files are copied byte-for-byte with hashes;
SPDX metadata is never substituted for text. Presence is not a legal completeness
assessment. Custom/missing declarations and absent texts remain explicit diagnostics.

Actual ARM64 audit: **530 third parties, 913 original text files, 22 missing-text
gaps** (results.json identifies exact packages). Strict generation exits 1 with a
manifest; package scripts retain that diagnostic outside temporary staging. Missing
texts include gpui-kit, AccessKit and objc families. Do not publish as complete.
`--allow-incomplete` is for clearly identified audit copies only.

Resource inventory: 106 default Kit/Lucide SVGs (default-icons.txt), original
LICENSE-LUCIDE, project-owned app icon source plus embedded PNG and platform icon
variants, GPUI Apple Metal shader source. Fonts use OS fallback and are not bundled.
Remote weather images are runtime provider data, not static package assets. Nested
native crate notices are preserved; this inventory does not certify that every
vendored subcomponent's attribution is sufficient.

Entrypoints: macOS Resources → app/ZIP/DMG before signing; Linux doc directory →
DEB/AppDir; Windows portable payload → tar. Universal inventories each real target.
Linux AppImage additionally refuses copying native libraries without their original
license sources. Windows NSIS stays OPEN. Other target source caches may be missing;
No cross-platform compatibility or full license coverage is claimed.

Validation: 9 generator tests, 5 controlled macOS layout/signing-order tests, shell
syntax; two real offline generations byte-identical, strict missing-source failure,
no Tauri/Wry closure, generated payload checkout/HOME literal scan. Injected notices
into a **copy** of the existing P6b app and real ZIP; binary hash unchanged (results).
The app/ZIP copy validation above predates R1; those copies were not regenerated
and contain the superseded inventory. Original P6b binary hash rechecked unchanged.
Copy signature invalidated; it is an incomplete
notice audit, not renewed release-integrity acceptance. DMG layout uses controlled
host-tool tests; no actual new DMG, release rebuild, GUI or other-platform runtime.
P6 remains OPEN; P7/defaults/old hooks unchanged.

R1: conventional candidates exclude source-code suffixes, including `copying.rs`.
Both objc2-foundation versions (0.2.2/0.3.2) now have empty texts and explicit gaps.
Four implementation files were removed from the count. Explicit Cargo `license_file`
can identify a nonconventional name; paths resolving outside the cached crate fail.
Document-name positive cases, explicit names, traversal/symlink rejection and the
copying.rs-only regression pass. Two fresh offline generations match; strict exits
1 and produces the same 50-gap manifest. No new app/ZIP/DMG or release rebuild.

Path-fix review: resolved source files now export normalized crate-relative paths.
The final resolved destination is checked against its package payload before and
after parent creation, rejecting redirecting directory/file symlinks. Production
`generate()` tests cover returning `../../../a/b/c/terms.data`, normalized manifest
paths, unchanged external sentinels, both destination symlink forms, source escape
and conventional/explicit document collection. Two fresh offline inventories match;
counts remain 530/863/50. Strict generation correctly exits 1 (not a successful
complete delivery) with the same manifest. No app/ZIP/DMG was regenerated.

## Verified original-source overlay (current audit)

The earlier 50-gap/863-document results above describe R1/path-fix history, not
current delivery. The current inventory supplies **20 of the original 50 packages**,
adding 34 delivered documents from 21 unique official original files; **30 remain
OPEN**. See `scripts/packaging/license-sources/index.json`: exact package/version,
registry identity, locked .crate SHA256, cached manifest SHA256, .cargo_vcs_info
commit/path, official immutable URL and original text SHA256. Before retrieval all
20 cached manifest/VCS identities were checked against their lock-checksummed local
.crate archives. Cached archives contained no genuine license documents (Rust
copying modules excluded). No Cargo cache/lock/dependency changes.

Generator fallback applies only when cached crate texts are absent. It checks the
index's lock identity, package/version/source/repository, manifest and VCS identity,
canonical source/destination boundaries and original hash before copying upstream
texts under the package payload. No runtime network fallback. Identity/hash/missing
source failures stop generation. Conventional/explicit license_file and prior path
regressions remain intact. Source provenance is delivered in the manifest.

9 generator tests and 5 existing controlled macOS tests pass; final actual locked
ARM64 output and metadata-reused repeat compare byte-identical. Strict actually
exits 1 with 30 gaps and an equal manifest, not a successful complete distribution.
Payload and repository overlay checkout/HOME literal scans pass. No app/ZIP/DMG,
release build or GUI action. Original signed/audited artifacts remain untouched.
Exact remaining packages/reasons are in results.json. This is source evidence,
not a legal sufficiency/completeness assessment; P6 remains OPEN.

## Four-individual-package follow-up (current audit)

Only zune-inflate, seahash, mac and pathfinder_geometry were investigated. Added
zune-inflate 0.2.54: exact .cargo_vcs_info commit and published homepage identify
the official source; exact-commit crate manifest equals Cargo.toml.orig bytes.
Unmodified root LICENSE.md attribution/terms notice plus original LICENSE-ZLIB
permission text are delivered (not generic replacement Apache/MIT terms).
The root notice alone is not treated as the recovered permission text.

Current totals supersede earlier audit counts: **530 packages / 899 documents /
29 gaps**. This follow-up closes 1 of 4 selected gaps; cumulative original 50 gaps
now have 21 supplied and 29 unresolved. 23 unique official files yield 36 overlay
package copies. mac official 0.1.1 tag matches all 12 published files but includes
no original permission text; remains OPEN. seahash official exact-commit GitLab
GETs return 403; pathfinder exact-commit raw/API GETs return 404/422. Exact URLs,
responses and mac tag binding are recorded in results.json. No neighboring sources
or generic SPDX texts were used; modern objc2/protoc groups untouched.

9 generator tests pass; actual locked/offline ARM64 audit and production repeat
are identical; strict actually exits 1 with equal 29-gap manifest. Path scan passes.
No generator code change was needed; previous canonical/source identity protections
remain intact. No retained app/ZIP/DMG changed. P6 remains OPEN, not legal clearance.

## Modern objc2-family evidence follow-up (no gap change)

All 19 selected package identities were tied to their lock-checksummed archives
and five exact upstream commits. Original LICENSE.md responses and four directly
referenced current official responses are retained separately at
`objc2-documents/index.json`. MIT's linked official endpoint returned 403; no
substitute was used. The declarations name four selected crates as MIT and offer
the remaining 15 under Zlib OR Apache-2.0 OR MIT. Apple SDK redistribution caveat
and all original text/placeholders are preserved, not interpreted as legal advice.
Current external terms are not historical package-version originals. Per PM,
these documents do not close missing-original gaps and are not generator-overlay
inputs. All 19 targeted gaps remain OPEN; total stays **530/899/29**. Nine existing
generator tests pass, real offline audit/repeat agree, strict actually exits 1.
No generator rule, old candidate, other package group or runtime action changed.

## Protoc-family follow-up (current audit)

The seven 3.0.0 packages share exact rust-protoc-bin-vendored commit
20ebfb74aad5fb0f084ca2c2ebc0885b4ad18430. Recovered that commit's original root
MIT notice, plus original Protobuf v3.19.4 LICENSE from exact tag-resolved commit
22d0e265de7d2b3d2e9a00d071313502e7d4cccf. Published version.txt and upstream
vendoring script bind the version; every cached platform descriptor.proto equals
that exact Protobuf source. See protoc/index.json and remapped reverse-build-tree.
No generic license text or nearby version was substituted.

These are weather-schema host build dependencies, not application runtime tools.
The selector depends unconditionally on all six platform crates but chooses one
for the build host; app target does not choose the compiler. Current package scripts
do not copy protoc executables/include trees into the app. Normal+build notice
inventory intentionally includes these tools; it is not a distribution inventory.
No strict selection rule was changed to remove them. No new licensing requirement
was imposed on the build-tool classification.

Current totals supersede historical earlier sections: **530 packages / 913
original documents / 22 gaps**. Seven targeted original-text gaps recovered, not
all-P6 acceptance. Overall original 50 gaps now 28 supplied / 22 unresolved. Two
new unique originals generate 14 per-package document copies. Nine focused tests
pass; audit/repeat byte-identical; strict actually exits 1 with 22 remaining gaps.
No compiler execution, binary-to-release-asset byte comparison, app/ZIP/DMG rebuild
or old artifact reinspection. Source provenance, not legal completeness assurance.
