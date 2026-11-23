#!/usr/bin/env bash
set -euo pipefail
source "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/packaging/common.sh"
case "$target" in aarch64-apple-darwin|x86_64-apple-darwin|universal-apple-darwin) ;; *) echo "unsupported macOS target: $target" >&2; exit 2;; esac
# Preserve the planned deployment target; older-system runtime acceptance is still open.
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-11.0}"
if [[ "$dry_run" == 1 ]]; then
  if [[ "$target" == universal-apple-darwin ]]; then
    echo 'build x86_64-apple-darwin + aarch64-apple-darwin; lipo -create (never a Cargo universal target)'
  fi
  echo "renderer=gui-gpui features=daemon,tui,gui-gpui target=$target profile=$profile version=$version minimum=$MACOSX_DEPLOYMENT_TARGET"
  echo "output=$output/Weather.app + Weather.app.zip + Weather_${version}_${target}.dmg; local candidate, not notarized"
  exit 0
fi
[[ "$(uname -s)" == Darwin ]] || { echo 'macOS host required' >&2; exit 1; }
for tool in lipo otool plutil codesign ditto hdiutil python3; do command -v "$tool" >/dev/null; done
app="$output/Weather.app"
[[ ! -e "$app" ]] || { echo "output already exists: $app (choose a fresh --output)" >&2; exit 1; }
stage="$(mktemp -d "$output/.stage.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/Weather.app/Contents/"{MacOS,Resources}
binary="$stage/Weather.app/Contents/MacOS/weather.app"
if [[ "$target" == universal-apple-darwin ]]; then
  build_gpui x86_64-apple-darwin
  build_gpui aarch64-apple-darwin
  lipo -create "$(binary_path x86_64-apple-darwin)" \
    "$(binary_path aarch64-apple-darwin)" -output "$binary"
else
  build_gpui "$target"
  cp "$(binary_path "$target")" "$binary"
fi
chmod 755 "$binary"
python3 - "$binary" "$repository_root" <<'PYPATH'
from pathlib import Path
import sys
if sys.argv[2].encode() in Path(sys.argv[1]).read_bytes():
    raise SystemExit('checkout absolute path remains in binary; refusing candidate')
PYPATH
archs="$(lipo -archs "$binary")"
case "$target:$archs" in aarch64-apple-darwin:arm64|x86_64-apple-darwin:x86_64|universal-apple-darwin:'x86_64 arm64'|universal-apple-darwin:'arm64 x86_64') ;; *) echo "unexpected architectures: $archs" >&2; exit 1;; esac
otool -L "$binary" > "$output/dependencies.txt"
# No unchecked developer/homebrew dylibs or arch-specific external payload.
if awk '/^\t/ {print $1}' "$output/dependencies.txt" | grep -Ev '^(/usr/lib/|/System/Library/|$)'; then
  echo 'non-system dylib requires explicit bundling; refusing incomplete app' >&2; exit 1
fi
otool -l "$binary" > "$output/load-commands.txt"
cp weather-renderer/gui-assets/bundle-icons/icon.icns "$stage/Weather.app/Contents/Resources/icon.icns"
write_notices "$stage/Weather.app/Contents/Resources"
python3 - "$stage/Weather.app/Contents/Info.plist" "$version" "$MACOSX_DEPLOYMENT_TARGET" <<'PY'
import plistlib, sys
with open(sys.argv[1], 'wb') as f:
    plistlib.dump(dict(CFBundleName='Weather', CFBundleDisplayName='Weather',
        CFBundleIdentifier='dev.weather.desktop', CFBundleExecutable='weather.app',
        CFBundlePackageType='APPL', CFBundleInfoDictionaryVersion='6.0',
        LSApplicationCategoryType='public.app-category.weather',
        CFBundleShortVersionString=sys.argv[2],
        CFBundleVersion=sys.argv[2], CFBundleIconFile='icon.icns',
        LSMinimumSystemVersion=sys.argv[3], NSHighResolutionCapable=True,
        NSPrincipalClass='NSApplication'), f)
PY
plutil -lint "$stage/Weather.app/Contents/Info.plist"
# Ad-hoc signing is local integrity only, never Developer ID or notarization.
codesign --force --sign - "$stage/Weather.app"
codesign --verify --deep --strict "$stage/Weather.app"
mv "$stage/Weather.app" "$app"
ditto -c -k --sequesterRsrc --keepParent "$app" "$output/Weather.app.zip"
mkdir "$stage/dmg"
ditto "$app" "$stage/dmg/Weather.app"
ln -s /Applications "$stage/dmg/Applications"
hdiutil create -volname Weather -srcfolder "$stage/dmg" -ov -format UDZO "$output/Weather_${version}_${target}.dmg"
(cd "$output"; shasum -a 256 Weather.app.zip "Weather_${version}_${target}.dmg" > SHA256SUMS; shasum -a 256 -c SHA256SUMS)
printf 'Local ad-hoc candidate only; not notarized: %s\n' "$output"
