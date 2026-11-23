#!/bin/sh
set -u
ROOT=$(CDPATH= cd -- "$(dirname "$0")/../../../.." && pwd)
cd "$ROOT" || exit 1
OUT="$ROOT/docs/migration/evidence/p1e-integration"
printf 'name\texit_code\tcommand\tlog_absolute_path\n' > "$OUT/command-results.tsv"
failed=0
run() {
 name=$1; shift
 "$@" > "$OUT/$name.log" 2>&1
 code=$?
 python3 -c 'import pathlib,sys; p=pathlib.Path(sys.argv[1]); s=p.read_text(); p.write_text(s.rstrip()+"\n" if s.strip() else "")' "$OUT/$name.log"
 printf '%s\t%s\t%s\t%s\n' "$name" "$code" "$*" "$OUT/$name.log" >> "$OUT/command-results.tsv"
 echo "$name: $code"
 if [ "$code" -ne 0 ]; then failed=1; fi
}
run core-tests cargo test --locked -p weather-gui-core -- --nocapture
run core-daemon-tests cargo test --locked -p weather-gui-core --features daemon -- --nocapture
run launcher-check cargo check --locked -p weather-app --features gui
run tauri-tests cargo test --locked -p weather-app --features gui --lib
run core-clippy cargo clippy --locked -p weather-gui-core -p weather-renderer-common --all-targets --all-features -- -D warnings
run tauri-clippy cargo clippy --locked -p weather-app --features gui --lib -- -D warnings
run fmt sh -c 'rustfmt --edition 2024 --check weather-renderer/gui-core/src/lib.rs weather-renderer/gui-core/src/preferences.rs weather-renderer/gui-core/src/presentation/*.rs weather-renderer/gui-core/src/service.rs weather-renderer/gui-core/src/service/tests.rs weather-renderer/common/src/daemon.rs weather-renderer/gui/src-tauri/src/lib.rs'
run selection-tests sh -c 'cd weather-renderer/gui && bun test tests/recovery.test.ts && bunx tsc --noEmit'
exit "$failed"
