//! The multimeter: a CS7721, a meter chip of the FS9721-LP3 kind that
//! measures by itself. See `docs/dmm.md`.
//!
//! The processor chooses the function of the chip and "presses" its keys
//! through two shift registers, which switch the input path too, and
//! reads the segments of the LCD the chip would drive from its serial
//! output: USART2, PA3, 2400 baud, 14 bytes a frame, about three frames
//! a second. Nothing is sent to the chip. While the multimeter is on, a
//! square wave of TIM1 is on PB15, which the stock firmware has there
//! then; what it feeds is not known.
//!
//! The order of the writes and the waits between them are those of the
//! stock firmware, function by function: what the outputs of the second
//! register switch is not known, so nothing else is written to it.

use core::cell::{Cell, RefCell};
use core::fmt;
use core::sync::atomic::{AtomicU16, AtomicU32, Ordering};

use embassy_futures::select::{Either, select};
use embassy_stm32::Peri;
use embassy_stm32::gpio::{AfType, Flex, Level, Output, OutputType, Speed};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::pac;
use embassy_stm32::peripherals::{PA3, PB0, PB15, PC4, PE0, PE6, USART2};
use embassy_stm32::usart::{Config, UartRx};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::channel::Channel;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Timer, with_timeout};

use crate::fpga;
use crate::println;
use crate::ui;

/// Bytes of a frame. The high nibble of each is its number, from 1.
pub const FRAME: usize = 14;
pub type Frame = [u8; FRAME];

/// Without a frame for this long the chip is started anew. It sends
/// three a second.
const SILENCE: Duration = Duration::from_millis(2000);
/// How often in a row it is started anew before it is left alone.
const RESTARTS: u8 = 3;
/// How long the frame is waited for that tells whether a current
/// function is at AC or DC.
const FRESH: Duration = Duration::from_millis(1500);

/// Register A: the function code of the chip, its `SELECT` key and the
/// key or reset that is pulsed when the multimeter is entered, both low
/// active. Bits 0 and 5 are never changed.
const A_FUNCTION: u8 = 0x1e;
const A_SELECT: u8 = 0x40;
const A_ENTER: u8 = 0x80;
/// Register B: the input path. Bit 0 is never changed.
const B_PATH: u8 = 0xfe;

/// The compare value of the stock firmware for the wave, of its period
/// of 651.
const WAVE_HALF: u32 = 300;
const WAVE_PERIOD: u32 = 651;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Function {
    DcV,
    AcV,
    DcMv,
    Resistance,
    Continuity,
    Diode,
    Capacitance,
    DcA,
    AcA,
    DcMa,
    AcMa,
}

impl Function {
    /// The power of ten of the least step of its readings in any range,
    /// in V, A, ohm or F.
    fn exponent(self) -> i32 {
        match self {
            Function::Resistance | Function::Continuity => -3,
            Function::Capacitance => -12,
            _ => -6,
        }
    }
}

/// What setting a function is made of.
#[derive(Clone, Copy)]
enum Step {
    /// The function code, bits 4 to 1 of register A.
    A(u8),
    /// The input path, bits 7 to 1 of register B.
    B(u8),
    /// In ms.
    Wait(u16),
    /// A press of the `SELECT` key of the chip.
    Select,
}

impl Function {
    /// In the order they are saved in: add at the end only.
    pub const ALL: [Function; 11] = [
        Function::DcV,
        Function::AcV,
        Function::DcMv,
        Function::Resistance,
        Function::Continuity,
        Function::Diode,
        Function::Capacitance,
        Function::DcA,
        Function::AcA,
        Function::DcMa,
        Function::AcMa,
    ];

