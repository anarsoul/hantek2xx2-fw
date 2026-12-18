#!/usr/bin/env python3
"""Writes src/ui/fixed_large_font.rs: the font of 10 by 20 of
embedded-graphics, each character cut to its ink, one bit a pixel, for the
large text of the generator and the multimeter (`text_on` in
src/ui/large.rs); with `small`, src/ui/fixed_small_font.rs: the same of
the font of 6 by 12, for the small text (`draw_small` in src/ui/text.rs).
These are the fonts of the firmware unless it is built with the feature
`dejavu` (tools/name-font.py).

    tools/mono-font.py /path/to/10x20.bdf > src/ui/fixed_large_font.rs
    tools/mono-font.py /path/to/6x12.bdf small > src/ui/fixed_small_font.rs

The BDF files are the X11 misc-fixed fonts, in the public domain, which
embedded-graphics makes its fonts of; they come with it, in `fonts/src/`
of the crate:

    $(cargo metadata --format-version 1 | python3 -c 'import json,sys;
    print([p for p in json.load(sys.stdin)["packages"]
    if p["name"] == "embedded-graphics"][0]["manifest_path"])' | xargs dirname)/fonts/src/

Each character is the font's cell without the columns that have no ink on
either side, and one column of space after it. The digits keep the
columns that any digit has ink in, so that all are as wide and those of a
value that changes stay where they are. The space is `SPACE` columns. The
cells are placed in the rows of the text as tools/name-font.py places
DejaVu Sans: 12 rows from the top of the cell for the small text, the
foot of a capital at row 18 of `TEXT_HEIGHT` for the large text. Of the
rows only those that some character has ink in are kept.
"""
import sys

SMALL = sys.argv[2:] == ["small"]
ASCII = [chr(c) for c in range(32, 127)]
if SMALL:
    # Δ, for which the cursors' readout has '\x7f'.
    HEIGHT, FOOT, SPACE, CHARS = 12, None, 3, ASCII + ["Δ"]
else:
    HEIGHT, FOOT, SPACE, CHARS = 24, 18, 5, ASCII + ["Ω", "µ"]


def read_bdf(path):
    """The font's ascent and, by character, its advance and its ink as
    (x, y) from the left of the cell and its top, which is the ascent
    above the baseline."""
    ascent, glyphs = None, {}
    with open(path, encoding="latin-1") as f:
        lines = iter(f.read().splitlines())
    for line in lines:
        words = line.split()
        if not words:
            continue
        if words[0] == "FONT_ASCENT":
            ascent = int(words[1])
        elif words[0] == "STARTCHAR":
            code, advance, bbx = None, None, None
            for line in lines:
                words = line.split()
                if words[0] == "ENCODING":
                    code = int(words[1])
                elif words[0] == "DWIDTH":
                    advance = int(words[1])
                elif words[0] == "BBX":
                    bbx = [int(w) for w in words[1:5]]
                elif words[0] == "BITMAP":
                    break
            if code is None or advance is None or bbx is None or ascent is None:
                sys.exit("%s: a character without ENCODING, DWIDTH or BBX" % path)
            width, height, left, bottom = bbx
            ink = set()
            for row in range(height):
                bits = int(next(lines), 16)
                span = (width + 7) // 8 * 8
                for column in range(width):
                    if bits >> (span - 1 - column) & 1:
                        ink.add((left + column, ascent - bottom - height + row))
            glyphs[chr(code)] = (advance, ink)
    if ascent is None:
        sys.exit("%s has no FONT_ASCENT" % path)
    return ascent, glyphs


def main():
    ascent, glyphs = read_bdf(sys.argv[1])
    top = 0 if FOOT is None else FOOT - ascent
    missing = [ch for ch in CHARS if ch not in glyphs]
    if missing:
        sys.exit("the font has no %s" % " ".join(missing))
    digits = set(x for ch in "0123456789" for x, _ in glyphs[ch][1])
    boxes = []
    for ch in CHARS:
        ink = glyphs[ch][1]
        if ch == " ":
            boxes.append((ch, SPACE, set()))
            continue
        columns = digits if ch.isdigit() else set(x for x, _ in ink)
        left, right = min(columns), max(columns)
        for _, y in ink:
            if not 0 <= y + top < HEIGHT:
                sys.exit("%r does not fit into %d rows" % (ch, HEIGHT))
        boxes.append((ch, right - left + 2, set((x - left, y + top) for x, y in ink)))
    used = [y for _, _, ink in boxes for _, y in ink]
    first, last = min(used), max(used)
    bits, table = [], []
    for ch, width, ink in boxes:
        table.append((len(bits), width, ch))
        for y in range(first, last + 1):
            bits.extend(1 if (x, y) in ink else 0 for x in range(width))
    if len(bits) > 0xFFFF:
        sys.exit("%d pixels do not fit into the u16 of GLYPHS" % len(bits))
    data = bytearray((len(bits) + 7) // 8)
    for n, bit in enumerate(bits):
        data[n // 8] |= bit << 7 - n % 8
    out = sys.stdout
    if SMALL:
        out.write("//! The font of 6 by 12 of embedded-graphics, each character cut to its\n")
        out.write("//! ink, one bit a pixel: the small text, in rows of 12. Made by\n")
        out.write("//! `tools/mono-font.py ... small`; do not edit. The font is X11's\n")
        out.write("//! misc-fixed 6x12, in the public domain.\n\n")
        out.write("/// The first of the 12 rows that a box has, and how many.\n")
    else:
        out.write("//! The font of 10 by 20 of embedded-graphics, each character cut to its\n")
        out.write("//! ink, one bit a pixel: the large text of the generator and the\n")
        out.write("//! multimeter. Made by `tools/mono-font.py`; do not edit. The font is\n")
        out.write("//! X11's misc-fixed 10x20, in the public domain.\n\n")
        out.write("/// The first row of the `TEXT_HEIGHT` rows that a box has, and how many.\n")
    out.write("pub const FIRST_ROW: i32 = %d;\npub const ROWS: i32 = %d;\n\n" % (first, last - first + 1))
    out.write("/// The bits of a pixel in `BITS`.\n")
    out.write("pub const BITS_PER_PIXEL: usize = 1;\n\n")
    out.write("/// Which pixel of `BITS` each character's box begins with and its width,\n")
    out.write("/// for ' ' to '~'%s.\n" % (" and then Δ" if SMALL else " and then Ω and µ"))
    out.write("pub static GLYPHS: [(u16, u8); %d] = [\n" % len(table))
    # Padded as rustfmt lines the comments up.
    entries = ["(%d, %d)," % (start, width) for start, width, _ in table]
    pad = max(map(len, entries))
    for entry, (_, _, ch) in zip(entries, table):
        out.write("    %s // %s\n" % (entry.ljust(pad), ch if ch != " " else "space"))
    out.write("];\n\n")
    out.write("/// The boxes, row by row, one bit a pixel, the first the highest:\n")
    out.write("/// 1 where the pixel is ink.\n")
    out.write("pub static BITS: [u8; %d] = [\n" % len(data))
    for n in range(0, len(data), 16):
        out.write("    " + " ".join("0x%02x," % b for b in data[n:n + 16]) + "\n")
    out.write("];\n")


main()
