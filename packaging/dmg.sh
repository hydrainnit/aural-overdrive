#!/bin/sh
# Wraps dist/Aural Overdrive.app in a disk image, and in the zip that the updater uses.
# packaging/art/layout.py arranges the window; packaging/art/render.sh draws its background.
set -eu
cd "$(dirname "$0")/.."
app="dist/Aural Overdrive.app"; name="Aural Overdrive"
version=$(plutil -extract CFBundleShortVersionString raw "$app/Contents/Info.plist")
archs=$(lipo -archs "$app/Contents/MacOS/aural-overdrive"); case "$archs" in *" "*) kind=universal;; x86_64) kind=x64;; *) kind=arm64;; esac
base="dist/Aural-Overdrive-$version-mac-$kind"
t=$(mktemp -d); trap 'hdiutil detach "$t/v" -quiet 2>/dev/null || true; rm -rf "$t"' EXIT
mkdir -p "$t/s/.background" "$t/v"
ditto "$app" "$t/s/$name.app"; ln -s /Applications "$t/s/Applications"
cp packaging/art/dmg.tiff "$t/s/.background/dmg.tiff"; cp packaging/AppIcon.icns "$t/s/.VolumeIcon.icns"
hdiutil create -quiet -srcfolder "$t/s" -volname "$name" -fs HFS+ -format UDRW -size 160m "$t/rw.dmg"
hdiutil attach -quiet -nobrowse -noautoopen -mountpoint "$t/v" "$t/rw.dmg"
python3 packaging/art/layout.py "$t/v"
SetFile -a C "$t/v" 2>/dev/null || true
rm -rf "$t/v/.fseventsd" "$t/v/.Trashes"
hdiutil detach -quiet "$t/v"
rm -f "$base.dmg" "$base.zip"
hdiutil convert -quiet "$t/rw.dmg" -format UDZO -imagekey zlib-level=9 -o "$base.dmg"
hdiutil verify -quiet "$base.dmg"
ditto -c -k --keepParent "$app" "$base.zip"
ls -l "$base.dmg" "$base.zip"
