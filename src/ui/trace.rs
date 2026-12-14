//! The traces and the marks of the trigger around them.

use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

use super::theme::{
    BACKGROUND, CHANNEL_COLOURS, TRACE_BACKGROUND, TRACE_HEIGHT, TRACE_LEFT, TRACE_TOP,
};
use crate::fpga;
use crate::lcd::Lcd;

/// The row of the screen for a sample. 255 is at the top.
fn trace_y(sample: u8) -> i32 {
    TRACE_TOP + (255 - i32::from(sample)) * (TRACE_HEIGHT - 1) / 255
}

/// Draws the traces over those on the screen, `shown`. Only the columns
/// that differ are drawn, and each from top to bottom once, so that
/// nothing is seen black in between. Channel 2 is drawn over channel 1.
pub fn draw_trace(lcd: &mut Lcd, shown: &mut fpga::Trace) {
    let trace = fpga::TRACE.lock(|t| *t.borrow());
    let bottom_edge = TRACE_TOP + TRACE_HEIGHT;
    for x in 0..fpga::COLUMNS {
        let new = [trace[0][x], trace[1][x]];
        if new == [shown[0][x], shown[1][x]] {
            continue;
        }
        shown[0][x] = new[0];
        shown[1][x] = new[1];
        // The rows each channel takes; none if the first is not above
        // the second, as for a channel that is off.
        let rows = new.map(|(min, max)| (trace_y(max), trace_y(min) + 1));
        let mut cuts = [
            TRACE_TOP,
            rows[0].0,
            rows[0].1,
            rows[1].0,
            rows[1].1,
            bottom_edge,
        ];
        cuts.sort_unstable();
        let x = TRACE_LEFT + x as i32;
        for pair in cuts.windows(2) {
            let (from, to) = (pair[0].max(TRACE_TOP), pair[1].min(bottom_edge));
            if to <= from {
                continue;
            }
            let within = |ch: usize| from >= rows[ch].0 && from < rows[ch].1;
            let colour = if within(1) {
                CHANNEL_COLOURS[1]
            } else if within(0) {
                CHANNEL_COLOURS[0]
            } else {
                TRACE_BACKGROUND
            };
            // The LCD cannot fail.
            let _ = lcd.fill_solid(
                &Rectangle::new(Point::new(x, from), Size::new(1, (to - from) as u32)),
                colour,
            );
        }
    }
}

/// The mark of the trigger level, left of the trace, in the colour of
/// the channel the trigger is on.
pub fn draw_level(lcd: &mut Lcd, settings: &fpga::Settings) {
    let width = (TRACE_LEFT - 1) as u32;
    let _ = lcd.fill_solid(
        &Rectangle::new(
            Point::new(0, TRACE_TOP),
            Size::new(width, TRACE_HEIGHT as u32),
        ),
        BACKGROUND,
    );
    let y = trace_y((128 + i32::from(settings.trigger.level)).clamp(0, 255) as u8);
    let top = (y - 1).clamp(TRACE_TOP, TRACE_TOP + TRACE_HEIGHT - 3);
    let _ = lcd.fill_solid(
        &Rectangle::new(Point::new(2, top), Size::new(width - 2, 3)),
        CHANNEL_COLOURS[settings.trigger_channel()],
    );
}

/// The mark of where the trigger is in time, above the trace, at the
/// edge if it is off the screen.
pub fn draw_position(lcd: &mut Lcd, settings: &fpga::Settings) {
    let _ = lcd.fill_solid(
        &Rectangle::new(
            Point::new(TRACE_LEFT, TRACE_TOP - 4),
            Size::new(fpga::COLUMNS as u32, 3),
        ),
        BACKGROUND,
    );
    let column = (fpga::COLUMNS as i32 / 2 + i32::from(settings.position))
        .clamp(2, fpga::COLUMNS as i32 - 3);
    let _ = lcd.fill_solid(
        &Rectangle::new(
            Point::new(TRACE_LEFT + column - 2, TRACE_TOP - 4),
            Size::new(5, 3),
        ),
        CHANNEL_COLOURS[settings.trigger_channel()],
    );
}
