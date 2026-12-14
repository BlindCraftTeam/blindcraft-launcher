#!/bin/sh
# Makes dist/blindcraft-launcher_<version>_amd64.deb from target/release/blindcraft-launcher.
# Run from the repository root after cargo build --release, on the oldest Ubuntu the package
# should run on (the release workflow uses Ubuntu 22.04, glibc 2.35).
set -e
ver="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
root=build-deb/root
rm -rf build-deb
mkdir -p "$root/DEBIAN" dist
sh packaging/linux/install-files.sh target/release/blindcraft-launcher "$root/usr"
install -Dm644 README.md "$root/usr/share/doc/blindcraft-launcher/README.md"
install -Dm644 ACCESSIBILITY.md "$root/usr/share/doc/blindcraft-launcher/ACCESSIBILITY.md"
size="$(du -sk "$root/usr" | cut -f1)"
sed -e "s/@VERSION@/$ver/" -e "s/@SIZE@/$size/" packaging/debian/control.in > "$root/DEBIAN/control"
dpkg-deb --root-owner-group --build "$root" "dist/blindcraft-launcher_${ver}_amd64.deb"
echo "Made dist/blindcraft-launcher_${ver}_amd64.deb"
