//! The picture of the scope: the grid, the traces and the marks around
//! them, drawn strip by strip.

use embassy_futures::yield_now;
use embassy_time::{Duration, Instant};
use embedded_graphics::pixelcolor::Rgb565;

use super::strip::{self, Strip};
use super::text::{CHAR_HEIGHT, CHAR_WIDTH, Label, draw_label};
use super::theme::{
    AREA_HEIGHT, AREA_TOP, BACKGROUND, BAR, CHANNEL_COLOURS, DIVISION, DOTS, GRID_DOTS, GRID_LEFT,
    GRID_LINES, GRID_WIDTH, TRIGGER, ZERO_Y,
};
use crate::fpga;
use crate::lcd::Lcd;

const AREA_BOTTOM: i32 = AREA_TOP + AREA_HEIGHT;
const GRID_RIGHT: i32 = GRID_LEFT + GRID_WIDTH;

/// How far a mark reaches from its middle, along the edge it is on.
const MARK: i32 = 4;

/// The row of the screen for a sample; the first or the last of the grid
/// for one that is off it.
fn sample_y(sample: i32) -> i32 {
    (ZERO_Y - (sample - fpga::MIDDLE)).clamp(AREA_TOP, AREA_BOTTOM - 1)
}

/// What is drawn besides the grid and the traces. All strips are drawn
/// anew when it changes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Marks {
    /// Where 0 V of each channel is, in counts above the middle; none
    /// for one that is off. It is marked left of the grid.
    zero: [Option<i8>; 2],
    /// The channel that is drawn over the other: the one the keys act on.
    front: usize,
    /// The level of the trigger, in counts from the middle, and where it
    /// is in time, in columns from the middle. None in the roll, which
    /// has no trigger.
    trigger: Option<(i8, i16)>,
}

impl Marks {
    fn of(settings: &fpga::Settings, front: usize) -> Self {
        Self {
            zero: settings.channels.map(|c| c.on.then_some(c.position)),
            front,
            trigger: (!settings.roll).then_some((settings.trigger.level, settings.position)),
        }
    }

    fn draw(&self, strip: &mut Strip) {
        // 0 V of each channel: a flag left of the grid that points at it.
        for ch in [1 - self.front, self.front] {
            if let Some(position) = self.zero[ch] {
                let y = sample_y(fpga::MIDDLE + i32::from(position));
                for x in 1..GRID_LEFT - 1 {
                    let half = (GRID_LEFT - 2 - x).min(MARK);
                    strip.line(x, y - half, y + half + 1, CHANNEL_COLOURS[ch]);
                }
            }
        }
        let Some((level, position)) = self.trigger else {
            return;
        };
        // The level: a flag right of the grid.
        let y = sample_y(fpga::MIDDLE + i32::from(level));
        for x in GRID_RIGHT + 1..GRID_RIGHT + 9 {
            let half = (x - GRID_RIGHT - 1).min(MARK);
            strip.line(x, y - half, y + half + 1, TRIGGER);
        }
        // The place in time: a triangle that hangs from the top of the
        // grid, at its edge if the trigger is off the screen.
        let x = (GRID_LEFT + GRID_WIDTH / 2 + i32::from(position))
            .clamp(GRID_LEFT + MARK + 1, GRID_RIGHT - MARK - 2);
        for dx in -MARK..=MARK {
            strip.line(
                x + dx,
                AREA_TOP + 1,
                AREA_TOP + 2 + MARK - dx.abs(),
                TRIGGER,
            );
        }
    }
}

/// The grid in the columns of the strip: a frame, lines through the
/// middle, and dots along the other divisions.
fn grid(strip: &mut Strip) {
    for x in strip.columns() {
        let column = x - GRID_LEFT;
        if !(0..GRID_WIDTH).contains(&column) {
            continue;
        }
        if column == 0 || column == GRID_WIDTH - 1 || column == GRID_WIDTH / 2 {
            strip.line(x, AREA_TOP, AREA_BOTTOM, GRID_LINES);
            continue;
        }
        if column % DIVISION == 0 {
            for y in (AREA_TOP..AREA_BOTTOM).step_by(DOTS as usize) {
                strip.pixel(x, y, GRID_DOTS);
            }
        } else if column % DOTS == 0 {
            for y in (AREA_TOP..AREA_BOTTOM).step_by(DIVISION as usize) {
                strip.pixel(x, y, GRID_DOTS);
            }
        }
        for y in [AREA_TOP, ZERO_Y, AREA_BOTTOM - 1] {
            strip.pixel(x, y, GRID_LINES);
        }
    }
}

/// A trace in the columns of the strip. A column is the line from its
/// least sample to its greatest, and `fpga` makes them so that the lines
/// of two columns meet.
fn trace(strip: &mut Strip, columns: &[(u8, u8); fpga::COLUMNS], colour: Rgb565) {
    for x in strip.columns() {
        let Some(&(min, max)) = usize::try_from(x - GRID_LEFT)
            .ok()
            .and_then(|column| columns.get(column))
        else {
            continue;
        };
        if min <= max {
            strip.line(
                x,
                sample_y(i32::from(max)),
                sample_y(i32::from(min)) + 1,
                colour,
            );
        }
    }
}