    /// Which of `ALL` it is.
    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|&f| f == self).unwrap_or(0) as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            Function::DcV => "DC V",
            Function::AcV => "AC V",
            Function::DcMv => "DC mV",
            Function::Resistance => "Resistance",
            Function::Continuity => "Continuity",
            Function::Diode => "Diode",
            Function::Capacitance => "Capacitance",
            Function::DcA => "DC A",
            Function::AcA => "AC A",
            Function::DcMa => "DC mA",
            Function::AcMa => "AC mA",
        }
    }

    /// As the stock firmware sets it, see "Mode selection" in
    /// `docs/dmm.md`: `0x0802a9b4` and the functions around it.
    fn steps(self) -> &'static [Step] {
        use Step::{A, B, Select, Wait};
        match self {
            Function::DcV => &[A(0x14), Wait(50), B(0xce), Wait(50), B(0xc0), Wait(50)],
            Function::AcV => &[A(0x12), Wait(50), B(0xce), Wait(100), B(0xc0), Wait(50)],
            Function::DcMv => &[A(0x16), Wait(50), B(0xce), Wait(100), B(0x3e), Wait(50)],
            Function::Resistance => &[
                A(0x0e),
                Wait(300),
                B(0x30),
                Wait(100),
                B(0x3e),
                Wait(50),
                A(0x1a),
                Wait(50),
            ],
            Function::Continuity => &[
                A(0x0e),
                Wait(300),
                B(0x30),
                Wait(100),
                B(0x3e),
                Wait(50),
                A(0x1a),
                Wait(50),
                Select,
                Wait(100),
                Select,
            ],
            Function::Diode => &[
                A(0x0e),
                Wait(300),
                B(0x30),
                Wait(100),
                B(0x3e),
                Wait(50),
                A(0x1a),
                Wait(50),
                Select,
            ],
            Function::Capacitance => &[A(0x0e), Wait(100), B(0x30), Wait(100), B(0x3e), Wait(100)],
            // The input path stays as it is for the current.
            Function::DcA | Function::AcA => &[A(0x10), Wait(750)],
            Function::DcMa | Function::AcMa => &[A(0x1c), Wait(750)],
        }
    }

    /// Whether it is to be AC, for the functions where the `SELECT` key
    /// of the chip chooses between AC and DC.
    fn selects_ac(self) -> Option<bool> {
        match self {
            Function::DcA | Function::DcMa => Some(false),
            Function::AcA | Function::AcMa => Some(true),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Unit {
    None,
    Volt,
    Ampere,
    Ohm,
    Farad,
    Hertz,
    Percent,
}

impl Unit {
    pub fn name(self) -> &'static str {
        match self {
            Unit::None => "",
            Unit::Volt => "V",
            Unit::Ampere => "A",
            Unit::Ohm => "Ohm",
            Unit::Farad => "F",
            Unit::Hertz => "Hz",
            Unit::Percent => "%",
        }
    }
}

/// What a frame shows.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Reading {
    /// The four digits as a number; `None` if they show `L`, which is
    /// more than the range holds or an open input.
    pub digits: Option<u16>,
    pub negative: bool,
    /// How many of the digits are behind the decimal point.
    pub decimals: u8,
    /// The power of ten of the prefix of the unit: -9 for n to 6 for M.
    pub prefix: i8,
    pub unit: Unit,
    pub ac: bool,
    pub dc: bool,
    /// The chip chooses the range.
    pub auto: bool,
    pub diode: bool,
    pub continuity: bool,
    /// The supply of the chip is low, by its own measure.
    pub low_battery: bool,
}

/// A digit from its seven segments, as the stock firmware knows them
/// (`0x0802815c`); 10 is `L`, 11 a digit that is blank.
fn digit(first: u8, second: u8) -> Option<u8> {
    match first & 7 | (second & 0x0f) << 4 {
        SEGMENTS_L => Some(10),
        0x00 => Some(11),
        segments => SEGMENTS
            .iter()
            .position(|&digit| digit == segments)
            .map(|digit| digit as u8),
    }
}

/// The segments of the digits 0 to 9 and of `L` as a frame has them:
/// the low nibble of the first byte of a digit without its bit 3, and
/// the low nibble of the second in the high one.
pub const SEGMENTS: [u8; 10] = [0xd7, 0x50, 0xb5, 0xf1, 0x72, 0xe3, 0xe7, 0x51, 0xf7, 0xf3];
pub const SEGMENTS_L: u8 = 0x86;

/// The most the four digits show.
const DIGITS_MOST: i64 = 9999;

