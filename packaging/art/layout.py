#!/usr/bin/env python3
"""Lays out the window of the mounted disk image: python3 layout.py <mount point>
Writes the .DS_Store that Finder would, so that no Finder and no screen is needed."""
import ctypes, plistlib, struct, sys
root = sys.argv[1]
ICONS = {"Aural Overdrive.app": (175, 228), "Applications": (485, 228)}
WIDTH, HEIGHT, TITLE = 660, 420, 28

def alias(path):
    """An alias record, as Finder keeps it for the background picture."""
    cs = ctypes.CDLL("/System/Library/Frameworks/CoreServices.framework/CoreServices")
    ref, h = ctypes.create_string_buffer(80), ctypes.c_void_p()
    cs.FSPathMakeRef.argtypes = [ctypes.c_char_p, ctypes.c_void_p, ctypes.c_void_p]
    cs.FSNewAlias.argtypes = [ctypes.c_void_p, ctypes.c_void_p, ctypes.POINTER(ctypes.c_void_p)]
    cs.GetHandleSize.argtypes = [ctypes.c_void_p]; cs.GetHandleSize.restype = ctypes.c_long
    for e in (cs.FSPathMakeRef(path.encode(), ref, None), cs.FSNewAlias(None, ref, ctypes.byref(h))): assert e == 0, f"alias: error {e}"
    return ctypes.string_at(ctypes.cast(h, ctypes.POINTER(ctypes.c_void_p))[0], cs.GetHandleSize(h))
def blob(b): return b"blob" + struct.pack(">I", len(b)) + b
def plist(d): return blob(plistlib.dumps(d, fmt=plistlib.FMT_BINARY))

window = dict(ShowStatusBar=False, ShowToolbar=False, ShowTabView=False, ShowPathbar=False, ShowSidebar=False, ContainerShowSidebar=False, SidebarWidth=0, WindowBounds="{{%d, %d}, {%d, %d}}" % (360, 240, WIDTH, HEIGHT + TITLE))
icons = dict(viewOptionsVersion=1, backgroundType=2, backgroundImageAlias=alias(root + "/.background/dmg.tiff"), backgroundColorRed=1.0, backgroundColorGreen=1.0, backgroundColorBlue=1.0, gridOffsetX=0.0, gridOffsetY=0.0, gridSpacing=100.0, arrangeBy="none",
             showIconPreview=True, showItemInfo=False, labelOnBottom=True, textSize=13.0, iconSize=112.0, scrollPositionX=0.0, scrollPositionY=0.0)
records = [(".", b"bwsp", plist(window)), (".", b"icvl", b"type" + b"icnv"), (".", b"icvp", plist(icons)), (".", b"vSrn", b"long" + struct.pack(">I", 1))]
records += [(n, b"Iloc", blob(struct.pack(">II", *at) + b"\xff" * 6 + b"\0\0")) for n, at in ICONS.items()]
records.sort(key=lambda r: (r[0].lower(), r[1]))
leaf = struct.pack(">II", 0, len(records)) + b"".join(struct.pack(">I", len(n)) + n.encode("utf-16-be") + k + v for n, k, v in records)
assert len(leaf) <= 0x1000, "the layout no longer fits one page"
# A small file made of blocks whose sizes are powers of two: header, tree, table of blocks, and one page of records.
TREE, TABLE, PAGE = (0x20, 5), (0x800, 11), (0x1000, 12)
table = struct.pack(">II", 3, 0) + b"".join(struct.pack(">I", at | size) for at, size in (TABLE, TREE, PAGE)).ljust(1024, b"\0")
table += struct.pack(">I", 1) + b"\x04DSDB" + struct.pack(">I", 1)
free = {n: [1 << n] for n in list(range(6, 11)) + list(range(13, 31))}
table += b"".join(struct.pack(">I", len(free.get(n, []))) + b"".join(struct.pack(">I", a) for a in free.get(n, [])) for n in range(32))
body = bytearray(0x2000)
def put(at, b): body[at:at + len(b)] = b
put(0, b"Bud1" + struct.pack(">III", TABLE[0], 0x800, TABLE[0]) + bytes.fromhex("0000100c0000008700002 00b00000000".replace(" ", "")))
put(TREE[0], struct.pack(">IIIII", 2, 0, len(records), 1, 0x1000)); put(TABLE[0], table); put(PAGE[0], leaf)
open(root + "/.DS_Store", "wb").write(struct.pack(">I", 1) + body)
print("laid out", len(records), "records")