/// The measurements: two lines in a box at the bottom left of the grid,
/// in the colour of the channel they are of.
pub const MEASURE_LINES: usize = 2;
const MEASURE_CHARS: usize = 16;
const MEASURE_LEFT: i32 = GRID_LEFT + 4;
const MEASURE_WIDTH: i32 = MEASURE_CHARS as i32 * CHAR_WIDTH + 4;
const MEASURE_HEIGHT: i32 = MEASURE_LINES as i32 * CHAR_HEIGHT + 2;
const MEASURE_TOP: i32 = AREA_BOTTOM - 4 - MEASURE_HEIGHT;

pub type Measurements = Option<([Label; MEASURE_LINES], usize)>;

fn measurements(strip: &mut Strip, (lines, channel): &([Label; MEASURE_LINES], usize)) {
    if !strip.has(MEASURE_LEFT, MEASURE_LEFT + MEASURE_WIDTH) {
        return;
    }
    for x in MEASURE_LEFT..MEASURE_LEFT + MEASURE_WIDTH {
        strip.line(x, MEASURE_TOP, MEASURE_TOP + MEASURE_HEIGHT, BAR);
    }
    for (n, line) in lines.iter().enumerate() {
        let place = (MEASURE_LEFT + 2, MEASURE_TOP + 1 + n as i32 * CHAR_HEIGHT);
        let colour = CHANNEL_COLOURS[*channel];
        draw_label(strip, place, MEASURE_CHARS, line, false, colour, BAR);
    }
}

/// How a redraw went.
#[derive(Clone, Copy)]
pub struct Redraw {
    /// Strips that were drawn, of `strip::COUNT`.
    pub strips: u32,
    /// The time it took to compose and to send them, without the time
    /// other tasks ran in between.
    pub busy: Duration,
}

pub struct Scope {
    /// Two: one is composed while the DMA sends the other.
    strips: [Strip; 2],
    /// The one to compose next.
    next: usize,
    /// What is on the screen.
    shown: fpga::Trace,
    marks: Option<Marks>,
    measured: Measurements,
}

impl Scope {
    pub const fn new() -> Self {
        Self {
            strips: [Strip::new(), Strip::new()],
            next: 0,
            shown: [[fpga::NO_COLUMN; fpga::COLUMNS]; 2],
            marks: None,
            measured: None,
        }
    }

    /// Has the next `draw` draw every strip: something else was drawn
    /// over them.
    /// The measurements that are shown.
    pub fn measured(&self) -> Measurements {
        self.measured
    }

    pub fn invalidate(&mut self) {
        self.marks = None;
    }

    /// Draws `fpga::TRACE` and the marks for `settings`. Only the strips
    /// in which something differs from what is on the screen are drawn.
    /// The other tasks of the executor run after every strip: a whole
    /// redraw takes longer than the key scan can wait.
    pub async fn draw(
        &mut self,
        lcd: &mut Lcd,
        settings: &fpga::Settings,
        front: usize,
        measured: Measurements,
    ) -> Redraw {
        // The strips of the measurements again if they are others.
        let box_changed = measured != self.measured;
        self.measured = measured;
        // A copy: the trace may be another one after a strip.
        let new = fpga::TRACE.lock(|t| *t.borrow());
        let marks = Marks::of(settings, front);
        let all = self.marks != Some(marks);
        self.marks = Some(marks);
        let mut redraw = Redraw {
            strips: 0,
            busy: Duration::from_ticks(0),
        };
        for n in 0..strip::COUNT {
            let x = n * strip::WIDTH;
            // The columns of the traces that are in this strip.
            let column = |x: i32| (x - GRID_LEFT).clamp(0, GRID_WIDTH) as usize;
            let columns = column(x)..column(x + strip::WIDTH);
            let same = (0..2).all(|ch| new[ch][columns.clone()] == self.shown[ch][columns.clone()]);
            let of_box =
                box_changed && x < MEASURE_LEFT + MEASURE_WIDTH && x + strip::WIDTH > MEASURE_LEFT;
            if same && !all && !of_box {
                continue;
            }
            let start = Instant::now();
            for ch in 0..2 {
                self.shown[ch][columns.clone()].copy_from_slice(&new[ch][columns.clone()]);
            }
            // Not the one that was sent last: the DMA may still be at it.
            let strip = &mut self.strips[self.next];
            self.next = 1 - self.next;
            strip.start(x, BACKGROUND);
            grid(strip);
            for ch in [1 - marks.front, marks.front] {
                trace(strip, &new[ch], CHANNEL_COLOURS[ch]);
            }
            marks.draw(strip);
            if let Some(measured) = &self.measured {
                measurements(strip, measured);
            }
            strip.send(lcd);
            redraw.strips += 1;
            redraw.busy += start.elapsed();
            yield_now().await;
        }
        redraw
    }
}
