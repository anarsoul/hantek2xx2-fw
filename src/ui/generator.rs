//! The screen of the generator, where the traces are otherwise: the
//! wave type and a picture of one period at the top, and under them the
//! numbers that can be set, one to a row. `Up` and `Down` choose a row,
//! `Left` and `Right` change its number. See "DMM and AWG screens" in
//! `design/ui.md`.
//!
//! The picture is drawn from the samples that go to the FPGA, so it
//! shows what the duty cycle and the like make of the wave. It does not
//! show the frequency, the amplitude or the offset.

use core::fmt;

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::large::text_on;
use super::meter::{Chars, fill, message_box};
use super::scope::Message;
use super::text::{CHAR_HEIGHT, CHAR_WIDTH, draw_strokes};
use super::theme::{
    AREA_HEIGHT, AREA_TOP, BACKGROUND, CELL, GRID_DOTS, GRID_LINES, TEXT, TEXT_DIM,
};
use crate::awg::{self, Generator, Parameter, Wave};
use crate::lcd::{self, Lcd};

/// The fields of the text are as wide as the font of 6 by 12 twice its
/// size was; the text is drawn by `text_on`.
const SCALE: i32 = 2;
const LEFT: i32 = 4;
/// The wave type, left of the picture.
const WAVE_CHARS: usize = 11;
const WAVE_TOP: i32 = AREA_TOP + 16;
/// The picture of a period: a frame, and a column for every pixel
/// inside it.
const PICTURE_LEFT: i32 = 142;
const PICTURE_TOP: i32 = AREA_TOP + 4;
const PICTURE_WIDTH: i32 = 174;
const PICTURE_HEIGHT: i32 = 48;
/// How far the greatest sample is from the middle of the picture.
const PICTURE_PEAK: i32 = PICTURE_HEIGHT / 2 - 5;
/// The rows: as many as the wave type with the most numbers has.
pub const ROWS: usize = 6;
const ROWS_TOP: i32 = AREA_TOP + AREA_HEIGHT - ROWS as i32 * ROW_HEIGHT;
const ROW_HEIGHT: i32 = CHAR_HEIGHT * SCALE;
/// What a model without a generator is told, under its two rows.
const NO_GENERATOR: [&str; 2] = [
    "This model has no AWG.",
    "The output is a square wave from 0 V to 2 V.",
];
const NOTE_TOP: i32 = ROWS_TOP + 3 * ROW_HEIGHT;
/// Characters of a name, and the cells of a value: their fields are as
/// wide as the font of 6 by 12 twice its size had them. A value has up to
/// `VALUE_CHARS` characters, which DejaVu Sans fits into its field (178
/// of 180 pixels with "1.234 V (2.468 Vpp)", the longest there was), and
/// the font of 10 by 20 cut to its ink with room to spare (143).
const NAME_CHARS: usize = 11;
const VALUE_CELLS: usize = 15;
const VALUE_CHARS: usize = 19;

/// What the screen shows: the generator, and what the keys act on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct View {
    pub settings: Generator,
    /// The device has no generator: the screen is that of its test
    /// signal, which has a frequency and a duty cycle and nothing else.
    pub limited: bool,
    /// The row that is chosen: which of the parameters of the wave type.
    pub row: usize,
    /// What `Left` and `Right` change the frequency by: which of
    /// `awg::FREQUENCY_STEPS`.
    pub step: usize,
}

impl View {
    /// What the rows are of.
    pub fn parameters(&self) -> &'static [Parameter] {
        if self.limited {
            &awg::TEST_PARAMETERS
        } else {
            self.settings.wave.parameters()
        }
    }

    /// The parameter of the row that is chosen.
    pub fn parameter(&self) -> Parameter {
        let parameters = self.parameters();
        parameters[self.row.min(parameters.len() - 1)]
    }

    /// The step of the frequency in Hz.
    pub fn step_hz(&self) -> u32 {
        awg::FREQUENCY_STEPS[self.step % awg::FREQUENCY_STEPS.len()]
    }
}

/// A frequency in Hz with its digits in groups of three: "25 000 000".
pub struct Grouped(pub u32);

impl fmt::Display for Grouped {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (millions, thousands, ones) = (self.0 / 1_000_000, self.0 / 1000 % 1000, self.0 % 1000);
        match (millions, thousands) {
            (0, 0) => write!(f, "{}", ones),
            (0, _) => write!(f, "{} {:03}", thousands, ones),
            _ => write!(f, "{} {:03} {:03}", millions, thousands, ones),
        }
    }
}

