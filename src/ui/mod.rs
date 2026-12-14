//! What is on the screen, and the events that change it.
//!
//! One loop owns the LCD. The other tasks send it what happened and never
//! draw themselves.

use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer};

mod bars;
mod scope;
mod strip;
mod text;
mod theme;

use bars::{Bars, Cell, Field};
use scope::Scope;
use text::{Label, Volts};
use theme::{CHANNEL_COLOURS, ERROR, GOOD, TEXT, TEXT_DIM, TRIGGER};

use crate::calibration::Serial;
use crate::fpga::{self, Command, TriggerChange};
use crate::keys;
use crate::lcd::{self, Lcd};
use crate::mcu::Mcu;
use crate::println;
use crate::timebase;
use crate::usb;

// Not all of it is on the screen until `Sys Info` is there.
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

/// A held arrow key acts again after this long,
const REPEAT_AFTER: Duration = Duration::from_millis(400);
/// then this often,
const REPEAT_PERIOD: Duration = Duration::from_millis(120);
/// and this often once it was held for `REPEAT_FASTER_AFTER`.
const REPEAT_FASTER_AFTER: Duration = Duration::from_secs(2);
const REPEAT_PERIOD_FASTER: Duration = Duration::from_millis(50);

/// The battery is shown as empty below this, in mV. See `battery`, which
/// turns the device off a little lower.
const BATTERY_LOW: u32 = 3300;

/// What the arrow keys and the function keys act on. The `Channel`,
/// `Time` and `Trig` keys choose it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Channel(usize),
    Time,
    Trigger,
}

/// What an arrow key or `Enter` does. As in the stock firmware: an arrow
/// moves a thing the way it points, and the other two change the scale:
/// `Right` is the coarser V/div, `Up` the slower time base.
fn arrow(name: &str, focus: Focus) -> Option<Command> {
    Some(match (name, focus) {
        ("Right", Focus::Channel(channel)) => Command::Scale {
            channel,
            coarser: true,
        },
        ("Left", Focus::Channel(channel)) => Command::Scale {
            channel,
            coarser: false,
        },
        ("Up", Focus::Channel(channel)) => Command::Vertical { channel, up: true },
        ("Down", Focus::Channel(channel)) => Command::Vertical { channel, up: false },
        ("Enter", Focus::Channel(channel)) => Command::VerticalMiddle { channel },
        ("Up", Focus::Time) => Command::Timebase { slower: true },
        ("Down", Focus::Time) => Command::Timebase { slower: false },
        ("Right", Focus::Time) => Command::Position { right: true },
        ("Left", Focus::Time) => Command::Position { right: false },
        ("Enter", Focus::Time) => Command::PositionMiddle,
        ("Up", Focus::Trigger) => Command::Trigger(TriggerChange::Level { up: true }),
        ("Down", Focus::Trigger) => Command::Trigger(TriggerChange::Level { up: false }),
        ("Enter", Focus::Trigger) => Command::Trigger(TriggerChange::Middle),
        _ => return None,
    })
}

fn on_off(on: bool) -> &'static str {
    if on { "On" } else { "Off" }
}

