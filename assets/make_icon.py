"""Build assets/icon.ico from assets/icon-512.png (rendered from assets/icon.svg).

The glyph is Lucide "volume-2" (ISC license, see assets/ICON_LICENSE.txt).
Requires Pillow: pip install pillow
"""
import os, struct
from PIL import Image

HERE = os.path.dirname(__file__)
SRC = os.path.join(HERE, "icon-512.png")
OUT = os.path.join(HERE, "icon.ico")
SIZES = [16, 24, 32, 48, 64, 128, 256]

def bmp_frame(img):
    w, h = img.size
    px = img.convert("RGBA").tobytes()  # top-down RGBA
    hdr = struct.pack('<IiiHHIIiiII', 40, w, h * 2, 1, 32, 0, w * h * 4, 0, 0, 0, 0)
    rows = bytearray()
    for y in range(h - 1, -1, -1):
        row = px[y * w * 4:(y + 1) * w * 4]
        # RGBA -> BGRA
        bgra = bytearray(len(row))
        bgra[0::4] = row[2::4]
        bgra[1::4] = row[1::4]
        bgra[2::4] = row[0::4]
        bgra[3::4] = row[3::4]
        rows += bgra
    and_row = ((w + 31) // 32) * 4
    mask = bytearray()
    for y in range(h - 1, -1, -1):
        m = bytearray(and_row)
        for x in range(w):
            if px[(y * w + x) * 4 + 3] < 128:
                m[x // 8] |= 0x80 >> (x % 8)
        mask += m
    return hdr + bytes(rows) + bytes(mask)

src = Image.open(SRC).convert("RGBA")
frames = [(s, bmp_frame(src.resize((s, s), Image.LANCZOS))) for s in SIZES]
out = bytearray(struct.pack('<HHH', 0, 1, len(frames)))
offset = 6 + 16 * len(frames)
for s, data in frames:
    out += struct.pack('<BBBBHHII', s if s < 256 else 0, s if s < 256 else 0, 0, 0, 1, 32, len(data), offset)
    offset += len(data)
for _, data in frames:
    out += data
open(OUT, "wb").write(out)
print("wrote", OUT, len(out), "bytes")
