//! The list behind the `Menu` key, on three pages that `F1` turns: the
//! settings that are changed rarely, in groups under headings, those that
//! save the battery, and what there is to know about the device. It takes
//! the place of the traces while it is open.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::bars::Cell;
use super::text::{CHAR_HEIGHT, Label, draw_label_in};
use super::theme::{AREA_HEIGHT, AREA_TOP, BACKGROUND, CELL, GRID_LINES, TEXT, TEXT_DIM};
use crate::gateware;
use crate::lcd::{self, Lcd};

/// The rows that can be chosen and changed, on the pages before the last.
pub const BACKLIGHT: usize = 0;
pub const SOUND: usize = 1;
pub const TEST_SIGNAL: usize = 2;
pub const PERSISTENCE: usize = 3;
pub const RATE_LIMIT: usize = 4;
pub const INTERLEAVE: usize = 5;
pub const GATEWARE: usize = 6;
pub const ZERO: usize = 7;
pub const RESET: usize = 8;
pub const BACKLIGHT_TIMER: usize = 9;
pub const AUTO_OFF: usize = 10;
/// The rows that only tell something, on the last page.
pub const FIRMWARE: usize = 11;
pub const PROCESSOR: usize = 12;
pub const FPGA: usize = 13;
pub const SERIAL: usize = 14;
/// Where the factors of the gains, the generator and the multimeter
/// come from.
pub const GAIN: usize = 15;
pub const GENERATOR: usize = 16;
pub const MULTIMETER: usize = 17;
pub const BATTERY: usize = 18;
/// The counters of the FPGA link: reads given up and captures dropped,
/// which should stay at 0.
pub const LINK: usize = 19;
/// The share of the reads that were not answered and asked again.
pub const RETRIED: usize = 20;
pub const ROWS: usize = 21;

const NAMES: [&str; ROWS] = [
    "Backlight",
    "Sound",
    "Test signal",
    "Persistence",
    "Max sample rate",
    "Interleaved sampling",
    "Open gateware",
    "Zero calibration",
    "Reset settings",
    "Backlight timer",
    "Auto power off",
    "Firmware",
    "Processor",
    "FPGA",
    "Serial number",
    "Gain factors",
    "Generator factors",
    "Multimeter factors",
    "Battery",
    "Link errors",
    "Retried reads",
];

/// A line of a page, from the top.
#[derive(Clone, Copy)]
enum Line {
    Heading(&'static str),
    Row(usize),
}
use Line::{Heading, Row};

struct Page {
    /// The label of `F1`: which page of how many,
    number: &'static str,
    /// and its name.
    name: &'static str,
    lines: &'static [Line],
}

/// How high a heading is, with the space above it, and a row, on all
/// pages: nine rows and three headings, and ten rows and two headings, nearly
/// fill the area.
const HEADING_HEIGHT: i32 = 18;
const ROW_HEIGHT: i32 = 16;

/// The settings in the order of their page, which is the order in which
/// `Up` and `Down` choose them. Then what there is to know.
const PAGES: [Page; 3] = [
    Page {
        number: "Page 1/3",
        name: "Settings",
        lines: &[
            Heading("Screen and sound"),
            Row(BACKLIGHT),
            Row(PERSISTENCE),
            Row(SOUND),
            Heading("Sampling"),
            Row(RATE_LIMIT),
            Row(INTERLEAVE),
            Row(ZERO),
            Heading("Other"),
            Row(TEST_SIGNAL),
            Row(GATEWARE),
            Row(RESET),
        ],
    },
    Page {
        number: "Page 2/3",
        name: "Power",
        lines: &[Heading("Power saving"), Row(BACKLIGHT_TIMER), Row(AUTO_OFF)],
    },
    Page {
        number: "Page 3/3",
        name: "Info",
        lines: &[
            Heading("Device"),
            Row(FIRMWARE),
            Row(PROCESSOR),
            Row(FPGA),
            Row(SERIAL),
            Row(GAIN),
            Row(GENERATOR),
            Row(MULTIMETER),
            Heading("Status"),
            Row(BATTERY),
            Row(LINK),
            Row(RETRIED),
        ],
    },
];

/// How high the lines of a page are together.
const fn height(lines: &[Line]) -> i32 {
    let mut height = 0;
    let mut n = 0;
    while n < lines.len() {
        height += match lines[n] {
            Heading(_) => HEADING_HEIGHT,
            Row(_) => ROW_HEIGHT,
        };
        n += 1;
    }
    height
}
const _: () = {
    let mut n = 0;
    while n < PAGES.len() {
        assert!(height(PAGES[n].lines) <= AREA_HEIGHT);
        n += 1;
    }
};

/// The most rows that a page has: `Menu` keeps what it drew of one page,
/// not of all rows, which would take 28 bytes of RAM for each.
const PAGE_ROWS: usize = {
    let mut most = 0;
    let mut page = 0;
    while page < PAGES.len() {
        let mut rows = 0;
        let mut n = 0;
        while n < PAGES[page].lines.len() {
            if let Row(_) = PAGES[page].lines[n] {
                rows += 1;
            }
            n += 1;
        }
        if rows > most {
            most = rows;
        }
        page += 1;
    }
    most
};

/// Where the names and the values begin. A value goes to 8 pixels
/// before the right edge: the serial number is wider than half the
/// screen.
const LEFT: i32 = 12;
const VALUE_LEFT: i32 = 150;
const VALUE_WIDTH: i32 = lcd::WIDTH as i32 - VALUE_LEFT - 8;
/// The headings and the lines under them, and the bar of the chosen
/// row.
const HEADING_LEFT: i32 = 8;
const BAR_LEFT: i32 = 4;

/// Where the row `Reset settings` is: `Enter` asks first, and does it
/// when pressed again.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Reset {
    Idle,
    Asked,
    Done,
}

