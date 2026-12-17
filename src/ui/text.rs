//! The small text on the screen: DejaVu Sans at 11 pixels, each character
//! as wide as the font has it (`small_font.rs`). A place is drawn whole
//! with its background, so that a value that changes leaves nothing of
//! the one before.

use core::fmt::{self, Write};

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

/// The unit of the places that are counted in characters (`draw_label`),
/// as wide as a character of the font of 6 by 12 that was used before:
/// the small font's digits are 7 pixels and most letters 6 to 8. The
/// height of a line of the small font.
pub const CHAR_WIDTH: i32 = 6;
pub const CHAR_HEIGHT: i32 = 12;
/// The most characters of a `Label`: the longest value of the settings
/// list, a serial number.
pub const LABEL: usize = 20;

/// A short text. What does not fit is dropped.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Label {
    text: [u8; LABEL],
    len: usize,
}

impl Label {
    pub const fn new() -> Self {
        Self {
            text: [b' '; LABEL],
            len: 0,
        }
    }

    /// How many characters it has.
    pub fn len(&self) -> usize {
        self.len
    }

    /// The characters, which are of ASCII.
    pub fn as_str(&self) -> &str {
        core::str::from_utf8(&self.text[..self.len]).unwrap_or("")
    }

    pub fn of(args: fmt::Arguments) -> Self {
        let mut label = Self::new();
        let _ = label.write_fmt(args);
        label
    }
}

impl Write for Label {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes().filter(u8::is_ascii) {
            if self.len < LABEL {
                self.text[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// Draws a label in a place of `chars` characters at `x`, `y`, the top
/// left, over what was there: from the left of the place, or in its
/// middle. The place is as wide as `chars` characters of `CHAR_WIDTH`.
pub fn draw_label<D: DrawTarget<Color = Rgb565>>(
    lcd: &mut D,
    place: (i32, i32),
    chars: usize,
    label: &Label,
    middle: bool,
    colour: Rgb565,
    background: Rgb565,
) {
    let width = chars as i32 * CHAR_WIDTH;
    draw_label_in(lcd, place, width, label, middle, (colour, background));
}

/// Draws a text at `x`, `y`, the top left, and leaves what is between
/// the strokes as it was: for a place that was filled before, where the
/// strokes are a fifth of the pixels.
pub fn draw_strokes<D: DrawTarget<Color = Rgb565>>(
    lcd: &mut D,
    (x, y): (i32, i32),
    text: &str,
    colour: Rgb565,
) {
    let width = i32::from(crate::lcd::WIDTH) - x;
    draw_small(lcd, (x, y), width, text, false, colour, None);
}

/// The box of `character` in the small font: where its bits begin in
/// `small_font::BITS` and its width. `'\x7f'` is Δ, as in the readout of
/// the cursors; another character that is not of ASCII is `?`.
fn small_glyph(character: char) -> (usize, i32) {
    let index = match character {
        ' '..='\x7f' => character as usize - ' ' as usize,
        _ => '?' as usize - ' ' as usize,
    };
    let (start, width) = super::small_font::GLYPHS[index];
    (usize::from(start), i32::from(width))
}

/// Draws a label in a place of `width` pixels, as `draw_label` does.
pub fn draw_label_in<D: DrawTarget<Color = Rgb565>>(
    lcd: &mut D,
    place: (i32, i32),
    width: i32,
    label: &Label,
    middle: bool,
    (colour, background): (Rgb565, Rgb565),
) {
    let text = label.as_str();
    draw_small(lcd, place, width, text, middle, colour, Some(background));
}

/// How many pixels `text` takes.
pub fn text_width(text: &str) -> i32 {
    text.chars().map(|c| small_glyph(c).1).sum()
}

/// Draws `text` in the small font, DejaVu Sans at 11 pixels with each
/// character as wide as the font has it, in a place of `width` pixels at
/// `x`, `y`, the top left, `CHAR_HEIGHT` high: from its left or in its
/// `middle`. With a `background` the whole place is drawn, so that a
/// text drawn over another leaves nothing of it; without one only the
/// strokes are. What does not fit into the place is left out.
pub fn draw_small<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    place: (i32, i32),
    width: i32,
    text: &str,
    middle: bool,
    colour: Rgb565,
    background: Option<Rgb565>,
) {
    let all = i32::MIN..i32::MAX;
    small_in(
        target,
        place,
        width,
        text,
        middle,
        (colour, background),
        all,
    );
}

/// The strokes of `text` in the small font from `x`, `y`, of only the
/// characters that are in `columns`: for a strip, which is 16 columns of
/// a text that may be as wide as the screen.
pub fn draw_strokes_within<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    (x, y): (i32, i32),
    text: &str,
    colour: Rgb565,
    columns: core::ops::Range<i32>,
) {
    let width = i32::from(crate::lcd::WIDTH) - x;
    small_in(target, (x, y), width, text, false, (colour, None), columns);
}

/// `draw_small` and `draw_strokes_within`: the characters of `text` that
/// are in the place and in `columns`.
fn small_in<D: DrawTarget<Color = Rgb565>>(
    target: &mut D,
    (x, y): (i32, i32),
    width: i32,
    text: &str,
    middle: bool,
    (colour, background): (Rgb565, Option<Rgb565>),
    columns: core::ops::Range<i32>,
) {
    use super::small_font::{BITS, FIRST_ROW, ROWS};
    use embedded_graphics::primitives::Rectangle;
    let end = x + width;
    let mut left = if middle {
        x + ((width - text_width(text)) / 2).max(0)
    } else {
        x
    };
    // Neither the LCD nor a strip can fail.
    let blank = |target: &mut D, from: i32, to: i32| {
        if let Some(background) = background
            && to > from
        {
            let area = Rectangle::new(
                Point::new(from, y),
                Size::new((to - from) as u32, CHAR_HEIGHT as u32),
            );
            let _ = target.fill_solid(&area, background);
        }
    };
    blank(target, x, left);
    for character in text.chars() {
        let (start, glyph_width) = small_glyph(character);
        let shown = glyph_width.min(end - left);
        if shown <= 0 || left >= columns.end {
            break;
        }
        if left + shown <= columns.start {
            left += shown;
            continue;
        }
        let on = |row: i32, column: i32| {
            let r = row - FIRST_ROW;
            if !(0..ROWS).contains(&r) {
                return false;
            }
            let bit = start + (r * glyph_width + column) as usize;
            BITS[bit / 8] & 0x80 >> (bit % 8) != 0
        };
        match background {
            Some(background) => {
                let area = Rectangle::new(
                    Point::new(left, y),
                    Size::new(shown as u32, CHAR_HEIGHT as u32),
                );
                let colours = (0..CHAR_HEIGHT).flat_map(|row| {
                    (0..shown).map(
                        move |column| {
                            if on(row, column) { colour } else { background }
                        },
                    )
                });
                let _ = target.fill_contiguous(&area, colours);
            }
            None => {
                let pixels = (0..CHAR_HEIGHT).flat_map(|row| {
                    (0..shown)
                        .filter(move |&column| on(row, column))
                        .map(move |column| Pixel(Point::new(left + column, y + row), colour))
                });
                let _ = target.draw_iter(pixels);
            }
        }
        left += shown;
    }
    blank(target, left, end);
}

/// A number with four digits and the prefix of its size before its
/// unit: "1.000 kHz", "250.0 us". The value is a whole number of
/// 10^`exponent` of the unit.
pub struct Si {
    pub value: u64,
    pub exponent: i32,
    pub unit: &'static str,
}

impl fmt::Display for Si {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (mut value, mut exponent) = (self.value, self.exponent);
        // Four digits, the last one rounded.
        while value >= 10_000 {
            value = (value + 5) / 10;
            exponent += 1;
        }
        if value == 0 {
            return write!(f, "0 {}", self.unit);
        }
        let digits = value.ilog10() as i32 + 1;
        // The prefix: the power of 1000 the first digit is in.
        let prefix = (exponent + digits - 1).div_euclid(3).clamp(-4, 2);
        let mut decimals = 3 * prefix - exponent;
        while decimals < 0 {
            value *= 10;
            decimals += 1;
        }
        let name = ["p", "n", "u", "m", "", "k", "M"][(prefix + 4) as usize];
        let ten = 10u64.pow(decimals as u32);
        write!(f, "{}", value / ten)?;
        if decimals > 0 {
            write!(f, ".{:0width$}", value % ten, width = decimals as usize)?;
        }
        write!(f, " {}{}", name, self.unit)
    }
}

/// A time in ps that may be before the trigger: "-1.250 ms".
pub struct Time(pub i64);

impl fmt::Display for Time {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let time = Si {
            value: self.0.unsigned_abs(),
            exponent: -12,
            unit: "s",
        };
        write!(f, "{}{}", if self.0 < 0 { "-" } else { "" }, time)
    }
}

