#!/usr/bin/env bash
# Shared local packaging contract. No CI environment or frontend toolchain needed.
set -euo pipefail
repository_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
cd "$repository_root"
target="${PACKAGE_TARGET:-$(rustc -vV | awk '/^host:/ {print $2}')}"
profile="${PACKAGE_PROFILE:-release}"
output="${PACKAGE_OUTPUT:-$repository_root/target/gpui-candidate}"
dry_run=0
allow_incomplete_notices=0
while (($#)); do
  case "$1" in
    --target|--profile|--output)
      [[ $# -ge 2 && -n "$2" ]] || { echo "missing value: $1" >&2; exit 2; }
      case "$1" in --target) target="$2";; --profile) profile="$2";; --output) output="$2";; esac
      shift 2;;
    --dry-run) dry_run=1; shift;;
    --allow-incomplete-notices) allow_incomplete_notices=1; shift;;
    *) echo "unknown packaging option: $1" >&2; exit 2;;
  esac
done
case "$profile" in release|release-lto-static|dev) ;; *) echo "unsupported profile: $profile" >&2; exit 2;; esac
if [[ "$allow_incomplete_notices" == 1 ]]; then
  [[ "$profile" == dev && "$target" == *-apple-darwin &&
     -z "${CI:-}${GITHUB_ACTIONS:-}${GITHUB_RUN_ID:-}${GITLAB_CI:-}" ]] || {
    echo '--allow-incomplete-notices is restricted to local macOS dev candidates; CI/release forbidden' >&2; exit 2;
  }
fi
notices_complete=true
profile_dir="$profile"
[[ "$profile" != dev ]] || profile_dir=debug
# Resolve version and configured target directory instead of assuming ./target.
metadata="$(cargo metadata --locked --offline --no-deps --format-version 1)"
version="$(printf '%s' "$metadata" | python3 -c 'import json,sys; print(next(p["version"] for p in json.load(sys.stdin)["packages"] if p["name"] == "weather-app"))')"
target_directory="$(printf '%s' "$metadata" | python3 -c 'import json,sys; print(json.load(sys.stdin)["target_directory"])')"
mkdir -p "$output"
output="$(cd "$output" && pwd)"
binary_path() {
  if [[ "$1" == "$(rustc -vV | awk '/^host:/ {print $2}')" ]]; then
    printf '%s/%s/weather-app' "$target_directory" "$profile_dir"
  else
    printf '%s/%s/%s/weather-app' "$target_directory" "$1" "$profile_dir"
  fi
}
build_gpui() {
  local build_target="$1"
  local build_args=(--locked --offline -p weather-app --no-default-features
    --features daemon,tui,gui-gpui --profile "$profile")
  if [[ "$profile" == dev ]]; then
    # RustEmbed otherwise reads Kit icons from the developer's registry checkout.
    # Keep application assertions; the generated asset impl and RustEmbed's
    # cfg-gated Filenames enum must agree on embedded rather than filesystem mode.
    build_args+=(--config 'profile.dev.package.gpui-kit-assets.debug-assertions=false'
      --config 'profile.dev.package.rust-embed.debug-assertions=false')
  fi
  if [[ "$build_target" != "$(rustc -vV | awk '/^host:/ {print $2}')" ]]; then
    build_args+=(--target "$build_target")
  fi
  # Generated Rust diagnostics must not disclose checkout/home paths in a bundle.
  # Cargo's encoded flags preserve path arguments containing whitespace.
  local encoded_flags
  encoded_flags="$(python3 - "$repository_root" "$target_directory" <<'PYFLAGS'
import os, sys
flags = (os.environ['CARGO_ENCODED_RUSTFLAGS'].split('\x1f')
         if 'CARGO_ENCODED_RUSTFLAGS' in os.environ
         else os.environ.get('RUSTFLAGS', '').split())
flags = [flag for flag in flags if flag]
flags.append('--remap-path-prefix=' + sys.argv[2] + '=/build-target')
flags.append('--remap-path-prefix=' + sys.argv[1] + '=/weather')
if os.environ.get('HOME'):
    flags.append('--remap-path-prefix=' + os.environ['HOME'] + '=/build-home')
print('\x1f'.join(flags))
PYFLAGS
)"
  CARGO_ENCODED_RUSTFLAGS="$encoded_flags" cargo build "${build_args[@]}"
}
write_notices() {
  cp "$repository_root/LICENSE" "$1/LICENSE"
  local notice_args=()
  [[ "$allow_incomplete_notices" != 1 ]] || notice_args+=(--allow-incomplete)
  if [[ "$target" == universal-apple-darwin ]]; then
    for notice_target in x86_64-apple-darwin aarch64-apple-darwin; do
      python3 "$repository_root/scripts/packaging/generate_notices.py" \
        --target "$notice_target" --output "$output/notices-$notice_target" ${notice_args[@]+"${notice_args[@]}"}
      cp -R "$output/notices-$notice_target" "$1/THIRD_PARTY_NOTICES-$notice_target"
    done
  else
    python3 "$repository_root/scripts/packaging/generate_notices.py" \
      --target "$target" --output "$output/notices-$target" ${notice_args[@]+"${notice_args[@]}"}
    cp -R "$output/notices-$target" "$1/THIRD_PARTY_NOTICES"
  fi
  notices_complete="$(python3 - "$1" <<'PYNOTICE'
import json, pathlib, sys
manifests = list(pathlib.Path(sys.argv[1]).glob('THIRD_PARTY_NOTICES*/manifest.json'))
assert manifests, 'missing notice manifests'
print(str(all(not json.loads(p.read_text())['gaps'] for p in manifests)).lower())
PYNOTICE
)"
  cat > "$1/CANDIDATE.txt" <<NOTICE
LOCAL CANDIDATE ONLY — DO NOT DISTRIBUTE OR PUBLISH
Weather $version — GPUI local candidate; profile=$profile; target=$target
notices_complete=$notices_complete; incomplete notices keep license delivery OPEN.
Not a signed/notarized release. Native GUI, installer compatibility and old-system acceptance remain OPEN.
Kit assets/icons and Metal shaders are embedded by the locked Rust dependencies.
Text uses OS font fallback; no downloaded fonts or application-relative cwd resources.
Dependency original license texts and source inventory: THIRD_PARTY_NOTICES* in this payload.
NOTICE
}
