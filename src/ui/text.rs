//! Text on the screen: one font with characters of one width, so that a
//! value that changes is drawn over its own place and nothing else.

use core::fmt::{self, Write};

use embedded_graphics::mono_font::MonoTextStyleBuilder;
use embedded_graphics::mono_font::ascii::FONT_6X12;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::text::{Baseline, Text};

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
/// middle.
pub fn draw_label<D: DrawTarget<Color = Rgb565>>(
    lcd: &mut D,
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
    // Only characters of ASCII get in, and neither the LCD nor a strip
    // can fail.
    let text = core::str::from_utf8(&place[..chars]).unwrap_or("");
    let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(lcd);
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
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_6X12)
        .text_color(colour)
        .build();
    // Neither the LCD nor a strip can fail.
    let _ = Text::with_baseline(text, Point::new(x, y), style, Baseline::Top).draw(lcd);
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
/// "500 mHz", "2 kHz", "10 MHz"; "500mHz" with `{:#}`.
pub struct HertzPerDivision(pub u64);

impl fmt::Display for HertzPerDivision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (value, prefix) = match self.0 {
            ..1_000 => (self.0, "m"),
            1_000..1_000_000 => (self.0 / 1_000, ""),
            1_000_000..1_000_000_000 => (self.0 / 1_000_000, "k"),
            _ => (self.0 / 1_000_000_000, "M"),
        };
        // `{:#}` without the space.
        let space = if f.alternate() { "" } else { " " };
        write!(f, "{}{}{}Hz", value, space, prefix)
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