/// The factors of the current ranges, in 1/1024: of A, of DC mA and of
/// AC mA. See "Current ranges are rescaled by the MCU" in `docs/dmm.md`.
static FACTORS: [AtomicU16; 3] = [
    AtomicU16::new(1024),
    AtomicU16::new(1024),
    AtomicU16::new(1024),
];

/// Sets the factors of the current ranges, from the calibration.
pub fn set_factors(factors: [u16; 3]) {
    for (factor, value) in FACTORS.iter().zip(factors) {
        factor.store(value, Ordering::Relaxed);
    }
}

/// A number of ten to the power of `exponent`, as `Reading::value`
/// gives it.
pub type Value = (i32, i32);

/// A value as a number of ten to the power of `exponent`, which is not
/// above its own by more than the digits of a 64 bit number allow.
fn scaled((value, own): Value, exponent: i32) -> i64 {
    let value = i64::from(value);
    match own - exponent {
        0 => value,
        up @ 1..=14 => value * 10i64.pow(up as u32),
        15.. => value.signum() * i64::MAX / 2,
        down => {
            let by = 10i64.pow(down.unsigned_abs().min(18));
            (value.abs() + by / 2) / by * value.signum()
        }
    }
}

/// The readings since the function was set, the relative mode was changed
/// or they were reset; those that are over the range are not in it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Statistics {
    pub count: u32,
    pub min: Value,
    pub max: Value,
    /// In ten to the power of `exponent`, the least step of the
    /// function, so that a change of the range loses nothing.
    sum: i64,
    exponent: i32,
}

impl Statistics {
    /// `exponent` is that of the function, `Function::exponent`.
    fn add(was: Option<Self>, value: Value, exponent: i32) -> Self {
        let was = was.unwrap_or(Self {
            count: 0,
            min: value,
            max: value,
            sum: 0,
            exponent,
        });
        Self {
            count: was.count.saturating_add(1),
            min: if less(value, was.min) { value } else { was.min },
            max: if less(was.max, value) { value } else { was.max },
            sum: was.sum.saturating_add(scaled(value, was.exponent)),
            exponent: was.exponent,
        }
    }

    /// The mean as a number of a power of ten, with three digits more
    /// than the least step has.
    pub fn mean(&self) -> (i64, i32) {
        let count = i64::from(self.count.max(1));
        let (whole, rest) = (self.sum / count, self.sum % count);
        (
            whole
                .saturating_mul(1000)
                .saturating_add(rest * 1000 / count),
            self.exponent - 3,
        )
    }
}

/// Whether `a` is less than `b`.
fn less(a: Value, b: Value) -> bool {
    let exponent = a.1.min(b.1);
    scaled(a, exponent) < scaled(b, exponent)
}

impl Reading {
    /// `None` if a digit is none the chip shows.
    pub fn parse(frame: &Frame) -> Option<Self> {
        let mut value = 0;
        let mut overload = false;
        let mut decimals = 0;
        for n in 0..4 {
            let first = frame[1 + 2 * n];
            match digit(first, frame[2 + 2 * n])? {
                10 => overload = true,
                11 => value *= 10,
                d => value = value * 10 + u16::from(d),
            }
            // The point is before the digit that has it.
            if n != 0 && first & 8 != 0 {
                decimals = 4 - n as u8;
            }
        }
        let bit = |byte: usize, bit: u8| frame[byte] & 1 << bit != 0;
        let prefix = if bit(9, 2) {
            -9
        } else if bit(9, 3) {
            -6
        } else if bit(10, 3) {
            -3
        } else if bit(9, 1) {
            3
        } else if bit(10, 1) {
            6
        } else {
            0
        };
        let unit = if bit(12, 2) {
            Unit::Volt
        } else if bit(12, 3) {
            Unit::Ampere
        } else if bit(11, 2) {
            Unit::Ohm
        } else if bit(11, 3) {
            Unit::Farad
        } else if bit(12, 1) {
            Unit::Hertz
        } else if bit(10, 2) {
            Unit::Percent
        } else {
            Unit::None
        };
        Some(Self {
            digits: (!overload).then_some(value),
            negative: bit(1, 3),
            decimals,
            prefix,
            unit,
            ac: bit(0, 3),
            dc: bit(0, 2),
            auto: bit(0, 1),
            diode: bit(9, 0),
            continuity: bit(10, 0),
            low_battery: bit(12, 0),
        })
    }

