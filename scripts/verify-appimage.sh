#!/usr/bin/env bash
# verify-appimage.sh <AppImage>: geen schermbibliotheken erin, wel launcher-cli en een groot
# pictogram.
set -euo pipefail
image=$(realpath "$1")
folder=$(mktemp -d)
trap 'rm -rf "$folder"' EXIT
cd "$folder"
"$image" --appimage-extract >/dev/null
wrong=$(find squashfs-root -name 'libwayland-*.so*' -o -name 'libxkbcommon.so*' -o -name 'libXau.so*' -o -name 'libXdmcp.so*')
[ -z "$wrong" ] || { echo "Deze horen er niet in: $wrong"; exit 1; }
[ -x squashfs-root/usr/bin/launcher-cli ] || { echo "launcher-cli ontbreekt"; exit 1; }
[ -f squashfs-root/usr/share/icons/hicolor/512x512/apps/openaec-installer.png ] || { echo "het grote pictogram ontbreekt"; exit 1; }
echo "$(basename "$image") is in orde"