/// A voltage in mV as volts with one decimal, which is the step of the
/// keys, or with all three if the remote control set it finer: "-0.5",
/// "1.234".
struct Level(i32);

impl fmt::Display for Level {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let sign = if self.0 < 0 { "-" } else { "" };
        let mv = self.0.unsigned_abs();
        if mv.is_multiple_of(100) {
            write!(f, "{}{}.{}", sign, mv / 1000, mv % 1000 / 100)
        } else {
            write!(f, "{}{}.{:03}", sign, mv / 1000, mv % 1000)
        }
    }
}

/// The value of a parameter as the row has it.
fn value(settings: &Generator, parameter: Parameter) -> [char; VALUE_CHARS] {
    let value = settings.get(parameter);
    match parameter {
        Parameter::Frequency => Chars::of(format_args!("{} Hz", Grouped(value as u32))),
        // From the least to the greatest of the wave, as `SOUR:VOLT`
        // has it: twice the peak, which is what is kept.
        Parameter::Amplitude => Chars::of(format_args!("{} Vpp", Level(2 * value))),
        Parameter::Offset => Chars::of(format_args!("{} V", Level(value))),
        _ => Chars::of(format_args!("{} %", value)),
    }
}

/// What a row shows: its parameter, the value as text, and whether it is
/// the chosen one. `None` for a row the wave type does not have.
type Row = Option<(Parameter, [char; VALUE_CHARS], bool)>;

/// What is on the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Shown {
    limited: bool,
    wave: Wave,
    /// What the picture was drawn of: the generator with everything but
    /// the shape as at the start, and the table of `SOUR:ARB:DATA`.
    shape: Generator,
    table: u32,
    rows: [Row; ROWS],
}

impl Shown {
    fn of(view: &View) -> Self {
        let settings = &view.settings;
        let parameters = view.parameters();
        let chosen = view.row.min(parameters.len() - 1);
        let mut rows = [None; ROWS];
        for (n, (row, &parameter)) in rows.iter_mut().zip(parameters).enumerate() {
            *row = Some((parameter, value(settings, parameter), n == chosen));
        }
        Self {
            limited: view.limited,
            wave: settings.wave,
            shape: Generator {
                wave: settings.wave,
                duty: settings.duty,
                symmetry: settings.symmetry,
                trapezoid: settings.trapezoid,
                ..Generator::START
            },
            table: crate::arbitrary::revision(),
            rows,
        }
    }
}

/// Draws one period of the wave in its frame. `BAND` columns at a time are
/// composed and sent to the LCD whole, each pixel once and in its last
/// colour, so that one picture turns into the next without a flash.
fn picture(lcd: &mut Lcd, shape: &Generator) {
    /// As many columns as the LCD takes at once, 256 pixels.
    const BAND: i32 = 256 / PICTURE_HEIGHT;
    const WIDTH: i32 = PICTURE_WIDTH + 2;
    let middle = PICTURE_HEIGHT / 2;
    let row = |column: i32| {
        let i = (column * awg::SAMPLES as i32 / PICTURE_WIDTH) as usize;
        let sample = crate::arbitrary::sample(shape, i);
        middle - i32::from(sample) * PICTURE_PEAK / 32767
    };
    let mut before = row(0);
    for first in (0..WIDTH).step_by(BAND as usize) {
        let count = BAND.min(WIDTH - first);
        // The rows of the wave in each column: from where it was to where
        // it is, so that an edge is a line. None in the frame.
        let mut wave = [(1, 0); BAND as usize];
        for (x, wave) in (first..first + count).zip(&mut wave) {
            if (1..=PICTURE_WIDTH).contains(&x) {
                let now = row(x - 1);
                *wave = (now.min(before), now.max(before));
                before = now;
            }
        }
        let colour = |x: i32, y: i32| {
            let (from, to) = wave[(x - first) as usize];
            if x == 0 || x == WIDTH - 1 || y == 0 || y == PICTURE_HEIGHT - 1 {
                GRID_LINES
            } else if (from..=to).contains(&y) {
                TEXT
            } else if y == middle {
                GRID_DOTS
            } else {
                BACKGROUND
            }
        };
        let colour = &colour;
        let area = Rectangle::new(
            Point::new(PICTURE_LEFT + first, PICTURE_TOP),
            Size::new(count as u32, PICTURE_HEIGHT as u32),
        );
        let colours =
            (0..PICTURE_HEIGHT).flat_map(|y| (first..first + count).map(move |x| colour(x, y)));
        // The LCD cannot fail.
        let _ = lcd.fill_contiguous(&area, colours);
    }
}

