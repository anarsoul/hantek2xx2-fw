#!/usr/bin/env python3
"""Writes src/ui/name_font.rs: DejaVu Sans at 18 pixels, two bits a pixel,
for the large text of the generator and the multimeter (`text_on` in
src/ui/large.rs); with `small`, src/ui/small_font.rs: the same at 11
pixels, ASCII only, for the small text (`draw_small` in src/ui/text.rs).
These are the fonts of the firmware built with the feature `dejavu`;
without it, those of tools/mono-font.py.

    tools/name-font.py /path/to/DejaVuSans.ttf > src/ui/name_font.rs
    tools/name-font.py /path/to/DejaVuSans.ttf small > src/ui/small_font.rs

Needs Pillow. DejaVuSans.ttf comes with DejaVu (https://dejavu-fonts.github.io)
and with matplotlib (mpl-data/fonts/ttf/). Its license is
src/ui/name_font-LICENSE.txt, which has to go with the bitmaps.

Each character is a box as wide as its advance and 24 rows high, with the
foot of a capital at row 18 of the `TEXT_HEIGHT` of src/ui/large.rs; a
character whose ink goes past its advance gets a wider box. Where one bit a
pixel leaves a whole column or more without ink than the outline's side
bearings (`side_bearings`), the box is that much narrower; where it leaves
the columns without ink on one side, they are shared as those bearings are.
Of the rows only those that some character has ink in are kept.

The box is found with one bit a pixel, which is where the strokes are, and
filled with the same character drawn smooth: each pixel is how much of it
the outline covers, in the 4 steps of `LEVELS`, 0 none and 3 all of it. One
bit a pixel made every stroke of 18 pixels 2 wide, so that "0" was heavy,
and steps of the curves of "S" and "e". The smooth outline is hinted in
full, as that of one bit a pixel is, so that the upright and the level
strokes are whole pixels and only the curves and the slopes have steps
between. A box gets wider where the smooth ink goes past it. The pixels of all boxes are one after the other, row by
row, two bits each, the first the highest two.
"""
import math
import os
import sys

# Full hinting: the instructions of the font move the outline to whole
# pixels across as well as down, as they do for one bit a pixel. FreeType
# leaves the moves across out of smooth text unless it runs them as
# version 35 does, and reads this when Pillow loads it. Without them the
# upright strokes are soft: half a pixel either side of a whole one.
os.environ["FREETYPE_PROPERTIES"] = "truetype:interpreter-version=35"

from PIL import Image, ImageDraw, ImageFont  # noqa: E402

SMALL = sys.argv[2:] == ["small"]
ASCII = [chr(c) for c in range(32, 127)]
if SMALL:
    # 12 rows, as a character of the font of 6 by 12, the highest ink of
    # ASCII in the first.
    # and Δ, for which the cursors' readout has '\x7f'.
    SIZE, HEIGHT, FOOT, CHARS = 11, 12, None, ASCII + ["Δ"]
else:
    SIZE, HEIGHT, FOOT, CHARS = 18, 24, 18, ASCII + ["Ω", "µ"]


# The steps of a pixel, 2 bits.
LEVELS = 4


def render(font, ch):
    image = Image.new("1", (48, 48), 0)
    draw = ImageDraw.Draw(image)
    draw.fontmode = "1"
    draw.text((8, 36), ch, font=font, fill=1, anchor="ls")
    pixels = image.load()
    return [[pixels[x, y] for x in range(48)] for y in range(48)], round(font.getlength(ch))


def smooth(font, ch):
    """`ch` where `render` has it, each pixel one of the `LEVELS`."""
    image = Image.new("L", (48, 48), 0)
    draw = ImageDraw.Draw(image)
    draw.fontmode = "L"
    draw.text((8, 36), ch, font=font, fill=255, anchor="ls")
    pixels = image.load()
    step = lambda v: (v * (LEVELS - 1) + 127) // 255
    return [[step(pixels[x, y]) for x in range(48)] for y in range(48)]


