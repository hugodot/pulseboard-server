#!/usr/bin/env python3
"""Bake the screen fonts into src/render/fonts.bin.

The designs draw Liberation Sans and DejaVu Sans Mono at fixed pixel sizes with
no anti-aliasing. This script rasterises every glyph the server may draw with
Pillow (FreeType, 1-bit mode), and stores bitmaps, advances and kerning in one
small file. The server then draws text with no font library, and its pixels are
the same as Pillow's.

Run it only when the fonts, sizes or character set change:

    pip install pillow
    python3 tools/bake_fonts.py

It checks its own output against Pillow before writing the file.
"""
import os
import random
import struct
import sys

from PIL import Image, ImageDraw, ImageFont

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
FONT_DIR = os.path.join(ROOT, "assets", "fonts")
OUT = os.path.join(ROOT, "src", "render", "fonts.bin")

# family id -> (file, sizes). Ids must match `Family` in src/render/font.rs.
FAMILIES = {
    0: ("LiberationSans-Regular.ttf", [11, 12, 13, 15]),
    1: ("LiberationSans-Bold.ttf", [12, 13, 15, 16, 18, 21, 24, 26, 27, 30, 33, 40, 50]),
    2: ("DejaVuSansMono.ttf", [10, 11, 12, 13]),
    3: ("DejaVuSansMono-Bold.ttf", [10, 11, 12, 13]),
}

# Latin-1 without the soft hyphen (U+00AD), which has no ink and no fixed width.
CHARS = [chr(c) for c in range(0x20, 0x7F)] + [chr(c) for c in range(0xA1, 0x100) if c != 0xAD]
CHARS += list("–—‘’“”•…€™−×▲▼")


REF = "H "  # Every glyph is measured next to this, see measure().


def ink(pixels):
    xs = [p[0] for p in pixels]
    ys = [p[1] for p in pixels]
    return min(xs), min(ys), max(xs), max(ys)


def pillow_pixels(font, text):
    """Black pixels of `text` drawn at (0, 0), as (x, y) pairs."""
    image = Image.new("1", (1400, 200), 1)
    draw = ImageDraw.Draw(image)
    draw.fontmode = "1"
    ox, oy = 40, 60
    draw.text((ox, oy), text, font=font, fill=0)
    px = image.load()
    box = image.convert("L").point(lambda v: 255 - v).getbbox()
    if not box:
        return set()
    return {
        (x - ox, y - oy)
        for y in range(box[1], box[3])
        for x in range(box[0], box[2])
        if px[x, y] == 0
    }


def has_glyph(font, ch):
    if ch == " ":
        return True
    mask = font.getmask(ch, mode="1")
    if mask.size[0] == 0:
        return False
    # FreeType draws ".notdef" (a box) for missing characters; compare with one.
    missing = font.getmask("￿", mode="1")
    return not (mask.size == missing.size and bytes(mask) == bytes(missing))


def measure(font, ascent, ch, ref_advance):
    """One glyph as Pillow places it.

    Pillow positions a string in two steps that do not always agree: the
    string's box comes from each glyph's outline box, the pixels come from
    each glyph's bitmap. So a glyph needs both: `top` and `left` of its
    bitmap, and `box_top` / `box_left` of its outline box. Pillow has no
    call for these, so they are read off two renders: the glyph alone, and
    the glyph after "H " (which gives its position relative to a known one).

    Returns a dict; `top` is relative to the top of "H" until fixed up.
    """
    advance = font.getlength(ch, mode="1")
    assert advance == int(advance), (ch, advance)
    mask, (off_x, off_y) = font.getmask2(ch, mode="1")
    g = {"advance": int(advance), "box_top": ascent - off_y, "box_left": off_x,
         "left": 0, "top": 0, "bmp_left": 0, "bmp_top": 0, "w": 0, "h": 0, "rows": []}
    both = pillow_pixels(font, REF + ch)
    pixels = {p for p in both if p[0] > ref_advance}
    if not pixels:
        return g
    # The "H" itself can move when a taller glyph follows it, so take its
    # top from this same render.
    ref_top_y = ink(both - pixels)[1]
    x0, y0, x1, y1 = ink(pixels)
    ref_width = int(font.getlength(REF, mode="1"))
    g["left"] = x0 - ref_width
    g["top"] = -(y0 - ref_top_y)  # rows above the top of "H"
    # FreeType's bitmap can start with empty rows or columns. Pillow lines
    # strings up on the bitmap edge, not the ink, so keep how far in the ink
    # starts when the glyph is drawn alone.
    inked = [(x, y) for y in range(mask.size[1]) for x in range(mask.size[0])
             if mask.getpixel((x, y))]
    g["skip_x"] = min(x for x, _ in inked)
    g["skip_y"] = min(y for _, y in inked)
    g["w"], g["h"] = x1 - x0 + 1, y1 - y0 + 1
    g["rows"] = [[1 if (x, y) in pixels else 0 for x in range(x0, x1 + 1)]
                 for y in range(y0, y1 + 1)]
    return g


