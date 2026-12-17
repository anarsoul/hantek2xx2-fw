//! The status bar above the traces and the labels of the function keys
//! below them. A field is drawn only when what it shows changed.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::text::{CHAR_HEIGHT, Label, draw_label_in, text_width};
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

/// Where a field begins and how wide it is, in pixels. Two pixels are
/// left around each for its outline, so that two outlines do not overlap.
/// In the small font they are as wide as "Search", "-60 dBV DC",
/// "500mV GND", "500ms" and "X-600mV", and the last one as the battery
/// icon. A longer text is `squeezed`.
const PLACES: [(i32, i32); FIELDS] = [
    (2, 40),
    (47, 69),
    (121, 69),
    (195, 38),
    (237, 52),
    (294, 25),
];
/// The time base and the trigger with the spectrum, in the same place:
/// as wide as "500mHz" (Hz/div) and "Normal" (the sweep).
const SPECTRUM_PLACES: [(i32, i32); 2] = [(195, 46), (245, 44)];
const FIELD_TOP: i32 = STATUS_TOP + 2;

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
    /// The state may be as wide as the fields of the channels too.
    wide_state: bool,
    /// The time base and the trigger are where the spectrum has them.
    spectrum: bool,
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
            wide_state: false,
            spectrum: false,
        }
    }

    /// Where the field `n` begins and how wide it is.
    fn place(&self, n: usize) -> (i32, i32) {
        match n {
            TIME | TRIGGER if self.spectrum => SPECTRUM_PLACES[n - TIME],
            _ => PLACES[n],
        }
    }

    /// Whether `text` fits into the field `n`.
    pub fn fits(&self, n: usize, text: &Label) -> bool {
        text_width(text.as_str()) <= self.place(n).1
    }

    /// `text` with as few of its spaces, the first first, left out as it
    /// takes to fit into the field `n`: "500mV GND", "/-600mV".
    pub fn squeezed(&self, n: usize, text: Label) -> Label {
        let mut text = text;
        while !self.fits(n, &text) {
            let Some(at) = text.as_str().find(' ') else {
                break;
            };
            let (before, after) = text.as_str().split_at(at);
            text = Label::of(format_args!("{}{}", before, &after[1..]));
        }
        text
    }

    /// Moves the border between the time base and the trigger to where
    /// the spectrum has it, or back: its Hz/div is wider than a time
    /// base, and its sweep narrower than a trigger level. Both fields
    /// are drawn anew, over what was there.
    pub fn spectrum(&mut self, lcd: &mut Lcd, spectrum: bool) {
        if self.spectrum != spectrum {
            self.spectrum = spectrum;
            let (x, _) = PLACES[TIME];
            let (end, width) = PLACES[TRIGGER];
            fill(
                lcd,
                x - 2,
                STATUS_TOP,
                end + width + 2 - (x - 2),
                STATUS_HEIGHT,
                BAR,
            );
            self.fields[TIME] = None;
            self.fields[TRIGGER] = None;
        }
    }

    /// Lets the state take the place of the fields of the channels too,
    /// for the screens of the multimeter and the generator, which have
    /// none, and without an FPGA, when there is no capture: "AWG Off" and
    /// "No FPGA" are wider than its field in the small font. The field of
    /// CH1 is then under it, and not outlined when the CH1 key selects
    /// it; that of CH2 still shows its V/div. The fields are drawn anew
    /// when it changes, over what was there.
    pub fn wide_state(&mut self, lcd: &mut Lcd, wide: bool) {
        if self.wide_state != wide {
            self.wide_state = wide;
            let x = PLACES[STATE].0;
            fill(
                lcd,
                x - 2,
                STATUS_TOP,
                PLACES[CH2].0 - x,
                STATUS_HEIGHT,
                BAR,
            );
            self.fields = [None; FIELDS];
        }
    }

    /// Makes a field of the status bar show `field`.
    pub fn field(&mut self, lcd: &mut Lcd, n: usize, field: Field) {
        let old = self.fields[n].replace(field);
        // The place of CH1 is the state's while that is wide.
        if old == Some(field) || n == CH1 && self.wide_state {
            return;
        }
        let (x, width) = self.place(n);
        // The state may take the place of the fields of the channels,
        // on the screens that have none and without an FPGA.
        let width = if n == STATE && self.wide_state {
            PLACES[CH2].0 - 2 - x
        } else {
            width
        };
        draw_label_in(
            lcd,
            (x, FIELD_TOP),
            width,
            &field.text,
            false,
            (field.colour, BAR),
        );
        if old.map(|f| f.outlined) != Some(field.outlined) {
            let colour = if field.outlined { TEXT } else { BAR };
            let (left, top) = (x - 2, FIELD_TOP - 1);
            let (width, height) = (width + 4, CHAR_HEIGHT + 2);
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
        let (x, width) = PLACES[BATTERY];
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
            draw_label_in(
                lcd,
                (x, LABELS_TOP),
                CELL_WIDTH - 2,
                &name,
                true,
                (TEXT_DIM, CELL),
            );
        }
        let top = LABELS_TOP + CHAR_HEIGHT;
        let colours = (cell.colour, CELL);
        draw_label_in(lcd, (x, top), CELL_WIDTH - 2, &cell.value, true, colours);
    }
}
