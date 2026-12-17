//! The status bar above the traces and the labels of the function keys
//! below them. A field is drawn only when what it shows changed.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::text::{CHAR_HEIGHT, CHAR_WIDTH, Label, draw_label};
use super::theme::{
    BAR, CELL, CELL_WIDTH, CHANNEL_COLOURS, ERROR, LABELS_HEIGHT, LABELS_TOP, STATUS_HEIGHT,
    STATUS_TOP, TEXT, TEXT_DIM,
};
use crate::lcd::{self, Lcd};

/// The fields of the status bar, from the left.
pub const STATE: usize = 0;
pub const CH1: usize = 1;
pub const CH2: usize = 2;
pub const TIME: usize = 3;
pub const TRIGGER: usize = 4;
pub const BATTERY: usize = 5;
const FIELDS: usize = 6;

/// Where a field begins and how many characters it has. Two pixels are
/// left around each for its outline.
const PLACES: [(i32, usize); FIELDS] = [(2, 7), (49, 10), (114, 10), (179, 6), (220, 9), (279, 6)];
const FIELD_TOP: i32 = STATUS_TOP + 2;
/// Characters of the field of the trigger, and of the time base.
pub const TRIGGER_CHARS: usize = PLACES[TRIGGER].1;
pub const TIME_CHARS: usize = PLACES[TIME].1;
/// Characters of the field of a channel.
pub const CHANNEL_CHARS: usize = PLACES[CH1].1;
/// Characters that fit in the label of a function key.
const CELL_CHARS: usize = 13;

/// The segments of the battery icon.
pub const BATTERY_SEGMENTS: u8 = 4;
/// The body of the icon, in the middle of its field; the tip is right of
/// it.
const BODY_WIDTH: i32 = 23;
const BODY_HEIGHT: i32 = 10;
const TIP_WIDTH: i32 = 2;
const TIP_HEIGHT: i32 = 4;
const SEGMENT_WIDTH: i32 = 4;
/// The plus of a battery that is charged.
const CHARGING: Rgb565 = CHANNEL_COLOURS[0];

/// What the battery icon shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Battery {
    /// Segments that are filled, `BATTERY_SEGMENTS` at the most.
    pub level: u8,
    /// Nearly empty: the icon is red.
    pub low: bool,
    pub charging: bool,
}

/// A field of the status bar.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Field {
    pub text: Label,
    pub colour: Rgb565,
    /// The arrow keys act on it.
    pub outlined: bool,
}

/// The label of a function key: what the key changes, and under it what
/// that is now.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub name: &'static str,
    pub value: Label,
    pub colour: Rgb565,
}

/// What is on the screen of both.
pub struct Bars {
    fields: [Option<Field>; FIELDS],
    battery: Option<Battery>,
    /// The outer `None` is a cell that was not drawn yet.
    cells: [Option<Option<Cell>>; 4],
}

fn fill(lcd: &mut Lcd, x: i32, y: i32, width: i32, height: i32, colour: Rgb565) {
    // The LCD cannot fail.
    let _ = lcd.fill_solid(
        &Rectangle::new(Point::new(x, y), Size::new(width as u32, height as u32)),
        colour,
    );
}

impl Bars {
    /// Clears the places of both bars.
    pub fn new(lcd: &mut Lcd) -> Self {
        let width = i32::from(lcd::WIDTH);
        fill(lcd, 0, STATUS_TOP, width, STATUS_HEIGHT, BAR);
        fill(lcd, 0, LABELS_TOP, width, LABELS_HEIGHT, BAR);
        Self {
            fields: [None; FIELDS],
            battery: None,
            cells: [None; 4],
        }
    }

