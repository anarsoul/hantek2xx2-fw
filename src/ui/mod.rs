//! What is on the screen, and the events that change it.
//!
//! One loop owns the LCD. The other tasks send it what happened and never
//! draw themselves.

use core::cell::Cell as StdCell;
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

use embassy_futures::select::{Either, select};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer};

mod bars;
mod functions;
mod generator;
mod idle;
mod large;
mod menu;
mod meter;
// The fonts: those of embedded-graphics cut to their ink, or DejaVu Sans
// with the feature `dejavu`. Both have the same items.
#[cfg_attr(not(feature = "dejavu"), path = "fixed_large_font.rs")]
mod name_font;
mod scope;
#[cfg_attr(not(feature = "dejavu"), path = "fixed_small_font.rs")]
mod small_font;
mod strip;
mod text;
mod theme;

use bars::{Bars, Cell, Field};
use generator::Grouped;
use idle::Idle;
use menu::Menu;
use meter::Meter;
use scope::Scope;
use text::{Decibels, HertzPerDivision, Label, Microvolts, PerDivision, Si, Time, Volts};
use theme::{CHANNEL_COLOURS, ERROR, GOOD, TEXT, TEXT_DIM, TRIGGER};

use crate::buzzer;
use crate::calibration::{Count, Found, Serial};
use crate::cursors::{self, Cursors};
use crate::dmm::{self, Function};
use crate::fpga::{self, Command, GeneratorSet, TriggerChange};
use crate::gateware;
use crate::keys;
use crate::lcd::{self, Lcd};
use crate::mcu::{Kind, Mcu};
use crate::port;
use crate::power;
use crate::println;
use crate::storage;
use crate::time;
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
    /// the serial number from its UFM, `None` if there is none, how many
    /// of the factors the UFM has, `None` if it was not read, and the
    /// zero calibration that is saved, with the supply it ran on.
    Fpga {
        version: Option<[u8; 8]>,
        serial: Option<Serial>,
        found: Option<Found>,
        zero: fpga::SavedZero,
    },
    /// The version of the design that runs after a load of the gateware,
    /// `None` if it does not answer: `gateware::runs` tells how it went.
    Gateware(Option<[u8; 8]>),
    /// The status of the FPGA, `None` if it did not answer, and how the
    /// reads went so far.
    FpgaStatus {
        status: Option<u8>,
        counters: fpga::Counters,
    },
    /// A capture is to be drawn: `fpga::picture()` has its traces and
    /// `fpga::shown()` what was measured of it.
    Capture,
    /// A setting of the scope was changed.
    Settings(fpga::Settings),
    /// What the scope is doing changed.
    State(fpga::State),
    /// How many of `fpga::ZERO_STEPS` the zero calibration has done.
    Progress(u8),
    /// The zero calibration is over, and how it went.
    Calibrated(fpga::Zeroed),
    /// What the zero calibration found was discarded.
    Uncalibrated,
    /// The auto set is over; whether it found a signal.
    AutoSet(bool),
    /// The battery is empty and the device is turned off in
    /// `battery::EMPTY_NOTICE`.
    BatteryEmpty,
    /// The remote control sets the backlight, 1 to 10.
    Backlight(u8),
    /// A key was pressed while `resting`, or the remote control set the
    /// time to the dimming or to the power off: the light comes back,
    /// the notice goes and the times begin anew.
    Wake,
    /// The remote control set the persistence.
    Persistence,
    /// `dmm::status()` is another now: the multimeter was entered or
    /// left, or its function or its reading changed.
    Meter,
    /// `fpga::generator()` is another now: the screen of the generator
    /// was entered or left, or the generator was set.
    Generator,
    /// `remote()` is another now.
    Remote,
    /// The remote control set the cursors: `cursors()` has them.
    Cursors,
    /// `Reset settings` of the settings list: `fpga::task` did its
    /// part, and what is kept here is to be as at the first start.
    Reset,
    /// The remote control asks for the picture on the screen. It is sent
    /// with `port::reply`, and `SCREEN_SENT` tells when it is.
    Screen,
}

/// Set when the picture `Event::Screen` asked for is sent.
pub static SCREEN_SENT: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// The backlight as it is set, 1 to 10, for the remote control.
static BACKLIGHT: AtomicU8 = AtomicU8::new(BACKLIGHT_STEPS);
pub const BACKLIGHT_STEPS: u8 = 10;
/// `Backlight timer`: which of `BACKLIGHT_TIMES`.
static BACKLIGHT_TIMER: AtomicU8 = AtomicU8::new(0);
/// `Auto power off`: which of `POWER_OFF_TIMES`.
static AUTO_OFF: AtomicU8 = AtomicU8::new(0);
pub use idle::{BACKLIGHT_TIMES, POWER_OFF_TIMES};

/// The screen is dimmed, as no key was pressed for the time that is set.
static DIMMED: AtomicBool = AtomicBool::new(false);

/// The notice of the auto power off is on the screen.
static ENDING: AtomicBool = AtomicBool::new(false);

/// The screen is dimmed, or tells that the device is about to turn off:
/// the key scan sends `Event::Wake` in place of a key that goes down.
pub fn resting() -> bool {
    DIMMED.load(Ordering::Relaxed) || ENDING.load(Ordering::Relaxed)
}

/// `Backlight timer`: which of `BACKLIGHT_TIMES`.
pub fn backlight_timer() -> u8 {
    BACKLIGHT_TIMER.load(Ordering::Relaxed)
}

/// Sets it for the remote control. The loop takes it with the restart of
/// the time, see `Idle::set_limits`.
pub async fn request_backlight_timer(time: u8) {
    BACKLIGHT_TIMER.store(time % BACKLIGHT_TIMES.len() as u8, Ordering::Relaxed);
    EVENTS.send(Event::Wake).await;
}

/// `Auto power off`: which of `POWER_OFF_TIMES`.
pub fn auto_off() -> u8 {
    AUTO_OFF.load(Ordering::Relaxed)
}

/// Sets it for the remote control, as `request_backlight_timer`.
pub async fn request_auto_off(time: u8) {
    AUTO_OFF.store(time % POWER_OFF_TIMES.len() as u8, Ordering::Relaxed);
    EVENTS.send(Event::Wake).await;
}

/// The set of measurements that is shown and the channel the keys act
/// on, for `storage`.
static MEASURE_SET: AtomicU8 = AtomicU8::new(0);

/// The remote control has the screen stand still, so that captures
/// can be read faster: see `set_remote`.
static REMOTE: AtomicBool = AtomicBool::new(false);

/// The traces are not drawn, and `fpga` reads every capture for the
/// remote control in place of one every `SCREEN_PERIOD` for the screen.
pub fn remote() -> bool {
    REMOTE.load(Ordering::Relaxed)
}

/// Turns that on or off, with a message on the screen while it is on.
/// Not saved. While it is on and a program has the port open, the key
/// scan drops the keys, so that a finger does not end what a program
/// reads; `SYST:KEY` goes on. It ends by itself when the port is
/// closed or the cable taken out, and with a key if no program has the port open: one that
/// does not set DTR does not lock the keys.
pub async fn set_remote(on: bool) {
    REMOTE.store(on, Ordering::Relaxed);
    EVENTS.send(Event::Remote).await;
}

/// Turns it off, from where there is no waiting: the key scan and the
/// task of `usb`. The loop of `ui` takes the message away when it runs
/// next, with this event or with the capture that comes.
pub fn end_remote() {
    if REMOTE.swap(false, Ordering::Relaxed) {
        let _ = EVENTS.try_send(Event::Remote);
    }
}

/// The zero calibration or the auto set runs, and the keys do nothing.
static LOCKED: AtomicBool = AtomicBool::new(false);

/// The keys are locked while the zero calibration or the auto set runs:
/// `fpga` takes no command meanwhile, and the multimeter would measure
/// next to it. The loop of `run` leaves them out, those of `SYST:KEY`
/// too, and the key scan does not beep for them. The power key is not
/// one of them, see `power`.
pub fn locked() -> bool {
    LOCKED.load(Ordering::Relaxed)
}

/// A set of measurements is on the screen, so `fpga` is to measure the
/// edges of every capture too.
pub fn measuring() -> bool {
    MEASURE_SET.load(Ordering::Relaxed) != 0
}
static KEYS_CHANNEL: AtomicU8 = AtomicU8::new(0);
/// The persistence that is set: which of `PERSISTENCE`.
static PERSISTENCE_SET: AtomicU8 = AtomicU8::new(0);
pub use scope::PERSISTENCE;

/// What is saved of the screen: the backlight, 1 to 10, the set of
/// measurements, the channel the keys act on and the persistence.
pub fn saved() -> (u8, u8, u8, u8) {
    (
        BACKLIGHT.load(Ordering::Relaxed),
        MEASURE_SET.load(Ordering::Relaxed),
        KEYS_CHANNEL.load(Ordering::Relaxed),
        persistence(),
    )
}

/// The persistence that is set: which of `PERSISTENCE`.
pub fn persistence() -> u8 {
    PERSISTENCE_SET.load(Ordering::Relaxed)
}

/// Sets the persistence for the remote control. `persistence` tells it
/// at once; the screen has it once the loop got the event.
pub async fn request_persistence(mode: u8) {
    PERSISTENCE_SET.store(mode % PERSISTENCE.len() as u8, Ordering::Relaxed);
    EVENTS.send(Event::Persistence).await;
}

/// The cursors as they are set, for the remote control and `storage`.
static CURSORS: Mutex<CriticalSectionRawMutex, StdCell<Cursors>> =
    Mutex::new(StdCell::new(Cursors::START));

/// The cursors as they are set.
pub fn cursors() -> Cursors {
    CURSORS.lock(|c| c.get())
}

/// Sets the cursors for the remote control. `cursors` tells them at
/// once; the screen has them once the loop got the event.
pub async fn request_cursors(cursors: Cursors) {
    CURSORS.lock(|c| c.set(cursors));
    EVENTS.send(Event::Cursors).await;
}

/// The channel the keys act on, which the voltages of the cursors and
/// the measurements are of.
pub fn keys_channel() -> usize {
    usize::from(KEYS_CHANNEL.load(Ordering::Relaxed)).min(1)
}

/// The backlight in percent.
pub fn backlight() -> u8 {
    BACKLIGHT.load(Ordering::Relaxed) * 10
}

/// Sets the backlight for the remote control, 1 to 10. `backlight`
/// tells it at once; the panel has it once the loop got the event.
pub async fn request_backlight(steps: u8) {
    let steps = steps.clamp(1, BACKLIGHT_STEPS);
    BACKLIGHT.store(steps, Ordering::Relaxed);
    EVENTS.send(Event::Backlight(steps)).await;
}

/// Events for the screen. A sender waits when it is full.
pub static EVENTS: Channel<CriticalSectionRawMutex, Event, 8> = Channel::new();

