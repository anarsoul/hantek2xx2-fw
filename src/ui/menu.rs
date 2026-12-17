//! The list behind the `Menu` key: the settings that are changed
//! rarely, and under them what there is to know about the device. It
//! takes the place of the traces while it is open.

use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::text::{CHAR_WIDTH, LABEL, Label, draw_label, draw_label_in};
use super::theme::{AREA_HEIGHT, AREA_TOP, BACKGROUND, CELL, TEXT, TEXT_DIM};
use crate::lcd::{self, Lcd};

/// The rows that can be chosen and changed, the first of the list.
pub const BACKLIGHT: usize = 0;
pub const SOUND: usize = 1;
pub const TEST_SIGNAL: usize = 2;
pub const PERSISTENCE: usize = 3;
pub const RATE_LIMIT: usize = 4;
pub const INTERLEAVE: usize = 5;
pub const ZERO: usize = 6;
pub const RESET: usize = 7;
const SETTINGS: usize = 8;
/// The rows that only tell something.
pub const FIRMWARE: usize = 8;
pub const PROCESSOR: usize = 9;
pub const FPGA: usize = 10;
pub const SERIAL: usize = 11;
pub const BATTERY: usize = 12;
/// The counters of the FPGA link: reads without an answer and captures
/// dropped.
pub const LINK: usize = 13;
pub const ROWS: usize = 14;

const NAMES: [&str; ROWS] = [
    "Backlight",
    "Sound",
    "Test signal",
    "Persistence",
    "Max sample rate",
    "Interleaved sampling",
    "Zero calibration",
    "Reset settings",
    "Firmware",
    "Processor",
    "FPGA",
    "Serial number",
    "Battery",
    "Unanswered/dropped",
];

const LEFT: i32 = 10;
/// Characters of a name; the value begins after them.
const NAME: usize = 21;
const VALUE_LEFT: i32 = LEFT + NAME as i32 * CHAR_WIDTH;
/// The place of a value, to 4 pixels before the right edge: the serial
/// number is wider than `LABEL` characters of `CHAR_WIDTH`.
const VALUE_WIDTH: i32 = lcd::WIDTH as i32 - VALUE_LEFT - 4;
const TITLE_TOP: i32 = AREA_TOP + 2;
/// The font is as high: fourteen rows and the hint fit so, and no
/// more.
const ROW_HEIGHT: i32 = 12;
const HINT_TOP: i32 = AREA_TOP + AREA_HEIGHT - 12;

/// The top of a row. The rows that only tell something are set apart.
fn row_top(row: usize) -> i32 {
    let gap = if row < SETTINGS { 0 } else { 4 };
    TITLE_TOP + 14 + row as i32 * ROW_HEIGHT + gap
}

/// Where the row `Reset settings` is: `Enter` asks first, and does it
/// when pressed again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reset {
    Idle,
    Asked,
    Done,
}

pub struct Menu {
    /// The row the arrow keys act on.
    selected: usize,
    /// What is on the screen: the value of each row and whether it is
    /// drawn as the chosen one.
    shown: [Option<(Label, bool)>; ROWS],
    reset: Reset,
}

impl Menu {
    /// Clears the area of the traces and draws what does not change.
    pub fn open(lcd: &mut Lcd) -> Self {
        // The LCD cannot fail.
        let _ = lcd.fill_solid(
            &Rectangle::new(
                Point::new(0, AREA_TOP),
                Size::new(u32::from(lcd::WIDTH), AREA_HEIGHT as u32),
            ),
            BACKGROUND,
        );
        let text = |lcd: &mut Lcd, x, y, text: &str| {
            let label = Label::of(format_args!("{}", text));
            draw_label(lcd, (x, y), LABEL, &label, false, TEXT_DIM, BACKGROUND);
        };
        text(lcd, LEFT, TITLE_TOP, "Settings");
        text(lcd, LEFT, HINT_TOP, "Up/Down: select");
        text(lcd, LEFT + 17 * CHAR_WIDTH, HINT_TOP, "Left/Right: change");
        text(lcd, LEFT + 37 * CHAR_WIDTH, HINT_TOP, "Menu: close");
        Self {
            selected: 0,
            shown: [None; ROWS],
            reset: Reset::Idle,
        }
    }

    /// `Enter` on the row `Reset settings`: true if it is the second
    /// one, after which the settings are to be reset.
    pub fn confirm_reset(&mut self) -> bool {
        let confirmed = self.reset == Reset::Asked;
        self.reset = if confirmed { Reset::Done } else { Reset::Asked };
        confirmed
    }

    /// Another key than `Enter`: a reset that was asked for is not
    /// done.
    pub fn cancel_reset(&mut self) {
        if self.reset == Reset::Asked {
            self.reset = Reset::Idle;
        }
    }

    pub fn selected(&self) -> usize {
        self.selected
    }

    /// Chooses the row above or below, round again at the ends.
    pub fn step(&mut self, down: bool) {
        self.reset = Reset::Idle;
        let step = if down { 1 } else { SETTINGS - 1 };
        self.selected = (self.selected + step) % SETTINGS;
    }

    /// Makes the rows show `values`. Only rows that changed are drawn.
    pub fn draw(&mut self, lcd: &mut Lcd, values: &[Label; ROWS]) {
        let reset = Label::of(format_args!(
            "{}",
            match self.reset {
                Reset::Idle => "Press Enter",
                Reset::Asked => "Press Enter again",
                Reset::Done => "Done",
            }
        ));
        for (row, value) in values.iter().enumerate() {
            let value = if row == RESET { &reset } else { value };
            let chosen = row == self.selected;
            let old = self.shown[row].replace((*value, chosen));
            if old == Some((*value, chosen)) {
                continue;
            }
            let y = row_top(row);
            let (name_colour, background) = if chosen {
                (TEXT, CELL)
            } else {
                (TEXT_DIM, BACKGROUND)
            };
            if old.map(|(_, chosen)| chosen) != Some(chosen) {
                let name = Label::of(format_args!("{}", NAMES[row]));
                draw_label(lcd, (LEFT, y), NAME, &name, false, name_colour, background);
            }
            let colours = (TEXT, background);
            draw_label_in(lcd, (VALUE_LEFT, y), VALUE_WIDTH, value, false, colours);
        }
    }
}
