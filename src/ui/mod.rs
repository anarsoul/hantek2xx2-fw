//! What is on the screen, and the events that change it.
//!
//! One loop owns the LCD. The other tasks send it what happened and never
//! draw themselves.

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embedded_graphics::pixelcolor::Rgb565;
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

mod text;
mod theme;
mod trace;

use text::{Volts, draw_line};
use theme::{BACKGROUND, CHANNEL_COLOURS, TRACE_BACKGROUND, TRACE_HEIGHT, TRACE_LEFT, TRACE_TOP};
use trace::{draw_level, draw_position, draw_trace};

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
