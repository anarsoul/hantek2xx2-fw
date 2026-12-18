//! The large text of the multimeter and the generator: their names and
//! values (`text_on`) in the font of 10 by 20 cut to its ink, or DejaVu
//! Sans with the feature `dejavu`, each character as wide as the font
//! has it, and the unit of the multimeter (`draw_unit`) in the font of 10
//! by 20 of embedded-graphics twice its size, its edges smoothed.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::meter::fill;
use super::text::{CHAR_HEIGHT, level, shades};
use super::theme::{BACKGROUND, TEXT};
use crate::lcd::Lcd;

/// The height of the text of `text_on`: that of the font of 6 by 12
/// twice its size.
pub const TEXT_HEIGHT: i32 = 2 * CHAR_HEIGHT;

/// The unit, from the font of 10 by 20 of embedded-graphics twice its
/// size, its edges smoothed (EPX), in cells of 19 by 38 from 2 pixels
/// above the top that is given, so that the foot of a capital is where
/// that of the font of 6 by 12 three times its size was.
const UNIT_CELL: (i32, i32) = (19, 38);

/// The rows of a character of 10 by 20, the highest bit the left column.
type Rows = [u16; 20];

/// The characters of the units in the font of 10 by 20, copied from
/// `fonts/raw/ascii/font_10x20.raw` of embedded-graphics 0.8, and Ω
/// and µ from its ISO 8859-7 and ISO 8859-1 fonts: 480 bytes, where
/// the whole font is 2400.
#[rustfmt::skip]
static UNIT_GLYPHS: [(char, Rows); 12] = [
    ('n', [0, 0, 0, 0, 0, 0, 0, 0, 0x6e00, 0x7300, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0, 0, 0, 0]),
    ('µ', [0, 0, 0, 0, 0, 0, 0, 0, 0, 0x6300, 0x6300, 0x6300, 0x6300, 0x6300, 0x7700, 0x7d00, 0x6000, 0x6000, 0x6000, 0]),
    ('m', [0, 0, 0, 0, 0, 0, 0, 0, 0x5b00, 0x7f80, 0x6d80, 0x6d80, 0x6d80, 0x6d80, 0x6d80, 0x6d80, 0, 0, 0, 0]),
    ('k', [0, 0, 0, 0x6000, 0x6000, 0x6000, 0x6000, 0x6000, 0x6300, 0x6600, 0x6c00, 0x7800, 0x7c00, 0x6600, 0x6300, 0x6180, 0, 0, 0, 0]),
    ('M', [0, 0, 0, 0x6180, 0x6180, 0x7380, 0x7380, 0x7f80, 0x6d80, 0x6d80, 0x6d80, 0x6d80, 0x6180, 0x6180, 0x6180, 0x6180, 0, 0, 0, 0]),
    ('V', [0, 0, 0, 0x6180, 0x6180, 0x6180, 0x6180, 0x3300, 0x3300, 0x3300, 0x1e00, 0x1e00, 0x1e00, 0x0c00, 0x0c00, 0x0c00, 0, 0, 0, 0]),
    ('A', [0, 0, 0, 0x0c00, 0x1e00, 0x3300, 0x3300, 0x6180, 0x6180, 0x6180, 0x7f80, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0, 0, 0, 0]),
    ('Ω', [0, 0, 0, 0x1e00, 0x3300, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x3300, 0x1200, 0x7380, 0, 0, 0, 0]),
    ('F', [0, 0, 0, 0x7f80, 0x6000, 0x6000, 0x6000, 0x6000, 0x6000, 0x7e00, 0x6000, 0x6000, 0x6000, 0x6000, 0x6000, 0x6000, 0, 0, 0, 0]),
    ('H', [0, 0, 0, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x7f80, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0x6180, 0, 0, 0, 0]),
    ('z', [0, 0, 0, 0, 0, 0, 0, 0, 0x3f80, 0x0180, 0x0300, 0x0600, 0x0c00, 0x1800, 0x3000, 0x3f80, 0, 0, 0, 0]),
    ('%', [0, 0, 0, 0, 0x3980, 0x6d80, 0x6f00, 0x3b00, 0x0600, 0x0600, 0x0c00, 0x0c00, 0x1b80, 0x1ec0, 0x36c0, 0x3380, 0, 0, 0, 0]),
];

/// The rows of `character` of a unit; a space, or a character that
/// is not in `UNIT_GLYPHS`, is blank.
fn glyph(character: char) -> Rows {
    UNIT_GLYPHS
        .iter()
        .find(|(c, _)| *c == character)
        .map_or([0; 20], |(_, rows)| *rows)
}

