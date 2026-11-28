#!/usr/bin/env bash
# Independent local Git transport; no worktree, hardlinks, alternates or target reuse.
# Usage: reproduce-clean-macos.sh SOURCE_REPOSITORY FULL_COMMIT NEW_RUN_DIRECTORY [--allow-incomplete-notices]
set -euo pipefail
[[ $# == 3 || ( $# == 4 && "$4" == --allow-incomplete-notices ) ]] || {
  echo 'usage: SOURCE_REPOSITORY FULL_COMMIT NEW_RUN_DIRECTORY [--allow-incomplete-notices]' >&2; exit 2;
}
profile=release
notice_args=()
if [[ $# == 4 ]]; then
  profile=dev
  notice_args+=(--allow-incomplete-notices)
fi
source_repository="$(cd "$1" && pwd)"
revision="$2"
[[ "$revision" =~ ^[0-9a-f]{40}$ ]] || { echo 'full immutable commit required' >&2; exit 2; }
[[ ! -e "$3" ]] || { echo 'run directory must be new' >&2; exit 2; }
mkdir -p "$3"
run="$(cd "$3" && pwd)"
exec > >(tee "$run/reproduce.log") 2>&1
trap 'result=$?; printf "%s\n" "$result" > "$run/exit-code"; date -u +%FT%TZ > "$run/ended-at"; exit "$result"' EXIT
date -u +%FT%TZ > "$run/started-at"
printf '%s\n' "$revision" > "$run/source-commit"
printf 'source=%q\nrevision=%q\nrun=%q\n' "$source_repository" "$revision" "$run"
git init -q "$run/source"
git -C "$run/source" fetch --no-tags "$source_repository" "$revision"
git -C "$run/source" checkout --detach FETCH_HEAD
[[ "$(git -C "$run/source" rev-parse HEAD)" == "$revision" ]]
[[ ! -e "$run/source/.git/objects/info/alternates" ]]
[[ -d "$run/source/.git" && ! -L "$run/source/.git" ]]
git -C "$run/source" status --porcelain=v1 --untracked-files=all > "$run/source-status-before.txt"
[[ ! -s "$run/source-status-before.txt" ]]
# A copied object must never share an inode with any source object.
python3 - "$source_repository" "$run/source" <<'PY'
import os, pathlib, subprocess, sys
source = pathlib.Path(subprocess.check_output(['git', '-C', sys.argv[1], 'rev-parse', '--absolute-git-dir'], text=True).strip()) / 'objects'
copy = pathlib.Path(sys.argv[2]) / '.git' / 'objects'
inodes = {(p.stat().st_dev, p.stat().st_ino) for p in source.rglob('*') if p.is_file()}
assert not any((p.stat().st_dev, p.stat().st_ino) in inodes for p in copy.rglob('*') if p.is_file()), 'shared Git object inode'
print('independent Git object inodes; no alternates')
PY
(cd "$run/source"; rustc -vV; cargo -V; sw_vers; xcode-select -p; clang --version; uname -a) > "$run/toolchain.txt" 2>&1
# Full Xcode is optional when Command Line Tools suffice; preserve its diagnostic.
(xcodebuild -version > "$run/xcode-version.txt" 2>&1) || printf '%s\n' "$?" > "$run/xcode-version-exit-code"
export CARGO_NET_OFFLINE=true
export CARGO_TARGET_DIR="$run/cargo-target"
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
# Existing packaging remaps the checkout and HOME, but this independent target
# lives outside both. Remap generated source diagnostics as well, without editing
# the pinned source snapshot or reusing a previously compiled artifact.
export CARGO_ENCODED_RUSTFLAGS="$(python3 - "$CARGO_TARGET_DIR" <<'PYFLAGS'
import os, sys
flags = os.environ.get('CARGO_ENCODED_RUSTFLAGS', '').split('\x1f') if 'CARGO_ENCODED_RUSTFLAGS' in os.environ else os.environ.get('RUSTFLAGS', '').split()
flags = [flag for flag in flags if flag]
flags.append('--remap-path-prefix=' + sys.argv[1] + '=/build-target')
print('\x1f'.join(flags))
PYFLAGS
)"
python3 - <<'PYENV' > "$run/build-environment.json"
import json, os
keys = ['CARGO_NET_OFFLINE', 'CARGO_TARGET_DIR', 'CARGO_BUILD_JOBS', 'CARGO_HOME',
        'CARGO_ENCODED_RUSTFLAGS', 'RUSTFLAGS', 'MACOSX_DEPLOYMENT_TARGET',
        'WEATHER_BUILD_VERSION', 'SDKROOT']
print(json.dumps({key: os.environ.get(key) for key in keys}, indent=2))
assert not os.environ.get('WEATHER_BUILD_VERSION'), 'version override would mask Git provenance'
PYENV
cp "$0" "$run/reproduction-harness.sh"
printf 'CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=%q MACOSX_DEPLOYMENT_TARGET=%q CARGO_ENCODED_RUSTFLAGS=%q bash scripts/package-macos.sh --target aarch64-apple-darwin --profile %q --output %q %s\n' "$CARGO_TARGET_DIR" "$MACOSX_DEPLOYMENT_TARGET" "$CARGO_ENCODED_RUSTFLAGS" "$profile" "$run/candidate" "${notice_args[*]-}" > "$run/build-command.txt"
(cd "$run/source"; bash scripts/package-macos.sh --target aarch64-apple-darwin --profile "$profile" --output "$run/candidate" ${notice_args[@]+"${notice_args[@]}"})
git -C "$run/source" status --porcelain=v1 --untracked-files=all > "$run/source-status-after.txt"
[[ ! -s "$run/source-status-after.txt" ]]
(cd "$run/source"; cargo metadata --offline --locked --format-version 1 --no-deps) > "$run/workspace-metadata.json"
shasum -a 256 "$run/source/Cargo.lock" > "$run/lockfile-SHA256"
# Static inspection only: never execute application/daemon even for --version.
cp "$run/candidate/manifest.json" "$run/build-provenance.json"
codesign --verify --deep --strict "$run/candidate/Weather.app" > "$run/signature-verify.txt" 2>&1
codesign -dv --verbose=4 "$run/candidate/Weather.app" > "$run/signature-details.txt" 2>&1
for dmg in "$run/candidate"/*.dmg; do hdiutil verify "$dmg"; done > "$run/dmg-verify.txt" 2>&1
python3 - "$run" <<'PY'
import hashlib, json, os, pathlib, sys
run = pathlib.Path(sys.argv[1])
def digest(path):
    value = hashlib.sha256()
    with path.open('rb') as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b''):
            value.update(block)
    return value.hexdigest()
for p in (run / 'candidate' / 'Weather.app').rglob('*'):
    if not p.is_file():
        continue
    data = p.read_bytes()
    for raw_path in [str(run / 'source'), str(run / 'cargo-target'), os.environ.get('HOME', '')]:
        if raw_path and raw_path.encode() in data:
            raise SystemExit('absolute build path in bundle: ' + str(p))
files = [{'path': str(p.relative_to(run / 'candidate')), 'bytes': p.stat().st_size,
          'sha256': digest(p)}
         for p in sorted((run / 'candidate').rglob('*')) if p.is_file()]
(run / 'artifact-hashes.json').write_text(json.dumps(files, indent=2) + '\n')
PY
printf 'PASS: clean immutable checkout %s app/ZIP/DMG built offline; not byte-determinism, license clearance or runtime acceptance\n' "$profile"