    /// Multiplies a current by the factor of its range, as the stock
    /// firmware does. Whether that changed it.
    fn correct(&mut self) -> bool {
        let factor = match (self.unit, self.prefix, self.ac) {
            (Unit::Ampere, 0, _) => &FACTORS[0],
            (Unit::Ampere, -3, false) => &FACTORS[1],
            (Unit::Ampere, -3, true) => &FACTORS[2],
            _ => return false,
        };
        let factor = u32::from(factor.load(Ordering::Relaxed));
        match self.digits {
            Some(digits) if factor != 1024 => {
                let corrected = (u32::from(digits) * factor + 512) / 1024;
                self.digits = Some(corrected.min(DIGITS_MOST as u32) as u16);
                true
            }
            _ => false,
        }
    }

    /// Makes it the difference to `reference`, with the decimal point
    /// and the prefix it has. More than four digits is `L`, as is a
    /// reading that is.
    fn subtract(&mut self, reference: Value) {
        let Some((value, exponent)) = self.value() else {
            return;
        };
        let difference = i64::from(value) - scaled(reference, exponent);
        self.negative = difference < 0;
        self.digits = (difference.abs() <= DIGITS_MOST).then_some(difference.unsigned_abs() as u16);
    }

    /// The reading as a whole number of a power of ten of the unit
    /// without a prefix: the number and the power. `None` if the digits
    /// show `L`.
    pub fn value(&self) -> Option<Value> {
        let digits = i32::from(self.digits?);
        Some((
            if self.negative { -digits } else { digits },
            i32::from(self.prefix) - i32::from(self.decimals),
        ))
    }

    pub fn prefix_name(&self) -> &'static str {
        match self.prefix {
            -9 => "n",
            -6 => "u",
            -3 => "m",
            3 => "k",
            6 => "M",
            _ => "",
        }
    }
}

/// The bytes of a frame as the log of the stock firmware in `docs/` has
/// them: " 17 27 3d".
struct Hex<'a>(&'a Frame);

impl fmt::Display for Hex<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0
            .iter()
            .try_for_each(|byte| write!(f, " {:02x}", byte))
    }
}

/// As on the display of a meter: "-0.123 mV DC AUTO".
impl fmt::Display for Reading {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.negative {
            f.write_str("-")?;
        }
        match self.digits {
            None => f.write_str("OL")?,
            Some(digits) if self.decimals == 0 => write!(f, "{}", digits)?,
            Some(digits) => {
                let scale = 10u16.pow(u32::from(self.decimals));
                write!(
                    f,
                    "{}.{:0width$}",
                    digits / scale,
                    digits % scale,
                    width = usize::from(self.decimals)
                )?;
            }
        }
        write!(f, " {}{}", self.prefix_name(), self.unit.name())?;
        for (on, name) in [
            (self.ac, " AC"),
            (self.dc, " DC"),
            (self.auto, " AUTO"),
            (self.diode, " diode"),
            (self.continuity, " continuity"),
            (self.low_battery, " low battery"),
        ] {
            if on {
                f.write_str(name)?;
            }
        }
        Ok(())
    }
}

pub enum Command {
    /// Enters the multimeter, which stops the scope, or leaves it.
    On(bool),
    /// Applied at once if the multimeter is on, and when it is entered
    /// if not.
    Function(Function),
    /// Keeps what is shown, or goes on. The `Run/Stop` key.
    Hold(bool),
    /// Shows the difference to the reading that is here now, or the
    /// readings again. Not without a reading.
    Relative(bool),
    /// Begins the statistics anew, the least and the most reading.
    ResetStatistics,
}

/// A command and who sent it.
pub struct Request {
    pub command: Command,
    /// Sent by `scpi`, which waits for `ANSWER`. The keys do not wait:
    /// were their commands answered too, one of them that was done
    /// while `scpi` waited would end the wait before its own command.
    pub remote: bool,
}

