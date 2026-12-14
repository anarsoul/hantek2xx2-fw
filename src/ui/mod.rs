//! What is on the screen, and the events that change it.
//!
//! One loop owns the LCD. The other tasks send it what happened and never
//! draw themselves.

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant};
use embedded_graphics::prelude::*;
use embedded_graphics::primitives::Rectangle;

mod scope;
mod strip;
mod text;
mod theme;

use scope::Scope;
use text::{Volts, draw_line};
use theme::{AREA_TOP, BAR, CHANNEL_COLOURS, ERROR, LABELS_HEIGHT, LABELS_TOP, STATUS_TOP, TEXT};

use crate::calibration::Serial;
use crate::fpga::{self, TriggerChange};
use crate::keys;
use crate::lcd::{self, Lcd};
use crate::mcu::Mcu;
use crate::println;
use crate::timebase;
use crate::usb;

// Not all of it is on the screen until the status bar and `Sys Info`
// are there.
#[allow(dead_code)]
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
    /// The remote control asks for the picture on the screen. It is sent
    /// with `usb::reply`, and `SCREEN_SENT` tells when it is.
    Screen,
}

/// Set when the picture `Event::Screen` asked for is sent.
pub static SCREEN_SENT: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Events for the screen. A sender waits when it is full.
pub static EVENTS: Channel<CriticalSectionRawMutex, Event, 8> = Channel::new();

/// The line below the traces, in the middle of what the labels of the
/// function keys will take.
const FOCUS_TOP: i32 = LABELS_TOP + 4;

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
        draw_line(lcd, FOCUS_TOP, colour, format_args!("CH{} off", n));
        return;
    }
    let scale = input.scale_name();
    let coupling = input.coupling.name();
    match capture.and_then(|c| c.channels[channel]) {
        Some(s) => draw_line(
            lcd,
            FOCUS_TOP,
            colour,
            format_args!(
                "CH{} {} {}: {}..{}, mean {}",
                n, scale, coupling, s.min, s.max, s.mean
            ),
        ),
        None => draw_line(
            lcd,
            FOCUS_TOP,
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
                    FOCUS_TOP,
                    TEXT,
                    format_args!("Trig position: center{}", roll),
                ),
                _ => draw_line(
                    lcd,
                    FOCUS_TOP,
                    TEXT,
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
            FOCUS_TOP,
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

/// The line above the traces: what the scope is doing, the time base,
/// its sample rate and the frequency of the test signal. No "/div": the
/// line is full without it.
fn draw_status(lcd: &mut Lcd, state: fpga::State, settings: &fpga::Settings, answered: bool) {
    if !answered {
        draw_line(lcd, STATUS_TOP, ERROR, format_args!("FPGA: no answer"));
        return;
    }
    draw_line(
        lcd,
        STATUS_TOP,
        TEXT,
        format_args!(
            "{} {} {} {}",
            state.name(),
            timebase::name(settings.timebase),
            timebase::rate(settings.timebase, settings.interleaved()),
            settings.test_signal_name()
        ),
    );
}

/// How the redraws of the traces went since the last line on the
/// console.
struct Redraws {
    since: Instant,
    count: u32,
    strips: u32,
    /// The time the last redraw of all strips took.
    whole: Option<Duration>,
}

impl Redraws {
    fn new() -> Self {
        Self {
            since: Instant::now(),
            count: 0,
            strips: 0,
            whole: None,
        }
    }

    /// Counts a redraw, and prints once a second.
    fn add(&mut self, redraw: scope::Redraw) {
        if redraw.strips == 0 {
            return;
        }
        self.count += 1;
        self.strips += redraw.strips;
        if redraw.strips == strip::COUNT as u32 {
            self.whole = Some(redraw.busy);
        }
        if self.since.elapsed() >= Duration::from_secs(1) {
            match self.whole {
                Some(whole) => println!(
                    "screen: {} redraws, {} strips; a whole one took {} us",
                    self.count,
                    self.strips,
                    whole.as_micros()
                ),
                None => println!(
                    "screen: {} redraws, {} strips; none of them whole",
                    self.count, self.strips
                ),
            }
            *self = Self::new();
        }
    }
}

/// Draws the screen and keeps it up to date. Does not return.
pub async fn run(mut lcd: Lcd, mcu: Mcu) -> ! {
    // What the lines on the screen had before is on the console.
    println!(
        "hantek2xx2-fw {}, MCU: {:?}, j_id {}",
        env!("CARGO_PKG_VERSION"),
        mcu.kind,
        mcu.j_id
    );
    for (top, height) in [(STATUS_TOP, AREA_TOP), (LABELS_TOP, LABELS_HEIGHT)] {
        let _ = lcd.fill_solid(
            &Rectangle::new(
                Point::new(0, top),
                Size::new(u32::from(lcd::WIDTH), height as u32),
            ),
            BAR,
        );
    }
    let mut settings = fpga::Settings::START;
    let mut capture = None;
    let mut state = fpga::State::Waiting;
    let mut answered = true;
    draw_status(&mut lcd, state, &settings, answered);
    // The channel the keys act on, or did before the time base.
    let mut channel = 0;
    let mut focus = Focus::Channel(channel);
    draw_focus(&mut lcd, &settings, None, focus);
    let mut scope = Scope::new();
    let mut redraws = Redraws::new();
    redraws.add(scope.draw(&mut lcd, &settings, channel).await);

    loop {
        match EVENTS.receive().await {
            // The rows of a BMP file, which `scpi` sent the header of:
            // from the bottom, the low byte of a pixel first. Nothing
            // else is drawn meanwhile, and no key is heard.
            Event::Screen => {
                let mut pixels = [0u16; lcd::WIDTH as usize];
                let mut bytes = [0u8; 2 * lcd::WIDTH as usize];
                for y in (0..lcd::HEIGHT).rev() {
                    lcd.read_row(y, &mut pixels);
                    for (pair, pixel) in bytes.as_chunks_mut::<2>().0.iter_mut().zip(pixels) {
                        *pair = pixel.to_le_bytes();
                    }
                    // A host that does not take a row will not take the
                    // rest either, and the screen stands still for it.
                    if !usb::reply(&bytes).await {
                        break;
                    }
                }
                SCREEN_SENT.signal(());
            }
            // On the console; the screen gets them with the status bar.
            Event::Battery { .. } | Event::FpgaStatus { .. } => {}
            Event::Fpga { version, .. } => {
                answered = version.is_some();
                draw_status(&mut lcd, state, &settings, answered);
            }
            Event::State(new) => {
                state = new;
                draw_status(&mut lcd, state, &settings, answered);
            }
            Event::Capture(c) => {
                redraws.add(scope.draw(&mut lcd, &settings, channel).await);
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
                    draw_status(&mut lcd, state, &s, answered);
                }
                settings = s;
                // The marks, if they are others now.
                redraws.add(scope.draw(&mut lcd, &settings, channel).await);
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
                        // The channel the keys act on is drawn over the
                        // other.
                        redraws.add(scope.draw(&mut lcd, &settings, channel).await);
                    }
                }
                // As in the stock firmware: `Right` is the coarser V/div,
                // `Up` the slower time base, and `Up` and `Down` move a
                // channel.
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
                    ("Up", Focus::Channel(channel)) => {
                        Some(fpga::Command::Vertical { channel, up: true })
                    }
                    ("Down", Focus::Channel(channel)) => {
                        Some(fpga::Command::Vertical { channel, up: false })
                    }
                    ("Enter", Focus::Channel(channel)) => {
                        Some(fpga::Command::VerticalMiddle { channel })
                    }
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
