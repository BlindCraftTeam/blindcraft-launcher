#!/bin/sh
# Puts the launcher's program, menu entry, icons and AppStream file under a prefix.
# Used by the Flatpak, Debian and Arch builds: install-files.sh <program> <prefix>
set -e
program="$1"
prefix="$2"
here="$(cd "$(dirname "$0")/.." && pwd)"
id=io.github.BlindCraftTeam.Launcher
install -Dm755 "$program" "$prefix/bin/blindcraft-launcher"
install -Dm644 "$here/linux/$id.desktop" "$prefix/share/applications/$id.desktop"
install -Dm644 "$here/linux/$id.metainfo.xml" "$prefix/share/metainfo/$id.metainfo.xml"
for n in 16 24 32 48 64 128 256 512; do
  install -Dm644 "$here/icons/${n}x${n}.png" "$prefix/share/icons/hicolor/${n}x${n}/apps/$id.png"
done
