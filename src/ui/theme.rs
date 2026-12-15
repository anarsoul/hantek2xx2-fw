//! The colours and the places of what is on the screen, in the
//! coordinates of embedded-graphics: y from the top. See `design/ui.md`.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

use crate::fpga;

/// A colour from its usual three bytes.
pub const fn rgb(r: u8, g: u8, b: u8) -> Rgb565 {
    Rgb565::new(r >> 3, g >> 2, b >> 3)
}

/// Behind the traces.
pub const BACKGROUND: Rgb565 = Rgb565::BLACK;
/// Behind the text above and below the traces.
pub const BAR: Rgb565 = rgb(0x1c, 0x1c, 0x1c);
pub const TEXT: Rgb565 = rgb(0xd1, 0xd1, 0xd1);
/// The names of the function keys' labels, above their values.
pub const TEXT_DIM: Rgb565 = rgb(0x9a, 0x9a, 0x9a);
/// Behind the label of a function key.
pub const CELL: Rgb565 = rgb(0x2c, 0x2c, 0x2c);
/// Running and triggered.
pub const GOOD: Rgb565 = rgb(0x40, 0xd0, 0x40);
pub const ERROR: Rgb565 = Rgb565::RED;
/// The two channels: yellow, as in the stock firmware, and blue.
pub const CHANNEL_COLOURS: [Rgb565; 2] = [rgb(0xff, 0xff, 0x00), rgb(0x40, 0x90, 0xff)];
/// What the persistence keeps of a channel: its colour at less than
/// half the brightness.
pub const PERSISTENCE_COLOURS: [Rgb565; 2] = [rgb(0x70, 0x70, 0x00), rgb(0x1c, 0x40, 0x70)];
/// The marks of the trigger.
pub const TRIGGER: Rgb565 = rgb(0xef, 0x9f, 0x27);
/// The cursors: the ones the arrow keys move, and the others.
pub const CURSOR: Rgb565 = rgb(0xff, 0xff, 0xff);
pub const CURSOR_DIM: Rgb565 = rgb(0x8c, 0x8c, 0x8c);
/// The dots of the divisions.
pub const GRID_DOTS: Rgb565 = rgb(0x3a, 0x3a, 0x3a);
/// The frame and the two lines through the middle.
pub const GRID_LINES: Rgb565 = rgb(0x5e, 0x5e, 0x5e);

/// The status bar above the traces, and the labels of the function keys
/// below them.
pub const STATUS_TOP: i32 = 0;
pub const STATUS_HEIGHT: i32 = 16;
pub const LABELS_TOP: i32 = 216;
pub const LABELS_HEIGHT: i32 = 24;
/// The label of a function key: four across the screen, above the keys.
pub const CELL_WIDTH: i32 = 80;

/// The area that is drawn in strips: the whole width of the screen, with
/// the grid in it and the marks left and right of the grid.
pub const AREA_TOP: i32 = 16;
pub const AREA_HEIGHT: i32 = 200;
/// The grid: 12 by 8 divisions of 25 pixels. A count of a sample is a
/// pixel.
pub const GRID_LEFT: i32 = 10;
pub const GRID_WIDTH: i32 = fpga::COLUMNS as i32;
pub const DIVISION: i32 = 25;
/// Dots of a division line are this far apart.
pub const DOTS: i32 = 5;
/// The row of a sample at the middle, `fpga::MIDDLE`, which is 0 V.
pub const ZERO_Y: i32 = AREA_TOP + AREA_HEIGHT / 2;