pub struct Menu {
    page: usize,
    /// The row of the page the arrow keys act on, `None` on the page
    /// `Info`.
    selected: Option<usize>,
    /// What is on the screen: the value of each row of the page, from the
    /// top, and whether it is drawn as the chosen one.
    shown: [Option<(Label, bool)>; PAGE_ROWS],
    /// The page is to be drawn whole, over what was there.
    fresh: bool,
    reset: Reset,
    /// The setting `Open gateware` when the list was opened.
    gateware: bool,
}

fn fill(lcd: &mut Lcd, x: i32, y: i32, width: i32, height: i32, colour: Rgb565) {
    // The LCD cannot fail.
    let _ = lcd.fill_solid(
        &Rectangle::new(Point::new(x, y), Size::new(width as u32, height as u32)),
        colour,
    );
}

/// The settings of a page that `Up` and `Down` choose, in their order.
fn settings(page: usize) -> impl Iterator<Item = usize> {
    PAGES[page].lines.iter().filter_map(|line| match line {
        Row(row) if *row < FIRMWARE => Some(*row),
        _ => None,
    })
}

/// A heading of `height` at `y`, and the line under it. Every pixel of
/// its place is drawn once, so that what was there before goes without
/// the place showing empty first.
fn draw_heading(lcd: &mut Lcd, y: i32, height: i32, text: &str) {
    let full = lcd::WIDTH as i32;
    let width = full - 2 * HEADING_LEFT;
    // The text and the line at the foot of the place.
    let top = y + height - 16;
    let line = top + CHAR_HEIGHT + 1;
    fill(lcd, 0, y, full, top - y, BACKGROUND);
    fill(lcd, 0, top, HEADING_LEFT, CHAR_HEIGHT, BACKGROUND);
    let label = Label::of(format_args!("{}", text));
    draw_label_in(
        lcd,
        (HEADING_LEFT, top),
        width,
        &label,
        false,
        (TEXT, BACKGROUND),
    );
    fill(
        lcd,
        full - HEADING_LEFT,
        top,
        HEADING_LEFT,
        CHAR_HEIGHT,
        BACKGROUND,
    );
    fill(lcd, 0, top + CHAR_HEIGHT, full, 1, BACKGROUND);
    fill(lcd, 0, line, HEADING_LEFT, 1, BACKGROUND);
    fill(lcd, HEADING_LEFT, line, width, 1, GRID_LINES);
    fill(lcd, full - HEADING_LEFT, line, HEADING_LEFT, 1, BACKGROUND);
    fill(lcd, 0, line + 1, full, y + height - line - 1, BACKGROUND);
}

impl Menu {
    /// The first page, drawn by `draw` over the traces.
    pub fn open() -> Self {
        Self {
            page: 0,
            selected: settings(0).next(),
            shown: [None; PAGE_ROWS],
            fresh: true,
            reset: Reset::Idle,
            gateware: gateware::wanted(),
        }
    }

    /// `Open gateware` was changed since the list was opened, to another
    /// than the one of this start.
    pub fn restart_needed(&self) -> bool {
        gateware::wanted() != self.gateware && gateware::restart_needed()
    }

    /// `F1`: the next page, drawn by `draw` over this one.
    pub fn turn(&mut self) {
        self.page = (self.page + 1) % PAGES.len();
        self.selected = settings(self.page).next();
        self.reset = Reset::Idle;
        self.shown = [None; PAGE_ROWS];
        self.fresh = true;
    }

    /// `Enter` on the row `Reset settings`: true if it is the second
    /// one, after which the settings are to be reset.
    pub fn confirm_reset(&mut self) -> bool {
        let confirmed = self.reset == Reset::Asked;
        self.reset = if confirmed { Reset::Done } else { Reset::Asked };
        confirmed
    }

