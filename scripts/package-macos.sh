#!/usr/bin/env bash
set -euo pipefail
source "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/packaging/common.sh"
case "$target" in aarch64-apple-darwin|x86_64-apple-darwin|universal-apple-darwin) ;; *) echo "unsupported macOS target: $target" >&2; exit 2;; esac
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-14.0}"
if [[ "$dry_run" == 1 ]]; then
  if [[ "$target" == universal-apple-darwin ]]; then
    echo 'build x86_64-apple-darwin + aarch64-apple-darwin; lipo -create (never a Cargo universal target)'
  fi
  echo "renderer=gpui features=desktop target=$target profile=$profile version=$version minimum=$MACOSX_DEPLOYMENT_TARGET"
  echo "output=$output/Weather.app + Weather.app.zip + Weather_${version}_${target}.dmg"
  exit 0
fi
[[ "$(uname -s)" == Darwin ]] || { echo 'macOS host required' >&2; exit 1; }
for tool in lipo otool plutil codesign ditto hdiutil strip python3; do command -v "$tool" >/dev/null; done
app="$output/Weather.app"
stage="$(mktemp -d "$output/.stage.XXXXXX")"
trap 'rm -rf "$stage"' EXIT
mkdir -p "$stage/Weather.app/Contents/"{MacOS,Resources}
binary="$stage/Weather.app/Contents/MacOS/weather.app"
cp "$repository_root/LICENSE" "$stage/Weather.app/Contents/Resources/LICENSE"
cp "$repository_root/weather-renderer/gpui/3rdparty/THIRD_PARTY_NOTICES.txt" "$stage/Weather.app/Contents/Resources/THIRD_PARTY_NOTICES.txt"
prune_ci_build_intermediates() {
  local profile_root="$1"
  [[ "${GITHUB_ACTIONS:-}" == "true" ]] || return 0
  rm -rf "$profile_root/deps" "$profile_root/build" "$profile_root/incremental" "$profile_root/.fingerprint"
}
if [[ "$target" == universal-apple-darwin ]]; then
  build_gpui x86_64-apple-darwin
  x86_64_binary="$(binary_path x86_64-apple-darwin)"
  if [[ "${GITHUB_ACTIONS:-}" == "true" ]]; then
    cp "$x86_64_binary" "$stage/weather-app-x86_64"
    prune_ci_build_intermediates "$(dirname "$x86_64_binary")"
    x86_64_binary="$stage/weather-app-x86_64"
  fi
  build_gpui aarch64-apple-darwin
  aarch64_binary="$(binary_path aarch64-apple-darwin)"
  lipo -create "$x86_64_binary" "$aarch64_binary" -output "$binary"
  rm -f "$stage/weather-app-x86_64"
  prune_ci_build_intermediates "$(dirname "$aarch64_binary")"
else
  build_gpui "$target"
  built_binary="$(binary_path "$target")"
  cp "$built_binary" "$binary"
  prune_ci_build_intermediates "$(dirname "$built_binary")"
fi
chmod 755 "$binary"
[[ "$profile" != dev ]] || strip -S "$binary"
python3 - "$binary" "$repository_root" "$target_directory" <<'PYPATH'
from pathlib import Path
import os, sys
body = Path(sys.argv[1]).read_bytes()
for private in [*sys.argv[2:], os.environ.get('HOME')]:
    if private and private.encode() in body:
        raise SystemExit('checkout/home/target absolute path remains in binary; refusing bundle')
PYPATH
archs="$(lipo -archs "$binary")"
case "$target:$archs" in aarch64-apple-darwin:arm64|x86_64-apple-darwin:x86_64|universal-apple-darwin:'x86_64 arm64'|universal-apple-darwin:'arm64 x86_64') ;; *) echo "unexpected architectures: $archs" >&2; exit 1;; esac
otool -L "$binary" > "$output/dependencies.txt"
if awk '/^\t/ {print $1}' "$output/dependencies.txt" | grep -Ev '^(/usr/lib/|/System/Library/|$)'; then
  echo 'non-system dylib requires explicit bundling; refusing incomplete app' >&2; exit 1
fi
otool -l "$binary" > "$output/load-commands.txt"
cp weather-renderer/gpui/assets/bundle-icons/icon.icns "$stage/Weather.app/Contents/Resources/icon.icns"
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
codesign --force --sign - "$stage/Weather.app"
codesign --verify --deep --strict "$stage/Weather.app"
rm -rf "$app"
mv "$stage/Weather.app" "$app"
ditto -c -k --sequesterRsrc --keepParent "$app" "$output/Weather.app.zip"
mkdir "$stage/dmg"
ditto "$app" "$stage/dmg/Weather.app"
ln -s /Applications "$stage/dmg/Applications"
dmg_src_mb="$(du -sm "$stage/dmg" | awk '{print $1}')"
dmg_size_mb="$((dmg_src_mb + dmg_src_mb / 4 + 64))"
hdiutil create -volname Weather -srcfolder "$stage/dmg" -fs HFS+ -size "${dmg_size_mb}m" -ov -format UDZO "$output/Weather_${version}_${target}.dmg"
python3 "$repository_root/scripts/packaging/package_manifest.py" \
  --output "$output" --target "$target" --profile "$profile" --version "$version" \
  --minimum "$MACOSX_DEPLOYMENT_TARGET"
(cd "$output"; shasum -a 256 Weather.app.zip "Weather_${version}_${target}.dmg" manifest.json > SHA256SUMS; shasum -a 256 -c SHA256SUMS)
printf 'Built Weather: %s\n' "$output"
