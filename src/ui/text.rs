//! Text on the screen: one font with characters of one width, so that a
//! value that changes is drawn over its own place and nothing else.

use core::fmt::{self, Write};

use embedded_graphics::mono_font::MonoTextStyleBuilder;
use embedded_graphics::mono_font::ascii::FONT_6X12;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

use crate::lcd::Lcd;

/// The width and the height of a character.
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
/// middle.
pub fn draw_label(
    lcd: &mut Lcd,
    (x, y): (i32, i32),
    chars: usize,
    label: &Label,
    middle: bool,
    colour: Rgb565,
    background: Rgb565,
) {
    let chars = chars.min(LABEL);
    let len = label.len.min(chars);
    let before = if middle { (chars - len) / 2 } else { 0 };
    let mut place = [b' '; LABEL];
    place[before..before + len].copy_from_slice(&label.text[..len]);
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_6X12)
        .text_color(colour)
        .background_color(background)
        .build();
    // Only characters of ASCII get in, and the LCD cannot fail.
    let text = core::str::from_utf8(&place[..chars]).unwrap_or("");
    let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(lcd);
}

/// A voltage in mV, shown as "1.00 V", "12.5 V" or "-240 mV": seven
/// characters at the most up to 99 V.
pub struct Volts(pub i32);

impl fmt::Display for Volts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mv = self.0.unsigned_abs();
        if mv < 1000 {
            return write!(f, "{} mV", self.0);
        }
        let sign = if self.0 < 0 { "-" } else { "" };
        if mv < 10_000 {
            write!(f, "{}{}.{:02} V", sign, mv / 1000, mv % 1000 / 10)
        } else {
            write!(f, "{}{}.{} V", sign, mv / 1000, mv % 1000 / 100)
        }
    }
}
