//! The picture of the scope: the grid, the traces and the marks around
//! them, drawn strip by strip.

use core::cell::UnsafeCell;
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_futures::yield_now;
use embassy_time::{Duration, Instant};
use embedded_graphics::pixelcolor::Rgb565;

use super::strip::{self, Strip};
use super::text::draw_strokes_within;
use super::text::{CHAR_HEIGHT, CHAR_WIDTH, Label, text_width};
use super::theme::{
    AREA_HEIGHT, AREA_TOP, BACKGROUND, BAR, CHANNEL_COLOURS, CURSOR, CURSOR_DIM, DIVISION, DOTS,
    GRID_DOTS, GRID_LEFT, GRID_LINES, GRID_WIDTH, PERSISTENCE_COLOURS, TEXT, TEXT_DIM, TRIGGER,
    ZERO_Y,
};
use crate::fft::LogGrid;
use crate::fpga;
use crate::lcd::Lcd;
use crate::time;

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
    /// for one that is off, and in the spectrum. It is marked left of
    /// the grid.
    zero: [Option<i8>; 2],
    /// The channel that is drawn over the other: the one the keys act on.
    front: usize,
    /// The level of the trigger, in counts from the middle, and where it
    /// is in time, in columns from the middle. None in the roll, which
    /// has no trigger, and in the spectrum, which has no time.
    trigger: Option<(i8, i16)>,
    /// The X-Y mode: 0 V of channel 1 is marked above the grid, and
    /// the trigger not at all.
    xy: bool,
    /// The logarithmic frequency scale of the spectrum, which has a grid
    /// of its own.
    log: Option<LogGrid>,
}

impl Marks {
    fn of(settings: &fpga::Settings, front: usize) -> Self {
        Self {
            zero: settings
                .channels
                .map(|c| (c.on && !settings.fft()).then_some(c.position)),
            front,
            trigger: (!settings.roll() && !settings.xy() && !settings.fft())
                .then_some((settings.trigger.level, settings.position)),
            xy: settings.xy(),
            log: settings
                .fft()
                .then(|| fpga::spectrum_axis(settings).grid())
                .flatten(),
        }
    }

