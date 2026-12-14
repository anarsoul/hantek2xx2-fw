//! What is on the screen, and the events that change it.
//!
//! One loop owns the LCD. The other tasks send it what happened and never
//! draw themselves.

use core::fmt::{self, Write};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embedded_graphics::mono_font::MonoTextStyleBuilder;
use embedded_graphics::mono_font::ascii::FONT_9X15;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;
use embedded_graphics::text::{Baseline, Text};

use crate::calibration::Serial;
use crate::fpga::{self, TriggerChange};
use crate::keys;
use crate::lcd::Lcd;
use crate::mcu::Mcu;
use crate::timebase;

#[derive(Clone, Copy)]
pub enum Event {
    /// A key went down or up.
    Key { key: u8, down: bool },
    Battery {
        mv: u32,
        external: bool,
        charging: bool,
    },
    /// The version the FPGA gave at start, `None` if it did not answer,
    /// and the serial number from its UFM, `None` if there is none.
    Fpga {
        version: Option<[u8; 8]>,
        serial: Option<Serial>,
    },
    /// The status of the FPGA, `None` if it did not answer, and how the
    /// reads went so far.
    FpgaStatus {
        status: Option<u8>,
        counters: fpga::Counters,
    },
    /// A capture is in `fpga::TRACE` to be drawn.
    Capture(fpga::Capture),
    /// A setting of the scope was changed.
    Settings(fpga::Settings),
    /// What the scope is doing changed.
    State(fpga::State),
}

/// Events for the screen. A sender waits when it is full.
pub static EVENTS: Channel<CriticalSectionRawMutex, Event, 8> = Channel::new();

const BACKGROUND: Rgb565 = Rgb565::new(10, 20, 10);
const LEFT: i32 = 6;
const LINE_HEIGHT: i32 = 18;
/// Characters of the font that fit in a line.
const COLUMNS: usize = 34;

/// Where the trace is drawn: 12 divisions of 25 pixels across, and the
/// 256 values of a sample on what is left below the text.
const TRACE_LEFT: i32 = 10;
const TRACE_TOP: i32 = 134;
const TRACE_HEIGHT: i32 = 104;
const TRACE_BACKGROUND: Rgb565 = Rgb565::BLACK;

/// The row of the screen for a sample. 255 is at the top.
fn trace_y(sample: u8) -> i32 {
    TRACE_TOP + (255 - i32::from(sample)) * (TRACE_HEIGHT - 1) / 255
}

/// The colours of the two channels.
const CHANNEL_COLOURS: [Rgb565; 2] = [Rgb565::YELLOW, Rgb565::new(16, 45, 29)];

