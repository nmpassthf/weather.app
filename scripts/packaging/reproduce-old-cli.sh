#!/usr/bin/env bash
# Build only the real original 0.1.4 daemon/TUI from immutable local history.
set -euo pipefail
[[ $# == 2 ]] || { echo 'usage: SOURCE_REPOSITORY NEW_RUN_DIRECTORY' >&2; exit 2; }
source_repository="$(cd "$1" && pwd)"
[[ ! -e "$2" ]] || { echo 'run directory must be new' >&2; exit 2; }
mkdir -p "$2"
run="$(cd "$2" && pwd)"
exec > >(tee "$run/build.log") 2>&1
trap 'result=$?; echo "$result" > "$run/exit-code"; date -u +%FT%TZ > "$run/ended-at"; exit "$result"' EXIT
date -u +%FT%TZ > "$run/started-at"
revision=3e9ba8cda3f75b67742f592d5698e4f9efabf8dc
git init -q "$run/source"
git -C "$run/source" fetch --no-tags "$source_repository" "$revision"
git -C "$run/source" checkout --detach FETCH_HEAD
[[ "$(git -C "$run/source" rev-parse HEAD)" == "$revision" ]]
[[ ! -e "$run/source/.git/objects/info/alternates" ]]
cd "$run/source"
git status --porcelain=v1 --untracked-files=all > "$run/source-status-before.txt"
[[ ! -s "$run/source-status-before.txt" ]]
export CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$run/cargo-target" CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0
printf '%s\n' 'CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=<run>/cargo-target CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 cargo build --offline --locked -p weather-app --no-default-features --features daemon,tui' > "$run/build-command.txt"
cargo build --offline --locked -p weather-app --no-default-features --features daemon,tui
git status --porcelain=v1 --untracked-files=all > "$run/source-status-after.txt"
[[ ! -s "$run/source-status-after.txt" ]]
shasum -a 256 "$run/cargo-target/debug/weather-app" > "$run/binary-SHA256"
"$run/cargo-target/debug/weather-app" daemon --version > "$run/binary-version.txt"
