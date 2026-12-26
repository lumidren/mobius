"""Build docs/brand/readme-banner.gif from docs/brand/banner-anim.html, standard library only.

    py tools/brand/make_gif.py [frames]

1. Edge renders one full frame, then only the moving part (the knot and the orbit) for every
   moment of the loop.
2. The PNG screenshots are decoded here (zlib + PNG filters).
3. One shared 256-colour palette is built from all frames, and every frame is written as a GIF
   image: the first one full size, the rest as patches over the same place, so the file stays small.
"""
from __future__ import annotations

import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT))
from mobius.lab.browser import find_browser  # noqa: E402

PAGE = ROOT / "docs" / "brand" / "banner-anim.html"
OUT = ROOT / "docs" / "brand" / "readme-banner.gif"
SCALE = 0.75
FULL = (1600, 520)
CROP = (1072, 36, 504, 484)          # x, y, w, h in page pixels; multiples of 4, so they scale to whole pixels
DELAY_CS = 8                         # 80 ms per frame


# ------------------------------------------------------------------ PNG
def read_png(path: Path) -> tuple[int, int, list[bytes]]:
    """Returns width, height and one bytes object of RGB triples per row."""
    data = path.read_bytes()
    assert data[:8] == b"\x89PNG\r\n\x1a\n", "not a PNG"
    pos, idat, w = 8, b"", 0
    while pos < len(data):
        length, kind = struct.unpack(">I4s", data[pos:pos + 8])
        body = data[pos + 8:pos + 8 + length]
        if kind == b"IHDR":
            w, h, depth, ctype = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and ctype in (2, 6), f"unsupported PNG (depth {depth}, colour type {ctype})"
            bpp = 4 if ctype == 6 else 3
        elif kind == b"IDAT":
            idat += body
        pos += 12 + length
    raw = zlib.decompress(idat)
    stride = w * bpp
    rows, prev = [], bytearray(stride)
    for y in range(h):
        ftype = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        if ftype == 1:
            for i in range(bpp, stride):
                line[i] = (line[i] + line[i - bpp]) & 255
        elif ftype == 2:
            line = bytearray((a + b) & 255 for a, b in zip(line, prev))
        elif ftype == 3:
            for i in range(stride):
                left = line[i - bpp] if i >= bpp else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 255
        elif ftype == 4:
            for i in range(stride):
                a = line[i - bpp] if i >= bpp else 0
                b = prev[i]
                c = prev[i - bpp] if i >= bpp else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                line[i] = (line[i] + (a if pa <= pb and pa <= pc else b if pb <= pc else c)) & 255
        prev = line
        if bpp == 4:
            rgb = bytearray(w * 3)
            rgb[0::3], rgb[1::3], rgb[2::3] = line[0::4], line[1::4], line[2::4]
            rows.append(bytes(rgb))
        else:
            rows.append(bytes(line))
    return w, h, rows