    fn draw(&self, strip: &mut Strip) {
        // 0 V of each channel: a flag left of the grid that points at it.
        for ch in [1 - self.front, self.front] {
            if let (Some(position), true, 0) = (self.zero[ch], self.xy, ch) {
                // Along x: a triangle that hangs from the top.
                let x = figure_x(fpga::MIDDLE + i32::from(position));
                for dx in -MARK..=MARK {
                    strip.line(
                        x + dx,
                        AREA_TOP + 1,
                        AREA_TOP + 2 + MARK - dx.abs(),
                        CHANNEL_COLOURS[ch],
                    );
                }
            } else if let Some(position) = self.zero[ch] {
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
fn grid(strip: &mut Strip, log: Option<LogGrid>, readout: Option<(i32, i32, i32, i32)>) {
    // On the logarithmic frequency scale: the lines of the decades, a
    // dot every 5 pixels, and those of 2 to 9 times them, every 10, in
    // place of those of the divisions.
    for x in strip.columns() {
        let column = x - GRID_LEFT;
        if !(0..GRID_WIDTH).contains(&column) {
            continue;
        }
        let middle = column == GRID_WIDTH / 2 && log.is_none();
        if column == 0 || column == GRID_WIDTH - 1 || middle {
            strip.line(x, AREA_TOP, AREA_BOTTOM, GRID_LINES);
            continue;
        }
        let vertical = match log {
            None => (column % DIVISION == 0).then_some(DOTS),
            Some(log) => {
                if log.decade(column as usize) {
                    Some(DOTS)
                } else if log.mark(column as usize) {
                    Some(2 * DOTS)
                } else {
                    None
                }
            }
        };
        if let Some(step) = vertical {
            for y in (AREA_TOP..AREA_BOTTOM).step_by(step as usize) {
                strip.pixel(x, y, GRID_DOTS);
            }
        }
        // The dots of the horizontal lines.
        if column % DOTS == 0 {
            for y in (AREA_TOP..AREA_BOTTOM).step_by(DIVISION as usize) {
                strip.pixel(x, y, GRID_DOTS);
            }
        }
        for y in [AREA_TOP, ZERO_Y, AREA_BOTTOM - 1] {
            strip.pixel(x, y, GRID_LINES);
        }
    }
    // The frequency of each decade, right of its line at the top of the
    // grid: the floor of the noise is at the bottom. Not one that does
    // not fit in the grid, or that the box of the cursors would cover a
    // part of.
    if let Some(log) = log {
        let mut mhz = log.first;
        for &column in log.decades.iter().filter(|&&c| c != u16::MAX) {
            let label = decade_name(mhz);
            let (x, y) = (GRID_LEFT + i32::from(column) + 2, AREA_TOP + 1);
            let width = text_width(label.as_str());
            let covered = readout.is_some_and(|(left, w, top, h)| {
                x < left + w && x + width > left && y < top + h && y + CHAR_HEIGHT > top
            });
            if !covered && x + width < GRID_LEFT + GRID_WIDTH - 1 {
                text(strip, (x, y), label.as_str(), TEXT_DIM, BACKGROUND);
            }
            mhz *= 10;
        }
    }
}

/// A power of ten in mHz as the frequency of a decade: "100 Hz",
/// "1 kHz".
fn decade_name(mhz: u64) -> Label {
    let mut digits = 0;
    let mut n = mhz;
    while n >= 10 {
        n /= 10;
        digits += 1;
    }
    // From 1 mHz, 10^-3 Hz, on.
    let (prefix, zeros) = (["m", "", "k", "M", "G"][digits / 3], digits % 3);
    Label::of(format_args!("1{} {}Hz", &"00"[..zeros], prefix))
}

/// A trace in the columns of the strip. A column is the line from its
/// least sample to its greatest, and `fpga` makes them so that the lines
/// of two columns meet.
fn trace(strip: &mut Strip, columns: &[(u8, u8)], colour: Rgb565) {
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

/// The column of the screen for a sample of channel 1 in the X-Y mode:
/// a count is a pixel, as it is along y, and the middle of the ADC is
/// the middle of the grid.
fn figure_x(sample: i32) -> i32 {
    GRID_LEFT + GRID_WIDTH / 2 + (sample - fpga::MIDDLE)
}

/// The figure of the X-Y mode in the columns of the strip: the lines
/// between the points, each column of a line from where the line comes
/// into it to where it leaves it, so that they meet.
fn figure(strip: &mut Strip, points: &[(u8, u8)], colour: Rgb565) {
    let place = |&(x, y): &(u8, u8)| (figure_x(i32::from(x)), sample_y(i32::from(y)));
    if let [point] = points {
        let (x, y) = place(point);
        strip.pixel(x, y, colour);
    }
    let columns = strip.columns();
    for pair in points.windows(2) {
        let (a, b) = (place(&pair[0]), place(&pair[1]));
        let ((x0, y0), (x1, y1)) = if a.0 <= b.0 { (a, b) } else { (b, a) };
        if x1 < columns.start || x0 >= columns.end {
            continue;
        }
        if x0 == x1 {
            strip.line(x0, y0.min(y1), y0.max(y1) + 1, colour);
            continue;
        }
        // In halves of a column, so that the borders of one are whole.
        let at = |x2: i32| {
            let x2 = x2.clamp(2 * x0, 2 * x1);
            y0 + (y1 - y0) * (x2 - 2 * x0) / (2 * (x1 - x0))
        };
        for x in x0.max(columns.start)..=x1.min(columns.end - 1) {
            let (from, to) = (at(2 * x - 1), at(2 * x + 1));
            strip.line(x, from.min(to), from.max(to) + 1, colour);
        }
    }
}

/// A text of ASCII at `x`, `y`, the top left, in a box that was filled
/// `under` before: the characters that are in the strip, and of them
/// the strokes. Seen on a device: with every character of the measurements
/// drawn into each of their six strips, pixel by pixel with the
/// background, a redraw of all strips took 28 ms and not 14 ms.
fn text(strip: &mut Strip, place: (i32, i32), text: &str, colour: Rgb565, under: Rgb565) {
    let columns = strip.columns();
    draw_strokes_within(strip, place, text, (colour, under), columns);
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

/// The outline of a box, on its outermost pixels.
fn frame(strip: &mut Strip, (left, width, top, height): (i32, i32, i32, i32), colour: Rgb565) {
    for x in left..left + width {
        if x == left || x == left + width - 1 {
            strip.line(x, top, top + height, colour);
        } else {
            strip.pixel(x, top, colour);
            strip.pixel(x, top + height - 1, colour);
        }
    }
}

/// With an outline while the arrow keys act on the cursors and the
/// function keys on the measurements.
fn measurements(
    strip: &mut Strip,
    (lines, channel): &([Label; MEASURE_LINES], usize),
    outlined: bool,
) {
    if !strip.has(MEASURE_LEFT, MEASURE_LEFT + MEASURE_WIDTH) {
        return;
    }
    for x in MEASURE_LEFT..MEASURE_LEFT + MEASURE_WIDTH {
        strip.line(x, MEASURE_TOP, MEASURE_TOP + MEASURE_HEIGHT, BAR);
    }
    if outlined {
        let place = (MEASURE_LEFT, MEASURE_WIDTH, MEASURE_TOP, MEASURE_HEIGHT);
        frame(strip, place, TEXT_DIM);
    }
    for (n, line) in lines.iter().enumerate() {
        let place = (MEASURE_LEFT + 2, MEASURE_TOP + 1 + n as i32 * CHAR_HEIGHT);
        let line = line.as_str();
        let line = line.get(..MEASURE_CHARS).unwrap_or(line);
        text(strip, place, line, CHANNEL_COLOURS[*channel], BAR);
    }
}

/// What is between the cursors: up to three lines in a box at the top
/// right of the grid, in the colour of the channel the voltages are of;
/// up to seven with the spectrum, which has what the cursors read too.
pub const CURSOR_LINES: usize = 7;
/// The widest line, "1/ΔT 1.234 MHz", is 89 pixels; two more on each
/// side of it.
const CURSOR_WIDTH: i32 = 89 + 4;
const CURSOR_LEFT: i32 = GRID_RIGHT - 4 - CURSOR_WIDTH;
/// Under the mark of the trigger.
const CURSOR_TOP: i32 = AREA_TOP + 8;
/// In a line of that box this is drawn as the Greek capital delta,
/// which the font has not.
pub const DELTA: char = '\x7f';
/// The dashes of cursor A and of cursor B: how many pixels are drawn,
/// and of how many.
const DASHES: [(i32, i32); 2] = [(6, 8), (2, 4)];
/// The box of the letter of a cursor: a character and a column before
/// it. A and B are 8 pixels wide in the small font.
const LETTER_WIDTH: i32 = 9;

/// The cursors and what else the multi-function key brought: see
/// `crate::cursors`, where the places are counted as they are here.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Overlay {
    /// The cursors of the time, A and B, in columns right of the middle
    /// of the grid, if they are on.
    pub x: Option<[i16; 2]>,
    /// The cursors of the voltage, in counts above the middle.
    pub y: Option<[i16; 2]>,
    /// Whether the arrow keys move A and B: those are brighter.
    pub moved: [bool; 2],
    /// The lines of the box; those that are empty are left out.
    pub lines: [Label; CURSOR_LINES],
    /// The channel the voltages are of.
    pub channel: usize,
    /// The keys act on the cursors and the measurements: their boxes
    /// have an outline.
    pub outlined: bool,
}

/// The column of the screen of a cursor of the time.
fn cursor_x(x: i16) -> i32 {
    GRID_LEFT + GRID_WIDTH / 2 + i32::from(x)
}

/// The row of the screen of a cursor of the voltage.
fn cursor_y(y: i16) -> i32 {
    (ZERO_Y - i32::from(y)).clamp(AREA_TOP, AREA_BOTTOM - 1)
}

/// The letter of a cursor at `x`, `y`, the top left, in a box of its
/// own so that it is read over a trace.
fn letter(strip: &mut Strip, (x, y): (i32, i32), n: usize, colour: Rgb565) {
    if !strip.has(x - 1, x + LETTER_WIDTH - 1) {
        return;
    }
    for column in x - 1..x + LETTER_WIDTH - 1 {
        strip.line(column, y, y + CHAR_HEIGHT, BAR);
    }
    text(strip, (x, y), ["A", "B"][n], colour, BAR);
}

impl Overlay {
    pub const NONE: Self = Self {
        x: None,
        y: None,
        moved: [false; 2],
        lines: [Label::new(); CURSOR_LINES],
        channel: 0,
        outlined: false,
    };

    /// The cursors as dashed lines over the grid, each with its letter:
    /// those of the voltage above their left end, those of the time
    /// right of their top, or left of it at the right edge. The ones the
    /// keys move are drawn last.
    fn draw(&self, strip: &mut Strip) {
        // B is over A only if it alone is moved.
        let order = if self.moved == [false, true] {
            [0, 1]
        } else {
            [1, 0]
        };
        for n in order {
            let colour = if self.moved[n] { CURSOR } else { CURSOR_DIM };
            let (on, period) = DASHES[n];
            if let Some(y) = self.y {
                let row = cursor_y(y[n]);
                for x in strip.columns() {
                    let column = x - GRID_LEFT;
                    if (0..GRID_WIDTH).contains(&column) && column % period < on {
                        strip.pixel(x, row, colour);
                    }
                }
                let top = if row - CHAR_HEIGHT >= AREA_TOP {
                    row - CHAR_HEIGHT
                } else {
                    row + 1
                };
                letter(strip, (GRID_LEFT + 3, top), n, colour);
            }
            if let Some(x) = self.x {
                let at = cursor_x(x[n]);
                for top in (AREA_TOP..AREA_BOTTOM).step_by(period as usize) {
                    strip.line(at, top, (top + on).min(AREA_BOTTOM), colour);
                }
                let left = if at + 1 + LETTER_WIDTH < GRID_RIGHT {
                    at + 2
                } else {
                    at - LETTER_WIDTH
                };
                letter(strip, (left, CURSOR_TOP), n, colour);
            }
        }
    }

    /// Whether a cursor of the time, with its letter, is in the columns
    /// from `left` on, `width` of them.
    fn has_x(&self, left: i32, width: i32) -> bool {
        self.x.iter().flatten().any(|&x| {
            let at = cursor_x(x);
            left <= at + LETTER_WIDTH + 1 && left + width > at - LETTER_WIDTH - 1
        })
    }

    /// The left, the width, the top and the height of the box; `None`
    /// if there is nothing to tell. The width is always the same: `grid`
    /// leaves out the frequency of a decade that the box covers a part
    /// of, and only the strips of the box are drawn again with it.
    fn place(&self) -> Option<(i32, i32, i32, i32)> {
        let lines = self.lines.iter().filter(|line| line.len() > 0).count() as i32;
        (lines > 0).then_some((
            CURSOR_LEFT,
            CURSOR_WIDTH,
            CURSOR_TOP,
            lines * CHAR_HEIGHT + 2,
        ))
    }

    /// The box with what is between the cursors.
    fn readout(&self, strip: &mut Strip) {
        let Some(place) = self.place() else {
            return;
        };
        let (left, width, top, height) = place;
        if !strip.has(left, left + width) {
            return;
        }
        for x in left..left + width {
            strip.line(x, top, top + height, BAR);
        }
        if self.outlined {
            frame(strip, place, TEXT_DIM);
        }
        let lines = self.lines.iter().filter(|line| line.len() > 0);
        for (n, line) in lines.enumerate() {
            let (x, y) = (left + 2, top + 1 + n as i32 * CHAR_HEIGHT);
            let colour = CHANNEL_COLOURS[self.channel.min(1)];
            // The small font has Δ for `DELTA`.
            text(strip, (x, y), line.as_str(), colour, BAR);
        }
    }
}

/// A message: one line or two in a box with a frame in the middle of
/// the area, over the traces. The second line is empty if there is
/// one. A line is 48 characters at the most.
pub const MESSAGE_LINES: usize = 2;
pub type Message = [&'static str; MESSAGE_LINES];
/// Between the frame and the text, left and right, and above and
/// below.
const MESSAGE_PAD: (i32, i32) = (8, 6);

/// The bar of the progress under the lines of a message: its height, and
/// the space above it. It is as wide as the text.
const PROGRESS: (i32, i32) = (4, 6);

/// The left, the width, the top and the height of the box of a message.
pub fn message_place(message: &Message) -> (i32, i32, i32, i32) {
    let text = message
        .iter()
        .map(|line| text_width(line))
        .max()
        .unwrap_or(0);
    let lines = message.iter().filter(|line| !line.is_empty()).count() as i32;
    let width = text + 2 * MESSAGE_PAD.0;
    let height = lines * CHAR_HEIGHT + 2 * MESSAGE_PAD.1;
    (
        (crate::lcd::WIDTH as i32 - width) / 2,
        width,
        AREA_TOP + (AREA_HEIGHT - height) / 2,
        height,
    )
}

/// The columns of the bar that are filled after `steps` of
/// `fpga::ZERO_STEPS`, in the box of `message`: from, to.
fn progress_columns(message: &Message, steps: u8) -> (i32, i32) {
    let (left, width, ..) = message_place(message);
    let from = left + MESSAGE_PAD.0;
    let full = width - 2 * MESSAGE_PAD.0;
    let steps = i32::from(steps.min(fpga::ZERO_STEPS));
    (from, from + full * steps / i32::from(fpga::ZERO_STEPS))
}

fn message_box(strip: &mut Strip, message: &Message, progress: Option<u8>) {
    let (left, width, top, mut height) = message_place(message);
    // The lines stay where they are without the bar.
    if progress.is_some() {
        height += PROGRESS.0 + PROGRESS.1;
    }
    if !strip.has(left, left + width) {
        return;
    }
    let (right, bottom) = (left + width, top + height);
    for x in left..right {
        let frame = x == left || x == right - 1;
        strip.line(x, top, bottom, if frame { TEXT_DIM } else { BAR });
        strip.pixel(x, top, TEXT_DIM);
        strip.pixel(x, bottom - 1, TEXT_DIM);
    }
    for (n, line) in message.iter().enumerate() {
        let x = left + (width - text_width(line)) / 2;
        let y = top + MESSAGE_PAD.1 + n as i32 * CHAR_HEIGHT;
        text(strip, (x, y), line, TEXT, BAR);
    }
    if let Some(steps) = progress {
        let (from, to) = progress_columns(message, steps);
        let bottom = bottom - MESSAGE_PAD.1;
        for x in from..right - MESSAGE_PAD.0 {
            let colour = if x < to { TEXT } else { GRID_LINES };
            strip.line(x, bottom - PROGRESS.0, bottom, colour);
        }
    }
}

/// The persistence: how long the traces that were shown stay on the
/// screen, dimmer, under the one that is shown now. `Some(None)` is for
/// good.
pub const PERSISTENCE: [(&str, Option<Option<Duration>>); 4] = [
    ("Off", None),
    ("1 s", Some(Some(Duration::from_secs(1)))),
    ("5 s", Some(Some(Duration::from_secs(5)))),
    ("Infinite", Some(None)),
];

/// A bit for every row of a column of the grid, bit 0 of the first
/// byte for the top row.
const ROW_BYTES: usize = AREA_HEIGHT as usize / 8;

type Rows = [[u8; ROW_BYTES]; fpga::COLUMNS];

/// The rows of `Afterglow`, here and not in it: the value of `Scope::new`
/// is moved into the future of `ui::run`, and at `opt-level = "z"` the
/// compiler made it on the stack first, 7.5 KB more of the stack than
/// there is. All zero, so in `.bss`; given out once.
struct AfterglowRows {
    taken: AtomicBool,
    rows: UnsafeCell<Rows>,
}

// The rows are given out only once, by `take_afterglow_rows`.
unsafe impl Sync for AfterglowRows {}

static AFTERGLOW_ROWS: AfterglowRows = AfterglowRows {
    taken: AtomicBool::new(false),
    rows: UnsafeCell::new([[0; ROW_BYTES]; fpga::COLUMNS]),
};

/// `AFTERGLOW_ROWS`; panics the second time: there is one `Scope`.
fn take_afterglow_rows() -> &'static mut Rows {
    let rows = &AFTERGLOW_ROWS;
    assert!(
        !rows.taken.swap(true, Ordering::Relaxed),
        "the afterglow rows were taken"
    );
    // SAFETY: only once, by the check above, so the reference is the
    // only one.
    unsafe { &mut *rows.rows.get() }
}

/// The points where a trace was, of the channel the keys act on: one
/// channel only, 7500 bytes, since the RAM has 17 KB left for this and
/// for the stack. A bit and not a count: every point that was hit is as
/// bright as the others, and all of them go at once when their time is
/// over.
struct Afterglow {
    /// Which of `PERSISTENCE`.
    mode: u8,
    rows: &'static mut Rows,
    /// When the first trace got in, if one did.
    since: Option<Instant>,
    /// What the traces in it were taken with.
    of: Option<(fpga::Settings, usize)>,
}

impl Afterglow {
    /// Once only: it takes `AFTERGLOW_ROWS`.
    fn new() -> Self {
        Self {
            mode: 0,
            rows: take_afterglow_rows(),
            since: None,
            of: None,
        }
    }

    fn clear(&mut self) {
        if self.since.take().is_some() {
            self.rows.as_flattened_mut().fill(0);
        }
    }

    /// Whether it is on with these settings. Not in the X-Y mode, which
    /// has no columns, nor in the roll, where the trace moves, nor in the
    /// spectrum.
    fn on(&self, settings: &fpga::Settings) -> bool {
        PERSISTENCE[usize::from(self.mode) % PERSISTENCE.len()]
            .1
            .is_some()
            && !settings.xy()
            && !settings.roll()
            && !settings.fft()
    }

    /// Before a redraw: empties it if its time is over or if the traces
    /// in it are not of these settings and this channel. Tells whether
    /// it did, which is when every strip is to be drawn.
    fn begin(&mut self, settings: &fpga::Settings, front: usize) -> bool {
        let time = PERSISTENCE[usize::from(self.mode) % PERSISTENCE.len()].1;
        let over = match (time, self.since) {
            (Some(Some(time)), Some(since)) => since.elapsed() >= time,
            _ => false,
        };
        let other = self.of != Some((*settings, front));
        self.of = Some((*settings, front));
        let had = self.since.is_some();
        if over || other || !self.on(settings) {
            self.clear();
        }
        had && self.since.is_none()
    }

    /// Adds the line from the least to the greatest sample of a column.
    fn add(&mut self, column: usize, (min, max): (u8, u8)) {
        if min > max {
            return;
        }
        let top = (sample_y(i32::from(max)) - AREA_TOP) as usize;
        let bottom = (sample_y(i32::from(min)) - AREA_TOP) as usize;
        let Some(rows) = self.rows.get_mut(column) else {
            return;
        };
        for (n, byte) in rows
            .iter_mut()
            .enumerate()
            .take(bottom / 8 + 1)
            .skip(top / 8)
        {
            // The bits of this byte from `top` to `bottom`.
            let from = top.saturating_sub(n * 8).min(7);
            let to = (bottom - n * 8).min(7);
            *byte |= (0xff << from) & (0xff >> (7 - to));
        }
        self.since.get_or_insert_with(Instant::now);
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
    strips: strip::Pair,
    /// What is on the screen: the traces, or the figure of the X-Y
    /// mode.
    shown: fpga::Picture,
    marks: Option<Marks>,
    measured: Measurements,
    /// The message to show, and the one that is on the screen.
    message: Option<Message>,
    message_shown: Option<Message>,
    /// The steps done of what the message tells of, for the bar under
    /// it, and what the bar on the screen has.
    progress: Option<u8>,
    progress_shown: Option<u8>,
    /// The cursors to show, and those that are on the screen.
    overlay: Overlay,
    overlay_shown: Overlay,
    afterglow: Afterglow,
}

impl Scope {
    /// Once only: there is one screen, and the afterglow is taken.
    pub fn new() -> Self {
        Self {
            strips: strip::Pair::new(),
            shown: fpga::Picture::new(),
            marks: None,
            measured: None,
            message: None,
            message_shown: None,
            progress: None,
            progress_shown: None,
            overlay: Overlay::NONE,
            overlay_shown: Overlay::NONE,
            afterglow: Afterglow::new(),
        }
    }

    /// Which of `PERSISTENCE` is set.
    pub fn persistence(&self) -> u8 {
        self.afterglow.mode
    }

    /// Sets the persistence, and begins it anew.
    pub fn set_persistence(&mut self, mode: u8) {
        self.afterglow.mode = mode % PERSISTENCE.len() as u8;
        self.clear_persistence();
    }

    /// Takes away what the persistence kept, at the next `draw`: for a
    /// new run.
    pub fn clear_persistence(&mut self) {
        self.afterglow.of = None;
    }

    /// Memory for a row of the screen, in the strip that was not sent
    /// last, which nothing needs between two redraws: for the picture
    /// of the screen, which the RAM has no buffer of its own for.
    pub fn row(&mut self) -> &mut [u16; crate::lcd::WIDTH as usize] {
        self.strips.scratch()
    }

    /// The measurements that are shown.
    pub fn measured(&self) -> Measurements {
        self.measured
    }

    /// The message that the next `draw` shows over the traces, or none.
    pub fn set_message(&mut self, message: Option<Message>) {
        self.message = message;
    }

    /// The steps of `fpga::ZERO_STEPS` that the next `draw` shows as a
    /// bar under the message, or no bar. Set with the message.
    pub fn set_progress(&mut self, progress: Option<u8>) {
        self.progress = progress;
    }

    /// The steps that were set.
    pub fn progress(&self) -> Option<u8> {
        self.progress
    }

    /// The cursors that the next `draw` shows.
    pub fn set_overlay(&mut self, overlay: Overlay) {
        self.overlay = overlay;
    }

    /// The cursors that were set.
    pub fn overlay(&self) -> Overlay {
        self.overlay
    }

    /// Has the next `draw` draw every strip: something else was drawn
    /// over them.
    pub fn invalidate(&mut self) {
        self.marks = None;
    }

    /// Draws `fpga::picture()` and the marks for `settings`. Only the strips
    /// in which something differs from what is on the screen are drawn.
    /// The other tasks of the executor run after every strip: a whole
    /// redraw takes longer than the scope and the remote control can
    /// wait.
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
        // The strips of the message that was there and of the one that
        // is now, if they are not the same.
        let other = self.message != self.message_shown
            || self.progress.is_some() != self.progress_shown.is_some();
        let boxes = [self.message_shown, self.message]
            .map(|m| m.filter(|_| other).map(|m| message_place(&m)));
        // Of the bar only those between where it ended and where it ends.
        let grown = match (&self.message, self.progress_shown, self.progress) {
            (Some(message), Some(was), Some(now)) if was != now => {
                let (was, now) = (was.min(now), was.max(now));
                Some((
                    progress_columns(message, was).1,
                    progress_columns(message, now).1,
                ))
            }
            _ => None,
        };
        self.progress_shown = self.progress;
        self.message_shown = self.message;
        // A copy: the trace may be another one after a strip.
        let mut new = fpga::picture();
        // Traces where a figure is to be drawn, or the other way round,
        // after the mode was changed and before a capture came: nothing
        // of it can be drawn.
        if new.is_figure() != settings.xy() {
            new.clear(settings.xy());
        }
        let marks = Marks::of(settings, front);
        // The figure is in any strip: all of them if it is another, and
        // so if the traces come after a figure.
        let figure_changed =
            new.is_figure() != self.shown.is_figure() || (settings.xy() && new != self.shown);
        if settings.xy() {
            self.shown = new;
        } else if self.shown.is_figure() {
            // All strips are drawn then, and have its columns anew.
            self.shown.clear(false);
        }
        // The persistence is of the channel the keys act on, and of the
        // other one while that is off: there is nothing else to keep.
        let glowing = if settings.channels[front].on {
            front
        } else {
            1 - front
        };
        let emptied = self.afterglow.begin(settings, glowing);
        let glow = self.afterglow.on(settings);
        // A cursor of the voltage is in every strip, and so are all of
        // them when another setting has them be drawn or not; one of
        // the time is in the strip of its line and its letter, and the
        // box in its own.
        let (overlay, was) = (self.overlay, self.overlay_shown);
        self.overlay_shown = overlay;
        let across = overlay.y != was.y
            || overlay.outlined != was.outlined
            || overlay.x.is_some() != was.x.is_some()
            || (overlay.moved != was.moved && overlay.y.is_some());
        let x_changed = overlay.x != was.x || overlay.moved != was.moved;
        let readout_changed = overlay.lines != was.lines || overlay.channel != was.channel;
        let readouts = [was.place(), overlay.place()].map(|p| p.filter(|_| readout_changed));
        let all = self.marks != Some(marks) || figure_changed || emptied || across;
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
            // The levels of a spectrum are not drawn: they change with
            // every capture and do not need a strip drawn.
            let same = (0..2)
                .filter(|&ch| new.levels_in() != Some(ch))
                .all(|ch| new.trace(ch)[columns.clone()] == self.shown.trace(ch)[columns.clone()]);
            let of_box =
                box_changed && x < MEASURE_LEFT + MEASURE_WIDTH && x + strip::WIDTH > MEASURE_LEFT;
            let of_message = boxes
                .iter()
                .flatten()
                .any(|&(left, width, ..)| x < left + width && x + strip::WIDTH > left)
                || grown.is_some_and(|(from, to)| x < to && x + strip::WIDTH > from);
            let of_cursor =
                x_changed && (was.has_x(x, strip::WIDTH) || overlay.has_x(x, strip::WIDTH));
            let of_readout = readouts
                .iter()
                .flatten()
                .any(|&(left, width, ..)| x < left + width && x + strip::WIDTH > left);
            if (same || settings.xy())
                && !all
                && !of_box
                && !of_message
                && !of_cursor
                && !of_readout
            {
                continue;
            }
            let start = time::now();
            if !settings.xy() {
                for ch in 0..2 {
                    self.shown.trace_mut(ch)[columns.clone()]
                        .copy_from_slice(&new.trace(ch)[columns.clone()]);
                }
            }
            // Not the one that was sent last: the DMA may still be at it.
            let strip = self.strips.start(x, BACKGROUND);
            grid(strip, marks.log, overlay.place());
            if settings.xy() {
                figure(strip, new.figure(), CHANNEL_COLOURS[marks.front]);
            } else {
                if glow {
                    for column in columns.clone() {
                        // Only a trace that is another one: the one
                        // that is drawn again after a setting changed
                        // was taken before it.
                        if !same {
                            self.afterglow.add(column, new.trace(glowing)[column]);
                        }
                        strip.dots(
                            GRID_LEFT + column as i32,
                            &self.afterglow.rows[column],
                            PERSISTENCE_COLOURS[glowing],
                        );
                    }
                }
                for ch in [1 - marks.front, marks.front] {
                    // Not the levels of the columns of a spectrum.
                    if new.levels_in() != Some(ch) {
                        trace(strip, new.trace(ch), CHANNEL_COLOURS[ch]);
                    }
                }
            }
            marks.draw(strip);
            overlay.draw(strip);
            if let Some(measured) = &self.measured {
                measurements(strip, measured, overlay.outlined);
            }
            overlay.readout(strip);
            if let Some(message) = &self.message {
                message_box(strip, message, self.progress);
            }
            self.strips.send(lcd);
            redraw.strips += 1;
            redraw.busy += start.elapsed();
            yield_now().await;
        }
        redraw
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The widest of each kind of line that `ui` puts into the box of
    /// the cursors; the digits are all as wide.
    #[test]
    fn cursor_lines_fit() {
        for line in [
            "1/\x7fT 1.234 MHz",
            "\x7fT -1.234 ms",
            "\x7fV -12.5 kV",
            "\x7fV -240 mV",
            "A 1.234 MHz",
            "B 1.234 MHz",
            "  -123.4 dBV",
            "\x7f -1.234 MHz",
            "\x7f -123.4 dB",
            "\x7fL -123.4 dB",
        ] {
            let width = text_width(line);
            assert!(width + 4 <= CURSOR_WIDTH, "{line:?} is {width} pixels");
        }
    }
}