/// Whether the pixel at `row`, `column` of the character twice its size
/// is on, by EPX: a pixel of the four that one of the font makes takes
/// the colour of the two neighbours of the font on its side when they
/// agree and the other two do not, which rounds the steps of the
/// diagonals instead of doubling them.
fn doubled(rows: &Rows, row: i32, column: i32) -> bool {
    let at = |r: i32, c: i32| {
        (0..20).contains(&r) && (0..16).contains(&c) && rows[r as usize] & 0x8000 >> c != 0
    };
    let (r, c) = (row / 2, column / 2);
    let (up, down, left, right) = (at(r - 1, c), at(r + 1, c), at(r, c - 1), at(r, c + 1));
    // The neighbours on the side of the corner, and those opposite it.
    let (vertical, horizontal, far_vertical, far_horizontal) = match (row % 2, column % 2) {
        (0, 0) => (up, left, down, right),
        (0, _) => (up, right, down, left),
        (_, 0) => (down, left, up, right),
        _ => (down, right, up, left),
    };
    if vertical == horizontal && vertical != far_vertical && horizontal != far_horizontal {
        vertical
    } else {
        at(r, c)
    }
}

/// Draws the unit at `x`, `y`, the top left, over what was there. Each
/// cell goes to the LCD whole.
pub fn draw_unit(lcd: &mut Lcd, (x, y): (i32, i32), text: impl Iterator<Item = char>) {
    let (width, height) = UNIT_CELL;
    for (n, character) in text.enumerate() {
        let left = x + n as i32 * width;
        let rows = glyph(character);
        let ink = |row, column| {
            if doubled(&rows, row, column + 1) {
                3
            } else {
                0
            }
        };
        paint(lcd, (left, y - 2, width, height), ink, TEXT, BACKGROUND);
    }
}

/// Sends the area `left`, `top`, `width`, `height` to the LCD whole, `ink`
/// telling of each pixel how much of it is `colour` and not `background`,
/// 0 to 3 (`shades`): in bands of at most the 256 pixels the LCD takes at
/// once.
fn paint(
    lcd: &mut Lcd,
    (left, top, width, height): (i32, i32, i32, i32),
    ink: impl Fn(i32, i32) -> u8,
    colour: Rgb565,
    background: Rgb565,
) {
    let shades = shades(colour, background);
    let band = 256 / width.max(1);
    let mut first = 0;
    while first < height {
        let count = band.min(height - first);
        let area = Rectangle::new(
            Point::new(left, top + first),
            Size::new(width as u32, count as u32),
        );
        let ink = &ink;
        let colours = (first..first + count)
            .flat_map(|row| (0..width).map(move |column| shades[usize::from(ink(row, column))]));
        // The LCD cannot fail.
        let _ = lcd.fill_contiguous(&area, colours);
        first += count;
    }
}

/// The box of `character` in the large font: which pixel of
/// `crate::ui::name_font::BITS` it begins with and its width. A character that is not in
/// it is `?`.
fn text_glyph(character: char) -> (usize, i32) {
    let index = match character {
        ' '..='~' => character as usize - ' ' as usize,
        'Ω' => 95,
        'µ' => 96,
        _ => '?' as usize - ' ' as usize,
    };
    let (start, width) = crate::ui::name_font::GLYPHS[index];
    (usize::from(start), i32::from(width))
}

/// Draws `text` in the large font of `TEXT_HEIGHT`, each character as wide
/// as the font has it: in the field of `width` pixels from `x`, `y`, at
/// its left or at its `right`, and the rest of the field `background`.
/// What does not fit is left out. The digits of the font are all as
/// wide, so that those of a value that changes stay where they are.
pub fn text_on(
    lcd: &mut Lcd,
    (x, y): (i32, i32),
    width: i32,
    text: impl Iterator<Item = char> + Clone,
    right: bool,
    colour: Rgb565,
    background: Rgb565,
) {
    let height = TEXT_HEIGHT;
    let used: i32 = text.clone().map(|c| text_glyph(c).1).sum();
    let used = used.min(width);
    let mut left = x;
    if right {
        fill(lcd, (x, y, width - used, height), background);
        left += width - used;
    }
    for character in text {
        let (start, glyph_width) = text_glyph(character);
        let shown = glyph_width.min(x + width - left);
        if shown <= 0 {
            break;
        }
        let ink = |row: i32, column: i32| {
            let r = row - crate::ui::name_font::FIRST_ROW;
            if !(0..crate::ui::name_font::ROWS).contains(&r) {
                return 0;
            }
            let pixel = start + (r * glyph_width + column) as usize;
            let depth = crate::ui::name_font::BITS_PER_PIXEL;
            level(&crate::ui::name_font::BITS, depth, pixel)
        };
        paint(lcd, (left, y, shown, height), ink, colour, background);
        left += shown;
    }
    fill(lcd, (left, y, x + width - left, height), background);
}