def side_bearings(path, ch):
    """The pixels without ink left and right of `ch` within its advance,
    as the outline has them: drawn 20 times as large and smooth."""
    size = 20 * SIZE
    font = ImageFont.truetype(path, size)
    image = Image.new("L", (3 * size, 2 * size), 0)
    ImageDraw.Draw(image).text((size, 3 * size // 2), ch, font=font, fill=255, anchor="ls")
    x0, _, x1, _ = image.getbbox()
    return (x0 - size) / 20, (size + font.getlength(ch) - x1) / 20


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
        if ink:
            # The columns without ink on either side. One bit a pixel can
            # make a glyph narrower than its outline and leave what it
            # takes off on one side: "W" was 9 columns of ink at the left
            # of 11, so that "AWG" read "AW G". A whole column or more
            # than the outline's side bearings is taken off the box, and
            # where the two sides differ by 2 or more, they are shared as
            # those bearings are; an exact tie leaves the column on the
            # right.
            lead, trail = ink[0] - left, width - (ink[-1] - left + 1)
            bearings = side_bearings(sys.argv[1], ch)
            extra = int(lead + trail - sum(bearings))
            if extra >= 1 or abs(trail - lead) >= 2:
                # Never more than the blank columns: side bearings below 0
                # would otherwise cut into the ink.
                width -= min(lead + trail, max(0, extra))
                slack = width - (ink[-1] - ink[0] + 1)
                share = bearings[0] / sum(bearings) if sum(bearings) > 0 else 0.5
                lead = min(slack, max(0, math.floor(slack * share + 0.5 - 1e-9)))
                left = ink[0] - lead
        rows = smooth(font, ch)
        ink = [x for x in range(48) if any(rows[y][x] for y in range(48))]
        if ink:
            # The smooth ink can be a column wider than that of one bit.
            first = min(left, ink[0])
            width = max(left + width, ink[-1] + 1) - first
            left = first
        box = [[0] * width for _ in range(HEIGHT)]
        for y in range(48):
            for x in range(width):
                if rows[y][left + x]:
                    if not 0 <= y + shift < HEIGHT:
                        sys.exit("%r does not fit into %d rows" % (ch, HEIGHT))
                    box[y + shift][x] = rows[y][left + x]
        if "0" <= ch <= "9" and width != round(font.getlength("0")):
            sys.exit("%r is not as wide as the other digits" % ch)
        boxes.append((ch, width, box))
    used = [y for y in range(HEIGHT) if any(any(box[y]) for _, _, box in boxes)]
    first, last = used[0], used[-1]
    bits, table = [], []
    for ch, width, box in boxes:
        table.append((len(bits), width, ch))
        for y in range(first, last + 1):
            bits.extend(box[y])
    data = bytearray((len(bits) + 3) // 4)
    for n, level in enumerate(bits):
        data[n // 4] |= level << 6 - 2 * (n % 4)
    out = sys.stdout
    if SMALL:
        out.write("//! DejaVu Sans at %d pixels, two bits a pixel: the small text, in\n" % SIZE)
        out.write("//! rows of 12. Made by `tools/name-font.py ... small`; do not edit.\n")
        out.write("//! The license of DejaVu Sans, which goes with it, is\n")
        out.write("//! `name_font-LICENSE.txt`.\n\n")
        out.write("/// The first of the 12 rows that a box has, and how many.\n")
    else:
        out.write("//! DejaVu Sans at %d pixels, two bits a pixel: the large text of\n" % SIZE)
        out.write("//! the generator and the multimeter. Made by `tools/name-font.py`;\n")
        out.write("//! do not edit. The license of DejaVu Sans, which goes with it, is\n")
        out.write("//! `name_font-LICENSE.txt`.\n\n")
        out.write("/// The first row of the `TEXT_HEIGHT` rows that a box has, and how many.\n")
    out.write("pub const FIRST_ROW: i32 = %d;\npub const ROWS: i32 = %d;\n\n" % (first, last - first + 1))
    out.write("/// The bits of a pixel in `BITS`.\n")
    out.write("pub const BITS_PER_PIXEL: usize = 2;\n\n")
    out.write("/// Which pixel of `BITS` each character's box begins with and its width,\n")
    out.write("/// for ' ' to '~'%s.\n" % (" and then Δ" if SMALL else " and then Ω and µ"))
    out.write("pub static GLYPHS: [(u16, u8); %d] = [\n" % len(table))
    # Padded as rustfmt lines the comments up.
    entries = ["(%d, %d)," % (start, width) for start, width, _ in table]
    pad = max(map(len, entries))
    for entry, (_, _, ch) in zip(entries, table):
        out.write("    %s // %s\n" % (entry.ljust(pad), ch if ch != " " else "space"))
    out.write("];\n\n")
    out.write("/// The boxes, row by row, two bits a pixel, the first the highest two:\n")
    out.write("/// how much of the pixel is ink, 0 none and 3 all of it.\n")
    out.write("pub static BITS: [u8; %d] = [\n" % len(data))
    for n in range(0, len(data), 16):
        out.write("    " + " ".join("0x%02x," % b for b in data[n:n + 16]) + "\n")
    out.write("];\n")


main()
