//! The screen of the multimeter, where the traces are otherwise: the
//! reading in large digits of seven segments, its unit right of them,
//! the function above.
//!
//! The digits are the segments of the frame as the chip sends them, so
//! the screen shows what the LCD of a meter with this chip would, the
//! leading zeros and the `0L` of an open input too. A segment is a
//! filled rectangle, which the LCD is fast at, and only the segments
//! that changed are drawn.

use embedded_graphics::Pixel;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::functions::Chooser;
use super::scope::{Message, message_place};
use super::text::{CHAR_HEIGHT, CHAR_WIDTH, Label, Si, draw_label, draw_strokes};
use super::theme::{AREA_HEIGHT, AREA_TOP, BACKGROUND, BAR, TEXT, TEXT_DIM};
use crate::dmm::{self, Function, Unit};
use crate::lcd::{self, Lcd};

/// A digit: its width, the thickness of a segment and the length of an
/// upright one. Its height is three segments across and two upright.
const WIDTH: i32 = 40;
const THICK: i32 = 7;
const UPRIGHT: i32 = 26;
const HEIGHT: i32 = 3 * THICK + 2 * UPRIGHT;
/// From a digit to the next; the decimal point is in between.
const PITCH: i32 = 58;
const DIGITS_LEFT: i32 = 40;
const DIGITS_TOP: i32 = AREA_TOP + 70;
/// The minus sign, left of the first digit.
const MINUS_WIDTH: i32 = 22;
const MINUS_GAP: i32 = 8;

/// The unit: characters of the font three times their size, with their
/// base line at the foot of the digits.
const UNIT_SCALE: i32 = 3;
const UNIT_CHARS: usize = 3;
const UNIT_LEFT: i32 = DIGITS_LEFT + 3 * PITCH + WIDTH + 8;
const UNIT_TOP: i32 = DIGITS_TOP + HEIGHT - 9 * UNIT_SCALE;

/// The function and `AUTO`, twice the size of the font.
const NAME_SCALE: i32 = 2;
const NAME_CHARS: usize = 11;
const NAME_LEFT: i32 = 10;
const NAME_TOP: i32 = AREA_TOP + 10;
const AUTO_CHARS: usize = 4;
const AUTO_LEFT: i32 = lcd::WIDTH as i32 - NAME_LEFT - AUTO_CHARS as i32 * CHAR_WIDTH * NAME_SCALE;

/// `REL`, left of `AUTO`.
const REL_LEFT: i32 = AUTO_LEFT - 4 * CHAR_WIDTH * NAME_SCALE;

/// The least and the most reading, side by side under the digits.
const EXTREME_CHARS: usize = 13;
const EXTREME_PITCH: i32 = lcd::WIDTH as i32 / 2;
const EXTREMES_LEFT: i32 = 2;
const EXTREMES_TOP: i32 = DIGITS_TOP + HEIGHT + 14;

/// The middle segment in every digit: no reading yet.
const WAITING: u8 = 0x20;
/// The bit of the minus sign and of the decimal point.
const POINT: u8 = 0x08;

/// Two characters the font does not have, as its characters are: six
/// columns, the highest bit of the six the left one, twelve rows.
const OMEGA: [u8; CHAR_HEIGHT as usize] = [
    0, 0, 0, 0b011100, 0b100010, 0b100010, 0b100010, 0b100010, 0b010100, 0b110110, 0, 0,
];
const MICRO: [u8; CHAR_HEIGHT as usize] = [
    0, 0, 0, 0, 0, 0b100100, 0b100100, 0b100100, 0b100100, 0b111010, 0b100000, 0b100000,
];

/// Where a segment of the digit `n` is: left, top, width, height. The
/// bits are those of the frame, see "Serial data" in `docs/dmm.md`: 0
/// the top, 1 and 2 the left ones, 4 and 6 the right ones, 5 the
/// middle, 7 the bottom; 3 is the minus sign in the first digit and the
/// decimal point before the others.
fn segment(n: usize, bit: u8) -> (i32, i32, i32, i32) {
    let x = DIGITS_LEFT + n as i32 * PITCH;
    let y = DIGITS_TOP;
    let across = WIDTH - 2 * THICK;
    match bit {
        0 => (x + THICK, y, across, THICK),
        1 => (x, y + THICK, THICK, UPRIGHT),
        2 => (x, y + 2 * THICK + UPRIGHT, THICK, UPRIGHT),
        3 if n == 0 => (
            x - MINUS_GAP - MINUS_WIDTH,
            y + THICK + UPRIGHT,
            MINUS_WIDTH,
            THICK,
        ),
        3 => (
            x - (PITCH - WIDTH + THICK) / 2,
            y + HEIGHT - THICK,
            THICK,
            THICK,
        ),
        4 => (x + WIDTH - THICK, y + THICK, THICK, UPRIGHT),
        5 => (x + THICK, y + THICK + UPRIGHT, across, THICK),
        6 => (x + WIDTH - THICK, y + 2 * THICK + UPRIGHT, THICK, UPRIGHT),
        _ => (x + THICK, y + 2 * THICK + 2 * UPRIGHT, across, THICK),
    }
}