/// A held arrow key acts again after this long,
const REPEAT_AFTER: Duration = Duration::from_millis(400);
/// then this often,
const REPEAT_PERIOD: Duration = Duration::from_millis(120);
/// and this often once it was held for `REPEAT_FASTER_AFTER`.
const REPEAT_FASTER_AFTER: Duration = Duration::from_secs(2);
const REPEAT_PERIOD_FASTER: Duration = Duration::from_millis(50);

/// When the battery icon changes, in mV as `battery` gives the voltage.
struct BatterySteps {
    /// Red below this, on battery power.
    low: u32,
    /// One segment more from each of these.
    segments: [u32; bars::BATTERY_SEGMENTS as usize],
}

/// Kind 3: from one discharge of a device, backlight at its brightest
/// and the scope capturing, with the voltage of the cells as `battery`
/// corrects it ("Charging" in `docs/power.md`). Each segment is a quarter
/// of the time to the power off, the last goes out some 30 minutes before
/// it, and the icon is red for the last 20.
const CORRECTED_STEPS: BatterySteps = BatterySteps {
    low: 3420,
    segments: [3450, 3520, 3610, 3820],
};
/// Other kinds, whose reading is that of the stock firmware, 3.1 V at the
/// power off: no discharge was recorded on them. The segments are among
/// the steps the stock firmware compares the voltage with; which of its
/// steps draws what was not read.
const STOCK_STEPS: BatterySteps = BatterySteps {
    low: 3300,
    segments: [3400, 3600, 3750, 3900],
};

/// The steps for the reading `battery` makes on this kind of processor.
fn battery_steps(kind: Kind) -> &'static BatterySteps {
    match kind {
        Kind::NoJep106 => &CORRECTED_STEPS,
        _ => &STOCK_STEPS,
    }
}

/// How far above a step the voltage has to be for a segment more than is
/// shown, so that a voltage at a step does not make one blink.
const BATTERY_HYSTERESIS: u32 = 30;

/// The segments of the battery icon for a voltage, `shown` being those
/// it has now.
fn battery_level(mv: u32, shown: Option<u8>, steps: &BatterySteps) -> u8 {
    let above = |mv: u32| steps.segments.iter().filter(|&&step| mv >= step).count() as u8;
    let level = above(mv);
    match shown {
        Some(shown) if level > shown => above(mv.saturating_sub(BATTERY_HYSTERESIS)).max(shown),
        _ => level,
    }
}

/// What the arrow keys and the function keys act on. The `Channel`,
/// `Time` and `Trig` keys and the multi-function key choose it.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Focus {
    Channel(usize),
    Time,
    Trigger,
    /// The cursors and the measurements.
    Measure,
    /// The settings list is open.
    Menu,
    /// The multimeter is on the screen.
    Meter,
    /// The generator is on the screen.
    Awg,
}

/// The step of the frequency of the generator at first: which of
/// `awg::FREQUENCY_STEPS`, 100 Hz.
const GENERATOR_STEP: usize = 2;

/// The labels of `F1` to `F3` with the generator on the screen. The
/// test signal of a model without one has neither an output to turn
/// off nor a wave type.
fn generator_keys(view: &generator::View) -> [Option<Cell>; 4] {
    let cell = |name, value: Label, colour| {
        Some(Cell {
            name,
            value,
            colour,
        })
    };
    let output = view.settings.output;
    let step = cell(
        "Freq. step",
        Label::of(format_args!("{} Hz", Grouped(view.step_hz()))),
        TEXT,
    );
    if view.limited {
        return [None, None, step, None];
    }
    [
        cell(
            "Output",
            Label::of(format_args!("{}", on_off(output))),
            if output { GOOD } else { TEXT },
        ),
        cell(
            "Waveform",
            Label::of(format_args!("{}", view.settings.wave.name())),
            TEXT,
        ),
        step,
        None,
    ]
}

/// The same function for the other of AC and DC, if it has one.
fn meter_other(function: Function) -> Option<Function> {
    Some(match function {
        Function::DcV => Function::AcV,
        Function::AcV => Function::DcV,
        Function::DcA => Function::AcA,
        Function::AcA => Function::DcA,
        Function::DcMa => Function::AcMa,
        Function::AcMa => Function::DcMa,
        _ => return None,
    })
}

/// The DC function of an AC one, and any other as it is.
fn meter_dc(function: Function) -> Function {
    match function {
        Function::AcV | Function::AcA | Function::AcMa => meter_other(function).unwrap_or(function),
        _ => function,
    }
}

/// What the bars show of the multimeter.
#[derive(Clone, Copy, PartialEq, Eq)]
struct MeterView {
    function: Function,
    hold: bool,
    relative: bool,
    /// The function the frame is on, while the window in which one is
    /// chosen is open.
    chosen: Option<Function>,
}