/// The function keys `F1` to `F4`: the label of each and what a press
/// does, by what the keys act on. A label without a command only shows
/// a value.
fn function_keys(focus: Focus, settings: &fpga::Settings) -> [Option<(Cell, Option<Command>)>; 4] {
    let cell = |name, value: &str, colour, command| {
        let value = Label::of(format_args!("{}", value));
        Some((
            Cell {
                name,
                value,
                colour,
            },
            command,
        ))
    };
    match focus {
        Focus::Channel(channel) => {
            let input = &settings.channels[channel];
            let colour = CHANNEL_COLOURS[channel];
            [
                cell(
                    "Coupling",
                    input.coupling.name(),
                    colour,
                    Some(Command::Coupling { channel }),
                ),
                cell(
                    ["CH1", "CH2"][channel],
                    on_off(input.on),
                    colour,
                    Some(Command::Enable { channel }),
                ),
                None,
                None,
            ]
        }
        Focus::Time => {
            let rate = timebase::rate(settings.timebase, settings.interleaved());
            let rate = Label::of(format_args!("{}", rate));
            [
                cell(
                    "Mode",
                    if settings.roll { "Roll" } else { "Y-T" },
                    TEXT,
                    Some(Command::Roll),
                ),
                cell(
                    "Test signal",
                    settings.test_signal_name(),
                    TEXT,
                    Some(Command::TestSignal),
                ),
                None,
                Some((
                    Cell {
                        name: "Sample rate",
                        value: rate,
                        colour: TEXT_DIM,
                    },
                    None,
                )),
            ]
        }
        Focus::Trigger => {
            let trigger = &settings.trigger;
            let source = settings.trigger_channel();
            let change = |change| Some(Command::Trigger(change));
            [
                cell(
                    "Source",
                    ["CH1", "CH2"][source],
                    CHANNEL_COLOURS[source],
                    change(TriggerChange::Source),
                ),
                cell(
                    "Slope",
                    trigger.slope.name(),
                    TEXT,
                    change(TriggerChange::Slope),
                ),
                cell(
                    "Sweep",
                    trigger.sweep.name(),
                    TEXT,
                    change(TriggerChange::Sweep),
                ),
                cell(
                    "Force",
                    on_off(trigger.force),
                    TEXT,
                    change(TriggerChange::Force),
                ),
            ]
        }
    }
}

/// What the bars show, besides the settings.
struct View {
    state: fpga::State,
    /// The FPGA gave its version at start.
    answered: bool,
    focus: Focus,
    /// In mV, and whether it is charged.
    battery: Option<(u32, bool, bool)>,
}

/// Brings the status bar and the labels of the function keys up to date.
fn draw_bars(lcd: &mut Lcd, bars: &mut Bars, view: &View, settings: &fpga::Settings) {
    let plain = |text: Label, colour| Field {
        text,
        colour,
        outlined: false,
    };
    let state = if view.answered {
        let colour = match view.state {
            fpga::State::Stopped => ERROR,
            fpga::State::Waiting => TRIGGER,
            _ => GOOD,
        };
        plain(Label::of(format_args!("{}", view.state.name())), colour)
    } else {
        plain(Label::of(format_args!("No FPGA")), ERROR)
    };
    bars.field(lcd, bars::STATE, state);
    for (channel, input) in settings.channels.iter().enumerate() {
        let text = if input.on {
            Label::of(format_args!(
                "{} {}",
                input.scale_name(),
                input.coupling.name()
            ))
        } else {
            Label::of(format_args!("Off"))
        };
        let field = Field {
            text,
            colour: CHANNEL_COLOURS[channel],
            outlined: view.focus == Focus::Channel(channel),
        };
        bars.field(lcd, [bars::CH1, bars::CH2][channel], field);
    }
    let time = Field {
        text: Label::of(format_args!("{}", timebase::name(settings.timebase))),
        colour: TEXT,
        outlined: view.focus == Focus::Time,
    };
    bars.field(lcd, bars::TIME, time);
    // The edge as a stroke, and the level in the colour of its channel.
    let slope = match settings.trigger.slope {
        fpga::Slope::Rising => '/',
        fpga::Slope::Falling => '\\',
        fpga::Slope::Either => 'X',
    };
    let trigger = Field {
        text: Label::of(format_args!(
            "{} {}",
            slope,
            Volts(settings.trigger_level_mv())
        )),
        colour: CHANNEL_COLOURS[settings.trigger_channel()],
        outlined: view.focus == Focus::Trigger,
    };
    bars.field(lcd, bars::TRIGGER, trigger);
    let battery = match view.battery {
        Some((mv, external, charging)) => {
            let colour = if charging {
                GOOD
            } else if mv < BATTERY_LOW && !external {
                ERROR
            } else {
                TEXT
            };
            plain(
                Label::of(format_args!("{}.{:02} V", mv / 1000, mv % 1000 / 10)),
                colour,
            )
        }
        None => plain(Label::new(), TEXT),
    };
    bars.field(lcd, bars::BATTERY, battery);

    for (n, key) in function_keys(view.focus, settings).into_iter().enumerate() {
        bars.cell(lcd, n, key.map(|(cell, _)| cell));
    }
}