fn text(
    lcd: &mut Lcd,
    place: (i32, i32),
    chars: usize,
    text: impl Iterator<Item = char> + Clone,
    colours: (Rgb565, Rgb565),
) {
    let width = chars as i32 * CHAR_WIDTH * SCALE;
    text_on(lcd, place, width, text, false, colours.0, colours.1);
}

pub struct Screen {
    /// `None` if something else is where the generator was drawn, or
    /// nothing was drawn yet.
    shown: Option<Shown>,
    /// The message to show over it, and the one that is on the screen.
    message: Option<Message>,
    message_shown: Option<Message>,
}

impl Screen {
    pub fn new() -> Self {
        Self {
            shown: None,
            message: None,
            message_shown: None,
        }
    }

    /// The message that the next `draw` shows over the generator, or
    /// none.
    pub fn set_message(&mut self, message: Option<Message>) {
        self.message = message;
    }

    /// Has the next `draw` draw everything: something else was drawn
    /// over it.
    pub fn invalidate(&mut self) {
        self.shown = None;
    }

    /// Makes the screen show `view`. Only what differs from what is
    /// there is drawn.
    pub fn draw(&mut self, lcd: &mut Lcd, view: &View) {
        let new = Shown::of(view);
        // What was under a message that is gone or another is drawn
        // anew.
        let message = self.message != self.message_shown;
        if message && self.message_shown.is_some() {
            self.shown = None;
        }
        self.message_shown = self.message;
        // Another screen, if the device is taken for another model.
        let old = self
            .shown
            .replace(new)
            .filter(|old| old.limited == new.limited);
        if old == Some(new) && !message {
            return;
        }
        if old.is_none() {
            let area = (0, AREA_TOP, i32::from(lcd::WIDTH), AREA_HEIGHT);
            fill(lcd, area, BACKGROUND);
            if new.limited {
                for (n, line) in NO_GENERATOR.iter().enumerate() {
                    let y = NOTE_TOP + n as i32 * (CHAR_HEIGHT + 2);
                    draw_strokes(lcd, (LEFT, y), line, TEXT_DIM, BACKGROUND);
                }
            }
        }
        if old.map(|old| old.wave) != Some(new.wave) {
            let name = if new.limited {
                "Test signal"
            } else {
                new.wave.name()
            };
            let width = WAVE_CHARS as i32 * CHAR_WIDTH * SCALE;
            text_on(
                lcd,
                (LEFT, WAVE_TOP),
                width,
                name.chars(),
                false,
                TEXT,
                BACKGROUND,
            );
        }
        if old.map(|old| (old.shape, old.table)) != Some((new.shape, new.table)) {
            picture(lcd, &new.shape);
        }
        for (n, &row) in new.rows.iter().enumerate() {
            let before = old.and_then(|old| old.rows[n]);
            if old.is_some() && before == row {
                continue;
            }
            let top = ROWS_TOP + n as i32 * ROW_HEIGHT;
            let Some((parameter, value, chosen)) = row else {
                if before.is_some() {
                    let place = (0, top, i32::from(lcd::WIDTH), ROW_HEIGHT);
                    fill(lcd, place, BACKGROUND);
                }
                continue;
            };
            let (colour, background) = if chosen {
                (TEXT, CELL)
            } else {
                (TEXT_DIM, BACKGROUND)
            };
            // The name, and what is left and right of the text, when
            // the row is another one or chosen now.
            if before.map(|(parameter, _, chosen)| (parameter, chosen)) != Some((parameter, chosen))
            {
                let right = LEFT + (NAME_CHARS + VALUE_CELLS) as i32 * CHAR_WIDTH * SCALE;
                fill(lcd, (0, top, LEFT, ROW_HEIGHT), background);
                let rest = i32::from(lcd::WIDTH) - right;
                fill(lcd, (right, top, rest, ROW_HEIGHT), background);
                let width = NAME_CHARS as i32 * CHAR_WIDTH * SCALE;
                let name = parameter.name();
                text_on(
                    lcd,
                    (LEFT, top),
                    width,
                    name.chars(),
                    false,
                    colour,
                    background,
                );
            }
            let left = LEFT + NAME_CHARS as i32 * CHAR_WIDTH * SCALE;
            let colours = (TEXT, background);
            text(lcd, (left, top), VALUE_CELLS, value.into_iter(), colours);
        }
        // Over what was drawn.
        if let Some(message) = &self.message {
            message_box(lcd, message);
        }
    }
}
