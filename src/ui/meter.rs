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

use super::text::{CHAR_HEIGHT, CHAR_WIDTH, Label, draw_label};
use super::theme::{AREA_HEIGHT, AREA_TOP, BACKGROUND, TEXT, TEXT_DIM};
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

/// The middle segment in every digit: no reading yet.
const WAITING: u8 = 0x20;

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

fn fill(lcd: &mut Lcd, (x, y, width, height): (i32, i32, i32, i32), colour: Rgb565) {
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
    (x, y): (i32, i32),
    scale: i32,
    text: impl Iterator<Item = char>,
    colour: Rgb565,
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
                draw_label(&mut target, (0, 0), 1, &label, false, colour, BACKGROUND);
                continue;
            }
        };
        let pixels = rows.iter().enumerate().flat_map(|(row, bits)| {
            (0..CHAR_WIDTH).map(move |column| {
                let on = bits & 0x20 >> column != 0;
                Pixel(
                    Point::new(column, row as i32),
                    if on { colour } else { BACKGROUND },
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
}

impl Shown {
    fn of(status: &dmm::Status) -> Self {
        let digits = match status.frame {
            Some(frame) => {
                core::array::from_fn(|n| frame[1 + 2 * n] & 0x0f | (frame[2 + 2 * n] & 0x0f) << 4)
            }
            None => [WAITING; 4],
        };
        Self {
            function: status.function,
            digits,
            unit: status.reading.as_ref().map_or([' '; UNIT_CHARS], unit),
            auto: status.reading.is_some_and(|reading| reading.auto),
        }
    }
}

pub struct Meter {
    /// `None` if something else is where the multimeter was drawn, or
    /// nothing was drawn yet.
    shown: Option<Shown>,
}

impl Meter {
    pub fn new() -> Self {
        Self { shown: None }
    }

    /// Has the next `draw` draw everything: something else was drawn
    /// over it.
    pub fn invalidate(&mut self) {
        self.shown = None;
    }

    /// Makes the screen show `status`. Only what differs from what is
    /// there is drawn.
    pub fn draw(&mut self, lcd: &mut Lcd, status: &dmm::Status) {
        let new = Shown::of(status);
        let old = self.shown.replace(new);
        if old == Some(new) {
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
    }
}
