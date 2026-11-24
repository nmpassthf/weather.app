#!/usr/bin/env bash
set -euo pipefail
root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/../.." && pwd)"
tmp="$(mktemp -d)"; trap 'rm -rf "$tmp"' EXIT
for script in "$root"/scripts/package-*.sh "$root"/scripts/packaging/*.sh; do bash -n "$script"; done
cd "$tmp"
MACOSX_DEPLOYMENT_TARGET= GPUI_MACOSX_DEPLOYMENT_TARGET= \
  "$root/scripts/package-macos.sh" --dry-run --target aarch64-apple-darwin --output "$tmp/mac" > "$tmp/mac.txt"
grep -q 'features=daemon,tui,gui-gpui target=aarch64-apple-darwin' "$tmp/mac.txt"
grep -q 'minimum=14.0$' "$tmp/mac.txt"
"$root/scripts/package-macos.sh" --dry-run --target universal-apple-darwin --output "$tmp/universal" > "$tmp/universal.txt"
grep -q 'lipo -create' "$tmp/universal.txt"
"$root/scripts/package-linux.sh" --dry-run --target x86_64-unknown-linux-gnu --output "$tmp/linux" > "$tmp/linux.txt"
grep -q 'real AppImage' "$tmp/linux.txt"
if "$root/scripts/package-macos.sh" --dry-run --target invalid --output "$tmp/bad" > "$tmp/bad.txt" 2>&1; then echo 'invalid target accepted' >&2; exit 1; fi
if "$root/scripts/package-macos.sh" --unknown > "$tmp/bad.txt" 2>&1; then echo 'invalid option accepted' >&2; exit 1; fi
make -C "$root" -n bundle-gpui > "$tmp/make.txt"
! grep -Eq '(bun|npm|tauri build)' "$tmp/make.txt"
echo 'PASS: syntax, explicit GPUI selectors, macOS universal real targets, arbitrary cwd, invalid options, no Bun'
