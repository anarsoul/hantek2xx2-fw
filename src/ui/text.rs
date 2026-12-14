//! Lines of text, and values as they are written on the screen.

use core::fmt::{self, Write};

use embedded_graphics::mono_font::MonoTextStyleBuilder;
use embedded_graphics::mono_font::ascii::FONT_9X15;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

use super::theme::{BAR, TEXT_COLUMNS, TEXT_LEFT};
use crate::lcd::Lcd;

/// A line of text of a fixed length. What does not fit is dropped.
struct Line {
    text: [u8; TEXT_COLUMNS],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            text: [b' '; TEXT_COLUMNS],
            len: 0,
        }
    }

    /// The whole line, filled up with spaces, so that drawing it takes
    /// away what was there before.
    fn padded(&self) -> &str {
        // Only whole characters of ASCII get in.
        core::str::from_utf8(&self.text).unwrap_or("")
    }
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes().filter(u8::is_ascii) {
            if self.len < TEXT_COLUMNS {
                self.text[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// A line of text whose top is the row `y` of the screen, over what was
/// there.
pub fn draw_line(lcd: &mut Lcd, y: i32, colour: Rgb565, args: fmt::Arguments) {
    let mut line = Line::new();
    let _ = line.write_fmt(args);
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_9X15)
        .text_color(colour)
        .background_color(BAR)
        .build();
    let position = Point::new(TEXT_LEFT, y);
    // The LCD cannot fail.
    let _ = Text::with_baseline(line.padded(), position, style, Baseline::Top).draw(lcd);
}

/// A voltage in mV, shown as "1.00 V" or "-240 mV".
pub struct Volts(pub i32);

impl fmt::Display for Volts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mv = self.0.unsigned_abs();
        if mv < 1000 {
            return write!(f, "{} mV", self.0);
        }
        let sign = if self.0 < 0 { "-" } else { "" };
        write!(f, "{}{}.{:02} V", sign, mv / 1000, mv % 1000 / 10)
    }
}
