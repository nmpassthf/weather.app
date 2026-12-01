#!/usr/bin/env bash

set -euo pipefail

script_dir="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)"
repository_root="$(cd -- "$script_dir/../.." && pwd)"
cd "$repository_root"

: "${TESTED_COMMIT:?TESTED_COMMIT is required}"
: "${SOURCE_RUN:?SOURCE_RUN is required}"
: "${GITHUB_RUN_ID:?GITHUB_RUN_ID is required}"

[[ "${WEATHER_RENDERER:-gpui}" == gpui ]] || { echo 'Only GPUI is supported; legacy renderer removed' >&2; exit 2; }
# Uses existing pinned local APPIMAGETOOL + SHA256; no acquisition fallback.
./scripts/package-linux.sh --target x86_64-unknown-linux-gnu --output "$repository_root/target/x86_64-unknown-linux-gnu/release/bundle"
mkdir -p dist/linux
cp target/x86_64-unknown-linux-gnu/release/bundle/*.AppImage target/x86_64-unknown-linux-gnu/release/bundle/*.deb dist/linux/

jq -n \
  --arg target "linux-x86_64" \
  --arg commit "$TESTED_COMMIT" \
  --arg source_run "$SOURCE_RUN" \
  --arg bundle_run "$GITHUB_RUN_ID" \
  '{target: $target, commit: $commit, source_run: $source_run, bundle_run: $bundle_run}' \
  > dist/linux/manifest.json
(
  cd dist/linux
  find . -type f ! -name SHA256SUMS -exec sha256sum {} + | sort > SHA256SUMS
)
