#!/bin/sh
# Redraws the installer pictures from art.html. Needs Google Chrome, and macOS for the file types.
set -eu
cd "$(dirname "$0")"
chrome="/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"
t=$(mktemp -d); trap 'rm -rf "$t"' EXIT
shot() { "$chrome" --headless=new --user-data-dir="$t/p" --no-first-run --disable-extensions --hide-scrollbars --allow-file-access-from-files --force-device-scale-factor="$4" --window-size="$2,$3" --virtual-time-budget=2500 --screenshot="$t/$5.png" "file://$PWD/art.html#$1" >/dev/null 2>&1; }
shot dmg 660 420 1 dmg; shot dmg 660 420 2 dmg@2x; shot side 328 628 1 side; shot small 220 220 1 small
sips -s dpiWidth 144 -s dpiHeight 144 "$t/dmg@2x.png" >/dev/null
tiffutil -cathidpicheck "$t/dmg.png" "$t/dmg@2x.png" -out dmg.tiff >/dev/null
cp "$t/dmg@2x.png" dmg.png
# Inno Setup wants plain 24-bit bitmaps, last row first.
for n in side small; do sips -s format bmp "$t/$n.png" --out "$n.bmp" >/dev/null; python3 -I - "$n.bmp" <<'P'
import struct, sys
b = bytearray(open(sys.argv[1], "rb").read()); o, = struct.unpack_from("<I", b, 10); w, h = struct.unpack_from("<ii", b, 18); assert struct.unpack_from("<H", b, 28)[0] == 24
if h < 0:
    r = (w * 3 + 3) & ~3; rows = [bytes(b[o + i * r:o + (i + 1) * r]) for i in range(-h)]
    struct.pack_into("<i", b, 22, -h); b[o:] = b"".join(reversed(rows)); open(sys.argv[1], "wb").write(b)
P
done
ls -l