    /// Any key but `Enter`, `ui` calls it for each: a reset that was
    /// asked for is not done.
    pub fn cancel_reset(&mut self) {
        if self.reset == Reset::Asked {
            self.reset = Reset::Idle;
        }
    }

    /// The row the arrow keys act on; none on the page `Info`.
    pub fn selected(&self) -> Option<usize> {
        self.selected
    }

    /// Chooses the setting above or below, round again at the ends.
    pub fn step(&mut self, down: bool) {
        self.reset = Reset::Idle;
        let page = self.page;
        let count = settings(page).count();
        let Some(at) = settings(page).position(|row| Some(row) == self.selected) else {
            return;
        };
        let next = if down { at + 1 } else { at + count - 1 } % count;
        self.selected = settings(page).nth(next);
    }

    /// The labels of `F1` to `F4` while the list is open.
    pub fn cells(&self) -> [Option<Cell>; 4] {
        let page = Cell {
            name: PAGES[self.page].number,
            value: Label::of(format_args!("{}", PAGES[self.page].name)),
            colour: TEXT,
        };
        [Some(page), None, None, None]
    }

    /// Makes the page show `values`, from the top down. A page that is
    /// new is drawn whole over the one before; after that only the rows
    /// that changed are drawn.
    pub fn draw(&mut self, lcd: &mut Lcd, values: &[Label; ROWS]) {
        let reset = Label::of(format_args!(
            "{}",
            match self.reset {
                Reset::Idle => "Press Enter",
                Reset::Asked => "Press Enter again",
                Reset::Done => "Done",
            }
        ));
        let fresh = core::mem::take(&mut self.fresh);
        let page = &PAGES[self.page];
        let mut y = AREA_TOP;
        let mut at = 0;
        for line in page.lines {
            let row = match line {
                Heading(text) => {
                    if fresh {
                        draw_heading(lcd, y, HEADING_HEIGHT, text);
                    }
                    y += HEADING_HEIGHT;
                    continue;
                }
                Row(row) => *row,
            };
            let value = if row == RESET { &reset } else { &values[row] };
            self.draw_row(lcd, y, ROW_HEIGHT, at, row, value);
            at += 1;
            y += ROW_HEIGHT;
        }
        if fresh {
            fill(
                lcd,
                0,
                y,
                lcd::WIDTH as i32,
                AREA_TOP + AREA_HEIGHT - y,
                BACKGROUND,
            );
        }
    }

    /// The row `row`, of `pitch` at `y`, if it is other than on the
    /// screen: its value, and its name and bar if it was chosen or not
    /// chosen before. The name and the value are drawn whole with their
    /// background and only the bar around them is filled: a row filled
    /// first and written after shows empty for a moment.
    fn draw_row(
        &mut self,
        lcd: &mut Lcd,
        y: i32,
        pitch: i32,
        at: usize,
        row: usize,
        value: &Label,
    ) {
        let chosen = self.selected() == Some(row);
        let old = self.shown[at].replace((*value, chosen));
        if old == Some((*value, chosen)) {
            return;
        }
        let (name_colour, background) = if chosen {
            (TEXT, CELL)
        } else {
            (TEXT_DIM, BACKGROUND)
        };
        // The bar is a pixel less high than the row.
        let height = pitch - 1;
        // The text in the middle of the bar.
        let top = y + (height - CHAR_HEIGHT) / 2;
        if old.map(|(_, chosen)| chosen) != Some(chosen) {
            let full = lcd::WIDTH as i32;
            let width = full - 2 * BAR_LEFT;
            let right = VALUE_LEFT + VALUE_WIDTH;
            let below = top + CHAR_HEIGHT;
            fill(lcd, 0, y, BAR_LEFT, pitch, BACKGROUND);
            fill(lcd, BAR_LEFT, y, width, top - y, background);
            fill(lcd, BAR_LEFT, top, LEFT - BAR_LEFT, CHAR_HEIGHT, background);
            let name = Label::of(format_args!("{}", NAMES[row]));
            let colours = (name_colour, background);
            draw_label_in(lcd, (LEFT, top), VALUE_LEFT - LEFT, &name, false, colours);
            fill(
                lcd,
                right,
                top,
                BAR_LEFT + width - right,
                CHAR_HEIGHT,
                background,
            );
            fill(lcd, BAR_LEFT, below, width, y + height - below, background);
            fill(lcd, BAR_LEFT, y + height, width, 1, BACKGROUND);
            fill(lcd, full - BAR_LEFT, y, BAR_LEFT, pitch, BACKGROUND);
        }
        let colours = (TEXT, background);
        draw_label_in(lcd, (VALUE_LEFT, top), VALUE_WIDTH, value, false, colours);
    }
}