def bake_face(path, size):
    font = ImageFont.truetype(path, size)
    ascent = font.getmetrics()[0]
    chars = [c for c in CHARS if has_glyph(font, c)]

    ref_advance = int(font.getlength("H", mode="1"))
    glyphs = {c: measure(font, ascent, c, ref_advance) for c in chars}

    # Tops are relative to "H" so far. "_" sits below the baseline, so drawn
    # alone its mask starts at the baseline and its first inked row tells how
    # far below it is. That pins the scale to the baseline.
    mask = font.getmask2("_", mode="1")[0]
    first = next(y for y in range(mask.size[1])
                 if any(mask.getpixel((x, y)) for x in range(mask.size[0])))
    assert first > 0, "underscore is expected to sit below the baseline"
    shift = -first - glyphs["_"]["top"]
    for c, g in glyphs.items():
        if g["rows"]:
            g["top"] += shift
            # Top and left of the bitmap itself, clamped at the origin the
            # way Pillow's own maximum and minimum are.
            g["bmp_top"] = g["top"] + g["skip_y"]
            g["bmp_left"] = g["left"] - g["skip_x"]
            assert g["bmp_top"] >= 0 and g["bmp_left"] <= 0, (c, g["bmp_top"], g["bmp_left"])

    kerning = []
    for a in chars:
        la = glyphs[a]["advance"]
        for b in chars:
            # Pillow's basic layout adds kerning in 1/64 pixel steps (one step
            # per pixel the font asks for), so it only ever moves a glyph when
            # a long run adds up to half a pixel. Keep the same unit.
            k = (font.getlength(a + b, mode="1") - la - glyphs[b]["advance"]) * 64
            if k:
                assert k == int(k) and -128 <= k <= 127, (a, b, k)
                kerning.append((a, b, int(k)))
    return font, ascent, chars, glyphs, kerning


def compose(ascent, glyphs, kerning, text):
    """Draw text the way the server does. Returns the black pixels and the length."""
    kern = {(a, b): k for a, b, k in kerning}
    placed, pen64, prev = [], 0, None
    for ch in text:
        if ch not in glyphs:
            ch = "?"
        if prev is not None:
            pen64 += kern.get((prev, ch), 0)
        placed.append(((pen64 + 32) >> 6, glyphs[ch]))
        pen64 += glyphs[ch]["advance"] * 64
        prev = ch
    box_top = max([0] + [g["box_top"] for _, g in placed])
    box_left = min([0] + [pen + g["box_left"] for pen, g in placed])
    bmp_top = max([0] + [g["bmp_top"] for _, g in placed])
    bmp_left = min([0] + [pen + g["bmp_left"] for pen, g in placed])
    pixels = set()
    for pen, g in placed:
        gx = box_left - bmp_left + pen + g["left"]
        gy = ascent - box_top + bmp_top - g["top"]
        for y in range(g["h"]):
            for x in range(g["w"]):
                if g["rows"][y][x]:
                    pixels.add((gx + x, gy + y))
    return pixels, pen64 / 64


SAMPLES = [
    "SALES TODAY", "$3,880", "So far today vs last Wednesday", "11.5% vs last Wed",
    "UPDATED 14:30", "EXAMPLE DATA", "WHY THEY'RE LATE", "Waiting on stock",
    "1h 04m", "6.9%", "38%", "“Refund not received”", "order #10482",
    "TOP ITEM: FIELD JACKET, 9 RETURNS", "Tidebreak Outfitters", "AVAVA To. Wa, Ty P. L'Y 7.1%",
    "▲ 5 vs yesterday ▼", "Café Zoë – 4.2× €1,234.50", "fi fl ff (x) [y] {z} a/b\\c",
    "j", "jay", "__", "_", ",.", "}Ø", "Ø}", "x", "-", "~", "Ålesund", "(", "Q",
]


def verify(font, ascent, chars, glyphs, kerning, label):
    rng = random.Random(7)
    samples = list(SAMPLES) + chars
    for _ in range(150):
        samples.append("".join(rng.choice(chars) for _ in range(rng.randint(2, 24))))
    bad = 0
    for text in samples:
        text = "".join(c if c in glyphs else "?" for c in text)
        ours, width = compose(ascent, glyphs, kerning, text)
        theirs = pillow_pixels(font, text)
        if ours != theirs or width != font.getlength(text, mode="1"):
            bad += 1
            if bad <= 3:
                print(f"{label}: baked text differs from Pillow for {text!r}", file=sys.stderr)
    return bad


def pack_bits(rows):
    bits = [b for row in rows for b in row]
    out = bytearray((len(bits) + 7) // 8)
    for i, b in enumerate(bits):
        if b:
            out[i // 8] |= 0x80 >> (i % 8)
    return bytes(out)


def main():
    blob = bytearray(b"PBF2")
    faces = [(fid, name, size) for fid, (name, sizes) in FAMILIES.items() for size in sizes]
    blob += struct.pack("<H", len(faces))
    failures = 0
    for fid, name, size in faces:
        font, ascent, chars, glyphs, kerning = bake_face(os.path.join(FONT_DIR, name), size)
        failures += verify(font, ascent, chars, glyphs, kerning, f"{name} {size}")
        blob += struct.pack("<BBbHH", fid, size, ascent, len(chars), len(kerning))
        for ch in chars:
            g = glyphs[ch]
            blob += struct.pack("<IbbbbbbBBb", ord(ch), g["left"], g["top"], g["box_left"],
                                g["box_top"], g["bmp_left"], g["bmp_top"], g["w"], g["h"],
                                g["advance"])
            blob += pack_bits(g["rows"])
        for a, b, k in kerning:
            blob += struct.pack("<IIb", ord(a), ord(b), k)
        print(f"{name} {size}px: {len(chars)} glyphs, {len(kerning)} kerning pairs")
    if failures:
        sys.exit(f"{failures} strings differ from Pillow; nothing written")
    with open(OUT, "wb") as f:
        f.write(blob)
    print(f"wrote {OUT} ({len(blob)} bytes)")


if __name__ == "__main__":
    main()