pub static COMMANDS: Channel<CriticalSectionRawMutex, Request, 2> = Channel::new();
/// Set when a command of `scpi` is done, and not for those of the keys.
/// One asks at a time.
pub static ANSWER: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// What the multimeter is set to and what it shows, for the remote
/// control.
#[derive(Clone, Copy)]
pub struct Status {
    pub on: bool,
    pub function: Function,
    /// The last frame, `None` if there was none since the function was
    /// set or for `SILENCE`.
    pub frame: Option<Frame>,
    /// What that frame shows, `None` if it has a digit that is none:
    /// a current with the factor of its range, and the difference to
    /// the reference if `relative`.
    pub reading: Option<Reading>,
    /// `reading` is another number than the digits of `frame`.
    pub processed: bool,
    /// `frame` and `reading` are kept as they are.
    pub hold: bool,
    pub relative: bool,
    /// `None` before the first reading that has a value.
    pub statistics: Option<Statistics>,
    /// Frames since the start, those that came during a hold too.
    pub frames: u32,
    /// Frames since the start that were taken for `reading`, so it
    /// stands during a hold.
    pub sequence: u32,
    /// When `frame` came, in us since the start; 0 without one.
    pub time: u64,
}

static STATUS: Mutex<CriticalSectionRawMutex, Cell<Status>> = Mutex::new(Cell::new(Status {
    on: false,
    function: Function::DcV,
    frame: None,
    reading: None,
    processed: false,
    hold: false,
    relative: false,
    statistics: None,
    frames: 0,
    sequence: 0,
    time: 0,
}));

pub fn status() -> Status {
    STATUS.lock(|s| s.get())
}

/// The frame that is being received.
struct Receiver {
    bytes: Frame,
    len: usize,
}

static RECEIVER: Mutex<CriticalSectionRawMutex, RefCell<Receiver>> =
    Mutex::new(RefCell::new(Receiver {
        bytes: [0; FRAME],
        len: 0,
    }));
/// The last complete frame, for the task.
static FRAMES: Signal<CriticalSectionRawMutex, Frame> = Signal::new();
/// Bytes that were not the next of their frame, and bytes with a
/// framing or a noise error.
static OUT_OF_STEP: AtomicU32 = AtomicU32::new(0);

/// A byte of the chip. It is taken into the frame if its high nibble is
/// the number it has there, so a byte that was lost drops the frame, and
/// the next one begins with the byte that says 1.
#[interrupt]
fn USART2() {
    let usart = pac::USART2;
    // Reading the status and then the data takes the errors away too.
    let status = usart.sr().read();
    let byte = usart.dr().read().dr() as u8;
    RECEIVER.lock(|receiver| {
        let mut receiver = receiver.borrow_mut();
        if status.fe() || status.ne() {
            OUT_OF_STEP.fetch_add(1, Ordering::Relaxed);
            receiver.len = 0;
            return;
        }
        if !status.rxne() {
            return;
        }
        if usize::from(byte >> 4) != receiver.len + 1 {
            OUT_OF_STEP.fetch_add(1, Ordering::Relaxed);
            receiver.len = 0;
            if byte >> 4 != 1 {
                return;
            }
        }
        let at = receiver.len;
        receiver.bytes[at] = byte;
        receiver.len += 1;
        if receiver.len == FRAME {
            receiver.len = 0;
            FRAMES.signal(receiver.bytes);
        }
    });
}

pub struct Pins {
    pub usart: Peri<'static, USART2>,
    pub rx: Peri<'static, PA3>,
    /// The two shift registers: data and clock of both, and a latch
    /// each.
    pub data: Peri<'static, PE0>,
    pub clock: Peri<'static, PC4>,
    pub latch_a: Peri<'static, PE6>,
    pub latch_b: Peri<'static, PB0>,
    /// Channel 3N of TIM1, which `lcd` has running for the backlight.
    pub wave: Peri<'static, PB15>,
}

struct Dmm {
    data: Output<'static>,
    clock: Output<'static>,
    latch_a: Output<'static>,
    latch_b: Output<'static>,
    /// What the registers hold, or will after the first write.
    a: u8,
    b: u8,
    on: bool,
    function: Function,
    /// The last frame, for the console to print only those that differ.
    last: Option<Frame>,
    /// How often in a row the chip was started anew for want of frames.
    restarts: u8,
    /// Frames with a digit that is none, since the start.
    bad: u32,
    hold: bool,
    /// The last reading, before the reference is taken off.
    plain: Option<Value>,
    /// What the relative mode takes off the readings.
    reference: Option<Value>,
    statistics: Option<Statistics>,
}

