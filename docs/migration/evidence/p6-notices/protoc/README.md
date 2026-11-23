# Seven protoc packages: host tools and original source notices

All seven are version 3.0.0; exact names, registry/archive/manifest hashes and
.cargo_vcs_info paths are in index.json. Archives were read-only and checksummed
against unchanged Cargo.lock; extracted manifest/VCS bytes match cached sources.
No candidate rebuild or compiler executable was run.

## Build graph is not the distributed payload

weather-schema/Cargo.toml places protoc-bin-vendored under [build-dependencies].
weather-schema/build.rs calls protoc_bin_path() via prost_build::Config and
compile_protos(); src/lib.rs includes generated Rust from OUT_DIR. The wrapper
has unconditional dependencies on six platform selector crates, so normal+build
Cargo tree includes all six. Its std::env::consts chooses by build host (not app
cross-compilation target). macOS aarch64 maps to the cached macos-x86_64 compiler;
other host branches cover Linux x86/x86_64/aarch64/powerpc64 and Windows.
reverse-build-tree.txt is a locked/offline candidate tree with checkout prefix
remapped to /weather, showing the build edge. It is not proof of runtime shipping.

scripts/package-macos.sh copies the weather-app output, icon and metadata/notices
before app/ZIP/DMG assembly. package-linux.sh builds AppDir from the application,
icon/desktop/doc payload and explicitly handled runtime library path. Windows
portable script copies the application and notices. None copies protoc executables,
the platform crate directories or protobuf include trees. This is a source-defined
packaging finding, not a re-audit of existing binaries or a legal conclusion.
Generated Rust schema use does not mean protoc itself is linked into the app.
The notice generator intentionally includes build edges; no strict rule changed.

## Exact original documents recovered

- Wrapper repository: same commit 20ebfb74aad5fb0f084ca2c2ebc0885b4ad18430 as all
  seven published .cargo_vcs_info files. Root LICENSE.txt is the unmodified MIT
  grant/copyright text for the wrapper code. Existing overlay identity/hash rules
  match each exact package to that original document.
- Original wrapper version.txt is v3.19.4, equal to the published file. Its exact
  update-bin.sh uses the official protocolbuffers/protobuf release artifact URLs
  for that version and unzips binaries/includes into six platform crates.
- Official Protobuf v3.19.4 tag API resolves to immutable source commit
  22d0e265de7d2b3d2e9a00d071313502e7d4cccf. Its original LICENSE is preserved
  unchanged as a supplementary build-tool source notice. It includes the upstream
  generated-code ownership explanation. All six cached descriptor.proto files
  match that source commit's descriptor.proto byte-for-byte (hash in index).

The two original documents are delivered via the reviewed source overlay to each
of seven packages (14 document copies). The Protobuf notice has its own official
repository/commit in each entry, separate from wrapper identity. Original bytes,
request timestamps, URLs and SHA256 are recorded. No SPDX template was substituted.
Binary identity against Google release ZIP payload bytes was not checked; no claim
is made that these two files certify all binary internals or legal completeness.
That untested boundary is not a newly imposed strict condition for these host tools.

## Validation and remaining gate

9 existing focused generator tests pass. Actual locked/offline ARM64 audit:
530 packages / 913 documents / 22 gaps (was 530/899/29). Repeat is byte-identical;
strict actually exits 1 with equal manifest. Seven original-text gaps recovered;
22 other gaps remain, so P6 stays OPEN. Payload/evidence private-path and all source
hash checks pass. No overlay matcher, canonical containment, strict selection,
dependency, default, permission, old candidate, GUI or release build change.