/// Draws the traces over those on the screen, `shown`. Only the columns
/// that differ are drawn, and each from top to bottom once, so that
/// nothing is seen black in between. Channel 2 is drawn over channel 1.
fn draw_trace(lcd: &mut Lcd, shown: &mut fpga::Trace) {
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

/// A line of text of a fixed length. What does not fit is dropped.
struct Line {
    text: [u8; COLUMNS],
    len: usize,
}

impl Line {
    fn new() -> Self {
        Self {
            text: [b' '; COLUMNS],
            len: 0,
        }
    }

    /// The whole line, filled up with spaces, so that drawing it takes
    /// away what was there before.
    fn padded(&self) -> &str {
        // Only whole characters of ASCII get in.
        core::str::from_utf8(&self.text).unwrap_or("")
    }
}

impl Write for Line {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes().filter(u8::is_ascii) {
            if self.len < COLUMNS {
                self.text[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

fn draw_line(lcd: &mut Lcd, row: i32, colour: Rgb565, args: fmt::Arguments) {
    let mut line = Line::new();
    let _ = line.write_fmt(args);
    let style = MonoTextStyleBuilder::new()
        .font(&FONT_9X15)
        .text_color(colour)
        .background_color(BACKGROUND)
        .build();
    let position = Point::new(LEFT, 6 + row * LINE_HEIGHT);
    // The LCD cannot fail.
    let _ = Text::with_baseline(line.padded(), position, style, Baseline::Top).draw(lcd);
}

/// The line of the channel the keys act on: its V/div and coupling as
/// they are set, and the last capture. No "/div": the line is full
/// without it.
fn draw_channel(
    lcd: &mut Lcd,
    settings: &fpga::Settings,
    capture: Option<&fpga::Capture>,
    channel: usize,
) {
    let input = &settings.channels[channel];
    let n = channel + 1;
    let colour = CHANNEL_COLOURS[channel];
    if !input.on {
        draw_line(lcd, 6, colour, format_args!("CH{} off", n));
        return;
    }
    let scale = input.scale_name();
    let coupling = input.coupling.name();
    match capture.and_then(|c| c.channels[channel]) {
        Some(s) => draw_line(
            lcd,
            6,
            colour,
            format_args!(
                "CH{} {} {}: {}..{}, mean {}",
                n, scale, coupling, s.min, s.max, s.mean
            ),
        ),
        None => draw_line(
            lcd,
            6,
            colour,
            format_args!("CH{} {} {}: no capture yet", n, scale, coupling),
        ),
    }
}

/// What the arrow keys and the function keys act on. The `Channel` and
/// `Time` keys choose it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Channel(usize),
    Time,
    Trigger,
}

/// A voltage in mV, shown as "1.00 V" or "-240 mV".
struct Volts(i32);

impl fmt::Display for Volts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mv = self.0.unsigned_abs();
        if mv < 1000 {
            return write!(f, "{} mV", self.0);
        }
        let sign = if self.0 < 0 { "-" } else { "" };
        write!(f, "{}{}.{:02} V", sign, mv / 1000, mv % 1000 / 10)
    }
}

/// The mark of the trigger level, left of the trace, in the colour of
/// the channel the trigger is on.
fn draw_level(lcd: &mut Lcd, settings: &fpga::Settings) {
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
fn draw_position(lcd: &mut Lcd, settings: &fpga::Settings) {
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

/// The line of what the scope is doing and of how the reads of the FPGA
/// went.
fn draw_status(lcd: &mut Lcd, state: fpga::State, status: Option<(Option<u8>, fpga::Counters)>) {
    match status {
        Some((Some(s), counters)) => draw_line(
            lcd,
            5,
            Rgb565::WHITE,
            format_args!(
                "{} St {:02x} na {} drop {}",
                state.name(),
                s,
                counters.unanswered,
                counters.dropped
            ),
        ),
        Some((None, counters)) => draw_line(
            lcd,
            5,
            Rgb565::RED,
            format_args!(
                "{} St -- na {} drop {}",
                state.name(),
                counters.unanswered,
                counters.dropped
            ),
        ),
        None => draw_line(lcd, 5, Rgb565::WHITE, format_args!("{}", state.name())),
    }
}

/// The line of what the keys act on.
fn draw_focus(
    lcd: &mut Lcd,
    settings: &fpga::Settings,
    capture: Option<&fpga::Capture>,
    focus: Focus,
) {
    match focus {
        Focus::Channel(channel) => draw_channel(lcd, settings, capture, channel),
        Focus::Time => {
            let divisions = settings.position / 25;
            let roll = if settings.roll { ", Roll" } else { "" };
            match divisions {
                0 => draw_line(
                    lcd,
                    6,
                    Rgb565::WHITE,
                    format_args!("Trig position: center{}", roll),
                ),
                _ => draw_line(
                    lcd,
                    6,
                    Rgb565::WHITE,
                    format_args!(
                        "Trig position: {} div {}{}",
                        divisions.abs(),
                        if divisions < 0 { "left" } else { "right" },
                        roll
                    ),
                ),
            }
        }
        Focus::Trigger => draw_line(
            lcd,
            6,
            CHANNEL_COLOURS[settings.trigger_channel()],
            format_args!(
                "Trig CH{} {} {}{} {}",
                settings.trigger_channel() + 1,
                settings.trigger.slope.name(),
                settings.trigger.sweep.name(),
                if settings.trigger.force { "+F" } else { "" },
                Volts(settings.trigger_level_mv())
            ),
        ),
    }
}

/// The line of the time base, its sample rate, and the test signal.
fn draw_timebase(lcd: &mut Lcd, settings: &fpga::Settings) {
    draw_line(
        lcd,
        3,
        Rgb565::WHITE,
        format_args!(
            "{}/div {} Test {}",
            timebase::name(settings.timebase),
            timebase::rate(settings.timebase, settings.interleaved()),
            settings.test_signal_name()
        ),
    );
}

/// Draws the screen and keeps it up to date. Does not return.
pub async fn run(mut lcd: Lcd, mcu: Mcu) -> ! {
    let _ = lcd.clear(BACKGROUND);
    draw_line(
        &mut lcd,
        0,
        Rgb565::YELLOW,
        format_args!("hantek2xx2-fw {}", env!("CARGO_PKG_VERSION")),
    );
    draw_line(
        &mut lcd,
        1,
        Rgb565::WHITE,
        format_args!("MCU: {:?}, j_id {}", mcu.kind, mcu.j_id),
    );
    draw_line(&mut lcd, 2, Rgb565::WHITE, format_args!("Battery: ..."));
    draw_line(&mut lcd, 4, Rgb565::WHITE, format_args!("FPGA: ..."));
    let mut settings = fpga::Settings::START;
    let mut capture = None;
    draw_timebase(&mut lcd, &settings);
    draw_level(&mut lcd, &settings);
    draw_position(&mut lcd, &settings);
    let mut state = fpga::State::Waiting;
    let mut status = None;
    draw_status(&mut lcd, state, status);
    // The channel the keys act on, or did before the time base.
    let mut channel = 0;
    let mut focus = Focus::Channel(channel);
    draw_focus(&mut lcd, &settings, None, focus);
    let _ = lcd.fill_solid(
        &Rectangle::new(
            Point::new(TRACE_LEFT, TRACE_TOP),
            Size::new(fpga::COLUMNS as u32, TRACE_HEIGHT as u32),
        ),
        TRACE_BACKGROUND,
    );

    let mut shown = [[fpga::NO_COLUMN; fpga::COLUMNS]; 2];
    loop {
        match EVENTS.receive().await {
            Event::Battery {
                mv,
                external,
                charging,
            } => draw_line(
                &mut lcd,
                2,
                Rgb565::GREEN,
                format_args!(
                    "Battery: {}.{:03} V{}{}",
                    mv / 1000,
                    mv % 1000,
                    if external { ", USB" } else { "" },
                    if charging { ", charging" } else { "" },
                ),
            ),
            // Byte 6 is what the stock firmware shows as `FPGA : V07`.
            Event::Fpga { version, serial } => {
                let serial = serial.as_ref().map_or("none", Serial::as_str);
                match version {
                    Some(v) => draw_line(
                        &mut lcd,
                        4,
                        if serial == "none" {
                            Rgb565::RED
                        } else {
                            Rgb565::GREEN
                        },
                        format_args!("FPGA: V{:02x}, S/N {}", v[6], serial),
                    ),
                    None => draw_line(
                        &mut lcd,
                        4,
                        Rgb565::RED,
                        format_args!("FPGA: no answer, S/N {}", serial),
                    ),
                }
            }
            Event::FpgaStatus {
                status: answer,
                counters,
            } => {
                status = Some((answer, counters));
                draw_status(&mut lcd, state, status);
            }
            Event::State(new) => {
                state = new;
                draw_status(&mut lcd, state, status);
            }
            Event::Capture(c) => {
                draw_trace(&mut lcd, &mut shown);
                capture = Some(c);
                if matches!(focus, Focus::Channel(_)) {
                    draw_focus(&mut lcd, &settings, capture.as_ref(), focus);
                }
            }
            Event::Settings(s) => {
                // Only what changed: a line of text takes a while.
                if (s.timebase, s.test_signal, s.interleaved())
                    != (
                        settings.timebase,
                        settings.test_signal,
                        settings.interleaved(),
                    )
                {
                    draw_timebase(&mut lcd, &s);
                }
                if (s.trigger.level, s.trigger_channel())
                    != (settings.trigger.level, settings.trigger_channel())
                {
                    draw_level(&mut lcd, &s);
                }
                if (s.position, s.trigger_channel())
                    != (settings.position, settings.trigger_channel())
                {
                    draw_position(&mut lcd, &s);
                }
                settings = s;
                draw_focus(&mut lcd, &settings, capture.as_ref(), focus);
            }
            // Keys are printed on the console by the scan.
            Event::Key { key, down } => {
                let name = keys::name(key);
                if down {
                    let new = match (name, focus) {
                        // `Channel` again is the other channel.
                        ("Channel", Focus::Channel(_)) => {
                            channel = 1 - channel;
                            Focus::Channel(channel)
                        }
                        ("Channel", _) => Focus::Channel(channel),
                        ("Time", _) => Focus::Time,
                        ("Trig", _) => Focus::Trigger,
                        _ => focus,
                    };
                    if new != focus {
                        focus = new;
                        draw_focus(&mut lcd, &settings, capture.as_ref(), focus);
                    }
                }
                // As in the stock firmware: `Right` is the coarser V/div,
                // `Up` the slower time base.
                let command = match (name, focus) {
                    ("Run/Stop", _) => Some(fpga::Command::RunStop),
                    ("AWG", _) => Some(fpga::Command::TestSignal),
                    ("Right", Focus::Channel(channel)) => Some(fpga::Command::Scale {
                        channel,
                        coarser: true,
                    }),
                    ("Left", Focus::Channel(channel)) => Some(fpga::Command::Scale {
                        channel,
                        coarser: false,
                    }),
                    ("F1", Focus::Channel(channel)) => Some(fpga::Command::Coupling { channel }),
                    ("F2", Focus::Channel(channel)) => Some(fpga::Command::Enable { channel }),
                    ("Up", Focus::Time) => Some(fpga::Command::Timebase { slower: true }),
                    ("Down", Focus::Time) => Some(fpga::Command::Timebase { slower: false }),
                    ("Right", Focus::Time) => Some(fpga::Command::Position { right: true }),
                    ("Left", Focus::Time) => Some(fpga::Command::Position { right: false }),
                    ("Enter", Focus::Time) => Some(fpga::Command::PositionMiddle),
                    ("F1", Focus::Time) => Some(fpga::Command::Roll),
                    (key, Focus::Trigger) => match key {
                        "Up" => Some(TriggerChange::Level { up: true }),
                        "Down" => Some(TriggerChange::Level { up: false }),
                        "Enter" => Some(TriggerChange::Middle),
                        "F1" => Some(TriggerChange::Source),
                        "F2" => Some(TriggerChange::Slope),
                        "F3" => Some(TriggerChange::Sweep),
                        "F4" => Some(TriggerChange::Force),
                        _ => None,
                    }
                    .map(fpga::Command::Trigger),
                    _ => None,
                };
                if let Some(command) = command.filter(|_| down) {
                    // Lost if four are waiting already.
                    let _ = fpga::COMMANDS.try_send(command);
                }
            }
        }
    }
}