# ------------------------------------------------------------------ palette
def build_palette(frames: list[list[bytes]]) -> list[tuple[int, int, int]]:
    """Most frequent colours after merging near-identical shades (5 bits per channel)."""
    counts: dict[int, list[int]] = {}
    for rows in frames:
        for row in rows:
            for i in range(0, len(row), 3):
                r, g, b = row[i], row[i + 1], row[i + 2]
                key = (r >> 3) << 10 | (g >> 3) << 5 | (b >> 3)
                acc = counts.get(key)
                if acc is None:
                    counts[key] = [1, r, g, b]
                else:
                    acc[0] += 1; acc[1] += r; acc[2] += g; acc[3] += b
    top = sorted(counts.values(), key=lambda a: -a[0])[:256]
    return [(a[1] // a[0], a[2] // a[0], a[3] // a[0]) for a in top]


def indexer(palette: list[tuple[int, int, int]]):
    cache: dict[int, int] = {}

    def index(r: int, g: int, b: int) -> int:
        key = r << 16 | g << 8 | b
        hit = cache.get(key)
        if hit is None:
            hit = min(range(len(palette)), key=lambda k: (palette[k][0] - r) ** 2 * 3 + (palette[k][1] - g) ** 2 * 4 + (palette[k][2] - b) ** 2 * 2)
            cache[key] = hit
        return hit
    return index


def to_indices(rows: list[bytes], index) -> bytes:
    out = bytearray()
    for row in rows:
        out.extend(index(row[i], row[i + 1], row[i + 2]) for i in range(0, len(row), 3))
    return bytes(out)


# ------------------------------------------------------------------ GIF
def lzw(indices: bytes, min_code: int = 8) -> bytes:
    clear, end = 1 << min_code, (1 << min_code) + 1
    table = {bytes([i]): i for i in range(clear)}
    nxt, size = end + 1, min_code + 1
    bits, nbits, out = 0, 0, bytearray()

    def emit(code: int) -> None:
        nonlocal bits, nbits
        bits |= code << nbits
        nbits += size
        while nbits >= 8:
            out.append(bits & 255)
            bits >>= 8
            nbits -= 8

    emit(clear)
    cur = b""
    for i in indices:
        nxt_seq = cur + bytes([i])
        if nxt_seq in table:
            cur = nxt_seq
            continue
        emit(table[cur])
        if nxt < 4096:
            table[nxt_seq] = nxt
            nxt += 1
            if nxt > (1 << size) and size < 12:
                size += 1
        else:
            emit(clear)
            table = {bytes([k]): k for k in range(clear)}
            nxt, size = end + 1, min_code + 1
        cur = bytes([i])
    if cur:
        emit(table[cur])
    emit(end)
    if nbits:
        out.append(bits & 255)
    blocks = bytearray([min_code])
    for k in range(0, len(out), 255):
        chunk = out[k:k + 255]
        blocks.append(len(chunk))
        blocks.extend(chunk)
    blocks.append(0)
    return bytes(blocks)


def write_gif(path: Path, size: tuple[int, int], palette, images: list[tuple[int, int, int, int, bytes]]) -> None:
    pal = list(palette) + [(0, 0, 0)] * (256 - len(palette))
    out = bytearray(b"GIF89a")
    out += struct.pack("<HHBBB", size[0], size[1], 0xF7, 0, 0)
    out += bytes(c for rgb in pal for c in rgb)
    out += b"\x21\xff\x0bNETSCAPE2.0\x03\x01\x00\x00\x00"           # loop forever
    for x, y, w, h, idx in images:
        out += struct.pack("<BBBBHBB", 0x21, 0xF9, 4, 0x04, DELAY_CS, 0, 0)   # keep the previous frame under the patch
        out += struct.pack("<BHHHHB", 0x2C, x, y, w, h, 0)
        out += lzw(idx)
    out += b"\x3b"
    path.write_bytes(bytes(out))


# ------------------------------------------------------------------ main
def main(n: int = 54) -> None:
    fw, fh = round(FULL[0] * SCALE), round(FULL[1] * SCALE)
    cx, cy, cw, ch = (round(v * SCALE) for v in CROP)
    with tempfile.TemporaryDirectory() as tmp:
        tmp = Path(tmp)
        base = tmp / "base.png"
        shot_url(f"?f=0&n={n}", base, fw, fh)
        frames = []
        for f in range(n):
            png = tmp / f"p{f:03d}.png"
            shot_url(f"?f={f}&n={n}&crop={CROP[0]},{CROP[1]}", png, cw, ch)
            frames.append(png)
            print(f"\r  rendered {f + 1}/{n}", end="", flush=True)
        print()
        bw, bh, base_rows = read_png(base)
        assert (bw, bh) == (fw, fh), (bw, bh)
        patches = []
        for png in frames:
            w, h, rows = read_png(png)
            assert (w, h) == (cw, ch), (w, h)
            patches.append(rows)
    palette = build_palette([base_rows] + patches[:: max(1, n // 9)])
    index = indexer(palette)
    images = [(0, 0, fw, fh, to_indices(base_rows, index))]               # frame 0, full size
    images += [(cx, cy, cw, ch, to_indices(rows, index)) for rows in patches[1:]]
    write_gif(OUT, (fw, fh), palette, images)
    print(f"wrote {OUT.relative_to(ROOT)}  {fw}x{fh}, {n} frames, {OUT.stat().st_size // 1024} KB")


def shot_url(query: str, png: Path, w: int, h: int) -> None:
    """Screenshot the page at one moment of the loop; the page reads that moment from the query string."""
    with tempfile.TemporaryDirectory() as prof:
        subprocess.run([find_browser(), "--headless", "--disable-gpu", f"--user-data-dir={prof}", "--hide-scrollbars",
                        "--virtual-time-budget=3000", f"--window-size={w},{h}", f"--screenshot={png.resolve()}",
                        PAGE.as_uri() + query], capture_output=True, timeout=120)


if __name__ == "__main__":
    main(int(sys.argv[1]) if len(sys.argv) > 1 else 54)
