#!/bin/sh
# Builds dist/Aural Overdrive.app. With AO_UNIVERSAL=1 it runs on both Apple silicon and Intel Macs.
# The signature is ad hoc: it proves the app is whole, not who made it.
set -eu
cd "$(dirname "$0")/.."
version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
out="${CARGO_TARGET_DIR:-target}"
app="dist/Aural Overdrive.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
if [ "${AO_UNIVERSAL:-0}" = 1 ]; then
  for t in aarch64-apple-darwin x86_64-apple-darwin; do MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p ao-app --target $t; done
  lipo -create "$out/aarch64-apple-darwin/release/aural-overdrive" "$out/x86_64-apple-darwin/release/aural-overdrive" -output "$app/Contents/MacOS/aural-overdrive"
else
  MACOSX_DEPLOYMENT_TARGET=11.0 cargo build --release -p ao-app
  cp "$out/release/aural-overdrive" "$app/Contents/MacOS/aural-overdrive"
fi
strip -x "$app/Contents/MacOS/aural-overdrive"
sed "s/@VERSION@/$version/g" packaging/Info.plist > "$app/Contents/Info.plist"
cp packaging/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
cp assets/Licences.html "$app/Contents/Resources/Licences.html"
cp LICENSE "$app/Contents/Resources/LICENSE.txt"
codesign --force --sign - "$app"
codesign --verify --strict "$app"
echo "$app $version $(lipo -archs "$app/Contents/MacOS/aural-overdrive")"
