# Modern objc2-family: exact declarations and external references, still OPEN

Scope: only the 19 package/version identities in index.json, tied to unchanged
Cargo.lock, archive checksum, extracted manifest hash and original VCS commit/path.
All cached manifests/VCS identities were compared against their checksum-verified
local .crate bytes. No cache mutation. Five immutable repository commits cover all
19 versions; each root LICENSE.md was fetched from its exact raw upstream URL.
All five responses have SHA256
7f976f7e9cb2d87df7230606feb932c3f21ac0e664045a775b600046ff850c54.

## What the exact declarations actually say

The four packages objc2 0.6.5, block2 0.6.2, objc2-foundation 0.3.2 and
objc2-encode 4.1.0 are named as currently MIT licensed. All other crates (the
remaining 15 selected packages) are offered under Zlib OR Apache-2.0 OR MIT,
at the recipient's option. The declaration points to upstream issue 23, the
Open Source Initiative MIT page, zlib's license page and Apache's 2.0 terms.

The unchanged Apple SDK section says the crates derive from Apple SDKs, links
Apple's Xcode agreement, and records the upstream author's uncertainty about
redistribution of such derived works. That caveat is preserved verbatim in every
saved declaration. This evidence does not interpret it or add an SDK-license
requirement beyond the upstream statement. No native/Xcode probe was performed.

## Three distinct evidence classes

1. version-declarations/: immutable exact-source upstream statements. These are
   original package-version declarations, but contain links rather than a full
   permission/attribution text applicable to the selected package.
2. external-references/: unchanged current responses directly referenced by those
   statements: zlib HTML, Apache terms, Apple Xcode PDF and upstream issue HTML.
   Index records URLs/final URLs, request times, response metadata and raw hashes.
   These current responses are NOT asserted to be historical-version originals.
   Apache appendix placeholders and all copyright wording remain untouched.
3. Missing same-package/same-commit original permission/attribution material:
   unresolved. OSI's exact linked MIT endpoint returned HTTP 403 Forbidden; no
   mirror, nearby version or SPDX template was substituted. Current zlib terms
   cannot silently supply a missing historical grant/copyright attribution.

The five declaration save times are immediate local response-write timestamps;
precise request-start times were not recorded and are not fabricated. External
reference request timestamps were recorded at GET start. Error responses are
recorded with precise URL/status in index.json; no repeated/broad retry loop.

## Deliberate non-integration

PM authorized evidence collection, not treating links alone as recovered original
texts. These materials are NOT added to scripts/packaging/license-sources/index.json
and are NOT injected into candidate packages. All 19 original-text gaps remain
OPEN. Generator, overlay matching, hash/containment rules and strict rejection are
unchanged. This archive does not certify legal completeness or make a licensing
judgment. A different policy for including explicitly referenced official terms
would require a separate reviewed decision; it was not implemented here.

Validation: 9 focused existing generator tests pass. Actual locked/offline ARM64
audit remains 530 packages / 899 documents / 29 total gaps, including all 19 here.
Production repeat is byte-identical; strict actually exits 1 and preserves the
same manifest. All recorded response hashes and personal-path scans pass. No
app/ZIP/DMG, builds, GUI/native probes, other package investigations or P7 changes.
