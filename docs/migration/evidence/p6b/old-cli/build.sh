#!/usr/bin/env bash
set -euo pipefail
run="$(cd "$(dirname "$0")" && pwd)"
trap 'result=$?; echo "$result" > "$run/exit-code"; date -u +%FT%TZ > "$run/ended-at"; exit "$result"' EXIT
date -u +%FT%TZ > "$run/started-at"
cd "$run/source"
export CARGO_NET_OFFLINE=true CARGO_TARGET_DIR="$run/cargo-target" CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0
printf '%s\n' 'CARGO_NET_OFFLINE=true CARGO_TARGET_DIR=<run>/cargo-target CARGO_BUILD_JOBS=2 CARGO_PROFILE_DEV_DEBUG=0 cargo build --offline --locked -p weather-app --no-default-features --features daemon,tui' > "$run/build-command.txt"
cargo build --offline --locked -p weather-app --no-default-features --features daemon,tui
git status --porcelain=v1 --untracked-files=all > "$run/source-status-after.txt"
[[ ! -s "$run/source-status-after.txt" ]]
shasum -a 256 "$run/cargo-target/debug/weather-app" > "$run/binary-SHA256"
"$run/cargo-target/debug/weather-app" daemon --version > "$run/binary-version.txt"