/// An arrow key that is held down.
struct Held {
    key: u8,
    since: Instant,
    /// When it acts again.
    again: Instant,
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
    println!(
        "hantek2xx2-fw {}, MCU: {:?}, j_id {}",
        env!("CARGO_PKG_VERSION"),
        mcu.kind,
        mcu.j_id
    );
    let mut settings = fpga::Settings::START;
    // The channel the keys act on, or did before the time base.
    let mut channel = 0;
    let mut view = View {
        state: fpga::State::Waiting,
        answered: true,
        focus: Focus::Channel(channel),
        battery: None,
    };
    let mut bars = Bars::new(&mut lcd);
    draw_bars(&mut lcd, &mut bars, &view, &settings);
    let mut scope = Scope::new();
    let mut redraws = Redraws::new();
    redraws.add(scope.draw(&mut lcd, &settings, channel).await);
    let mut held: Option<Held> = None;

    loop {
        let event = match &held {
            Some(held) => match select(EVENTS.receive(), Timer::at(held.again)).await {
                Either::First(event) => Some(event),
                Either::Second(()) => None,
            },
            None => Some(EVENTS.receive().await),
        };
        let Some(event) = event else {
            // The held key again, and sooner the longer it is held.
            if let Some(held) = &mut held {
                if let Some(command) = arrow(keys::name(held.key), view.focus) {
                    // Lost if four are waiting already.
                    let _ = fpga::COMMANDS.try_send(command);
                }
                held.again = Instant::now()
                    + if held.since.elapsed() < REPEAT_FASTER_AFTER {
                        REPEAT_PERIOD
                    } else {
                        REPEAT_PERIOD_FASTER
                    };
            }
            continue;
        };
        match event {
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
            // On the console; `Sys Info` is to show them.
            Event::FpgaStatus { .. } => {}
            Event::Battery {
                mv,
                external,
                charging,
            } => {
                view.battery = Some((mv, external, charging));
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            Event::Fpga { version, .. } => {
                view.answered = version.is_some();
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            Event::State(new) => {
                view.state = new;
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            Event::Capture(_) => {
                redraws.add(scope.draw(&mut lcd, &settings, channel).await);
            }
            Event::Settings(new) => {
                settings = new;
                draw_bars(&mut lcd, &mut bars, &view, &settings);
                // The marks, if they are others now.
                redraws.add(scope.draw(&mut lcd, &settings, channel).await);
            }
            // Keys are printed on the console by the scan.
            Event::Key { key, down } => {
                let name = keys::name(key);
                if !down {
                    if held.as_ref().is_some_and(|held| held.key == key) {
                        held = None;
                    }
                    continue;
                }
                held = None;
                let focus = match (name, view.focus) {
                    // `Channel` again is the other channel.
                    ("Channel", Focus::Channel(_)) => {
                        channel = 1 - channel;
                        Focus::Channel(channel)
                    }
                    ("Channel", _) => Focus::Channel(channel),
                    ("Time", _) => Focus::Time,
                    ("Trig", _) => Focus::Trigger,
                    (_, focus) => focus,
                };
                if focus != view.focus {
                    view.focus = focus;
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                    // The channel the keys act on is drawn over the
                    // other.
                    redraws.add(scope.draw(&mut lcd, &settings, channel).await);
                }
                let command = match name {
                    "Run/Stop" => Some(Command::RunStop),
                    "AWG" => Some(Command::TestSignal),
                    "F1" | "F2" | "F3" | "F4" => {
                        let n = usize::from(name.as_bytes()[1] - b'1');
                        function_keys(view.focus, &settings)
                            .into_iter()
                            .nth(n)
                            .flatten()
                            .and_then(|(_, command)| command)
                    }
                    "Up" | "Down" | "Left" | "Right" => {
                        let now = Instant::now();
                        held = Some(Held {
                            key,
                            since: now,
                            again: now + REPEAT_AFTER,
                        });
                        arrow(name, view.focus)
                    }
                    _ => arrow(name, view.focus),
                };
                if let Some(command) = command {
                    // Lost if four are waiting already.
                    let _ = fpga::COMMANDS.try_send(command);
                }
            }
        }
    }
}