/// The labels of `F1` to `F4` with the multimeter on the screen.
fn meter_keys(meter: MeterView) -> [Option<Cell>; 4] {
    let MeterView {
        function,
        relative,
        chosen,
        ..
    } = meter;
    let cell = |name, value: &str| {
        Some(Cell {
            name,
            value: Label::of(format_args!("{}", value)),
            colour: TEXT,
        })
    };
    if let Some(chosen) = chosen {
        return [
            cell("Apply", chosen.name()),
            None,
            None,
            cell("Cancel", function.name()),
        ];
    }
    let name = meter_dc(function).name();
    let ac = matches!(function, Function::AcV | Function::AcA | Function::AcMa);
    [
        cell("Function", name.strip_prefix("DC ").unwrap_or(name)),
        meter_other(function).and_then(|_| cell("AC/DC", if ac { "AC" } else { "DC" })),
        cell("Relative", on_off(relative)),
        cell("Min/Max", "Reset"),
    ]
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

/// The frequency of the test signal as a label has it: "1 kHz",
/// "2.5 kHz", "1.235 MHz".
fn test_signal(hz: u32) -> Label {
    let (value, unit) = match hz {
        ..1_000 => (hz, "Hz"),
        1_000..1_000_000 if hz.is_multiple_of(1_000) => (hz / 1_000, "kHz"),
        1_000_000.. if hz.is_multiple_of(1_000_000) => (hz / 1_000_000, "MHz"),
        _ => {
            return Label::of(format_args!(
                "{}",
                Si {
                    value: u64::from(hz),
                    exponent: 0,
                    unit: "Hz"
                }
            ));
        }
    };
    Label::of(format_args!("{} {}", value, unit))
}

/// The function keys `F1` to `F4`: the label of each and what a press
/// does, by what the keys act on. A label without a command only shows
/// a value. None with the settings list open.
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
        // With the spectrum, `F2` is the channel of it in place of the
        // channel on or off, and `F4` dB/div in place of the bandwidth
        // limit.
        Focus::Channel(channel) if settings.fft() => {
            let input = &settings.channels[channel];
            let source = settings.spectrum_channel();
            let colour = CHANNEL_COLOURS[channel];
            let scale = Label::of(format_args!("{} dB/div", settings.fft_scale));
            [
                cell(
                    "Coupling",
                    input.coupling.name(),
                    colour,
                    Some(Command::Coupling { channel }),
                ),
                cell(
                    "Source",
                    ["CH1", "CH2"][source],
                    CHANNEL_COLOURS[source],
                    Some(Command::FftSource),
                ),
                cell(
                    "Probe",
                    ["1X", "10X", "100X", "1000X"][usize::from(input.probe).min(3)],
                    colour,
                    Some(Command::Probe { channel }),
                ),
                cell("Scale", scale.as_str(), colour, Some(Command::FftScale)),
            ]
        }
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
                cell(
                    "Probe",
                    ["1X", "10X", "100X", "1000X"][usize::from(input.probe).min(3)],
                    colour,
                    Some(Command::Probe { channel }),
                ),
                cell(
                    "BW limit",
                    if input.limit { "20 MHz" } else { "Off" },
                    colour,
                    Some(Command::Limit { channel }),
                ),
            ]
        }
        Focus::Time => {
            let rate = timebase::rate(settings.sample_period());
            let rate = Label::of(format_args!("{}", rate));
            [
                cell("Mode", settings.view.name(), TEXT, Some(Command::Mode)),
                settings
                    .fft()
                    .then(|| {
                        cell(
                            "Frequency",
                            if settings.log_frequency {
                                "Log"
                            } else {
                                "Linear"
                            },
                            TEXT,
                            Some(Command::FrequencyScale),
                        )
                    })
                    .flatten(),
                settings
                    .fft()
                    .then(|| {
                        cell(
                            "Window",
                            settings.fft_window.name(),
                            TEXT,
                            Some(Command::FftWindow),
                        )
                    })
                    .flatten(),
                if settings.fft() {
                    let n = settings.fft_average;
                    let value = Label::of(format_args!("{}", n));
                    cell(
                        "Average",
                        match n {
                            crate::fft::MAX_HOLD => "Max hold",
                            1 => "Off",
                            _ => value.as_str(),
                        },
                        TEXT,
                        Some(Command::FftAverage),
                    )
                } else {
                    Some((
                        Cell {
                            name: "Sample rate",
                            value: rate,
                            colour: TEXT_DIM,
                        },
                        None,
                    ))
                },
            ]
        }
        // `measure_keys` has the labels of the cursors and the
        // measurements, whose keys send nothing to the scope.
        Focus::Menu | Focus::Meter | Focus::Awg | Focus::Measure => [None, None, None, None],
        Focus::Trigger => {
            let trigger = &settings.trigger;
            let source = settings.trigger_channel();
            let change = |change| Some(Command::Trigger(change));
            // With the spectrum, the source is its channel, the other
            // being off, and the status bar has the sweep in place of
            // the level: `F1` shows the level, which the arrows change.
            let level = Label::of(format_args!("{}", Microvolts(settings.trigger_level_uv())));
            [
                if settings.fft() {
                    cell("Level", level.as_str(), TEXT_DIM, None)
                } else {
                    cell(
                        "Source",
                        ["CH1", "CH2"][source],
                        CHANNEL_COLOURS[source],
                        change(TriggerChange::Source),
                    )
                },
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

/// The sets of measurements as the label of `F4` names them.
const MEASURE_NAMES: [&str; MEASURE_SETS as usize] = [
    "Off",
    "Vpp, Freq",
    "Max, Min",
    "Mean, Period",
    "RMS, Duty",
    "Rise, Fall",
];

/// Which of the cursors there are with these settings: those of the
/// time and those of the voltage. The X-Y mode has no time and its
/// voltages are along both ways, and the roll has no trigger to count
/// a time from. With the spectrum they are of the frequency and of the
/// level.
fn cursors_shown(cursors: &Cursors, settings: &fpga::Settings) -> (bool, bool) {
    (
        cursors.mode.time() && !settings.roll() && !settings.xy(),
        cursors.mode.voltage() && !settings.xy(),
    )
}

/// What the cursors of the frequency read in the spectrum, A and B:
/// their frequency in mHz and the level of the spectrum there, in
/// hundredths of a dBV, if it has one. Taken when a cursor moves and
/// twice a second, as the measurements are: numbers that change with
/// every capture cannot be read. While stopped, of every capture that is
/// shown, and when it stops, of the last one: they are to be those of
/// the spectrum that stays.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Markers {
    /// The places of the cursors they were taken at.
    at: [i16; 2],
    read: [(u64, Option<i32>); 2],
}

impl Markers {
    const NONE: Self = Self {
        at: [i16::MIN; 2],
        read: [(0, None); 2],
    };

    /// Of the spectrum that is on the screen. The frequency of a column
    /// is that of its left edge, and its level that of its highest bin;
    /// on the column of the peak, the peak between the bins.
    fn take(cursors: &Cursors, settings: &fpga::Settings) -> Self {
        let axis = fpga::spectrum_axis(settings);
        let peak = fpga::shown()
            .filter(|(_, c)| c.settings.fft())
            .and_then(|(_, c)| c.peak);
        Self {
            at: cursors.x,
            read: cursors.x.map(|x| {
                let column = (x - cursors::X_MIN) as u32;
                match peak.filter(|p| axis.column(p.mhz) == Some(column)) {
                    Some(p) => (p.mhz, Some(p.dbv)),
                    None => (axis.mhz(column), fpga::spectrum_level(column as usize)),
                }
            }),
        }
    }
}

/// The level of the cursors A and B of the level in the spectrum, in
/// hundredths of a dBV.
fn cursor_levels(cursors: &Cursors, settings: &fpga::Settings) -> [i32; 2] {
    let (top, count) = settings.fft_grid();
    cursors.y.map(|y| cursors::level_cdb(y, top, count))
}

/// A difference of frequencies in mHz: "-2.000 kHz".
fn signed_hz(mhz: i64) -> Label {
    Label::of(format_args!(
        "{}{}",
        if mhz < 0 { "-" } else { "" },
        Si {
            value: mhz.unsigned_abs(),
            exponent: -3,
            unit: "Hz"
        }
    ))
}

/// The time of the cursors A and B after the trigger, in ps.
fn cursor_times(cursors: &Cursors, settings: &fpga::Settings) -> [i64; 2] {
    let division = timebase::per_division(settings.timebase);
    cursors
        .x
        .map(|x| cursors::time_ps(x, settings.position, division))
}

/// The voltage of the cursors A and B at the tip of the probe of a
/// channel, in uV.
fn cursor_voltages(cursors: &Cursors, input: &fpga::Input) -> [i64; 2] {
    cursors
        .y
        .map(|y| cursors::voltage_uv(y, input.position, input.division_mv()))
}

/// The labels of `F1` to `F4` while the keys act on the cursors and the
/// measurements: which cursors there are, which of them the arrow keys
/// move and where that one is, the channel, and the set of
/// measurements.
fn measure_keys(view: &View, settings: &fpga::Settings) -> [Option<Cell>; 4] {
    let cell = |name, value: Label, colour| {
        Some(Cell {
            name,
            value,
            colour,
        })
    };
    let cursors = &view.cursors;
    let (time, voltage) = cursors_shown(cursors, settings);
    let n = cursors.moved.first();
    let plain = |text: &str| Label::of(format_args!("{}", text));
    // The spectrum: the frequency and the level, and `F4` puts cursor A
    // on a peak.
    if settings.fft() {
        let place = if voltage && (view.vertical || !time) {
            Label::of(format_args!(
                "{}",
                Decibels(cursor_levels(cursors, settings)[n], "dBV")
            ))
        } else if time {
            let column = (cursors.x[n] - cursors::X_MIN) as u32;
            let mhz = fpga::spectrum_axis(settings).mhz(column);
            Label::of(format_args!(
                "{}",
                Si {
                    value: mhz,
                    exponent: -3,
                    unit: "Hz"
                }
            ))
        } else {
            Label::of(format_args!("--"))
        };
        return [
            cell("Cursors", plain(cursors.mode.name()), TEXT),
            (cursors.mode != cursors::Mode::Off)
                .then(|| cell(cursors.moved.name(), place, TEXT))
                .flatten(),
            None,
            cell("Peak", plain("A to peak"), TEXT),
        ];
    }
    // With both, the place along the way the last arrow moved it.
    let place = if voltage && (view.vertical || !time) {
        let input = &settings.channels[view.channel];
        Label::of(format_args!(
            "{}",
            Microvolts(cursor_voltages(cursors, input)[n])
        ))
    } else if time {
        Label::of(format_args!("{}", Time(cursor_times(cursors, settings)[n])))
    } else {
        Label::of(format_args!("--"))
    };
    [
        cell("Cursors", plain(cursors.mode.name()), TEXT),
        (cursors.mode != cursors::Mode::Off)
            .then(|| cell(cursors.moved.name(), place, TEXT))
            .flatten(),
        cell(
            "Source",
            plain(["CH1", "CH2"][view.channel]),
            CHANNEL_COLOURS[view.channel],
        ),
        cell(
            "Measure",
            plain(MEASURE_NAMES[usize::from(view.measure_set) % MEASURE_NAMES.len()]),
            TEXT,
        ),
    ]
}

/// The cursors as `scope` draws them, with what is between them: the
/// time from A to B and the frequency of that as a period, and the
/// voltage from A to B.
fn overlay(view: &View, settings: &fpga::Settings) -> scope::Overlay {
    let cursors = &view.cursors;
    let (time, voltage) = cursors_shown(cursors, settings);
    let mut lines = [Label::new(); scope::CURSOR_LINES];
    if settings.fft() {
        // Each cursor of the frequency with the level there, and what
        // is between them; then what is between those of the level.
        let level = |level: Option<i32>| match level {
            Some(cdb) => Label::of(format_args!("  {}", Decibels(cdb, "dBV"))),
            None => Label::of(format_args!("  --")),
        };
        if time {
            let [(fa, la), (fb, lb)] = view.markers.read;
            let hz = |f: u64| Si {
                value: f,
                exponent: -3,
                unit: "Hz",
            };
            lines[0] = Label::of(format_args!("A {}", hz(fa)));
            lines[1] = level(la);
            lines[2] = Label::of(format_args!("B {}", hz(fb)));
            lines[3] = level(lb);
            lines[4] = Label::of(format_args!(
                "{} {}",
                scope::DELTA,
                signed_hz(fb as i64 - fa as i64).as_str()
            ));
            lines[5] = match (la, lb) {
                (Some(a), Some(b)) => {
                    Label::of(format_args!("{} {}", scope::DELTA, Decibels(b - a, "dB")))
                }
                _ => Label::of(format_args!("{} --", scope::DELTA)),
            };
        }
        if voltage {
            let [a, b] = cursor_levels(cursors, settings);
            lines[6] = Label::of(format_args!("{}L {}", scope::DELTA, Decibels(b - a, "dB")));
        }
        return scope::Overlay {
            x: time.then_some(cursors.x),
            y: voltage.then_some(cursors.y),
            moved: cursors.moved.each(),
            lines,
            channel: settings.spectrum_channel(),
            outlined: view.focus == Focus::Measure,
        };
    }
    if time {
        let [a, b] = cursor_times(cursors, settings);
        lines[0] = Label::of(format_args!("{}T {}", scope::DELTA, Time(b - a)));
        lines[1] = match cursors::frequency_mhz(b - a) {
            Some(value) => Label::of(format_args!(
                "1/{}T {}",
                scope::DELTA,
                Si {
                    value,
                    exponent: -3,
                    unit: "Hz"
                }
            )),
            None => Label::of(format_args!("1/{}T --", scope::DELTA)),
        };
    }
    if voltage {
        let [a, b] = cursor_voltages(cursors, &settings.channels[view.channel]);
        lines[2] = Label::of(format_args!("{}V {}", scope::DELTA, Microvolts(b - a)));
    }
    scope::Overlay {
        x: time.then_some(cursors.x),
        y: voltage.then_some(cursors.y),
        moved: cursors.moved.each(),
        lines,
        channel: view.channel,
        outlined: view.focus == Focus::Measure,
    }
}

/// A cursor is moved by this many pixels by a key that was held for
/// `REPEAT_FASTER_AFTER`, and by one before.
const CURSOR_FAST: i16 = 5;

/// An arrow key or `Enter` while the keys act on the cursors: an arrow
/// moves the cursors that lie across its way, and `Enter` puts all of
/// them back, two divisions either side of the middle.
fn cursor_key(name: &str, view: &mut View, settings: &fpga::Settings, fast: bool) {
    let (time, voltage) = cursors_shown(&view.cursors, settings);
    let by = if fast { CURSOR_FAST } else { 1 };
    let (vertical, by) = match name {
        "Enter" if time || voltage => {
            view.cursors.reset();
            return;
        }
        "Up" if voltage => (true, by),
        "Down" if voltage => (true, -by),
        "Right" if time => (false, by),
        "Left" if time => (false, -by),
        _ => return,
    };
    view.vertical = vertical;
    view.cursors.step(vertical, by);
}

/// What the bars show, besides the settings.
struct View {
    state: fpga::State,
    /// The FPGA gave its version at start.
    answered: bool,
    focus: Focus,
    /// In mV, and whether it is charged.
    battery: Option<(u32, bool, bool)>,
    /// The segments of the battery icon.
    battery_level: u8,
    /// The voltage is so low that the icon is red on battery power.
    battery_low: bool,
    /// The multimeter, if that is on.
    meter: Option<MeterView>,
    /// The generator, if its screen is on.
    awg: Option<generator::View>,
    /// The device has a generator, or is taken for one that has.
    generator: bool,
    /// The frequency of what the output has, in Hz.
    frequency: u32,
    cursors: Cursors,
    /// The last arrow moved the cursors of the voltage, not those of
    /// the time.
    vertical: bool,
    /// The set of measurements that is shown, and the channel the keys
    /// act on: what the loop has of them.
    measure_set: u8,
    channel: usize,
    /// What the cursors of the frequency read in the spectrum.
    markers: Markers,
    /// Where `F4` put cursor A on a peak of the spectrum. While it is
    /// still there, `F4` goes on to the next lower peak; once it was
    /// moved otherwise, to the highest.
    peak_cursor: Option<i16>,
}

impl View {
    /// The frequency of the test signal, if that is what the output
    /// has: `None` with a generator.
    fn test_signal(&self) -> Option<u32> {
        (!self.generator).then_some(self.frequency)
    }
}

fn draw_battery(lcd: &mut Lcd, bars: &mut Bars, view: &View) {
    if let Some((_, external, charging)) = view.battery {
        bars.battery(
            lcd,
            bars::Battery {
                level: view.battery_level,
                low: view.battery_low && !external,
                charging,
            },
        );
    }
}

/// With the spectrum: its channel, if the capture on the screen reached
/// the end of the ADC's range in it (a byte of 0 or 255, as auto set
/// takes it). The spectrum of such a capture has harmonics that the
/// signal does not have, and a fundamental too low.
fn spectrum_clipped(settings: &fpga::Settings) -> Option<usize> {
    if !settings.fft() {
        return None;
    }
    let (_, capture) = fpga::shown()?;
    if !capture.settings.fft() {
        return None;
    }
    let channel = capture.settings.spectrum_channel();
    let stats = capture.channels[channel]?;
    (channel == settings.spectrum_channel() && (stats.min == u8::MIN || stats.max == u8::MAX))
        .then_some(channel)
}

/// Brings the status bar and the labels of the function keys up to date.
fn draw_bars(lcd: &mut Lcd, bars: &mut Bars, view: &View, settings: &fpga::Settings) {
    let plain = |text: Label, colour| Field {
        text,
        colour,
        outlined: false,
    };
    // "No FPGA" takes the field of CH1 too: without an FPGA there is no
    // capture, and the V/div of CH1 is the least of what is missing.
    bars.wide_state(
        lcd,
        view.meter.is_some() || view.awg.is_some() || !view.answered,
    );
    bars.spectrum(lcd, settings.fft());
    // The multimeter has none of the fields of the scope.
    if let Some(meter) = view.meter {
        let state = if meter.hold {
            plain(Label::of(format_args!("Hold")), ERROR)
        } else {
            plain(Label::of(format_args!("DMM")), GOOD)
        };
        bars.field(lcd, bars::STATE, state);
        for n in [bars::CH1, bars::CH2, bars::TIME, bars::TRIGGER] {
            bars.field(lcd, n, plain(Label::new(), TEXT));
        }
        draw_battery(lcd, bars, view);
        // The settings list draws its own.
        if view.focus != Focus::Menu {
            for (n, cell) in meter_keys(meter).into_iter().enumerate() {
                bars.cell(lcd, n, cell);
            }
        }
        return;
    }
    // Nor has the generator.
    if let Some(awg) = &view.awg {
        let state = if awg.limited {
            plain(Label::of(format_args!("Signal")), GOOD)
        } else if awg.settings.output {
            plain(Label::of(format_args!("AWG On")), GOOD)
        } else {
            plain(Label::of(format_args!("AWG Off")), ERROR)
        };
        bars.field(lcd, bars::STATE, state);
        for n in [bars::CH1, bars::CH2, bars::TIME, bars::TRIGGER] {
            bars.field(lcd, n, plain(Label::new(), TEXT));
        }
        draw_battery(lcd, bars, view);
        // The settings list draws its own.
        if view.focus != Focus::Menu {
            for (n, cell) in generator_keys(awg).into_iter().enumerate() {
                bars.cell(lcd, n, cell);
            }
        }
        return;
    }
    let state = if view.answered {
        let colour = match view.state {
            fpga::State::Stopped => ERROR,
            fpga::State::Waiting | fpga::State::Calibrating | fpga::State::Searching => TRIGGER,
            _ => GOOD,
        };
        plain(Label::of(format_args!("{}", view.state.name())), colour)
    } else {
        plain(Label::of(format_args!("No FPGA")), ERROR)
    };
    bars.field(lcd, bars::STATE, state);
    let clipped = spectrum_clipped(settings);
    for (channel, input) in settings.channels.iter().enumerate() {
        let text = if clipped == Some(channel) {
            // In place of the level: the user is to choose a larger
            // V/div, which the spectrum does not show otherwise.
            let text = Label::of(format_args!("Clipped {}", input.coupling.name()));
            if !bars.fits(bars::CH1, &text) {
                Label::of(format_args!("Clipped"))
            } else {
                text
            }
        } else if input.on && settings.fft() {
            // The level of the top of the grid, without the space
            // where the field is too short for it.
            let top = i32::from(settings.fft_reference);
            let db = (top + 50 * top.signum()) / 100;
            // Without the coupling if it does not fit even so, as
            // "Clipped": "-100dBVGND".
            let text = Label::of(format_args!("{} dBV {}", db, input.coupling.name()));
            let text = bars.squeezed(bars::CH1, text);
            if bars.fits(bars::CH1, &text) {
                text
            } else {
                Label::of(format_args!("{} dBV", db))
            }
        } else if settings.fft() {
            // The other channel is off with the spectrum: its field has
            // the dB/div of the grid.
            Label::of(format_args!("{} dB/div", settings.fft_scale))
        } else if input.on {
            let text = Label::of(format_args!(
                "{} {}",
                PerDivision(input.division_mv()),
                input.coupling.name()
            ));
            bars.squeezed(bars::CH1, text)
        } else {
            Label::of(format_args!("Off"))
        };
        let field = Field {
            text,
            colour: if clipped == Some(channel) {
                ERROR
            } else if settings.fft() && !input.on {
                TEXT
            } else {
                CHANNEL_COLOURS[channel]
            },
            outlined: view.focus == Focus::Channel(channel),
        };
        bars.field(lcd, [bars::CH1, bars::CH2][channel], field);
    }
    let text = if settings.fft() && settings.log_frequency {
        Label::of(format_args!("Log"))
    } else if settings.fft() {
        let division = HertzPerDivision(settings.axis().division_mhz());
        bars.squeezed(bars::TIME, Label::of(format_args!("{}", division)))
    } else {
        let text = Label::of(format_args!("{}", timebase::name(settings.timebase)));
        bars.squeezed(bars::TIME, text)
    };
    let time = Field {
        text,
        // Dim while the spectrum on the screen still has the frequencies
        // of another time base, as the grid and the cursors have.
        colour: if settings.fft() && settings.axis() != fpga::spectrum_axis(settings) {
            TEXT_DIM
        } else {
            TEXT
        },
        outlined: view.focus == Focus::Time,
    };
    bars.field(lcd, bars::TIME, time);
    // The edge as a stroke, and the level in the colour of its channel;
    // with the spectrum, on which neither is drawn, the sweep, and the
    // level in the label of `F1`.
    let slope = match settings.trigger.slope {
        fpga::Slope::Rising => '/',
        fpga::Slope::Falling => '\\',
        fpga::Slope::Either => 'X',
    };
    let level = Microvolts(settings.trigger_level_uv());
    let text = if settings.fft() {
        Label::of(format_args!("{}", settings.trigger.sweep.name()))
    } else {
        bars.squeezed(
            bars::TRIGGER,
            Label::of(format_args!("{} {}", slope, level)),
        )
    };
    let trigger = Field {
        text,
        colour: CHANNEL_COLOURS[settings.trigger_channel()],
        outlined: view.focus == Focus::Trigger,
    };
    bars.field(lcd, bars::TRIGGER, trigger);
    draw_battery(lcd, bars, view);

    if view.focus == Focus::Measure {
        for (n, cell) in measure_keys(view, settings).into_iter().enumerate() {
            bars.cell(lcd, n, cell);
        }
        return;
    }
    // The settings list draws its own.
    if view.focus == Focus::Menu {
        return;
    }
    let keys = function_keys(view.focus, settings);
    for (n, key) in keys.into_iter().enumerate() {
        bars.cell(lcd, n, key.map(|(cell, _)| cell));
    }
}

/// What the settings list tells about the device.
struct Info {
    mcu: Mcu,
    /// The outer `None` until the FPGA was asked.
    fpga: Option<Option<[u8; 8]>>,
    serial: Option<Serial>,
    /// How many of the factors the UFM has, `None` if it was not read.
    found: Option<Found>,
    /// Whether the FPGA answered the last time, and how its reads went.
    link: Option<(bool, fpga::Counters)>,
    /// How the last zero calibration went, and whether it ran on
    /// external power: at start, that of the one that is saved.
    zero: Option<(fpga::Zeroed, bool)>,
}

/// The share of the transfers to the FPGA that were not answered, in
/// hundredths of a percent, above which the row `Retried reads` says
/// `high`, and the transfers there have to be first. Up to 1 % was seen on a 2C72 ("One
/// transfer in two hundred is not answered" in `docs/quirks.md`), so
/// twice that.
const RETRIED_LIMIT: u64 = 200;
const RETRIED_TRANSFERS: u32 = 1000;

/// The values of the rows of the settings list.
fn menu_values(view: &View, info: &Info, settings: &fpga::Settings) -> [Label; menu::ROWS] {
    let mut values = [Label::new(); menu::ROWS];
    values[menu::BACKLIGHT] = Label::of(format_args!("{} %", backlight()));
    values[menu::BACKLIGHT_TIMER] = Label::of(format_args!(
        "{}",
        BACKLIGHT_TIMES[usize::from(backlight_timer())].0
    ));
    values[menu::AUTO_OFF] = Label::of(format_args!(
        "{}",
        POWER_OFF_TIMES[usize::from(auto_off())].0
    ));
    values[menu::SOUND] = Label::of(format_args!("{}", on_off(buzzer::sound())));
    values[menu::TEST_SIGNAL] = match view.test_signal() {
        Some(hz) => test_signal(hz),
        None => Label::of(format_args!("AWG")),
    };
    values[menu::PERSISTENCE] = Label::of(format_args!(
        "{}",
        PERSISTENCE[usize::from(persistence()) % PERSISTENCE.len()].0
    ));
    // With one channel; half of it for each of two. 250 MS/s is more
    // than any grade of the AD9288 is made for, see "At 125 MS/s a half
    // of the ADC leaves codes out" in `docs/quirks.md`.
    values[menu::RATE_LIMIT] = Label::of(format_args!("{}", settings.rate_limit.name()));
    values[menu::INTERLEAVE] = Label::of(format_args!("{}", on_off(settings.interleave)));
    values[menu::GATEWARE] = Label::of(format_args!(
        "{}",
        match (gateware::wanted(), gateware::restart_needed()) {
            (true, true) => "On after restart",
            (false, true) => "Off after restart",
            (true, false) if gateware::runs() => "On",
            (true, false) => "Not loaded",
            (false, false) => "Off",
        }
    ));
    // `Done on USB power` if the zero calibration ran on it.
    values[menu::ZERO] = match info.zero {
        Some((fpga::Zeroed::Done, external)) => Label::of(format_args!(
            "Done{}",
            if external { " on USB power" } else { "" },
        )),
        Some(_) => Label::of(format_args!("Failed")),
        None => Label::of(format_args!("Probes off, Enter")),
    };
    values[menu::FIRMWARE] = Label::of(format_args!("{}", crate::VERSION));
    values[menu::PROCESSOR] = Label::of(format_args!(
        "{}",
        match info.mcu.kind {
            Kind::St => "STM32",
            Kind::Arm => "Clone (ARM ID)",
            Kind::GigaDevice => "GigaDevice",
            Kind::NoJep106 => "Clone (no ID)",
        }
    ));
    // Byte 6 is what the stock firmware shows as `FPGA : V07`.
    values[menu::FPGA] = match (info.fpga, info.link) {
        (None, _) => Label::new(),
        (Some(None), _) | (_, Some((false, _))) => Label::of(format_args!("No answer")),
        (Some(Some(version)), _) => Label::of(format_args!("V{:02x}", version[6])),
    };
    values[menu::SERIAL] = match (info.fpga, &info.serial) {
        (None, _) => Label::new(),
        (_, Some(serial)) => Label::of(format_args!("{}", serial.as_str())),
        (_, None) => Label::of(format_args!("None")),
    };
    // Where the factors come from: the UFM, the copy in the flash of
    // the processor, or none, and then this firmware uses 1. See
    // `Calibration::found`.
    if info.fpga.is_some() {
        let source = |count: Option<Count>| match count {
            None => Label::of(format_args!("Not read")),
            Some(Count { found: 0, .. }) => Label::of(format_args!("None")),
            Some(Count { found, of, flash }) => {
                let from = if flash { "Flash" } else { "UFM" };
                if found == of {
                    Label::of(format_args!("{}", from))
                } else {
                    Label::of(format_args!("{}, {} of {}", from, found, of))
                }
            }
        };
        values[menu::GAIN] = source(info.found.map(|f| f.gain));
        values[menu::GENERATOR] = source(info.found.map(|f| f.generator));
        values[menu::MULTIMETER] = source(info.found.map(|f| f.multimeter));
    }
    if let Some((mv, external, charging)) = view.battery {
        values[menu::BATTERY] = Label::of(format_args!(
            "{}.{:03} V{}{}",
            mv / 1000,
            mv % 1000,
            if external { " USB" } else { "" },
            if charging { " charging" } else { "" }
        ));
    }
    if let Some((_, counters)) = info.link {
        values[menu::LINK] = Label::of(format_args!("{} / {}", counters.failed, counters.dropped));
        // In hundredths of a percent, of all transfers. About one in
        // two hundred is not answered at first: see "One transfer in two
        // hundred is not answered" in `docs/quirks.md`. More than
        // `RETRIED_LIMIT` is told as high, once there were enough
        // transfers to tell.
        let share = u64::from(counters.unanswered) * 10_000 / u64::from(counters.transfers.max(1));
        let verdict = if counters.transfers < RETRIED_TRANSFERS {
            ""
        } else if share > RETRIED_LIMIT {
            " (high)"
        } else {
            " (OK)"
        };
        values[menu::RETRIED] = Label::of(format_args!(
            "{}.{:02} %{}",
            share / 100,
            share % 100,
            verdict
        ));
    }
    values
}

/// Sets the backlight, 1 to 10.
fn set_backlight(lcd: &mut Lcd, steps: u8) {
    let steps = steps.clamp(1, BACKLIGHT_STEPS);
    BACKLIGHT.store(steps, Ordering::Relaxed);
    lcd.set_backlight(u32::from(steps) * lcd::BACKLIGHT_STEP);
}

/// Which of `count` choices a key of the settings list goes to from
/// `at`: `Left` and `Right` stop at the ends, `Enter` goes round.
fn step_choice(name: &str, at: u8, count: usize) -> u8 {
    let count = count as u8;
    match name {
        "Left" => at.saturating_sub(1),
        "Right" => (at + 1).min(count - 1),
        "Enter" => (at + 1) % count,
        _ => at,
    }
}

/// A key with the settings list open: `F1` turns the page, `Up` and
/// `Down` choose a setting, `Left`, `Right` and `Enter` change it.
fn menu_key(name: &str, menu: &mut Menu, lcd: &mut Lcd) -> Option<Command> {
    let steps = BACKLIGHT.load(Ordering::Relaxed);
    match name {
        "F1" => menu.turn(),
        "Up" => menu.step(false),
        "Down" => menu.step(true),
        _ => {}
    }
    // Nothing on the page `Info`.
    let row = menu.selected()?;
    match (name, row) {
        ("Left", menu::BACKLIGHT) => set_backlight(lcd, steps.saturating_sub(1)),
        ("Right", menu::BACKLIGHT) => set_backlight(lcd, steps + 1),
        ("Enter", menu::BACKLIGHT) => set_backlight(lcd, steps % BACKLIGHT_STEPS + 1),
        (_, menu::BACKLIGHT_TIMER) => BACKLIGHT_TIMER.store(
            step_choice(name, backlight_timer(), BACKLIGHT_TIMES.len()),
            Ordering::Relaxed,
        ),
        (_, menu::AUTO_OFF) => AUTO_OFF.store(
            step_choice(name, auto_off(), POWER_OFF_TIMES.len()),
            Ordering::Relaxed,
        ),
        ("Left" | "Right" | "Enter", menu::SOUND) => buzzer::set_sound(!buzzer::sound()),
        ("Left", menu::TEST_SIGNAL) => {
            return Some(Command::TestSignal {
                higher: false,
                round: false,
            });
        }
        ("Right", menu::TEST_SIGNAL) => {
            return Some(Command::TestSignal {
                higher: true,
                round: false,
            });
        }
        ("Enter", menu::TEST_SIGNAL) => {
            return Some(Command::TestSignal {
                higher: true,
                round: true,
            });
        }
        ("Left", menu::PERSISTENCE) => {
            PERSISTENCE_SET.store(persistence().saturating_sub(1), Ordering::Relaxed)
        }
        ("Right", menu::PERSISTENCE) => PERSISTENCE_SET.store(
            (persistence() + 1).min(PERSISTENCE.len() as u8 - 1),
            Ordering::Relaxed,
        ),
        ("Enter", menu::PERSISTENCE) => PERSISTENCE_SET.store(
            (persistence() + 1) % PERSISTENCE.len() as u8,
            Ordering::Relaxed,
        ),
        ("Left", menu::RATE_LIMIT) => {
            return Some(Command::RateLimit {
                slower: true,
                round: false,
            });
        }
        ("Right", menu::RATE_LIMIT) => {
            return Some(Command::RateLimit {
                slower: false,
                round: false,
            });
        }
        ("Enter", menu::RATE_LIMIT) => {
            return Some(Command::RateLimit {
                slower: false,
                round: true,
            });
        }
        ("Left" | "Right" | "Enter", menu::INTERLEAVE) => return Some(Command::Interleave),
        ("Left" | "Right" | "Enter", menu::GATEWARE) => {
            gateware::set_wanted(!gateware::wanted());
        }
        ("Enter", menu::ZERO) => return Some(Command::ZeroCalibration),
        // The first `Enter` asks, the second does it.
        ("Enter", menu::RESET) if menu.confirm_reset() => {
            gateware::set_wanted(false);
            return Some(Command::Reset);
        }
        _ => {}
    }
    None
}

/// What an arrow key or `Enter` does, with the list open or not, and
/// with the generator on the screen.
fn act(name: &str, view: &View, menu: &mut Option<Menu>, lcd: &mut Lcd) -> Option<Command> {
    match (menu, &view.awg) {
        (Some(menu), _) => menu_key(name, menu, lcd),
        // `Left` and `Right` change the number of the row that is
        // chosen.
        (None, Some(awg)) => match name {
            "Left" | "Right" => Some(Command::Generator(GeneratorSet::Step {
                parameter: awg.parameter(),
                up: name == "Right",
                step: awg.step_hz(),
            })),
            _ => None,
        },
        (None, None) => arrow(name, view.focus),
    }
}

/// How long a message that tells how something went stays. A key takes
/// it away sooner.
const MESSAGE_TIME: Duration = Duration::from_secs(3);

const SEARCHING: scope::Message = ["Searching for a signal...", ""];
const NO_SIGNAL: scope::Message = ["No signal was found.", "Check the probe and the input."];
const TURNS_OFF: scope::Message = [
    "The scope turns off in 10 s.",
    "Press any key to keep it on.",
];
const CALIBRATING: scope::Message = [
    "The zero calibration is running.",
    "Leave the inputs as they are.",
];
const CALIBRATED: scope::Message = ["The zero calibration is done.", ""];
const NOT_CALIBRATED: scope::Message = [
    "The zero calibration failed.",
    "Disconnect the probes and run it again.",
];
const UNCALIBRATED: scope::Message = [
    "The scope is not calibrated.",
    "Run Zero calibration in the settings.",
];
const NOT_LOADED: scope::Message = [
    "The open gateware was not loaded.",
    "The scope uses the original one.",
];
const RESTART: scope::Message = ["Turn the device off and on", "to change the FPGA gateware."];
/// How long `UNCALIBRATED` and `NOT_LOADED` stay at start, and `RESTART`.
const NOTICE_TIME: Duration = Duration::from_secs(8);
const BATTERY_EMPTY: scope::Message = ["The battery is empty.", "Connect the charger."];
const REMOTE_CONTROL: scope::Message = ["Remote control is active.", "The keys are locked."];

/// The sets of measurements the multi-function key goes through; none
/// at first.
pub const MEASURE_SETS: u8 = 6;
/// The measurements follow the captures no faster than this.
const MEASURE_PERIOD: Duration = Duration::from_millis(500);

/// The levels and what the edges tell of the captures that came since
/// the measurements were shown last, summed up for their means.
struct Average {
    /// The last of them. One taken with other settings begins anew:
    /// counts of another V/div do not add up.
    last: Option<fpga::Capture>,
    /// By channel: the sums of `Levels` and how many there were.
    levels: [([i64; 4], i64); 2],
    /// By channel: the sum of each of `Timing` and how many there were.
    timing: [[(u64, u32); 4]; 2],
}

impl Average {
    fn new() -> Self {
        Self {
            last: None,
            levels: [([0; 4], 0); 2],
            timing: [[(0, 0); 4]; 2],
        }
    }

    fn add(&mut self, capture: &fpga::Capture) {
        if self
            .last
            .is_some_and(|last| last.settings != capture.settings)
        {
            *self = Self::new();
        }
        self.last = Some(*capture);
        for (sums, levels) in self.levels.iter_mut().zip(capture.levels) {
            if let Some(l) = levels {
                for (sum, level) in sums.0.iter_mut().zip([l.min, l.max, l.mean, l.rms]) {
                    *sum += i64::from(level);
                }
                sums.1 += 1;
            }
        }
        for (sums, timing) in self.timing.iter_mut().zip(capture.timing) {
            if let Some(t) = timing {
                let values = [t.period, t.duty.map(u32::from), t.rise, t.fall];
                for (sum, value) in sums.iter_mut().zip(values) {
                    if let Some(value) = value {
                        *sum = (sum.0 + u64::from(value), sum.1 + 1);
                    }
                }
            }
        }
    }

    /// Adds the capture that `fpga` sent to the screen last, unless
    /// its number is `added`, that of the one added last. By itself,
    /// so that the capture is on the stack only meanwhile and not in
    /// the frame of `run`, which is under everything that is drawn.
    #[inline(never)]
    fn add_shown(&mut self, added: &mut Option<u32>) {
        if let Some((number, capture)) = fpga::shown()
            && added.replace(number) != Some(number)
        {
            self.add(&capture);
        }
    }

    /// The last capture with the means in the place of its own levels
    /// and timing, and a new beginning. `None` if none came.
    fn take(&mut self) -> Option<fpga::Capture> {
        let mut capture = self.last?;
        capture.levels = self.levels.map(|(sums, n)| {
            (n > 0).then(|| {
                let [min, max, mean, rms] = sums.map(|sum| (sum / n) as i32);
                fpga::Levels {
                    min,
                    max,
                    mean,
                    rms,
                }
            })
        });
        capture.timing = self.timing.map(|sums| {
            let [period, duty, rise, fall] =
                sums.map(|(sum, n)| (n > 0).then(|| (sum / u64::from(n)) as u32));
            Some(fpga::Timing {
                period,
                duty: duty.map(|d| d as u16),
                rise,
                fall,
            })
        });
        *self = Self::new();
        Some(capture)
    }
}

/// The two lines of measurements of a channel in a capture, by the set
/// chosen.
fn measure(
    set: u8,
    channel: usize,
    capture: Option<&fpga::Capture>,
    settings: &fpga::Settings,
) -> scope::Measurements {
    // The measurements of the samples mean little next to a spectrum:
    // the cursors read it.
    if set == 0 || settings.fft() {
        return None;
    }
    // The V/div the capture was taken with, and the probe as it is set
    // now: a capture that is held is not taken anew for another probe.
    let levels = capture.and_then(|c| {
        let input = fpga::Input {
            probe: settings.channels[channel].probe,
            ..c.settings.channels[channel]
        };
        c.levels[channel].map(|l| (l, input))
    });
    let volts = |name: &str, level: fn(&fpga::Levels) -> i32| match &levels {
        Some((l, input)) => {
            let mv = fpga::Levels::mv(level(l), input);
            Label::of(format_args!("{} {}", name, Volts(mv)))
        }
        None => Label::of(format_args!("{} --", name)),
    };
    let timing = capture.and_then(|c| c.timing[channel]);
    // A time in ps: hundredths of a sample, and a sample in ps.
    let ps = |samples: Option<u32>| {
        let period = capture?.settings.sample_period();
        Some(u64::from(samples?) * period / 100).filter(|&ps| ps > 0)
    };
    let time = |name: &str, samples: Option<u32>| match ps(samples) {
        Some(ps) => Label::of(format_args!(
            "{} {}",
            name,
            Si {
                value: ps,
                exponent: -12,
                unit: "s"
            }
        )),
        None => Label::of(format_args!("{} --", name)),
    };
    let period = timing.and_then(|t| t.period);
    let lines = match set {
        1 => [
            volts("Vpp", |l| l.max - l.min),
            match ps(period) {
                // In mHz.
                Some(ps) => Label::of(format_args!(
                    "Freq {}",
                    Si {
                        value: 1_000_000_000_000_000 / ps,
                        exponent: -3,
                        unit: "Hz"
                    }
                )),
                None => Label::of(format_args!("Freq --")),
            },
        ],
        2 => [volts("Max", |l| l.max), volts("Min", |l| l.min)],
        3 => [volts("Mean", |l| l.mean), time("Period", period)],
        4 => [
            volts("RMS", |l| l.rms),
            match timing.and_then(|t| t.duty) {
                Some(duty) => Label::of(format_args!("Duty {}.{} %", duty / 10, duty % 10)),
                None => Label::of(format_args!("Duty --")),
            },
        ],
        _ => [
            time("Rise", timing.and_then(|t| t.rise)),
            time("Fall", timing.and_then(|t| t.fall)),
        ],
    };
    Some((lines, channel))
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
            since: time::now(),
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
        crate::VERSION,
        mcu.kind,
        mcu.j_id
    );
    // As they were when the device was turned off, if that was saved.
    let saved = storage::settings();
    let mut settings = saved.map_or(fpga::Settings::START, |s| s.settings);
    // The channel the keys act on, or did before the time base.
    let mut channel = saved.map_or(0, |s| usize::from(s.channel));
    KEYS_CHANNEL.store(channel as u8, Ordering::Relaxed);
    let mut view = View {
        state: fpga::State::Waiting,
        answered: true,
        focus: Focus::Channel(channel),
        battery: None,
        battery_level: 0,
        battery_low: false,
        meter: None,
        awg: None,
        generator: false,
        frequency: fpga::generator().settings.frequency,
        cursors: saved.map_or(Cursors::START, |s| s.cursors),
        vertical: false,
        measure_set: saved.map_or(0, |s| s.measure),
        channel,
        markers: Markers::NONE,
        peak_cursor: None,
    };
    CURSORS.lock(|c| c.set(view.cursors));
    let mut bars = Bars::new(&mut lcd);
    draw_bars(&mut lcd, &mut bars, &view, &settings);
    let mut measure_set = view.measure_set;
    MEASURE_SET.store(measure_set, Ordering::Relaxed);
    PERSISTENCE_SET.store(saved.map_or(0, |s| s.persistence), Ordering::Relaxed);
    BACKLIGHT_TIMER.store(saved.map_or(0, |s| s.backlight_timer), Ordering::Relaxed);
    AUTO_OFF.store(saved.map_or(0, |s| s.auto_off), Ordering::Relaxed);
    let mut scope = Scope::new();
    scope.set_persistence(persistence());
    scope.set_overlay(overlay(&view, &settings));
    // Taken out here: `saved` would be kept in the task over the wait.
    let backlight = saved.map_or(BACKLIGHT_STEPS, |s| s.backlight);
    let mut redraws = Redraws::new();
    redraws.add(
        scope
            .draw(
                &mut lcd,
                &settings,
                channel,
                measure(measure_set, channel, None, &settings),
            )
            .await,
    );
    // Only now, so that the screen is not seen while it is drawn for the
    // first time.
    set_backlight(&mut lcd, backlight);
    // The captures since the measurements were made last, when that
    // was, and what they were made of: a capture with the means in it.
    let mut average = Average::new();
    let mut measured_at = time::now();
    // The channel of the spectrum, if its capture was clipped when the
    // status bar was drawn last.
    let mut clipped: Option<usize> = None;
    // And the frequencies of the spectrum that was on the screen then.
    let mut axis = fpga::spectrum_axis(&settings);
    let mut measured_of: Option<fpga::Capture> = None;
    // The number of the capture that was added to `average` last.
    let mut added: Option<u32> = None;
    let mut held: Option<Held> = None;
    let mut info = Info {
        mcu,
        fpga: None,
        serial: None,
        found: None,
        link: None,
        zero: None,
    };
    // Open while `view.focus` is `Focus::Menu`, which `before` was not.
    let mut menu: Option<Menu> = None;
    let mut before = view.focus;
    // The screen of the multimeter, while that is on, and what the keys
    // acted on before it was.
    let mut meter: Option<Meter> = None;
    let mut before_meter = view.focus;
    // The screen of the generator, while that is on.
    let mut awg: Option<generator::Screen> = None;
    // The message over the traces, and until when it stays: for good
    // if `None`, which is until what it tells of is over.
    let mut message: Option<(scope::Message, Option<Instant>)> = None;
    // What `scope` was told to show.
    let mut message_set: Option<scope::Message> = None;
    // The steps the zero calibration has done, for the bar under its
    // message.
    let mut progress = 0;
    // The list is to be closed: a message is to be seen over the traces.
    let mut close_list = false;
    let mut idle = Idle::new(time::now());

    loop {
        // A key that is held is in use, and so is a scope that searches
        // or calibrates.
        let now = time::now();
        if held.is_some() || locked() {
            idle.restart(now);
        }
        idle.set_limits(
            BACKLIGHT_TIMES[usize::from(backlight_timer())].1,
            POWER_OFF_TIMES[usize::from(auto_off())].1,
        );
        // The auto power off: the screen tells of it first, over the
        // traces and with the light on.
        let off_at = idle.off_at();
        let notice_at = off_at.map(|at| at - idle::NOTICE);
        let ending = notice_at.is_some_and(|at| at <= now);
        if ending != ENDING.swap(ending, Ordering::Relaxed) {
            println!(
                "auto power off: {}",
                if ending { "soon" } else { "not now" }
            );
            if ending {
                message = Some((TURNS_OFF, None));
                close_list = true;
                buzzer::beep();
            } else if message.is_some_and(|(text, _)| text == TURNS_OFF) {
                message = None;
            }
        }
        if off_at.is_some_and(|at| at <= now) {
            power::request_off();
        }
        // The backlight timer.
        let dims_at = idle.dims_at();
        let dim = !ending && dims_at.is_some_and(|at| at <= now);
        if dim != DIMMED.swap(dim, Ordering::Relaxed) {
            println!("backlight: {}", if dim { "dimmed" } else { "back" });
            if dim {
                lcd.set_backlight(lcd::BACKLIGHT_DIMMED);
            } else {
                set_backlight(&mut lcd, BACKLIGHT.load(Ordering::Relaxed));
            }
        }
        // When the next of these is due.
        let idle_wake = [dims_at, notice_at, off_at]
            .into_iter()
            .flatten()
            .filter(|&at| at > now)
            .min();
        if core::mem::take(&mut close_list) && menu.take().is_some() {
            view.focus = before;
            draw_bars(&mut lcd, &mut bars, &view, &settings);
            scope.invalidate();
            if let Some(meter) = &mut meter {
                meter.invalidate();
            }
            if let Some(awg) = &mut awg {
                awg.invalidate();
            }
            message_set = None;
            scope.set_message(None);
        }
        // The persistence, if the list or the remote control set
        // another: the next redraw has it.
        if scope.persistence() != persistence() {
            scope.set_persistence(persistence());
            if menu.is_none() && meter.is_none() && awg.is_none() {
                let measured = scope.measured();
                redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
            }
        }
        // What the cursors of the frequency read, at once when they
        // moved.
        if settings.fft() && view.markers.at != view.cursors.x {
            view.markers = Markers::take(&view.cursors, &settings);
        }
        // The cursors, if a key, a setting or the remote control made
        // them others.
        let cursors_now = overlay(&view, &settings);
        if scope.overlay() != cursors_now {
            scope.set_overlay(cursors_now);
            if menu.is_none() && meter.is_none() && awg.is_none() {
                let measured = scope.measured();
                redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
            }
        }
        // The remote mode may have ended without its event. While it is
        // on, its message is back when another is gone: that of an auto
        // set or a zero calibration the program asked for.
        if remote() {
            message = message.or(Some((REMOTE_CONTROL, None)));
        } else if message.is_some_and(|(text, _)| text == REMOTE_CONTROL) {
            message = None;
        }
        // The message, if it is another one now. Under the list it is
        // drawn when that is closed.
        let now = message.map(|(text, _)| text);
        let bar = (now == Some(CALIBRATING)).then_some(progress);
        if now != message_set || bar != scope.progress() {
            message_set = now;
            scope.set_message(now);
            scope.set_progress(bar);
            if menu.is_none() && meter.is_none() && awg.is_none() {
                let measured = scope.measured();
                redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
            }
        }
        // The list or the multimeter, whichever is where the traces
        // are, with the message over the multimeter.
        match (&mut menu, &mut meter, &mut awg) {
            (Some(menu), ..) => {
                menu.draw(&mut lcd, &menu_values(&view, &info, &settings));
                for (n, cell) in menu.cells().into_iter().enumerate() {
                    bars.cell(&mut lcd, n, cell);
                }
            }
            (None, Some(meter), _) => {
                meter.set_message(message_set);
                meter.draw(&mut lcd, &dmm::status());
            }
            (None, None, Some(awg)) => {
                awg.set_message(message_set);
                if let Some(view) = &view.awg {
                    awg.draw(&mut lcd, view);
                }
            }
            (None, None, None) => {}
        }
        let until = message.and_then(|(_, until)| until);
        let wake = [held.as_ref().map(|held| held.again), until, idle_wake]
            .into_iter()
            .flatten()
            .min();
        let event = match wake {
            Some(at) => match select(EVENTS.receive(), Timer::at(at)).await {
                Either::First(event) => Some(event),
                Either::Second(()) => None,
            },
            None => Some(EVENTS.receive().await),
        };
        let Some(event) = event else {
            if until.is_some_and(|until| until <= time::now()) {
                message = None;
            }
            if held.as_ref().is_some_and(|held| held.again > time::now()) {
                continue;
            }
            // The held key again, and sooner the longer it is held.
            if let Some(held) = &mut held {
                let name = keys::name(held.key);
                if view.focus == Focus::Measure {
                    let fast = held.since.elapsed() >= REPEAT_FASTER_AFTER;
                    cursor_key(name, &mut view, &settings, fast);
                    CURSORS.lock(|c| c.set(view.cursors));
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                } else if let Some(command) = act(name, &view, &mut menu, &mut lcd) {
                    // Lost if four are waiting already.
                    let _ = fpga::COMMANDS.try_send(command);
                }
                held.again = time::now()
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
                let row = scope.row();
                for y in (0..lcd::HEIGHT).rev() {
                    lcd.read_row(y, row);
                    for pixel in row.iter_mut() {
                        *pixel = pixel.to_le();
                    }
                    // SAFETY: two bytes are in every `u16`, and any
                    // byte is a `u8`.
                    let bytes = unsafe { row.align_to::<u8>().1 };
                    // A host that does not take a row will not take the
                    // rest either, and the screen stands still for it.
                    if !port::reply(bytes).await {
                        break;
                    }
                }
                SCREEN_SENT.signal(());
            }
            Event::Backlight(steps) => {
                set_backlight(&mut lcd, steps);
                idle.restart(time::now());
            }
            Event::Wake => idle.restart(time::now()),
            // Drawn at the top of the loop. The multimeter is before
            // the generator if both say that they are on, which is so
            // for a moment when one takes the place of the other.
            Event::Meter | Event::Generator => {
                let status = dmm::status();
                let generator = fpga::generator();
                view.generator = generator.present;
                view.frequency = generator.settings.frequency;
                view.meter = status.on.then_some(MeterView {
                    function: status.function,
                    hold: status.hold,
                    relative: status.relative,
                    chosen: meter.as_ref().and_then(Meter::chosen),
                });
                let last = view.awg;
                view.awg = (generator.on && !status.on).then(|| generator::View {
                    settings: generator.settings,
                    limited: !generator.present,
                    row: last.map_or(0, |last| last.row),
                    step: last.map_or(GENERATOR_STEP, |last| last.step),
                });
                let (to_meter, to_awg) = (view.meter.is_some(), view.awg.is_some());
                if to_meter == meter.is_some() && to_awg == awg.is_some() {
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                    continue;
                }
                // The list is closed for it.
                if menu.take().is_some() {
                    view.focus = before;
                }
                if meter.is_none() && awg.is_none() {
                    before_meter = view.focus;
                }
                meter = to_meter.then(Meter::new);
                awg = to_awg.then(generator::Screen::new);
                held = None;
                if to_meter || to_awg {
                    view.focus = if to_meter { Focus::Meter } else { Focus::Awg };
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                } else {
                    view.focus = before_meter;
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                    scope.invalidate();
                    redraws.add(
                        scope
                            .draw(
                                &mut lcd,
                                &settings,
                                channel,
                                measure(measure_set, channel, measured_of.as_ref(), &settings),
                            )
                            .await,
                    );
                }
            }
            // Set at the top of the loop.
            Event::Persistence => {}
            // Drawn at the top of the loop.
            Event::Cursors => {
                view.cursors = cursors();
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            // The settings of the scope came as `Event::Settings`.
            Event::Reset => {
                measure_set = 0;
                view.measure_set = 0;
                MEASURE_SET.store(0, Ordering::Relaxed);
                PERSISTENCE_SET.store(0, Ordering::Relaxed);
                view.cursors = Cursors::START;
                CURSORS.lock(|c| c.set(view.cursors));
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            // Drawn at the top of the loop.
            Event::Progress(steps) => progress = steps,
            Event::Calibrated(zeroed) => {
                LOCKED.store(false, Ordering::Relaxed);
                info.zero = Some((zeroed, crate::usb::external_power()));
                let text = match zeroed {
                    fpga::Zeroed::Done => CALIBRATED,
                    fpga::Zeroed::Failed => NOT_CALIBRATED,
                };
                message = Some((text, Some(time::now() + MESSAGE_TIME)));
            }
            Event::Uncalibrated => info.zero = None,
            Event::AutoSet(ok) => {
                LOCKED.store(false, Ordering::Relaxed);
                message = (!ok).then(|| (NO_SIGNAL, Some(time::now() + MESSAGE_TIME)));
            }
            // Over the traces: the list is closed for it.
            Event::BatteryEmpty | Event::Remote => {
                if matches!(event, Event::BatteryEmpty) {
                    message = Some((BATTERY_EMPTY, None));
                    idle.restart(time::now());
                } else if remote() {
                    message = Some((REMOTE_CONTROL, None));
                    // No capture comes to the screen until the mode
                    // ends: those of before it are not to be in the
                    // measurements of then.
                    average = Average::new();
                } else {
                    if message.is_some_and(|(text, _)| text == REMOTE_CONTROL) {
                        message = None;
                    }
                    continue;
                }
                close_list = true;
            }
            Event::FpgaStatus { status, counters } => {
                info.link = Some((status.is_some(), counters));
            }
            Event::Battery {
                mv,
                external,
                charging,
            } => {
                let shown = view.battery.map(|_| view.battery_level);
                let steps = battery_steps(mcu.kind);
                view.battery_level = battery_level(mv, shown, steps);
                view.battery_low = mv < steps.low;
                view.battery = Some((mv, external, charging));
                idle.supply(external, time::now());
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            Event::Gateware(version) => {
                info.fpga = Some(version);
                if gateware::not_loaded() {
                    message = Some((NOT_LOADED, Some(time::now() + NOTICE_TIME)));
                }
            }
            Event::Fpga {
                version,
                serial,
                found,
                zero,
            } => {
                info.fpga = Some(version);
                info.serial = serial;
                info.found = found;
                match zero {
                    fpga::SavedZero::Missing => {
                        if message.is_none() {
                            message = Some((UNCALIBRATED, Some(time::now() + NOTICE_TIME)));
                        }
                    }
                    fpga::SavedZero::External => {
                        info.zero = Some((fpga::Zeroed::Done, true));
                    }
                    fpga::SavedZero::Battery | fpga::SavedZero::Unknown => {
                        info.zero = Some((fpga::Zeroed::Done, false));
                    }
                }
                view.answered = version.is_some();
                draw_bars(&mut lcd, &mut bars, &view, &settings);
            }
            Event::State(new) => {
                match new {
                    fpga::State::Searching => message = Some((SEARCHING, None)),
                    fpga::State::Calibrating => {
                        progress = 0;
                        message = Some((CALIBRATING, None));
                    }
                    _ => {}
                }
                // Until `Event::AutoSet` or `Event::Calibrated`, which
                // always comes. Not when the key is pressed: `fpga` may
                // drop its command. The list would hide the message.
                if let fpga::State::Searching | fpga::State::Calibrating = new {
                    LOCKED.store(true, Ordering::Relaxed);
                    held = None;
                    close_list = true;
                }
                // A new run begins without what the last one left.
                if view.state == fpga::State::Stopped {
                    scope.clear_persistence();
                }
                view.state = new;
                draw_bars(&mut lcd, &mut bars, &view, &settings);
                // The overlay is drawn with them at the top of the loop.
                if new == fpga::State::Stopped && settings.fft() {
                    view.markers = Markers::take(&view.cursors, &settings);
                }
                // Of the captures that came since the last ones, which
                // stay when stopped.
                if let Some(mean) = average.take()
                    && menu.is_none()
                    && meter.is_none()
                    && awg.is_none()
                {
                    measured_of = Some(mean);
                    measured_at = time::now();
                    let measured = measure(measure_set, channel, measured_of.as_ref(), &settings);
                    redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
                }
            }
            // The list is where the traces are while it is open.
            Event::Capture => {
                // Once: two events may tell of the same capture, when
                // the next one came before the first event was read.
                average.add_shown(&mut added);
                // The sign of a clipped spectrum, when it came or went,
                // and the colour of Hz/div, when the spectrum has another
                // sample rate.
                let now = (spectrum_clipped(&settings), fpga::spectrum_axis(&settings));
                if now != (clipped, axis) {
                    (clipped, axis) = now;
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                }
                let stopped = view.state == fpga::State::Stopped;
                if stopped && settings.fft() {
                    view.markers = Markers::take(&view.cursors, &settings);
                }
                if menu.is_none() && meter.is_none() && awg.is_none() {
                    // Numbers that change 30 times a second cannot be
                    // read, and take time to draw: the mean of the
                    // captures of half a second is shown. While stopped
                    // each is measured, since no other may come; not if
                    // the event before was of the same capture.
                    let measured = if measured_at.elapsed() >= MEASURE_PERIOD
                        || stopped && average.last.is_some()
                    {
                        measured_at = time::now();
                        measured_of = average.take();
                        if settings.fft() {
                            view.markers = Markers::take(&view.cursors, &settings);
                            scope.set_overlay(overlay(&view, &settings));
                        }
                        measure(measure_set, channel, measured_of.as_ref(), &settings)
                    } else {
                        scope.measured()
                    };
                    redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
                }
            }
            Event::Settings(new) => {
                settings = new;
                draw_bars(&mut lcd, &mut bars, &view, &settings);
                // The marks, if they are others now.
                if menu.is_none() && meter.is_none() && awg.is_none() {
                    redraws.add(
                        scope
                            .draw(
                                &mut lcd,
                                &settings,
                                channel,
                                measure(measure_set, channel, measured_of.as_ref(), &settings),
                            )
                            .await,
                    );
                }
            }
            // Keys are printed on the console by the scan.
            Event::Key { key, down } => {
                let mut name = keys::name(key);
                if down {
                    idle.restart(time::now());
                } else {
                    if held.as_ref().is_some_and(|held| held.key == key) {
                        held = None;
                    }
                    continue;
                }
                if locked() {
                    continue;
                }
                held = None;
                // Any key but `Enter` takes back a reset that was asked
                // for, `Run/Stop` and those the list does not use too.
                if name != "Enter"
                    && let Some(menu) = &mut menu
                {
                    menu.cancel_reset();
                }
                // Read by now.
                if message.is_some_and(|(_, until)| until.is_some()) {
                    message = None;
                }
                // The scope, the multimeter or the generator: `dmm` and
                // `fpga` tell when it is so. The multimeter takes the
                // place of the generator by itself.
                if let "DMM" | "Scope" | "AWG" = name {
                    // `DMM` closes the window in which a function is
                    // chosen, as `F4` does.
                    if let Some(screen) = &mut meter
                        && let Some(meter_view) = &mut view.meter
                    {
                        screen.close_chooser();
                        meter_view.chosen = None;
                        draw_bars(&mut lcd, &mut bars, &view, &settings);
                    }
                    let _ = dmm::COMMANDS.try_send(dmm::Request {
                        command: dmm::Command::On(name == "DMM"),
                        remote: false,
                    });
                    if name != "DMM" {
                        let mode = GeneratorSet::Mode(name == "AWG");
                        let _ = fpga::COMMANDS.try_send(Command::Generator(mode));
                    }
                    // The key of what is on the screen closes the settings
                    // list as `Menu` does, further down. That of another
                    // closes it when its screen comes, at `Event::Meter`.
                    let shown = match (&meter, &awg) {
                        (Some(_), _) => "DMM",
                        (None, Some(_)) => "AWG",
                        (None, None) => "Scope",
                    };
                    if menu.is_none() || name != shown {
                        continue;
                    }
                    name = "Menu";
                }
                // The keys of the generator: `Up` and `Down` choose a
                // row, `Left` and `Right`, further down, change it. The
                // settings list has its own keys.
                if menu.is_none()
                    && let Some(awg) = &mut view.awg
                {
                    let rows = awg.parameters().len();
                    let steps = crate::awg::FREQUENCY_STEPS.len();
                    let frequency = awg.parameter() == crate::awg::Parameter::Frequency;
                    let set = match name {
                        "Up" => {
                            awg.row = (awg.row.min(rows - 1) + rows - 1) % rows;
                            None
                        }
                        "Down" => {
                            awg.row = (awg.row.min(rows - 1) + 1) % rows;
                            None
                        }
                        "F1" | "Run/Stop" if !awg.limited => Some(GeneratorSet::Output(None)),
                        "F2" if !awg.limited => Some(GeneratorSet::Wave(None)),
                        "F3" => {
                            awg.step = (awg.step + 1) % steps;
                            None
                        }
                        "Enter" if frequency => {
                            awg.step = (awg.step + 1) % steps;
                            None
                        }
                        _ => None,
                    };
                    if let Some(set) = set {
                        let _ = fpga::COMMANDS.try_send(Command::Generator(set));
                    }
                    if let "Left" | "Right" | "Menu" = name {
                    } else {
                        // The label of the step, if that is another.
                        draw_bars(&mut lcd, &mut bars, &view, &settings);
                        continue;
                    }
                }
                // The keys of the multimeter. The settings list, when it
                // is open, has the keys it has with the scope.
                if let Some(screen) = &mut meter
                    && menu.is_none()
                {
                    let status = dmm::status();
                    let function = |function| Some(dmm::Command::Function(function));
                    let command = if let Some(chooser) = screen.chooser() {
                        // The window in which a function is chosen:
                        // the function is set once, when it is
                        // applied. `Menu` closes it for the list.
                        match name {
                            "Up" | "Down" | "Left" | "Right" => {
                                chooser.step(name);
                                None
                            }
                            "Enter" | "F1" => {
                                let chosen = chooser.selected();
                                screen.close_chooser();
                                (chosen != status.function)
                                    .then_some(dmm::Command::Function(chosen))
                            }
                            "F4" | "Menu" => {
                                screen.close_chooser();
                                None
                            }
                            _ => None,
                        }
                    } else {
                        match name {
                            "F1" | "Up" | "Down" => {
                                screen.open_chooser(status.function);
                                None
                            }
                            "F2" => meter_other(status.function).and_then(function),
                            "F3" => Some(dmm::Command::Relative(!status.relative)),
                            "F4" => Some(dmm::Command::ResetStatistics),
                            "Run/Stop" => Some(dmm::Command::Hold(!status.hold)),
                            _ => None,
                        }
                    };
                    // The labels of the keys, which are others while the
                    // window is open.
                    let chosen = screen.chosen();
                    if let Some(meter_view) = &mut view.meter
                        && meter_view.chosen != chosen
                    {
                        meter_view.chosen = chosen;
                        draw_bars(&mut lcd, &mut bars, &view, &settings);
                    }
                    // Lost if two are waiting already: a function takes
                    // a second to be set.
                    if let Some(command) = command {
                        let request = dmm::Request {
                            command,
                            remote: false,
                        };
                        let _ = dmm::COMMANDS.try_send(request);
                    }
                    if name != "Menu" {
                        continue;
                    }
                }
                // What the keys acted on when this one went down.
                let was = view.focus;
                let focus = match (name, view.focus) {
                    // Of the scope, which is not on the screen.
                    ("Channel" | "Time" | "Trig" | "Multi", focus)
                        if meter.is_some() || awg.is_some() =>
                    {
                        focus
                    }
                    // `Channel` again is the other channel.
                    ("Channel", Focus::Channel(_)) => {
                        channel = 1 - channel;
                        KEYS_CHANNEL.store(channel as u8, Ordering::Relaxed);
                        view.channel = channel;
                        Focus::Channel(channel)
                    }
                    ("Channel", _) => Focus::Channel(channel),
                    ("Time", _) => Focus::Time,
                    ("Trig", _) => Focus::Trigger,
                    // The multi-function key again is the next set of
                    // measurements, further down.
                    ("Multi", _) => Focus::Measure,
                    // `Menu` again closes the list.
                    ("Menu", Focus::Menu) => before,
                    ("Menu", focus) => {
                        before = focus;
                        Focus::Menu
                    }
                    (_, focus) => focus,
                };
                if focus != view.focus {
                    view.focus = focus;
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                    if focus == Focus::Menu {
                        menu = Some(Menu::open());
                    } else {
                        // The traces again where the list was, if it
                        // was open; if not, the channel the keys act on
                        // over the other.
                        if let Some(menu) = menu.take() {
                            if menu.restart_needed() {
                                message = Some((RESTART, Some(time::now() + NOTICE_TIME)));
                            }
                            scope.invalidate();
                            if let Some(meter) = &mut meter {
                                meter.invalidate();
                            }
                            if let Some(awg) = &mut awg {
                                awg.invalidate();
                            }
                        }
                        if meter.is_none() && awg.is_none() {
                            // With the outline of the boxes, or
                            // without it.
                            scope.set_overlay(overlay(&view, &settings));
                            redraws.add(
                                scope
                                    .draw(
                                        &mut lcd,
                                        &settings,
                                        channel,
                                        measure(
                                            measure_set,
                                            channel,
                                            measured_of.as_ref(),
                                            &settings,
                                        ),
                                    )
                                    .await,
                            );
                        }
                    }
                }
                let command = match name {
                    "Run/Stop" => Some(Command::RunStop),
                    // The traces are not shown with the list open.
                    "Auto" if menu.is_none() => Some(Command::AutoSet),
                    // The next set of measurements, as `F4` says.
                    // With the spectrum, cursor A on the highest peak, and
                    // again on the next lower one.
                    "F4" if was == Focus::Measure && settings.fft() => {
                        let a = view.cursors.x[0];
                        let after =
                            (view.peak_cursor == Some(a)).then_some((a - cursors::X_MIN) as usize);
                        if let Some((first, last)) = fpga::next_peak(after) {
                            // The column of the peak between the bins if
                            // it is in the run, the middle if not.
                            let axis = fpga::spectrum_axis(&settings);
                            let column = fpga::shown()
                                .and_then(|(_, c)| c.peak)
                                .and_then(|p| axis.column(p.mhz))
                                .map(|c| c as usize)
                                .filter(|c| (first..=last).contains(c))
                                .unwrap_or((first + last) / 2);
                            let cursors = &mut view.cursors;
                            cursors.x[0] = column as i16 + cursors::X_MIN;
                            view.peak_cursor = Some(cursors.x[0]);
                            cursors.mode = match cursors.mode {
                                cursors::Mode::Off | cursors::Mode::Time => cursors::Mode::Time,
                                _ => cursors::Mode::Both,
                            };
                            view.vertical = false;
                        }
                        None
                    }
                    "Multi" if was == Focus::Measure && settings.fft() => None,
                    "Multi" | "F4" if was == Focus::Measure => {
                        measure_set = (measure_set + 1) % MEASURE_SETS;
                        MEASURE_SET.store(measure_set, Ordering::Relaxed);
                        view.measure_set = measure_set;
                        let measured =
                            measure(measure_set, channel, measured_of.as_ref(), &settings);
                        redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
                        None
                    }
                    "Multi" => None,
                    "F1" if was == Focus::Measure => {
                        view.cursors.mode = view.cursors.mode.next();
                        None
                    }
                    "F2" if was == Focus::Measure => {
                        if view.cursors.mode != cursors::Mode::Off {
                            view.cursors.moved = view.cursors.moved.next();
                        }
                        None
                    }
                    // The other channel, as `Channel` chooses it: it is
                    // drawn over the first, and measured.
                    "F3" if was == Focus::Measure && settings.fft() => None,
                    "F3" if was == Focus::Measure => {
                        channel = 1 - channel;
                        KEYS_CHANNEL.store(channel as u8, Ordering::Relaxed);
                        view.channel = channel;
                        scope.set_overlay(overlay(&view, &settings));
                        let measured =
                            measure(measure_set, channel, measured_of.as_ref(), &settings);
                        redraws.add(scope.draw(&mut lcd, &settings, channel, measured).await);
                        None
                    }
                    "Up" | "Down" | "Left" | "Right" | "Enter" if was == Focus::Measure => {
                        if name != "Enter" {
                            let now = time::now();
                            held = Some(Held {
                                key,
                                since: now,
                                again: now + REPEAT_AFTER,
                            });
                        }
                        cursor_key(name, &mut view, &settings, false);
                        None
                    }
                    // The spectrum of the other channel, which the keys
                    // act on after it.
                    "F2" if settings.fft() && matches!(was, Focus::Channel(_)) => {
                        channel = 1 - settings.spectrum_channel();
                        KEYS_CHANNEL.store(channel as u8, Ordering::Relaxed);
                        view.channel = channel;
                        view.focus = Focus::Channel(channel);
                        Some(Command::FftSource)
                    }
                    // With the settings list open, `act` has them.
                    "F1" | "F2" | "F3" | "F4" if menu.is_none() => {
                        let n = usize::from(name.as_bytes()[1] - b'1');
                        function_keys(view.focus, &settings)
                            .into_iter()
                            .nth(n)
                            .flatten()
                            .and_then(|(_, command)| command)
                    }
                    "Up" | "Down" | "Left" | "Right" => {
                        let now = time::now();
                        held = Some(Held {
                            key,
                            since: now,
                            again: now + REPEAT_AFTER,
                        });
                        act(name, &view, &mut menu, &mut lcd)
                    }
                    _ => act(name, &view, &mut menu, &mut lcd),
                };
                if let Some(command) = command {
                    // Lost if four are waiting already.
                    let _ = fpga::COMMANDS.try_send(command);
                }
                // The labels of the cursors, and what the remote
                // control is told of them.
                if view.focus == Focus::Measure {
                    CURSORS.lock(|c| c.set(view.cursors));
                    draw_bars(&mut lcd, &mut bars, &view, &settings);
                }
            }
        }
    }
}
