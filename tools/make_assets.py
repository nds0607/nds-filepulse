"""Generate runtime/EXE icon assets from assets/icon.png.

Outputs:
  assets/icon.rgba  192x192 raw RGBA pixels (for window icon / egui logo texture)
  assets/icon.ico   multi-size 32bpp ICO (embedded into filepulse.exe by build.rs)

Usage: python tools/make_assets.py
"""
import io
import struct
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
SRC = ROOT / "assets" / "icon.png"
ICO_SIZES = [16, 24, 32, 48, 64, 128, 192]


def bmp_entry(img: Image.Image) -> bytes:
    """Encode one ICO image as a 32bpp BITMAPINFOHEADER DIB (bottom-up BGRA + AND mask)."""
    w, h = img.size
    px = img.convert("RGBA").load()
    pixels = bytearray()
    for y in range(h - 1, -1, -1):
        for x in range(w):
            r, g, b, a = px[x, y]
            pixels += bytes((b, g, r, a))
    mask_row = ((w + 31) // 32) * 4
    mask = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray(mask_row)
        for x in range(w):
            if px[x, y][3] < 128:
                row[x // 8] |= 0x80 >> (x % 8)
        mask += row
    header = struct.pack(
        "<IIIHHIIIIII",
        40,          # biSize
        w, h * 2,    # biWidth, biHeight (XOR + AND)
        1, 32,       # biPlanes, biBitCount
        0,           # biCompression = BI_RGB
        len(pixels) + len(mask),
        0, 0, 0, 0,
    )
    return header + bytes(pixels) + bytes(mask)


def main() -> None:
    src = Image.open(SRC).convert("RGBA")
    if src.size != (192, 192):
        raise SystemExit(f"expected 192x192 icon, got {src.size}")
    (ROOT / "assets" / "icon.rgba").write_bytes(src.tobytes())

    entries = []
    for size in ICO_SIZES:
        img = src if size == 192 else src.resize((size, size), Image.LANCZOS)
        entries.append((size, bmp_entry(img)))

    out = io.BytesIO()
    out.write(struct.pack("<HHH", 0, 1, len(entries)))
    offset = 6 + 16 * len(entries)
    for size, blob in entries:
        dim = 0 if size >= 256 else size
        out.write(struct.pack("<BBBBHHII", dim, dim, 0, 0, 1, 32, len(blob), offset))
        offset += len(blob)
    for _, blob in entries:
        out.write(blob)
    (ROOT / "assets" / "icon.ico").write_bytes(out.getvalue())
    print(f"icon.rgba {len(src.tobytes())} bytes; icon.ico {offset} bytes, {len(entries)} sizes")


if __name__ == "__main__":
    main()
