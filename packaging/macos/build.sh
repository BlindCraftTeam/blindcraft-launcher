#!/bin/sh
# Makes dist/blindcraft-launcher-<version>-macos-universal.dmg on a Mac: builds for Apple
# silicon and Intel, joins them into one program, and puts "BlindCraft Launcher.app" in a disk
# image with a link to Applications. Run from the repository root. The app is not signed.
set -e
ver="$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -n 1)"
rustup target add aarch64-apple-darwin x86_64-apple-darwin
for t in aarch64-apple-darwin x86_64-apple-darwin; do
  cargo build --release --locked -p blindcraft-launcher --target "$t"
done
rm -rf build-mac
app="build-mac/dmg/BlindCraft Launcher.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources" dist
lipo -create -output "$app/Contents/MacOS/blindcraft-launcher" \
  target/aarch64-apple-darwin/release/blindcraft-launcher \
  target/x86_64-apple-darwin/release/blindcraft-launcher
sed "s/@VERSION@/$ver/g" packaging/macos/Info.plist.in > "$app/Contents/Info.plist"
set_dir=build-mac/AppIcon.iconset
mkdir -p "$set_dir"
for n in 16 32 128 256 512; do
  cp "packaging/icons/${n}x${n}.png" "$set_dir/icon_${n}x${n}.png"
done
cp packaging/icons/32x32.png "$set_dir/icon_16x16@2x.png"
cp packaging/icons/64x64.png "$set_dir/icon_32x32@2x.png"
cp packaging/icons/256x256.png "$set_dir/icon_128x128@2x.png"
cp packaging/icons/512x512.png "$set_dir/icon_256x256@2x.png"
iconutil -c icns -o "$app/Contents/Resources/AppIcon.icns" "$set_dir"
ln -s /Applications build-mac/dmg/Applications
out="dist/blindcraft-launcher-${ver}-macos-universal.dmg"
rm -f "$out"
hdiutil create -volname "BlindCraft Launcher" -srcfolder build-mac/dmg -format UDZO -ov "$out"
echo "Made $out"