    /// Makes a field of the status bar show `field`.
    pub fn field(&mut self, lcd: &mut Lcd, n: usize, field: Field) {
        let old = self.fields[n].replace(field);
        if old == Some(field) {
            return;
        }
        let (x, chars) = PLACES[n];
        draw_label(
            lcd,
            (x, FIELD_TOP),
            chars,
            &field.text,
            false,
            field.colour,
            BAR,
        );
        if old.map(|f| f.outlined) != Some(field.outlined) {
            let colour = if field.outlined { TEXT } else { BAR };
            let (left, top) = (x - 2, FIELD_TOP - 1);
            let (width, height) = (chars as i32 * CHAR_WIDTH + 4, CHAR_HEIGHT + 2);
            fill(lcd, left, top, width, 1, colour);
            fill(lcd, left, top + height - 1, width, 1, colour);
            fill(lcd, left, top, 1, height, colour);
            fill(lcd, left + width - 1, top, 1, height, colour);
        }
    }

    /// Makes the field of the battery show `battery` as an icon: an
    /// outline with a segment for every quarter of the charge, and a plus
    /// over it while the battery is charged.
    pub fn battery(&mut self, lcd: &mut Lcd, battery: Battery) {
        if self.battery.replace(battery) == Some(battery) {
            return;
        }
        let (x, chars) = PLACES[BATTERY];
        let width = chars as i32 * CHAR_WIDTH;
        fill(lcd, x, FIELD_TOP, width, CHAR_HEIGHT, BAR);

        let colour = if battery.low { ERROR } else { TEXT };
        let left = x + (width - BODY_WIDTH - TIP_WIDTH) / 2;
        let top = FIELD_TOP + (CHAR_HEIGHT - BODY_HEIGHT) / 2;
        fill(lcd, left, top, BODY_WIDTH, BODY_HEIGHT, colour);
        fill(lcd, left + 1, top + 1, BODY_WIDTH - 2, BODY_HEIGHT - 2, BAR);
        let tip = top + (BODY_HEIGHT - TIP_HEIGHT) / 2;
        fill(lcd, left + BODY_WIDTH, tip, TIP_WIDTH, TIP_HEIGHT, colour);
        for n in 0..i32::from(battery.level.min(BATTERY_SEGMENTS)) {
            let x = left + 2 + n * (SEGMENT_WIDTH + 1);
            fill(lcd, x, top + 2, SEGMENT_WIDTH, BODY_HEIGHT - 4, colour);
        }
        if battery.charging {
            // With the bar's colour around it, so that it is seen over
            // the segments.
            let (x, y) = (left + BODY_WIDTH / 2, top + BODY_HEIGHT / 2);
            fill(lcd, x - 3, y - 2, 8, 4, BAR);
            fill(lcd, x - 1, y - 4, 4, 8, BAR);
            fill(lcd, x - 2, y - 1, 6, 2, CHARGING);
            fill(lcd, x, y - 3, 2, 6, CHARGING);
        }
    }

    /// Makes the label of the function key `n`, 0 for `F1`, show `cell`;
    /// nothing for a key that does nothing.
    pub fn cell(&mut self, lcd: &mut Lcd, n: usize, cell: Option<Cell>) {
        let old = self.cells[n].replace(cell);
        if old == Some(cell) {
            return;
        }
        // A pixel of the bar is left at either side.
        let x = n as i32 * CELL_WIDTH + 1;
        let Some(cell) = cell else {
            fill(lcd, x, LABELS_TOP, CELL_WIDTH - 2, LABELS_HEIGHT, BAR);
            return;
        };
        if old.flatten().map(|c| c.name) != Some(cell.name) {
            let name = Label::of(format_args!("{}", cell.name));
            draw_label(
                lcd,
                (x, LABELS_TOP),
                CELL_CHARS,
                &name,
                true,
                TEXT_DIM,
                CELL,
            );
        }
        let top = LABELS_TOP + CHAR_HEIGHT;
        draw_label(
            lcd,
            (x, top),
            CELL_CHARS,
            &cell.value,
            true,
            cell.colour,
            CELL,
        );
    }
}