/// Puts the wave on PB15 or holds the pin low. The timer runs for the
/// backlight, with the period of the stock firmware.
fn wave(on: bool) {
    let timer = pac::TIM1;
    let period = u32::from(timer.arr().read().arr()) + 1;
    // A compare value of the whole period is an output that stands.
    let compare = if on {
        period * WAVE_HALF / WAVE_PERIOD
    } else {
        period
    };
    timer.ccr(2).write(|w| w.set_ccr(compare as u16));
}

impl Dmm {
    fn new(pins: Pins) -> Self {
        let mut config = Config::default();
        config.baudrate = 2400;
        // The only error is a baud rate that cannot be made.
        let uart = UartRx::new_blocking(pins.usart, pins.rx, config).unwrap();
        // Only its set-up is used: dropping it would undo that.
        core::mem::forget(uart);
        // Below the keys and USB, above the console: a byte takes 4 ms.
        interrupt::USART2.set_priority(Priority::P10);
        interrupt::USART2.unpend();
        pac::USART2.cr1().modify(|w| w.set_rxneie(true));
        // SAFETY: the handler above is all that runs in it.
        unsafe { interrupt::USART2.enable() };

        // Channel 3 as a PWM whose complementary output alone is on,
        // standing until the multimeter is entered.
        let timer = pac::TIM1;
        wave(false);
        timer.ccmr_output(1).modify(|w| {
            w.set_ocm(0, pac::timer::vals::Ocm::PWM_MODE1);
            w.set_ocpe(0, true);
        });
        timer.ccer().modify(|w| w.set_ccne(2, true));
        timer.bdtr().modify(|w| w.set_moe(true));
        let mut pin = Flex::new(pins.wave);
        pin.set_as_af_unchecked(AfType::output(OutputType::PushPull, Speed::Medium));
        // Dropping it would make the pin an input.
        core::mem::forget(pin);

        Self {
            // All four low, as the stock firmware has them at start.
            data: Output::new(pins.data, Level::Low, Speed::Low),
            clock: Output::new(pins.clock, Level::Low, Speed::Low),
            latch_a: Output::new(pins.latch_a, Level::Low, Speed::Low),
            latch_b: Output::new(pins.latch_b, Level::Low, Speed::Low),
            a: 0xff,
            b: 0xff,
            on: false,
            function: Function::DcV,
            last: None,
            restarts: 0,
            bad: 0,
            hold: false,
            plain: None,
            reference: None,
            statistics: None,
        }
    }

    /// Eight bits into both registers, the first bit sent the highest,
    /// with the times of the stock firmware (`0x0802a308`). Longer ones,
    /// when another task runs in between, do no harm.
    async fn shift(&mut self, value: u8) {
        for n in (0..8).rev() {
            self.data.set_level((value & 1 << n != 0).into());
            self.clock.set_low();
            Timer::after_micros(100).await;
            self.clock.set_high();
            Timer::after_micros(100).await;
        }
    }

    async fn write_a(&mut self) {
        self.shift(self.a).await;
        latch(&mut self.latch_a).await;
    }

    async fn write_b(&mut self) {
        self.shift(self.b).await;
        latch(&mut self.latch_b).await;
    }

    /// A key of the chip, low active: `high` ms up, `low` ms down.
    async fn press(&mut self, key: u8, high: u64, low: u64) {
        self.a |= key;
        self.write_a().await;
        Timer::after_millis(high).await;
        self.a &= !key;
        self.write_a().await;
        Timer::after_millis(low).await;
        self.a |= key;
        self.write_a().await;
        Timer::after_millis(high).await;
    }

    /// A frame that began after this was called, if one comes.
    async fn fresh(&mut self) -> Option<Frame> {
        FRAMES.reset();
        with_timeout(FRESH, FRAMES.wait()).await.ok()
    }

