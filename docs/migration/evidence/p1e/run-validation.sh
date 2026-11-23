#!/bin/sh
# Run from any cwd; all saved logs use absolute paths. No daemon/user config is used.
set -u
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../../../.." && pwd)
cd "$ROOT" || exit 1
OUT="$ROOT/docs/migration/evidence/p1e"
printf 'name\texit_code\tcommand\tlog_absolute_path\n' > "$OUT/command-results.tsv"
failed=0
run() {
 name=$1; shift
 "$@" > "$OUT/$name.log" 2>&1
 code=$?
 printf '%s\t%s\t%s\t%s\n' "$name" "$code" "$*" "$OUT/$name.log" >> "$OUT/command-results.tsv"
 echo "$name: $code"
 if [ "$code" -ne 0 ]; then failed=1; fi
}
run core-tests cargo test --locked -p weather-gui-core -- --nocapture
run core-daemon-tests cargo test --locked -p weather-gui-core --features daemon -- --nocapture
run tauri-gui-tests cargo test --locked -p weather-app --no-default-features --features gui --lib
run tauri-daemon-tests cargo test --locked -p weather-app --features gui --lib
run tauri-check cargo check --locked -p weather-app --no-default-features --features gui
run tauri-daemon-check cargo check --locked -p weather-app --features gui
run core-clippy cargo clippy --locked -p weather-gui-core --all-targets --all-features -- -D warnings
run tauri-clippy cargo clippy --locked -p weather-app --features gui --lib -- -D warnings
run fmt rustfmt --edition 2024 --check weather-renderer/gui-core/src/service.rs weather-renderer/gui-core/src/service/tests.rs weather-renderer/gui-core/src/cache.rs weather-renderer/gui/src-tauri/src/lib.rs
run diff-check git diff --check
exit "$failed"
