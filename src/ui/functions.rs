//! The window in which a function of the multimeter is chosen: all of
//! them at once, in rows by the input they are measured at, over the
//! reading. The arrow keys move a frame over them, and nothing is set
//! until the choice is applied, since every function that is set
//! switches the input path and takes from 150 ms to 750 ms.

use super::meter::fill;
use super::text::{CHAR_HEIGHT, Label, draw_label};
use super::theme::{AREA_HEIGHT, AREA_TOP, BACKGROUND, CELL, GOOD, TEXT, TEXT_DIM};
use crate::dmm::Function;
use crate::lcd::{self, Lcd};

/// The functions in their rows: the first two at the V/Ohm input, then
/// those at the mA input and those at the A input.
const GRID: [&[Function]; 4] = [
    &[
        Function::DcV,
        Function::AcV,
        Function::DcMv,
        Function::Resistance,
    ],
    &[Function::Continuity, Function::Diode, Function::Capacitance],
    &[Function::DcMa, Function::AcMa],
    &[Function::DcA, Function::AcA],
];
/// The most functions in a row.
const COLUMNS: usize = 4;

const LEFT: i32 = 10;
const TITLE_TOP: i32 = AREA_TOP + 2;
/// The names of the inputs, above their rows.
const INPUTS: [(&str, i32); 3] = [
    ("V/Ohm input", AREA_TOP + 18),
    ("mA input", AREA_TOP + 84),
    ("A input", AREA_TOP + 126),
];
/// The top of each row.
const ROW_TOPS: [i32; 4] = [AREA_TOP + 32, AREA_TOP + 56, AREA_TOP + 98, AREA_TOP + 140];
const CELL_PITCH: i32 = 76;
const CELL_WIDTH: i32 = 72;
const CELL_HEIGHT: i32 = 22;
/// The characters of a name in its cell: `Capacitance` is the longest.
const NAME_CHARS: usize = 11;
const NAME_INSET: i32 = 4;
const HINT_TOP: i32 = AREA_TOP + AREA_HEIGHT - 14;

/// How a cell is drawn: whether the frame is on it, and whether it is
/// the function that is set.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Look {
    selected: bool,
    current: bool,
}

pub struct Chooser {
    row: usize,
    /// The column the frame was moved to with `Left` and `Right`; in a
    /// shorter row it is at the last one, and back in its column when
    /// the row is long enough again.
    column: usize,
    /// What is on the screen of each cell; `None` before it is drawn.
    shown: [[Option<Look>; COLUMNS]; 4],
}

impl Chooser {
    /// With the frame on `function`.
    pub fn at(function: Function) -> Self {
        let (row, column) = GRID
            .iter()
            .enumerate()
            .find_map(|(row, functions)| {
                let column = functions.iter().position(|&f| f == function)?;
                Some((row, column))
            })
            .unwrap_or((0, 0));
        Self {
            row,
            column,
            shown: [[None; COLUMNS]; 4],
        }
    }

    fn column(&self) -> usize {
        self.column.min(GRID[self.row].len() - 1)
    }

    /// The function the frame is on.
    pub fn selected(&self) -> Function {
        GRID[self.row][self.column()]
    }

    /// Moves the frame by an arrow key; it stops at the edges.
    pub fn step(&mut self, key: &str) {
        match key {
            "Left" => self.column = self.column().saturating_sub(1),
            "Right" => self.column = (self.column() + 1).min(GRID[self.row].len() - 1),
            "Up" => self.row = self.row.saturating_sub(1),
            "Down" => self.row = (self.row + 1).min(GRID.len() - 1),
            _ => {}
        }
    }

    /// Has the next `draw` draw everything: something was drawn over
    /// it.
    pub fn invalidate(&mut self) {
        self.shown = [[None; COLUMNS]; 4];
    }

    /// Draws what changed, with `current` as the function that is set;
    /// true if anything was drawn.
    pub fn draw(&mut self, lcd: &mut Lcd, current: Function) -> bool {
        let first = self.shown[0][0].is_none();
        if first {
            let area = (0, AREA_TOP, i32::from(lcd::WIDTH), AREA_HEIGHT);
            fill(lcd, area, BACKGROUND);
            let text = |lcd: &mut Lcd, (x, y), text: &str| {
                let label = Label::of(format_args!("{}", text));
                draw_label(
                    lcd,
                    (x, y),
                    label.len(),
                    &label,
                    false,
                    TEXT_DIM,
                    BACKGROUND,
                );
            };
            text(lcd, (LEFT, TITLE_TOP), "Choose a function");
            for (name, top) in INPUTS {
                text(lcd, (LEFT, top), name);
            }
            text(lcd, (LEFT, HINT_TOP), "Arrows: select");
            text(lcd, (LEFT + 102, HINT_TOP), "Enter: apply");
            text(lcd, (LEFT + 192, HINT_TOP), "F4: cancel");
        }
        let mut drew = first;
        let chosen = (self.row, self.column());
        for (row, functions) in GRID.iter().enumerate() {
            for (column, &function) in functions.iter().enumerate() {
                let look = Look {
                    selected: (row, column) == chosen,
                    current: function == current,
                };
                if self.shown[row][column].replace(look) == Some(look) {
                    continue;
                }
                drew = true;
                let (x, y) = (LEFT + column as i32 * CELL_PITCH, ROW_TOPS[row]);
                let background = if look.selected { CELL } else { BACKGROUND };
                if look.selected {
                    fill(lcd, (x, y, CELL_WIDTH, CELL_HEIGHT), TEXT);
                    fill(lcd, (x + 1, y + 1, CELL_WIDTH - 2, CELL_HEIGHT - 2), CELL);
                } else {
                    fill(lcd, (x, y, CELL_WIDTH, CELL_HEIGHT), BACKGROUND);
                }
                let colour = if look.current { GOOD } else { TEXT };
                let name = Label::of(format_args!("{}", function.name()));
                let top = y + (CELL_HEIGHT - CHAR_HEIGHT) / 2;
                draw_label(
                    lcd,
                    (x + NAME_INSET, top),
                    NAME_CHARS.min(name.len()),
                    &name,
                    false,
                    colour,
                    background,
                );
            }
        }
        drew
    }
}