    /// Sets the function, and drops what was read before.
    async fn set_function(&mut self) {
        println!("dmm: {}", self.function.name());
        self.forget();
        for &step in self.function.steps() {
            match step {
                Step::A(code) => {
                    self.a = self.a & !A_FUNCTION | code;
                    self.write_a().await;
                }
                Step::B(path) => {
                    self.b = self.b & !B_PATH | path;
                    self.write_b().await;
                }
                Step::Wait(ms) => Timer::after_millis(u64::from(ms)).await,
                Step::Select => self.press(A_SELECT, 50, 100).await,
            }
        }
        // The current is AC or DC as it was left: the `SELECT` key
        // changes it. The stock firmware looks at the last frame it has;
        // here it is one that came after the function was set.
        if let Some(ac) = self.function.selects_ac() {
            match self.fresh().await {
                Some(frame) => {
                    let (is_ac, is_dc) = (frame[0] & 8 != 0, frame[0] & 4 != 0);
                    if ac && is_dc || !ac && is_ac {
                        println!("dmm: SELECT, for {}", if ac { "AC" } else { "DC" });
                        self.press(A_SELECT, 50, 100).await;
                    }
                }
                None => println!("dmm: no frame to tell AC from DC by"),
            }
        }
        self.forget();
    }

    /// Drops the frame that is here and what it showed, and with it the
    /// hold, the relative mode and the statistics.
    fn forget(&mut self) {
        FRAMES.reset();
        self.last = None;
        self.set_hold(false);
        self.plain = None;
        self.reference = None;
        self.statistics = None;
        STATUS.lock(|s| {
            s.set(Status {
                on: self.on,
                function: self.function,
                frame: None,
                reading: None,
                processed: false,
                hold: false,
                relative: false,
                statistics: None,
                frames: s.get().frames,
                sequence: s.get().sequence,
                time: 0,
            })
        });
        changed();
    }

    /// The hold, with the LEDs of the `Run/Stop` key, which `fpga` has.
    fn set_hold(&mut self, hold: bool) {
        if self.hold != hold {
            self.hold = hold;
            // Lost if four commands are waiting there, which leaves the
            // LEDs as they were.
            let _ = fpga::COMMANDS.try_send(fpga::Command::Hold(hold));
        }
    }

    /// Brings the hold, the relative mode and the statistics of
    /// `status()` up to date.
    fn publish(&mut self) {
        STATUS.lock(|s| {
            s.set(Status {
                hold: self.hold,
                relative: self.reference.is_some(),
                statistics: self.statistics,
                ..s.get()
            })
        });
        changed();
    }

    /// What the stock firmware does when the multimeter is entered
    /// (`0x08036780`), from the pulse on: the pulse, a wait, the
    /// function.
    async fn start(&mut self) {
        self.press(A_ENTER, 50, 50).await;
        Timer::after_millis(300).await;
        self.set_function().await;
    }

    /// Does a request, and answers it if `scpi` waits for it.
    async fn request(&mut self, request: Request) {
        self.command(request.command).await;
        if request.remote {
            ANSWER.signal(());
        }
    }

    async fn command(&mut self, command: Command) {
        match command {
            Command::On(true) if !self.on => {
                println!("dmm: on");
                self.on = true;
                self.restarts = 0;
                // The screen first: the chip takes a second to start.
                self.forget();
                ui::EVENTS.send(ui::Event::Meter).await;
                fpga::COMMANDS.send(fpga::Command::Suspend(true)).await;
                wave(true);
                Timer::after_millis(300).await;
                self.start().await;
            }
            Command::On(false) if self.on => {
                println!(
                    "dmm: off, {} bytes out of step, {} frames with a digit that is none",
                    OUT_OF_STEP.load(Ordering::Relaxed),
                    self.bad
                );
                self.on = false;
                wave(false);
                self.forget();
                fpga::COMMANDS.send(fpga::Command::Suspend(false)).await;
                ui::EVENTS.send(ui::Event::Meter).await;
            }
            Command::On(_) => {}
            Command::Function(function) => {
                self.function = function;
                self.restarts = 0;
                if self.on {
                    self.set_function().await;
                } else {
                    self.forget();
                }
            }
            Command::Hold(hold) => {
                if self.on {
                    self.set_hold(hold);
                    self.publish();
                }
            }
            // The readings before and after are not to be compared.
            Command::Relative(on) => {
                let reference = if on { self.plain } else { None };
                if reference != self.reference {
                    self.reference = reference;
                    self.statistics = None;
                    self.publish();
                }
            }
            Command::ResetStatistics => {
                self.statistics = None;
                self.publish();
            }
        }
    }

