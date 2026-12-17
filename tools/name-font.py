#!/usr/bin/env python3
"""Writes src/ui/name_font.rs: DejaVu Sans at 18 pixels, one bit a pixel,
for the large text of the generator and the multimeter (`text_on` in
src/ui/large.rs); with `small`, src/ui/small_font.rs: the same at 11
pixels, ASCII only, for the small text (`draw_small` in src/ui/text.rs).

    tools/name-font.py /path/to/DejaVuSans.ttf > src/ui/name_font.rs
    tools/name-font.py /path/to/DejaVuSans.ttf small > src/ui/small_font.rs

Needs Pillow. DejaVuSans.ttf comes with DejaVu (https://dejavu-fonts.github.io)
and with matplotlib (mpl-data/fonts/ttf/). Its license is
src/ui/name_font-LICENSE.txt, which has to go with the bitmaps.

Each character is a box as wide as its advance and 24 rows high, with the
foot of a capital at row 18 of the `TEXT_HEIGHT` of src/ui/large.rs; a
character whose ink goes past its advance gets a wider box.
Of the rows only those that some character has ink in are kept. The bits of
all boxes are one after the other, row by row, the first the highest bit.
"""
import sys

from PIL import Image, ImageDraw, ImageFont

SMALL = sys.argv[2:] == ["small"]
ASCII = [chr(c) for c in range(32, 127)]
if SMALL:
    # 12 rows, as a character of the font of 6 by 12, the highest ink of
    # ASCII in the first.
    # and Δ, for which the cursors' readout has '\x7f'.
    SIZE, HEIGHT, FOOT, CHARS = 11, 12, None, ASCII + ["Δ"]
else:
    SIZE, HEIGHT, FOOT, CHARS = 18, 24, 18, ASCII + ["Ω", "µ"]


def render(font, ch):
    image = Image.new("1", (48, 48), 0)
    draw = ImageDraw.Draw(image)
    draw.fontmode = "1"
    draw.text((8, 36), ch, font=font, fill=1, anchor="ls")
    pixels = image.load()
    return [[pixels[x, y] for x in range(48)] for y in range(48)], round(font.getlength(ch))


def main():
    font = ImageFont.truetype(sys.argv[1], SIZE)
    capital, _ = render(font, "H")
    if FOOT is None:
        tops = []
        for ch in ASCII:
            rows, _ = render(font, ch)
            tops += [y for y in range(48) if any(rows[y])][:1]
        shift = -min(tops)
    else:
        shift = FOOT - max(y for y in range(48) if any(capital[y]))
    boxes = []
    for ch in CHARS:
        rows, advance = render(font, ch)
        ink = [x for x in range(48) if any(rows[y][x] for y in range(48))]
        left = min(8, ink[0]) if ink else 8
        width = max(advance, ink[-1] - left + 1 if ink else 0)
        box = [[0] * width for _ in range(HEIGHT)]
        for y in range(48):
            for x in range(width):
                if rows[y][left + x]:
                    if not 0 <= y + shift < HEIGHT:
                        sys.exit("%r does not fit into %d rows" % (ch, HEIGHT))
                    box[y + shift][x] = 1
        boxes.append((ch, width, box))
    used = [y for y in range(HEIGHT) if any(any(box[y]) for _, _, box in boxes)]
    first, last = used[0], used[-1]
    bits, table = [], []
    for ch, width, box in boxes:
        table.append((len(bits), width, ch))
        for y in range(first, last + 1):
            bits.extend(box[y])
    data = bytearray((len(bits) + 7) // 8)
    for n, bit in enumerate(bits):
        if bit:
            data[n // 8] |= 0x80 >> n % 8
    out = sys.stdout
    if SMALL:
        out.write("//! DejaVu Sans at %d pixels, one bit a pixel: the small text, in\n" % SIZE)
        out.write("//! rows of 12. Made by `tools/name-font.py ... small`; do not edit.\n")
        out.write("//! The license of DejaVu Sans, which goes with it, is\n")
        out.write("//! `name_font-LICENSE.txt`.\n\n")
        out.write("/// The first of the 12 rows that a box has, and how many.\n")
    else:
        out.write("//! DejaVu Sans at %d pixels, one bit a pixel: the large text of\n" % SIZE)
        out.write("//! the generator and the multimeter. Made by `tools/name-font.py`;\n")
        out.write("//! do not edit. The license of DejaVu Sans, which goes with it, is\n")
        out.write("//! `name_font-LICENSE.txt`.\n\n")
        out.write("/// The first row of the `TEXT_HEIGHT` rows that a box has, and how many.\n")
    out.write("pub const FIRST_ROW: i32 = %d;\npub const ROWS: i32 = %d;\n\n" % (first, last - first + 1))
    out.write("/// Where the bits of each character's box begin in `BITS` and its width,\n")
    out.write("/// for ' ' to '~'%s.\n" % (" and then Δ" if SMALL else " and then Ω and µ"))
    out.write("pub static GLYPHS: [(u16, u8); %d] = [\n" % len(table))
    # Padded as rustfmt lines the comments up.
    entries = ["(%d, %d)," % (start, width) for start, width, _ in table]
    pad = max(map(len, entries))
    for entry, (_, _, ch) in zip(entries, table):
        out.write("    %s // %s\n" % (entry.ljust(pad), ch if ch != " " else "space"))
    out.write("];\n\n")
    out.write("/// The boxes, row by row, the first bit the highest.\n")
    out.write("pub static BITS: [u8; %d] = [\n" % len(data))
    for n in range(0, len(data), 16):
        out.write("    " + " ".join("0x%02x," % b for b in data[n:n + 16]) + "\n")
    out.write("];\n")


main()
