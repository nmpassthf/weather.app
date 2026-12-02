#!/usr/bin/env bash
set -euo pipefail
source "$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")" && pwd)/packaging/common.sh"
case "$target" in x86_64-unknown-linux-gnu) deb_arch=amd64; appimage_arch=x86_64;; aarch64-unknown-linux-gnu) deb_arch=arm64; appimage_arch=aarch64;; *) echo "unsupported Linux target: $target" >&2; exit 2;; esac
if [[ "$dry_run" == 1 ]]; then
  echo "renderer=gpui features=desktop target=$target profile=$profile version=$version; DEB + real AppImage; pinned local APPIMAGETOOL + APPIMAGETOOL_SHA256 required"; exit 0
fi
[[ "$(uname -s)" == Linux ]] || { echo 'Linux host required' >&2; exit 1; }
: "${APPIMAGETOOL:?provide an existing pinned appimagetool (no automatic download)}"
: "${APPIMAGETOOL_SHA256:?provide the pinned tool SHA256}"
printf '%s  %s\n' "$APPIMAGETOOL_SHA256" "$APPIMAGETOOL" | sha256sum -c -
for tool in dpkg-deb dpkg-shlibdeps readelf ldd patchelf; do command -v "$tool" >/dev/null; done
build_gpui "$target"
binary="$(binary_path "$target")"
readelf --version-info "$binary" > "$output/symbol-versions.txt"
highest="$(grep -o 'GLIBC_[0-9.]*' "$output/symbol-versions.txt" | sort -Vu | tail -1)"
[[ -n "$highest" && "$(printf '%s\n' "$highest" GLIBC_2.35 | sort -V | tail -1)" == GLIBC_2.35 ]] || { echo "GLIBC ceiling exceeded: $highest" >&2; exit 1; }
ldd "$binary" > "$output/dependencies.txt"
! grep -q 'not found' "$output/dependencies.txt"
stage="$(mktemp -d "$output/.stage.XXXXXX")"; trap 'rm -rf "$stage"' EXIT
root="$stage/Weather.AppDir"
mkdir -p "$root/usr/bin" "$root/usr/share/applications" "$root/usr/share/icons/hicolor/256x256/apps" "$root/usr/share/doc/weather"
cp "$binary" "$root/usr/bin/weather.app"
chmod 755 "$root/usr/bin/weather.app"
cp weather-renderer/gui-assets/bundle-icons/128x128@2x.png "$root/usr/share/icons/hicolor/256x256/apps/weather.png"
cat > "$root/usr/share/applications/dev.weather.desktop.desktop" <<'DESKTOP'
[Desktop Entry]
Type=Application
Name=Weather
Exec=weather.app gui
Icon=weather
Categories=Utility;
Terminal=false
DESKTOP
cp "$repository_root/LICENSE" "$root/usr/share/doc/weather/LICENSE"
cp "$repository_root/3rdparty/THIRD_PARTY_NOTICES.txt" "$root/usr/share/doc/weather/THIRD_PARTY_NOTICES.txt"
cp "$root/usr/share/applications/dev.weather.desktop.desktop" "$root/weather.desktop"
cp "$root/usr/share/icons/hicolor/256x256/apps/weather.png" "$root/weather.png"
cat > "$root/AppRun" <<'APPRUN'
#!/bin/sh
HERE=$(CDPATH= cd -- "$(dirname -- "$0")" && pwd)
exec "$HERE/usr/bin/weather.app" "$@"
APPRUN
chmod 755 "$root/AppRun"
# Resolve runtime library requirements, including non-WebView GUI libraries.
mkdir "$stage/debian"
printf 'Source: weather\nSection: utils\nPriority: optional\nMaintainer: Weather\nStandards-Version: 4.6.0\n' > "$stage/debian/control"
depends="$(cd "$stage"; dpkg-shlibdeps -O -e "$root/usr/bin/weather.app" | sed -n 's/^shlibs:Depends=//p')"
[[ -n "$depends" ]] || { echo 'missing DEB runtime dependencies' >&2; exit 1; }
mkdir "$root/DEBIAN"
printf 'Package: weather\nVersion: %s\nArchitecture: %s\nMaintainer: Weather\nDepends: %s\nDescription: Weather desktop application\n' "$version" "$deb_arch" "$depends" > "$root/DEBIAN/control"
dpkg-deb --root-owner-group --build "$root" "$output/Weather_${version}_${deb_arch}.deb"
rm -rf "$root/DEBIAN"
# Bundle resolved non-system libraries; glibc/loader and hardware driver stack stay
# on the host. ldd output includes transitive libraries. Never copy vendor drivers.
mkdir -p "$root/usr/lib"
awk '/=> \// {print $3}' "$output/dependencies.txt" | while IFS= read -r library; do
  case "$(basename "$library")" in
    libc.so.*|libm.so.*|libdl.so.*|librt.so.*|libpthread.so.*|libresolv.so.*|libutil.so.*|libanl.so.*|libnss_*|libvulkan.so.*|libGL*|libEGL*|libdrm*|libgbm*) continue;;
  esac
  cp -L "$library" "$root/usr/lib/"
done
patchelf --set-rpath '$ORIGIN/../lib' "$root/usr/bin/weather.app"
for library in "$root"/usr/lib/*; do
  [[ -f "$library" ]] || continue
  chmod u+w "$library"
  patchelf --set-rpath '$ORIGIN' "$library"
done
LD_LIBRARY_PATH="$root/usr/lib" ldd "$root/usr/bin/weather.app" > "$output/appimage-dependencies.txt"
! grep -q 'not found' "$output/appimage-dependencies.txt"
# appimagetool does not bundle host Vulkan drivers; dependency inventories require review.
ARCH="$appimage_arch" "$APPIMAGETOOL" "$root" "$output/Weather_${version}_${appimage_arch}.AppImage"
(cd "$output"; sha256sum ./*.deb ./*.AppImage > SHA256SUMS; sha256sum -c SHA256SUMS)