    fn frame(&mut self, frame: Frame) {
        self.restarts = 0;
        let mut reading = Reading::parse(&frame);
        if reading.is_none() {
            self.bad += 1;
        }
        let new = self.last != Some(frame);
        if new {
            self.last = Some(frame);
            match reading {
                Some(reading) => println!("[dmm{}] {}", Hex(&frame), reading),
                None => println!("[dmm{}] a digit that is none", Hex(&frame)),
            }
        }
        // What is shown stays; the frames are counted, for `READ?`.
        if self.hold {
            STATUS.lock(|s| {
                let was = s.get();
                s.set(Status {
                    frames: was.frames.wrapping_add(1),
                    ..was
                })
            });
            return;
        }
        // Whether what is shown is another number than the chip's.
        let mut processed = false;
        if let Some(reading) = &mut reading {
            processed |= reading.correct();
            self.plain = reading.value();
            if let Some(reference) = self.reference {
                reading.subtract(reference);
                processed = true;
            }
            if let Some(value) = reading.value() {
                let exponent = self.function.exponent();
                self.statistics = Some(Statistics::add(self.statistics, value, exponent));
            }
        } else {
            self.plain = None;
        }
        // Told to the screen if it shows another thing for it: the
        // same frame is another reading once the relative mode is on.
        let differs = STATUS.lock(|s| {
            let was = s.get();
            s.set(Status {
                frame: Some(frame),
                reading,
                processed,
                statistics: self.statistics,
                frames: was.frames.wrapping_add(1),
                sequence: was.sequence.wrapping_add(1),
                time: Instant::now().as_micros(),
                ..was
            });
            let extremes = |s: Option<Statistics>| s.map(|s| (s.min, s.max));
            was.frame != Some(frame)
                || was.reading != reading
                || extremes(was.statistics) != extremes(self.statistics)
        });
        if differs {
            changed();
        }
    }

    /// No frame came for `SILENCE`.
    async fn silent(&mut self) {
        self.forget();
        if self.restarts >= RESTARTS {
            return;
        }
        self.restarts += 1;
        println!(
            "dmm: no frame for {} ms, started anew ({} of {})",
            SILENCE.as_millis(),
            self.restarts,
            RESTARTS
        );
        self.start().await;
    }
}

/// Tells the screen that `status()` is another now. If its queue is
/// full it is not told, and shows it with the next thing it hears of:
/// the battery, once a second, if nothing else. That the multimeter was
/// entered or left is sent so that it is not lost.
fn changed() {
    let _ = ui::EVENTS.try_send(ui::Event::Meter);
}

/// The pulse that has a register take what was shifted in.
async fn latch(pin: &mut Output<'static>) {
    pin.set_low();
    Timer::after_micros(200).await;
    pin.set_high();
    Timer::after_micros(200).await;
    pin.set_low();
}

/// Enters and leaves the multimeter, sets its function and takes the
/// frames of the chip. Does not return.
#[embassy_executor::task]
pub async fn task(pins: Pins) {
    let mut dmm = Dmm::new(pins);
    // As it was when the device was turned off.
    if let Some(saved) = crate::storage::settings() {
        dmm.function = Function::ALL[usize::from(saved.function)];
        dmm.forget();
        if saved.meter {
            dmm.command(Command::On(true)).await;
        }
    }
    loop {
        if !dmm.on {
            let request = COMMANDS.receive().await;
            dmm.request(request).await;
            continue;
        }
        match select(COMMANDS.receive(), with_timeout(SILENCE, FRAMES.wait())).await {
            Either::First(request) => dmm.request(request).await,
            Either::Second(Ok(frame)) => dmm.frame(frame),
            Either::Second(Err(_)) => dmm.silent().await,
        }
    }
}