/// A voltage in mV, shown as "-240 mV", "1.00 V", "12.5 V", "400 V" or
/// "12.5 kV": eight characters at the most.
pub struct Volts(pub i32);

impl fmt::Display for Volts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mv = self.0.unsigned_abs();
        if mv < 1000 {
            return write!(f, "{} mV", self.0);
        }
        let sign = if self.0 < 0 { "-" } else { "" };
        // In V, or in kV from 1000 V on.
        let (value, unit) = if mv < 1_000_000 {
            (mv, "V")
        } else {
            (mv / 1000, "kV")
        };
        match value {
            0..=9_999 => write!(
                f,
                "{}{}.{:02} {}",
                sign,
                value / 1000,
                value % 1000 / 10,
                unit
            ),
            10_000..=99_999 => write!(
                f,
                "{}{}.{} {}",
                sign,
                value / 1000,
                value % 1000 / 100,
                unit
            ),
            _ => write!(f, "{}{} {}", sign, value / 1000, unit),
        }
    }
}

/// A V/div in mV, which is 1, 2 or 5 of a power of ten: "500 mV",
/// "20 V", "10 kV".
pub struct PerDivision(pub i32);

impl fmt::Display for PerDivision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            ..=999 => write!(f, "{} mV", self.0),
            1000..=999_999 => write!(f, "{} V", self.0 / 1000),
            _ => write!(f, "{} kV", self.0 / 1_000_000),
        }
    }
}

/// Hz/div of the spectrum in mHz, which is 1, 2 or 5 of a power of ten:
/// "500 mHz", "2 kHz", "10 MHz".
pub struct HertzPerDivision(pub u64);

impl fmt::Display for HertzPerDivision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, prefix) = match self.0 {
            ..1_000 => (self.0, "m"),
            1_000..1_000_000 => (self.0 / 1_000, ""),
            1_000_000..1_000_000_000 => (self.0 / 1_000_000, "k"),
            _ => (self.0 / 1_000_000_000, "M"),
        };
        write!(f, "{} {}Hz", value, prefix)
    }
}

/// A level or a difference of levels in hundredths of a dB, to a tenth,
/// with its unit: "-0.9 dBV", "12.5 dB".
pub struct Decibels(pub i32, pub &'static str);

impl fmt::Display for Decibels {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let tenths = (self.0 + 5 * self.0.signum()) / 10;
        let sign = if tenths < 0 { "-" } else { "" };
        let tenths = tenths.unsigned_abs();
        write!(f, "{}{}.{} {}", sign, tenths / 10, tenths % 10, self.1)
    }
}