pub(super) fn fill(lcd: &mut Lcd, (x, y, width, height): (i32, i32, i32, i32), colour: Rgb565) {
    // The LCD cannot fail.
    let _ = lcd.fill_solid(
        &Rectangle::new(Point::new(x, y), Size::new(width as u32, height as u32)),
        colour,
    );
}

/// Draws every pixel as a square of `scale` pixels, from `x`, `y` on:
/// the font in a larger size.
struct Scaled<'a> {
    lcd: &'a mut Lcd,
    x: i32,
    y: i32,
    scale: i32,
}

impl OriginDimensions for Scaled<'_> {
    fn size(&self) -> Size {
        Size::new(u32::from(lcd::WIDTH), u32::from(lcd::HEIGHT))
    }
}

impl DrawTarget for Scaled<'_> {
    type Color = Rgb565;
    type Error = core::convert::Infallible;

    fn draw_iter<I>(&mut self, pixels: I) -> Result<(), Self::Error>
    where
        I: IntoIterator<Item = Pixel<Self::Color>>,
    {
        for Pixel(point, colour) in pixels {
            let square = (
                self.x + point.x * self.scale,
                self.y + point.y * self.scale,
                self.scale,
                self.scale,
            );
            fill(self.lcd, square, colour);
        }
        Ok(())
    }
}

/// Draws characters `scale` times the size of the font at `x`, `y`,
/// the top left, over what was there.
fn large(
    lcd: &mut Lcd,
    place: (i32, i32),
    scale: i32,
    text: impl Iterator<Item = char>,
    colour: Rgb565,
) {
    large_on(lcd, place, scale, text, colour, BACKGROUND);
}

/// The same on a background of another colour.
pub(super) fn large_on(
    lcd: &mut Lcd,
    (x, y): (i32, i32),
    scale: i32,
    text: impl Iterator<Item = char>,
    colour: Rgb565,
    background: Rgb565,
) {
    for (n, character) in text.enumerate() {
        let mut target = Scaled {
            lcd: &mut *lcd,
            x: x + n as i32 * CHAR_WIDTH * scale,
            y,
            scale,
        };
        let rows = match character {
            'Ω' => &OMEGA,
            'µ' => &MICRO,
            _ => {
                let label = Label::of(format_args!("{}", character));
                draw_label(&mut target, (0, 0), 1, &label, false, colour, background);
                continue;
            }
        };
        let pixels = rows.iter().enumerate().flat_map(|(row, bits)| {
            (0..CHAR_WIDTH).map(move |column| {
                let on = bits & 0x20 >> column != 0;
                Pixel(
                    Point::new(column, row as i32),
                    if on { colour } else { background },
                )
            })
        });
        // The target cannot fail.
        let _ = target.draw_iter(pixels);
    }
}

/// The unit of a reading with its prefix.
fn unit(reading: &dmm::Reading) -> [char; UNIT_CHARS] {
    let prefix = match reading.prefix {
        -9 => Some('n'),
        -6 => Some('µ'),
        -3 => Some('m'),
        3 => Some('k'),
        6 => Some('M'),
        _ => None,
    };
    let name: &[char] = match reading.unit {
        Unit::None => &[],
        Unit::Volt => &['V'],
        Unit::Ampere => &['A'],
        Unit::Ohm => &['Ω'],
        Unit::Farad => &['F'],
        Unit::Hertz => &['H', 'z'],
        Unit::Percent => &['%'],
    };
    let mut chars = [' '; UNIT_CHARS];
    for (place, character) in chars
        .iter_mut()
        .zip(prefix.into_iter().chain(name.iter().copied()))
    {
        *place = character;
    }
    chars
}

/// A few characters, of any kind, that are written as text is.
pub(super) struct Chars<const N: usize> {
    chars: [char; N],
    len: usize,
}

