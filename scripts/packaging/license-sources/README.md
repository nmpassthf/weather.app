# Exact original-source overlay

This checked-in overlay fills only verified missing crate notice sources. It is
not a generic license catalog and gives no legal completeness conclusion.

`index.json` binds each entry to package/version, registry identity, unchanged
Cargo.lock hash, lock-checksummed local .crate hash, Cargo.toml SHA256 and original
.cargo_vcs_info.json commit/path. The archive's Cargo.toml/VCS bytes were checked
against the cached extraction before retrieval. Official public GitHub tree APIs
at those exact commits located repository-root license documents. Each indexed
raw.githubusercontent.com URL is immutable by commit; its original response bytes
are checked in without substitution/normalization, with SHA256 in the index.
To independently refetch, GET only those indexed URLs and compare SHA256 before
using them; generation itself is entirely offline and never updates this overlay.
No credentials or project content were transmitted.

Covered groups: AccessKit (3 packages; root Apache/MIT and Chromium attribution),
GPUI Kit (1; root Apache), Lyon (5; root Apache/MIT), older objc2/objc-sys/framework
versions (4; exact-commit root MIT text), pathfinder_simd (1; root Apache/MIT),
profiling (2; root Apache/MIT), rust-i18n (2; root license), svg_fmt and taffy (1 each).
The separate GPUI documentation license was not attributed to the runtime crate.
Modern objc2 LICENSE.md contains links/discussion, not original license grant
texts; those 19 package gaps stay OPEN. The exact declarations are now explicitly
classified `upstream-declaration-only` and delivered without satisfying the grant
requirement; their SDK caveat and linked terms remain unchanged. No nearby-version
substitution or generic grant is supplied. Vendored compiler source attribution
is not resolved merely by its wrapper license.

Generator always adds matching overlay documents, including supplementary
notices when a crate already contains its own text. It rejects identity/hash
changes, missing originals and escaping paths; per-file provenance accompanies
payload copies. Lock changes deliberately invalidate entries until reverified.
Historical audit counts remain at docs/migration/evidence/p6-notices/results.json;
current delivery status is indexed in docs/migration/gpui-packaging.md.

Follow-up: zune-inflate 0.2.54 original LICENSE-ZLIB permission text and LICENSE.md
attribution/terms notice added at exact published VCS commit. Cargo.toml.orig
matches that commit's zune-inflate/Cargo.toml byte-for-byte; published homepage
identifies the official repository despite repository metadata being absent.
Current supplied packages: 21 (23 unique original files, 36 per-package copies).

Protoc follow-up: seven exact 3.0.0 packages now carry the wrapper commit's
original MIT notice and a supplementary original Protobuf v3.19.4 notice, bound by
published version.txt, same-commit vendoring script, official tag commit and six
exact descriptor.proto comparisons. These are host build tools, not copied compiler
payloads in current app packaging. No selector/strict rules were weakened; no
binary-to-release-asset identity or legal sufficiency claim. Current totals:
28 supplied packages, 25 unique original files, 50 per-package document copies.
