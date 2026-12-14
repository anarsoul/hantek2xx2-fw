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
use crate::fpga;
use crate::keys;
use crate::lcd::Lcd;
use crate::mcu::Mcu;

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

/// A column of the trace area with nothing in it: the least sample above
/// the greatest.
const NO_COLUMN: (u8, u8) = (255, 0);

/// Draws the trace over the one on the screen, `shown`. Only the columns
/// that differ are drawn, and each from top to bottom once, so that
/// nothing is seen black in between.
fn draw_trace(lcd: &mut Lcd, shown: &mut [(u8, u8); fpga::COLUMNS]) {
    let trace = fpga::TRACE.lock(|t| *t.borrow());
    let bottom_edge = TRACE_TOP + TRACE_HEIGHT;
    for (x, (new, old)) in trace.iter().zip(shown.iter_mut()).enumerate() {
        if new == old {
            continue;
        }
        *old = *new;
        let x = TRACE_LEFT + x as i32;
        let top = trace_y(new.1);
        let bottom = trace_y(new.0) + 1;
        let parts = [
            (TRACE_TOP, top, TRACE_BACKGROUND),
            (top, bottom, Rgb565::YELLOW),
            (bottom, bottom_edge, TRACE_BACKGROUND),
        ];
        for (from, to, colour) in parts {
            if to > from {
                // The LCD cannot fail.
                let _ = lcd.fill_solid(
                    &Rectangle::new(Point::new(x, from), Size::new(1, (to - from) as u32)),
                    colour,
                );
            }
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

/// The line of channel 1: its V/div and coupling as they are set, and the
/// last capture. No "/div": the line is full without it.
fn draw_channel(lcd: &mut Lcd, settings: &fpga::Settings, capture: Option<&fpga::Capture>) {
    let scale = settings.channels[0].scale_name();
    let coupling = settings.channels[0].coupling.name();
    match capture {
        Some(c) => draw_line(
            lcd,
            6,
            Rgb565::YELLOW,
            format_args!(
                "CH1 {} {}: {}..{}, mean {}",
                scale, coupling, c.min, c.max, c.mean
            ),
        ),
        None => draw_line(
            lcd,
            6,
            Rgb565::WHITE,
            format_args!("CH1 {} {}: no capture yet", scale, coupling),
        ),
    }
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
    draw_line(&mut lcd, 3, Rgb565::WHITE, format_args!("Key: none yet"));
    draw_line(&mut lcd, 4, Rgb565::WHITE, format_args!("FPGA: ..."));
    let mut settings = fpga::Settings::START;
    let mut capture = None;
    draw_channel(&mut lcd, &settings, None);
    let _ = lcd.fill_solid(
        &Rectangle::new(
            Point::new(TRACE_LEFT, TRACE_TOP),
            Size::new(fpga::COLUMNS as u32, TRACE_HEIGHT as u32),
        ),
        TRACE_BACKGROUND,
    );

    let mut shown = [NO_COLUMN; fpga::COLUMNS];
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
            Event::FpgaStatus { status, counters } => match status {
                Some(s) => draw_line(
                    &mut lcd,
                    5,
                    Rgb565::WHITE,
                    format_args!(
                        "St {:02x} rd {} na {} drop {}",
                        s, counters.transfers, counters.unanswered, counters.dropped
                    ),
                ),
                None => draw_line(
                    &mut lcd,
                    5,
                    Rgb565::RED,
                    format_args!(
                        "St -- rd {} na {} drop {}",
                        counters.transfers, counters.unanswered, counters.dropped
                    ),
                ),
            },
            Event::Capture(c) => {
                draw_trace(&mut lcd, &mut shown);
                capture = Some(c);
                draw_channel(&mut lcd, &settings, capture.as_ref());
            }
            Event::Settings(s) => {
                settings = s;
                draw_channel(&mut lcd, &settings, capture.as_ref());
            }
            Event::Key { key, down } => {
                draw_line(
                    &mut lcd,
                    3,
                    Rgb565::WHITE,
                    format_args!(
                        "Key: {} {}, code {}",
                        keys::name(key),
                        if down { "down" } else { "up" },
                        key + 1,
                    ),
                );
                // As in the stock firmware: `Right` is the coarser V/div.
                let command = match keys::name(key) {
                    "Run/Stop" => Some(fpga::Command::RunStop),
                    "Right" => Some(fpga::Command::Scale {
                        channel: 0,
                        coarser: true,
                    }),
                    "Left" => Some(fpga::Command::Scale {
                        channel: 0,
                        coarser: false,
                    }),
                    "F1" => Some(fpga::Command::Coupling { channel: 0 }),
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
