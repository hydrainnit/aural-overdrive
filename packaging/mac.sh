#!/bin/sh
# Builds dist/Aural Overdrive.app, signed for use on this Mac only.
set -eu
cd "$(dirname "$0")/.."
cargo build --release -p ao-app
bin="${CARGO_TARGET_DIR:-target}/release/aural-overdrive"
app="dist/Aural Overdrive.app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
cp "$bin" "$app/Contents/MacOS/aural-overdrive"
strip -x "$app/Contents/MacOS/aural-overdrive"
cp packaging/Info.plist "$app/Contents/Info.plist"
cp packaging/AppIcon.icns "$app/Contents/Resources/AppIcon.icns"
codesign --force --sign - "$app"
echo "$app"
