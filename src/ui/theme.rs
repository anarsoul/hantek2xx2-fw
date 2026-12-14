//! The colours and the places of what is on the screen, in the
//! coordinates of embedded-graphics: y from the top.

use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;

pub const BACKGROUND: Rgb565 = Rgb565::new(10, 20, 10);
pub const LEFT: i32 = 6;
pub const LINE_HEIGHT: i32 = 18;
/// Characters of the font that fit in a line.
pub const COLUMNS: usize = 34;

/// Where the trace is drawn: 12 divisions of 25 pixels across, and the
/// 256 values of a sample on what is left below the text.
pub const TRACE_LEFT: i32 = 10;
pub const TRACE_TOP: i32 = 134;
pub const TRACE_HEIGHT: i32 = 104;
pub const TRACE_BACKGROUND: Rgb565 = Rgb565::BLACK;

/// The colours of the two channels.
pub const CHANNEL_COLOURS: [Rgb565; 2] = [Rgb565::YELLOW, Rgb565::new(16, 45, 29)];