impl<const N: usize> Chars<N> {
    pub(super) fn of(args: core::fmt::Arguments) -> [char; N] {
        let mut chars = Self {
            chars: [' '; N],
            len: 0,
        };
        // What does not fit is dropped.
        let _ = core::fmt::write(&mut chars, args);
        chars.chars
    }
}

impl<const N: usize> core::fmt::Write for Chars<N> {
    fn write_str(&mut self, s: &str) -> core::fmt::Result {
        for character in s.chars() {
            if self.len < N {
                // The prefix as the unit of the reading has it.
                self.chars[self.len] = if character == 'u' { 'µ' } else { character };
                self.len += 1;
            }
        }
        Ok(())
    }
}

/// The least or the most reading with its name: "Min -1.234 kΩ".
fn extreme(name: &str, value: Option<dmm::Value>, unit: Unit) -> [char; EXTREME_CHARS] {
    let Some((value, exponent)) = value else {
        return Chars::of(format_args!("{}", name));
    };
    let unit = match unit {
        Unit::Ohm => "Ω",
        unit => unit.name(),
    };
    let size = Si {
        value: u64::from(value.unsigned_abs()),
        exponent,
        unit: "",
    };
    let sign = if value < 0 { "-" } else { "" };
    Chars::of(format_args!("{} {}{}{}", name, sign, size, unit))
}

/// The four digits of a number as segments, with the sign and the
/// decimal point: what a frame would have for it, `0L` for none.
fn segments(reading: &dmm::Reading) -> [u8; 4] {
    let mut digits = match reading.digits {
        Some(mut value) => {
            let mut digits = [0; 4];
            for digit in digits.iter_mut().rev() {
                *digit = dmm::SEGMENTS[usize::from(value % 10)];
                value /= 10;
            }
            digits
        }
        None => [0, dmm::SEGMENTS[0], dmm::SEGMENTS_L, 0],
    };
    if reading.negative {
        digits[0] |= POINT;
    }
    if let 1..=3 = reading.decimals {
        digits[4 - usize::from(reading.decimals)] |= POINT;
    }
    digits
}

/// What is on the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shown {
    function: Function,
    /// The segments of the four digits as the frame has them, the sign
    /// and the decimal points with them.
    digits: [u8; 4],
    unit: [char; UNIT_CHARS],
    /// The chip chooses the range.
    auto: bool,
    /// The difference to a reference is shown.
    relative: bool,
    /// The least and the most reading.
    extremes: [[char; EXTREME_CHARS]; 2],
}

impl Shown {
    fn of(status: &dmm::Status) -> Self {
        let digits = match (status.frame, status.reading) {
            // Another number than the chip shows: a current with its
            // factor, or the difference to the reference.
            (_, Some(reading)) if status.processed => segments(&reading),
            (Some(frame), _) => {
                core::array::from_fn(|n| frame[1 + 2 * n] & 0x0f | (frame[2 + 2 * n] & 0x0f) << 4)
            }
            (None, _) => [WAITING; 4],
        };
        let of_unit = status.reading.map_or(Unit::None, |reading| reading.unit);
        let (min, max) = status.statistics.map(|s| (s.min, s.max)).unzip();
        Self {
            function: status.function,
            digits,
            unit: status.reading.as_ref().map_or([' '; UNIT_CHARS], unit),
            auto: status.reading.is_some_and(|reading| reading.auto),
            relative: status.relative,
            extremes: [extreme("Min", min, of_unit), extreme("Max", max, of_unit)],
        }
    }
}

pub struct Meter {
    /// `None` if something else is where the multimeter was drawn, or
    /// nothing was drawn yet.
    shown: Option<Shown>,
    /// The message to show over the reading, and the one that is on the
    /// screen.
    message: Option<Message>,
    message_shown: Option<Message>,
    /// The window in which a function is chosen, while it is open.
    chooser: Option<Chooser>,
}

/// A message in its box, as `scope` has it over the traces.
pub(super) fn message_box(lcd: &mut Lcd, message: &Message) {
    let (left, width, top, height) = message_place(message);
    fill(lcd, (left, top, width, height), TEXT_DIM);
    fill(lcd, (left + 1, top + 1, width - 2, height - 2), BAR);
    let count = message.iter().filter(|line| !line.is_empty()).count() as i32;
    for (n, line) in message.iter().filter(|line| !line.is_empty()).enumerate() {
        let x = left + (width - line.len() as i32 * CHAR_WIDTH) / 2;
        let y = top + (height - CHAR_HEIGHT * count) / 2 + n as i32 * CHAR_HEIGHT;
        draw_strokes(lcd, (x, y), line, TEXT);
    }
}

impl Meter {
    pub fn new() -> Self {
        Self {
            shown: None,
            message: None,
            message_shown: None,
            chooser: None,
        }
    }

    /// Opens the window in which a function is chosen, with the frame
    /// on `function`.
    pub fn open_chooser(&mut self, function: Function) {
        self.chooser = Some(Chooser::at(function));
    }

    /// Closes the window: the reading is drawn again.
    pub fn close_chooser(&mut self) {
        if self.chooser.take().is_some() {
            self.shown = None;
        }
    }

    pub fn chooser(&mut self) -> Option<&mut Chooser> {
        self.chooser.as_mut()
    }

    /// The function the frame is on, while the window is open.
    pub fn chosen(&self) -> Option<Function> {
        self.chooser.as_ref().map(Chooser::selected)
    }

    /// The message that the next `draw` shows over the reading, or
    /// none.
    pub fn set_message(&mut self, message: Option<Message>) {
        self.message = message;
    }

    /// Has the next `draw` draw everything: something else was drawn
    /// over it.
    pub fn invalidate(&mut self) {
        self.shown = None;
        if let Some(chooser) = &mut self.chooser {
            chooser.invalidate();
        }
    }

    /// Makes the screen show `status`. Only what differs from what is
    /// there is drawn.
    pub fn draw(&mut self, lcd: &mut Lcd, status: &dmm::Status) {
        let message = self.message != self.message_shown;
        // The window in place of the reading, with the message over it.
        if let Some(chooser) = &mut self.chooser {
            if message && self.message_shown.is_some() {
                chooser.invalidate();
            }
            self.message_shown = self.message;
            let drew = chooser.draw(lcd, status.function);
            if (drew || message)
                && let Some(message) = &self.message
            {
                message_box(lcd, message);
            }
            return;
        }
        let new = Shown::of(status);
        // What was under a message that is gone or another is drawn
        // anew.
        if message && self.message_shown.is_some() {
            self.shown = None;
        }
        self.message_shown = self.message;
        let old = self.shown.replace(new);
        if old == Some(new) && !message {
            return;
        }
        if old.is_none() {
            let area = (0, AREA_TOP, i32::from(lcd::WIDTH), AREA_HEIGHT);
            fill(lcd, area, BACKGROUND);
        }
        if old.map(|old| old.function) != Some(new.function) {
            let name = new.function.name().chars();
            let name = name.chain(core::iter::repeat(' ')).take(NAME_CHARS);
            large(lcd, (NAME_LEFT, NAME_TOP), NAME_SCALE, name, TEXT);
        }
        if old.map(|old| old.relative) != Some(new.relative) {
            let text = if new.relative { "REL" } else { "   " };
            large(lcd, (REL_LEFT, NAME_TOP), NAME_SCALE, text.chars(), TEXT);
        }
        if old.map(|old| old.auto) != Some(new.auto) {
            let text = if new.auto { "AUTO" } else { "    " };
            large(
                lcd,
                (AUTO_LEFT, NAME_TOP),
                NAME_SCALE,
                text.chars(),
                TEXT_DIM,
            );
        }
        for (n, &digit) in new.digits.iter().enumerate() {
            // After the area was cleared no segment is lit.
            let changed = old.map_or(0, |old| old.digits[n]) ^ digit;
            for bit in (0..8).filter(|bit| changed & 1 << bit != 0) {
                let colour = if digit & 1 << bit != 0 {
                    TEXT
                } else {
                    BACKGROUND
                };
                fill(lcd, segment(n, bit), colour);
            }
        }
        if old.map(|old| old.unit) != Some(new.unit) {
            large(
                lcd,
                (UNIT_LEFT, UNIT_TOP),
                UNIT_SCALE,
                new.unit.into_iter(),
                TEXT,
            );
        }
        for (n, text) in new.extremes.into_iter().enumerate() {
            if old.map(|old| old.extremes[n]) != Some(text) {
                let x = EXTREMES_LEFT + n as i32 * EXTREME_PITCH;
                large(
                    lcd,
                    (x, EXTREMES_TOP),
                    NAME_SCALE,
                    text.into_iter(),
                    TEXT_DIM,
                );
            }
        }
        // Over what was drawn: a digit that changed is under it.
        if let Some(message) = &self.message {
            message_box(lcd, message);
        }
    }
}
