//! The registers of the FPGA and the scope that is made with them, over
//! the wires of `link.rs`. See `docs/fpga.md`.
//!
//! What can be set is in `Settings`: which channels are on, V/div and
//! coupling of each, the time base, the frequency of the test signal,
//! and the trigger: its channel, slope, sweep and level. The generator
//! puts out the test signal of the models without one, a square wave, at
//! 1 kHz as they have it or faster; on a model that has a generator it
//! puts out what `awg::Generator` is set to, and the scope stands still
//! while the screen of the generator is on, as it does for the
//! multimeter. Of the calibration the offset of the middle and the gain
//! are used, see `docs/calibration.md`.
//!
//! The chip select PB4 is the configuration port, which can erase the
//! FPGA. It is in `ufm::Port`, which reads the calibration with it and can
//! do nothing else; `link::Link` lends it the SPI once, at start.
//! See "Not erasing the FPGA" in `docs/fpga.md`.
//! With the feature `fpga-load` it is lent to `gateware.rs` too, which
//! loads another design into the SRAM: `gateware` here, after which the
//! scope goes on if that is `gateware/third.v`, and stands still for good
//! if not.

use core::cell::{Cell, RefCell};
use core::mem::MaybeUninit;
use core::ops::Range;
use core::sync::atomic::{AtomicU32, Ordering};

use embassy_futures::select::select;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::{CriticalSectionRawMutex, PanicRawMutex};
use embassy_sync::channel::Channel;
use embassy_sync::mutex::Mutex as AsyncMutex;
use embassy_sync::once_lock::OnceLock;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant};

use crate::awg::{self, Generator, Parameter, Wave};
use crate::calibration::{Calibration, Serial};
use crate::fft;
use crate::leds::Leds;
use crate::link::{self, Link};
use crate::measure;
use crate::record::{CLOCKS, Halves, NOT_MEASURED_8, RATES, Shift};
use crate::storage::{Interleave, Zero};
use crate::time;
use crate::timebase;
use crate::ufm;
use crate::ui::{EVENTS, Event};
use crate::{print, println};

/// First bytes of the frames, see "Framing on PA4" in `docs/fpga.md`.
const WRITE: u8 = 0xa8;
const READ: u8 = 0xa0;
const READ_SAMPLES: [u8; 2] = [0xa4, 0x01];
/// `c8` writes the byte after its register to that register of the EFB of
/// the FPGA, whichever it is, and the EFB has a port to the flash of the
/// FPGA among them: 07, the divider of the PLL for the clock of the
/// capture, is the only one ever sent. See "The clocks of the FPGA" and
/// "Not erasing the FPGA" in `docs/fpga.md`.
const CLOCK: [u8; 2] = [0xc8, 0x07];
const WAVE_TABLE: [u8; 2] = [0x50, 0x00];

/// Registers written.
const REG_CH1: u8 = 0x00;
const REG_CH2: u8 = 0x01;
const REG_TRIGGER: u8 = 0x02;
const REG_LEVEL: u8 = 0x03;
const REG_PRE: u8 = 0x06;
const REG_POST: u8 = 0x08;
const REG_CH1_OFFSET: u8 = 0x0a;
const REG_CH2_OFFSET: u8 = 0x0c;
const REG_MODE: u8 = 0x0e;
const REG_DIVIDER: u8 = 0x0f;
const REG_START: u8 = 0x17;
const REG_GEN_FREQUENCY: u8 = 0x18;
const REG_GEN_AMPLITUDE: u8 = 0x1c;
const REG_GEN_OFFSET: u8 = 0x1e;

/// Registers read.
const REG_STATUS: u8 = 0x00;
const REG_TRIGGER_ADDRESS: u8 = 0x01;
const REG_END: u8 = 0x03;
const REG_VERSION: u8 = 0x05;

/// Bits of the status: the capture was triggered, and it is complete.
const STATUS_TRIGGERED: u8 = 0x01;
const STATUS_COMPLETE: u8 = 0x02;
/// The device has a generator. See "Has it a generator" in
/// `docs/fpga.md`.
const STATUS_GENERATOR: u8 = 0x40;
/// The stock firmware reads that bit this long after it turned the
/// output of the generator off.
const GENERATOR_SETTLE: Duration = Duration::from_millis(10);

/// Bits of the trigger and control register, see "Register 02" in
/// `docs/fpga.md`: the trigger is on channel 1, not 2; the edge, none of
/// the two for the rising one; the output of the generator is on.
const TRIGGER_CH1: u8 = 0x01;
const TRIGGER_FALLING: u8 = 0x08;
const TRIGGER_EITHER: u8 = 0x10;
const GENERATOR_ON: u8 = 0x40;
/// A bit the stock firmware sets from an item of its trigger menu and in
/// its self-calibration. It makes the FPGA capture without a trigger,
/// seen on a device; a guess that the item is `Force`.
const TRIGGER_FORCE: u8 = 0x04;

/// Bit 1 of the start register: roll. Bit 0 is the auto sweep.
const START_ROLL: u8 = 0x02;

/// Bit 0 of the acquisition mode register: both halves of the ADC sample
/// the one channel that is on.
const MODE_INTERLEAVED: u8 = 0x01;

/// The edge that triggered is looked for this many samples either way of
/// where the trigger should be.
const EDGE_WINDOW: usize = 16;
/// Bits 2 to 4 of the status are the state of the acquisition, and from
/// this state on it was triggered. Seen on a device: 1 while the samples
/// before the trigger are taken, 2 while the trigger is waited for, 3
/// while those after it are taken, 4 when complete.
const STATE_TRIGGERED: u8 = 3;
/// How often what there is of a slow acquisition is shown.
const SCAN_PERIOD: Duration = Duration::from_millis(250);
/// A start that came after other writes is written again this long after
/// it. And a status that still says complete this long after a start
/// means that the start was not heard, if a capture takes longer than
/// that.
const START_HEARD: Duration = Duration::from_millis(20);

/// Counts each way of the trigger level, as the stock firmware has it.
const TRIGGER_HYSTERESIS: u8 = 10;
/// The longest `Remote::Lease` keeps a capture: one that is not taken
/// back, as when the host went away in the middle of a frame, ends by
/// itself. `scpi` reads both channels into RAM before it sends them;
/// should another capture be read between the two all the same, the
/// `Waveform` of each channel has the number of its capture, which
/// `scpi` compares.
const LEASE: Duration = Duration::from_millis(500);
/// The trigger level is this far from the middle of the screen at most,
/// in counts of the screen, 25 to a division: four divisions, as in the
/// stock firmware.
pub const LEVEL_LIMIT: i8 = 100;
/// What a key changes the level by: a fifth of a division.
const LEVEL_STEP: i8 = 5;

/// A trigger level in counts of the screen, within `LEVEL_LIMIT`.
fn level(counts: i32) -> i8 {
    counts.clamp(i32::from(-LEVEL_LIMIT), i32::from(LEVEL_LIMIT)) as i8
}
/// A sweep that gave no capture for this long, besides the time a
/// capture takes, is waiting for its trigger.
const PATIENCE: Duration = Duration::from_millis(300);

/// The test signal is what the stock firmware makes of the generator on
/// a model without one: a square wave of 1 kHz, 1.0 V, offset 1.0 V. See
/// "The generator" in `docs/fpga.md`. Here its frequency and its duty
/// cycle can be set, on the screen of the generator.
///
/// The frequencies in Hz that `Command::TestSignal` goes through: the
/// stock one, two for looking at the time bases that are too fast for
/// it, and one for those that are too slow. Not 10 MHz: the output is
/// a quarter of its size there.
const TEST_FREQUENCIES: [u32; 4] = [1, 1_000, 100_000, 1_000_000];

/// V/div settings, 10 mV/div to 10 V/div.
pub const SCALES: usize = 10;
/// The steps of the zero calibration for `Event::Progress`: every V/div
/// with each channel alone and with both, see `Fpga::find_zero`.
pub const ZERO_STEPS: u8 = 3 * SCALES as u8;
const SCALE_NAMES: [&str; SCALES] = [
    "10 mV", "20 mV", "50 mV", "100 mV", "200 mV", "500 mV", "1 V", "2 V", "5 V", "10 V",
];
/// The same in mV.
pub const SCALE_MV: [i32; SCALES] = [10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000];
/// The attenuations of a probe that can be set, as in the stock
/// firmware: what the voltages of a channel are multiplied by.
pub const PROBES: [i32; 4] = [1, 10, 100, 1000];
/// The first scale that is on the high relay coil: 500 mV/div.
const SCALE_HIGH: usize = 5;

/// Bits of the input stage registers, see "Registers 00 and 01" in
/// `docs/fpga.md`. The two relay coils: that of the scales below
/// 500 mV/div and that of the others.
const STAGE_COIL_LOW: u8 = 0x01;
const STAGE_OFF: u8 = 0x02;
const STAGE_COIL_HIGH: u8 = 0x08;
/// The bandwidth limit, by `docs/fpga.md`.
const STAGE_LIMIT: u8 = 0x04;
/// Coupling 1 of the stock firmware, which is DC, seen on a device; AC
/// without it.
const STAGE_DC: u8 = 0x10;
/// Gain code by scale. The five of each coil are the same steps but for
/// the third, as the stock firmware has them.
const STAGE_GAIN: [u8; SCALES] = [0x80, 0xc0, 0x20, 0x00, 0x60, 0x80, 0xc0, 0x40, 0x00, 0x60];
/// In place of the gain code with coupling GND, at every scale.
const STAGE_GAIN_GND: u8 = 0xe0;

/// How long a relay coil is driven, and the wait after. The stock times;
/// 1 ms each was enough on one device, see `docs/quirks.md`.
const RELAY_PULSE: Duration = Duration::from_millis(50);
const RELAY_REST: Duration = Duration::from_millis(50);
/// After the clock divider is changed.
const CLOCK_SETTLE: Duration = Duration::from_millis(50);

/// Bytes of the sample memory, a ring.
const MEMORY: usize = 6144;
/// Samples of a capture: before and after the trigger.
const PRE: u16 = 1536;
const POST: u16 = 1536;
pub const DEPTH: usize = (PRE + POST) as usize;

/// The sample memory as read from the FPGA. A capture of one channel
/// fills only its first `DEPTH` bytes, and `spectrum_parts` lends the
/// rest to the FFT.
struct Memory([u8; MEMORY]);

// The FFT works in the bytes that a capture of one channel leaves free.
const _: () = assert!(MEMORY - DEPTH >= fft::BYTES);

impl Memory {
    const fn new() -> Self {
        Self([0; MEMORY])
    }

    /// The samples of a capture of one channel, and the bytes after
    /// them for the FFT to work in, which the capture does not need.
    fn spectrum_parts(&mut self) -> (&[u8; DEPTH], &mut [u8; fft::BYTES]) {
        // Neither fails: the sizes are checked above.
        let (samples, free) = self.0.split_first_chunk_mut::<DEPTH>().unwrap();
        let buf = free.first_chunk_mut::<{ fft::BYTES }>().unwrap();
        (samples, buf)
    }
}

impl core::ops::Deref for Memory {
    type Target = [u8; MEMORY];

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl core::ops::DerefMut for Memory {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}
/// The fewest samples before the trigger, and after it: enough to look
/// for the edge that triggered.
const PRE_LEAST: usize = 40;
/// Samples to a column of the screen at the slow time bases, where the
/// samples before the trigger are counted by the columns.
const SLOW_SAMPLES_PER_COLUMN: i32 = 4;

/// Offset DAC values that put the trace of channel 1 at the middle on the
/// one 2C72 whose calibration was read, by scale, see
/// `docs/calibration.md`. Used until the zero calibration measured this
/// device, and what it starts from.
const OFFSET_MIDDLE: [u16; SCALES] = [
    33407, 33983, 35711, 38655, 44543, 33399, 33967, 35135, 38655, 44543,
];

/// What the offset DAC value changes by when the trace goes four
/// divisions up, on that 2C72, by scale: `bias_up` less `bias_zero` of
/// its self-calibration, with channel 1 alone. Used until the zero
/// calibration measured this device, and what its spans are saved as a
/// part of.
const OFFSET_SPAN: [u16; SCALES] = [512, 1024, 2560, 5184, 10368, 520, 1040, 2080, 5184, 10368];

/// What the offset DAC value of the middle changes by on external power
/// (USB), from that on the battery, of a channel whose zero calibration
/// was not run on both: the same at every V/div and in both channel
/// modes, -21 to -27 on a 2C72 for both channels, about -25 on a 2D42.
/// See "On external power" in `docs/calibration.md`.
const POWER_SHIFT: i32 = -23;

/// A wait for what was just set to settle: a relay, the clock, the
/// input after another offset or V/div. The virtual device started with
/// `--no-waits` does not wait, as its model has nothing that settles
/// (`src/sim/fpga.rs`): `tools/test-sim.py` runs its zero calibrations
/// so.
fn settle(duration: Duration) -> embassy_time::Timer {
    model_wait(duration, Duration::from_ticks(0))
}

/// `duration` on a device; `quick` on the virtual device started with
/// `--no-waits`, for a wait that its model does not need.
fn model_wait(duration: Duration, quick: Duration) -> embassy_time::Timer {
    #[cfg(not(target_os = "none"))]
    let duration = if crate::sim::options().no_waits {
        quick
    } else {
        duration
    };
    #[cfg(target_os = "none")]
    let _ = quick;
    time::after(duration)
}

/// The zero calibration: after each new offset DAC value, before the
/// capture that tells what it did, as the stock firmware waits in its
/// self-calibration.
const OFFSET_SETTLE: Duration = Duration::from_millis(50);
/// And after another V/div. Seen on a device: at 10 mV/div and at
/// 500 mV/div the input takes 0.35 s to within 0.2 counts of where it
/// stays, and is a count off after 0.1 s; at the others 0.1 s is enough.
const SCALE_SETTLE: Duration = Duration::from_millis(400);
/// Captures of each setting at the most until the mean is at the middle.
/// The first ones may only bring it into the range of the ADC, a span
/// at a time.
const ZERO_PASSES: usize = 8;
/// A mean this near the middle, in tenths of a count, is at the middle.
const ZERO_CLOSE: i32 = 3;
/// A mean this far from the middle, in tenths of a count, after the
/// last capture, is not that of an input at 0 V.
const ZERO_LEFT: i32 = 20;
/// A mean this far from the middle, in tenths of a count, is out of the
/// range of the ADC, or near enough to its end to be cut: the offset is
/// moved by four divisions towards it.
const ZERO_OUT: i32 = 1000;
/// The mean with coupling AC and that with coupling DC that are further
/// apart than this, in tenths of a count at 10 mV/div, are not those of
/// an input with nothing connected, but of one with a voltage there,
/// which coupling AC leaves out: 2 mV. An input with nothing connected
/// is at 0 V with both. The offset DAC value of 0 V is not held against
/// a nominal one: how far those of other devices are from the one 2C72
/// that `OFFSET_MIDDLE` is of is not known.
const ZERO_DC: i32 = 50;
/// A capture whose samples have a standard deviation above this, in
/// counts, is not of an input with nothing connected, but of one with a
/// probe on it, which may have a signal whose mean is 0 V. Open, at
/// 10 mV/div, the inputs of a 2C72 had 0.5 counts, and those of a 2D42 on
/// the USB of a laptop 1 to 5 mV peak to peak (seen on a device): the
/// 2.5 to 12 counts there are about 2 of standard deviation. Shorted with
/// clip leads they pick up 3 to 9 counts, and more from a laptop: the
/// zero calibration is made with the probes off.
const ZERO_NOISE: i64 = 4;
/// Where the trace is put above and below the middle to measure the
/// span of the offset DAC, in counts: well within the ADC's range at
/// every span that is taken.
const SPAN_POSITION: i8 = 60;
/// A span this far from the nominal one, in 1/256 of it, is not taken:
/// what is saved of it is an `i8`.
const SPAN_FAR: i32 = 127;
/// The time base at which the zero calibration measures the two halves
/// of the ADC, 200 ns/div: with each limit of the sample rate it has the
/// rate of that limit.
const INTERLEAVE_TIMEBASE: u8 = timebase::FAST_BELOW - 1;
/// The rate at which the two halves are not measured: at 250 MS/s, over
/// every grade of the ADC, the mean of a half jumps by 2 to 3 counts
/// from one capture to the next with the input shorted, and the
/// difference of the halves is 6.0 to 7.9 counts by V/div, where it is
/// 7.8 to 8.3 at 200 MS/s (seen on a 2C72). It gets what was found at
/// `INTERLEAVE_LIKE`: its mean is within a count of that.
const INTERLEAVE_UNMEASURED: RateLimit = RateLimit::Off;
const INTERLEAVE_LIKE: RateLimit = RateLimit::Grade100;
// `storage` saves the rates after the first, and gives the first what
// the second has (`record::SAVED_RATES`).
const _: () = assert!(INTERLEAVE_UNMEASURED as usize == 0 && INTERLEAVE_LIKE as usize == 1);
/// A half further from the middle than this, in tenths of a count, is
/// not taken.
const INTERLEAVE_FAR: i32 = 200;
/// The clocks of the FPGA, `c8 07`, at which 0 V is another than at the
/// 10 MHz of the zero calibration (`record::CLOCKS`): 125, 100, 71.4 and
/// 38.5 MHz, those of 200 ns/div with each limit of `RateLimit::ALL`.
/// Seen on a 2C72 with both channels on at 10 mV/div: 3.6, 3.0, 1.5 and
/// 0.4 counts below, at every time base that has the clock. See "At the
/// fast clocks" in `docs/calibration.md`.
const FAST_CLOCKS: [u8; CLOCKS] = [3, 4, 6, 12];
/// The captures at each fast clock and V/div that are measured.
const CLOCK_CAPTURES: i32 = 2;
/// The captures of a fast clock and V/div whose means of a channel are
/// further apart than this, in tenths of a count, are not of an input
/// with nothing connected: a hum, slow enough to look flat at
/// 200 ns/div, moves them, and a hum of 4 mV peak to peak passes
/// `ZERO_NOISE` at 10 mV/div. With the inputs shorted the means of the
/// halves of the ADC stayed within 0.7 counts at 200, 142.9 and
/// 76.9 MS/s (seen on a device).
const CLOCK_AGREE: i32 = 20;
/// In place of a mean at a fast clock that was not measured.
const NO_MEAN: i16 = i16::MIN;

/// The sums of some samples, for their mean and their spread.
#[derive(Clone, Copy, Default)]
struct Sums {
    count: i64,
    sum: i64,
    squares: i64,
}

impl Sums {
    fn add(&mut self, sample: u8) {
        let sample = i64::from(sample);
        self.count += 1;
        self.sum += sample;
        self.squares += sample * sample;
    }

    /// The mean, in tenths of a count from the middle.
    fn mean(&self) -> i32 {
        (self.sum * 10 / self.count.max(1)) as i32 - 10 * MIDDLE
    }

    /// Whether the standard deviation is within `ZERO_NOISE`, as that of
    /// an input at 0 V: the variance times the count squared against the
    /// limit's.
    fn quiet(&self) -> bool {
        self.count * self.squares - self.sum * self.sum
            <= (ZERO_NOISE * self.count) * (ZERO_NOISE * self.count)
    }
}

/// The auto set looks for the levels with the settings of this time
/// base, 2 ms/div, but for the dividers of the clock, which are those of
/// `AUTO_LEVELS_CLOCK`: a capture of 61.7 ms, which has a whole period
/// of 17 Hz and more.
const AUTO_LEVELS_AT: u8 = 17;
/// The dividers of the clock for the levels, `c8 07` and register `0f`:
/// 500 MHz / 51 / 197, 49.77 kS/s. At the 50 kS/s of 2 ms/div a signal
/// at a multiple of 50 kHz, as the test signal at 100 kHz or 1 MHz,
/// which comes from the same clock, is sampled at the same place of its
/// period every time, and the capture is a flat line (seen on a device).
/// 10047 has no factor 2 or 5, so that no frequency of 1, 2 or 5 times a
/// power of ten is a multiple of this rate: 50 kHz is folded to 234 Hz,
/// 100 kHz to 468 Hz, 1 MHz to 4.7 kHz, 10 MHz to 2.9 kHz. A signal at
/// a multiple of 49 766 Hz is the flat line instead.
const AUTO_LEVELS_CLOCK: (u8, u32) = (50, 196);
/// And for the period at these, the fastest first, so that the first
/// that has two edges in a capture samples the signal fast enough: 8 ns
/// a sample or 4, then 100 ns, 1 us, 10 us, 100 us and 500 us, which is
/// a capture of 1.5 s.
const AUTO_SEARCH: [u8; 6] = [5, 10, 13, 16, 19, 21];
/// Captures at the most until V/div stays as it is.
const AUTO_PASSES: usize = 6;
/// How many counts of the screen a signal may take, with one channel on
/// and with both: six divisions and three.
const AUTO_HEIGHT: [i32; 2] = [150, 75];
/// Where the middle of the signal of each channel is put, in counts
/// above the middle of the screen, with one channel on and with both:
/// channel 1 two divisions up then and channel 2 two down.
const AUTO_MIDDLE: [[i32; 2]; 2] = [[0, 0], [50, -50]];
/// Counts that a signal is taken to be larger than it was measured.
const AUTO_MARGIN: i32 = 3;
/// A signal is one that takes this many counts at the V/div found.
const AUTO_SIGNAL: i32 = 12;

/// The sample of a trace at the middle of the screen, where 0 V is with
/// a channel at position 0.
pub const MIDDLE: i32 = 128;
/// The position of a channel is this far from the middle at most, in
/// counts of the screen: four divisions, as in the stock firmware.
pub const VERTICAL_LIMIT: i8 = 100;
/// What a key moves a channel by: a fifth of a division.
const VERTICAL_STEP: i8 = 5;
/// Where the samples are with coupling GND, from the middle, on the one
/// 2C72 whose calibration was read. Used until the zero calibration
/// measured this device.
const GND_LEVEL: i32 = -116;
/// How far from `GND_LEVEL` the level with coupling GND can be, in
/// counts. Once on a 2C72 (2026-12-18) the samples of CH1 alone were flat
/// at the middle, as if coupling GND had not switched yet. Below, the
/// end of the ADC's range, 12 counts under `GND_LEVEL`, is nearer than
/// this: a level there is taken, as -127, the lowest that is saved.
const GND_FAR: i32 = 30;
/// A gain of 1, and the bits behind the point of a gain.
const GAIN_BITS: u32 = 10;
const GAIN_ONE: i32 = 1 << GAIN_BITS;

/// How often a read that was not answered is tried, in all.
const ATTEMPTS: u32 = 3;
/// How long an auto sweep of `gateware/third.v` waits for its trigger, in
/// samples: some 10 divisions from 10 us/div on. No less than 105 ms.
#[cfg(feature = "fpga-load")]
const AUTO_WAIT: u64 = 1024;
/// The filter of an offset, before a capture of `gateware/second.v`.
#[cfg(feature = "fpga-load")]
const GATEWARE_SETTLE: Duration = Duration::from_millis(50);
/// How often samples are read until they are not all `0xff`. Seen on a
/// device: with two, one capture of 4000 was all `0xff` with a signal
/// that is nowhere near the top, a read that was not answered twice in
/// a row. A trace that is off the top costs that many reads.
const SAMPLE_ATTEMPTS: u32 = 4;

/// Columns of the trace on the screen: 12 divisions of 25. How many
/// samples there are to a column is by the time base.
pub const COLUMNS: usize = 300;

/// How far from the middle of the screen the trigger can be put, in
/// columns: nine divisions either way. The screen is a part of the
/// capture, which is 30 divisions long with the trigger in its middle,
/// so nothing is written to the FPGA for it. The stock firmware shows
/// the middle of the capture and changes `pre` and `bak` instead, as
/// is done here at the slow time bases, see `Settings::pre`.
pub const POSITION_LIMIT: i16 = 225;
/// What a key moves the trigger by: a division.
const POSITION_STEP: i16 = 25;

/// A column of a trace with nothing in it: the least sample above the
/// greatest.
pub const NO_COLUMN: (u8, u8) = (255, 0);

/// The points of the X-Y mode at the most: as many as both traces have
/// columns, since they are kept in the same memory.
pub const XY_POINTS: usize = 2 * COLUMNS;

/// What the traces are drawn of: the least and the greatest sample of
/// every column, for channel 1 and then for channel 2, or in the X-Y
/// mode the figure. One memory for both, of which the RAM has little:
/// the screen has either the one or the other.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Picture {
    points: [(u8, u8); XY_POINTS],
    /// Whether `points` are the columns of the traces, and not a
    /// figure. All of a new one is zero, so that it is made where it
    /// is kept and not on the stack first.
    traces: bool,
    /// Of a figure, how many of `points` it has.
    len: u16,
    /// With the spectrum, the channel whose columns have the level of
    /// each column of the spectrum in place of a trace: the one that is
    /// off, counted from 1; 0 if none has, so that a new one is all
    /// zero.
    levels: u8,
}

impl Picture {
    /// A figure without points.
    pub const fn new() -> Self {
        Self {
            points: [(0, 0); XY_POINTS],
            traces: false,
            len: 0,
            levels: 0,
        }
    }

    /// Takes away what is in it: a figure without points for the X-Y
    /// mode, traces without columns otherwise.
    pub fn clear(&mut self, xy: bool) {
        self.traces = !xy;
        self.len = 0;
        self.levels = 0;
        if !xy {
            self.points.fill(NO_COLUMN);
        }
    }

    /// Whether it is the figure of the X-Y mode, and not the traces.
    pub fn is_figure(&self) -> bool {
        !self.traces
    }

    /// The channel whose columns are the levels of the spectrum and not
    /// a trace to draw.
    pub fn levels_in(&self) -> Option<usize> {
        usize::from(self.levels).checked_sub(1)
    }

    /// The level of a column of the spectrum, in hundredths of a dBV:
    /// that of the highest bin in it. `None` without a spectrum, past the
    /// last column, or with nothing in its bins.
    pub fn level(&self, column: usize) -> Option<i32> {
        let ch = self.levels_in()?;
        let (low, high) = *self.trace(ch).get(column)?;
        let level = i16::from_le_bytes([low, high]);
        (level != fft::SILENT).then_some(i32::from(level))
    }

    /// The columns of a channel: `NO_COLUMN` all over if it was off.
    /// Not to be asked of a figure.
    pub fn trace(&self, ch: usize) -> &[(u8, u8)] {
        &self.points[ch * COLUMNS..][..COLUMNS]
    }

    pub fn trace_mut(&mut self, ch: usize) -> &mut [(u8, u8)] {
        &mut self.points[ch * COLUMNS..][..COLUMNS]
    }

    /// The columns of a channel, and those of the other one.
    fn traces_mut(&mut self, ch: usize) -> [&mut [(u8, u8)]; 2] {
        let (one, two) = self.points[..2 * COLUMNS].split_at_mut(COLUMNS);
        if ch == 0 { [one, two] } else { [two, one] }
    }

    /// The samples of the two channels that are on the screen in time,
    /// one after the other: channel 1, which goes along x, and channel
    /// 2, as they are shown. The lines between them are the figure.
    /// None of traces.
    pub fn figure(&self) -> &[(u8, u8)] {
        &self.points[..usize::from(self.len).min(XY_POINTS)]
    }
}

/// An `Option` whose `None` is all zero bytes, so that a static that
/// starts with one is in `.bss`, and not copied from the flash at
/// start. That of `Option` is often the niche of an enum within, as 2
/// in `Settings`, which puts the whole static into `.data`.
#[derive(Clone, Copy)]
pub struct ZeroOption<T: Copy> {
    some: bool,
    value: MaybeUninit<T>,
}

impl<T: Copy> ZeroOption<T> {
    pub const NONE: Self = Self {
        some: false,
        value: MaybeUninit::zeroed(),
    };

    pub fn get(&self) -> Option<T> {
        self.as_ref().copied()
    }

    pub fn as_ref(&self) -> Option<&T> {
        // SAFETY: `some` is set only by `set`, with the value.
        self.some.then(|| unsafe { self.value.assume_init_ref() })
    }

    pub fn set(&mut self, value: T) {
        self.value = MaybeUninit::new(value);
        self.some = true;
    }
}

/// The last capture sent to the screen: what `to_trace` made of it.
struct Screen {
    picture: Picture,
    /// What is known of it besides the samples, and a number that is
    /// another one for every capture put here. Here and not in the
    /// `Event` that tells of it: it is 156 bytes, which every place of
    /// the queue of events would have.
    capture: ZeroOption<(u32, Capture)>,
}

/// Not a critical section: `to_trace` works on it for a long time, and
/// the power key, USB and the key scan are not to wait for that. Every
/// user (`fpga::task`, `ui`) is in the main executor and does not wait
/// while it holds it, so two cannot meet; if one in another executor
/// ever did, it would panic, and the panic turns the power off.
static SCREEN: Mutex<PanicRawMutex, RefCell<Screen>> = Mutex::new(RefCell::new(Screen {
    picture: Picture::new(),
    capture: ZeroOption::NONE,
}));

/// The last capture sent to the screen, as it is to be drawn.
pub fn picture() -> Picture {
    SCREEN.lock(|s| s.borrow().picture)
}

/// The level of a column of the spectrum that is on the screen, in
/// hundredths of a dBV; see `Picture::level`.
pub fn spectrum_level(column: usize) -> Option<i32> {
    SCREEN.lock(|s| s.borrow().picture.level(column))
}

/// The next peak of the spectrum that is on the screen, for `F4` after
/// the multi-function key: `fft::next_peak` of its columns.
pub fn next_peak(after: Option<usize>) -> Option<(usize, usize)> {
    SCREEN.lock(|s| {
        let screen = s.borrow();
        let (_, capture) = screen.capture.as_ref()?;
        let first = capture.settings.axis().first_column();
        fft::next_peak(|c| screen.picture.level(c), first, after)
    })
}

/// The capture that `picture()` is of, with its number: what `ui`
/// measures. Its view is the one it is drawn in, which need not be the
/// one it was taken in: `View::Fft` only if its spectrum is there.
/// `None` before the first one.
pub fn shown() -> Option<(u32, Capture)> {
    SCREEN.lock(|s| s.borrow().capture.get())
}

/// The frequencies along the screen: those of the spectrum that is on
/// it, which keeps the sample rate and the scale it was drawn with until
/// the next one is drawn, and for good while stopped; those of
/// `settings` if there is none.
pub fn spectrum_axis(settings: &Settings) -> fft::Axis {
    SCREEN.lock(|s| {
        s.borrow()
            .capture
            .as_ref()
            .map(|(_, c)| &c.settings)
            .filter(|of| of.fft())
            .unwrap_or(settings)
            .axis()
    })
}

/// The wait between two looks at the FPGA, in which the other tasks of
/// the main executor run.
const POLL: Duration = Duration::from_millis(5);

/// At most this often is a capture sent to the screen. One that is
/// complete sooner is not read at all, which is what takes the time: the
/// acquisition is started anew if another fits in before the screen is
/// due, and the capture is left in the FPGA until then if not. Seen on a
/// device: with every capture read, 64 a second at 10 us/div, the screen
/// got 19 of them, and the processor had nothing left.
const SCREEN_PERIOD: Duration = Duration::from_millis(33);

/// What is set for one channel.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Coupling {
    Dc,
    Ac,
    Gnd,
}

impl Coupling {
    /// As text: "DC".
    pub fn name(self) -> &'static str {
        match self {
            Coupling::Dc => "DC",
            Coupling::Ac => "AC",
            Coupling::Gnd => "GND",
        }
    }

    /// The one a press of the key gives after this.
    fn next(self) -> Self {
        match self {
            Coupling::Dc => Coupling::Ac,
            Coupling::Ac => Coupling::Gnd,
            Coupling::Gnd => Coupling::Dc,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Input {
    pub on: bool,
    pub coupling: Coupling,
    /// V/div, 0 (10 mV/div) to 9 (10 V/div).
    pub scale: u8,
    /// Where 0 V is on the screen, in counts above the middle:
    /// `-VERTICAL_LIMIT` to `VERTICAL_LIMIT`.
    pub position: i8,
    /// The attenuation of the probe, as an index of `PROBES`. It changes
    /// what the voltages are shown as and nothing in the scope.
    pub probe: u8,
    /// The bandwidth limit of the input stage, 20 MHz by the manual.
    pub limit: bool,
}

impl Input {
    /// The attenuation of the probe: 1, 10, 100 or 1000.
    pub fn probe(&self) -> i32 {
        PROBES[usize::from(self.probe).min(PROBES.len() - 1)]
    }

    /// V/div in mV at the tip of the probe.
    pub fn division_mv(&self) -> i32 {
        SCALE_MV[usize::from(self.scale).min(SCALES - 1)] * self.probe()
    }

    /// V/div at the input as text, without the probe: "500 mV".
    pub fn scale_name(&self) -> &'static str {
        SCALE_NAMES[usize::from(self.scale).min(SCALES - 1)]
    }

    /// The byte of the input stage register, and the bit of the relay
    /// coil that is to be pulsed with it.
    fn stage(&self) -> (u8, u8) {
        let scale = usize::from(self.scale).min(SCALES - 1);
        let coil = if scale < SCALE_HIGH {
            STAGE_COIL_LOW
        } else {
            STAGE_COIL_HIGH
        };
        let off = if self.on { 0 } else { STAGE_OFF };
        let limit = if self.limit { STAGE_LIMIT } else { 0 };
        // The stock firmware leaves the coupling bit as it was for GND;
        // here it is that of DC then.
        let coupling = match self.coupling {
            Coupling::Dc => STAGE_DC | STAGE_GAIN[scale],
            Coupling::Ac => STAGE_GAIN[scale],
            Coupling::Gnd => STAGE_DC | STAGE_GAIN_GND,
        };
        (off | limit | coupling, coil)
    }
}

/// The edge the trigger is on.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Slope {
    Rising,
    Falling,
    Either,
}

impl Slope {
    pub fn name(self) -> &'static str {
        match self {
            Slope::Rising => "Rising",
            Slope::Falling => "Falling",
            Slope::Either => "Either",
        }
    }

    fn next(self) -> Self {
        match self {
            Slope::Rising => Slope::Falling,
            Slope::Falling => Slope::Either,
            Slope::Either => Slope::Rising,
        }
    }
}

/// What the scope does when no trigger comes, and after a capture.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sweep {
    /// Captures without a trigger too.
    Auto,
    /// Waits for a trigger.
    Normal,
    /// Waits for a trigger, and stops after the capture.
    Single,
}

impl Sweep {
    pub fn name(self) -> &'static str {
        match self {
            Sweep::Auto => "Auto",
            Sweep::Normal => "Normal",
            Sweep::Single => "Single",
        }
    }

    fn next(self) -> Self {
        match self {
            Sweep::Auto => Sweep::Normal,
            Sweep::Normal => Sweep::Single,
            Sweep::Single => Sweep::Auto,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Trigger {
    /// The channel wanted, 0 or 1. If it is off the trigger is on the
    /// other: `Settings::trigger_channel` tells.
    pub source: u8,
    pub slope: Slope,
    pub sweep: Sweep,
    /// The level on the screen, in its counts from the middle, 25 to a
    /// division: `-LEVEL_LIMIT` to `LEVEL_LIMIT`. `Settings::set_position`
    /// and `Settings::set_scale` move it so that it keeps its voltage.
    pub level: i8,
    /// `TRIGGER_FORCE` is set.
    pub force: bool,
}

/// What the scope is doing, for the screen.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Stopped,
    /// Running, and no capture came for a while.
    Waiting,
    /// The last capture was taken without a trigger, in an auto sweep.
    Auto,
    /// The last capture was triggered.
    Triggered,
    /// The roll mode: samples are shown as they come, without a trigger.
    Roll,
    /// The zero calibration runs.
    Calibrating,
    /// The auto set runs.
    Searching,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Stopped => "Stop",
            State::Waiting => "Wait",
            State::Auto => "Auto",
            State::Triggered => "Trig'd",
            State::Roll => "Roll",
            State::Calibrating => "Cal",
            State::Searching => "Search",
        }
    }
}

/// Where the samples of one channel are among the bytes of a capture:
/// the first, and every which one after it.
#[derive(Clone, Copy)]
struct Layout {
    first: usize,
    step: usize,
}

/// How fast each half of the ADC may be clocked, by the grades of the
/// AD9288: the maximum conversion rate of a half is 100 MS/s for the
/// AD9288BST-100, 80 MS/s for the -80 and 40 MS/s for the -40. See "At
/// 125 MS/s a half of the ADC leaves codes out" in `docs/quirks.md`. A
/// time base whose clock is faster gets the one of the limit: 500 MHz
/// divided by `least_division` or more.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum RateLimit {
    /// No limit: 125 MS/s for each half below 500 ns/div, as the stock
    /// firmware does, which is over every grade.
    Off,
    /// 100 MS/s for each half, the -100: 200 MS/s with one channel.
    Grade100,
    /// 71.4 MS/s for each half (500 MHz / 7), under the 80 MS/s of the
    /// -80: 142.9 MS/s with one channel.
    Grade80,
    /// 38.5 MS/s for each half (500 MHz / 13), under the 40 MS/s of the
    /// -40: 76.9 MS/s with one channel. 500 MHz divided by a whole
    /// number has no 40 MS/s.
    Grade40,
}

impl RateLimit {
    /// In the order of the settings list, the fastest first. The index
    /// is what `storage` saves: 0 and 1 are what a flag of on and off
    /// was before the grades came.
    pub const ALL: [Self; 4] = [Self::Off, Self::Grade100, Self::Grade80, Self::Grade40];

    pub fn index(self) -> u8 {
        self as u8
    }

    pub fn from_index(index: u8) -> Option<Self> {
        Self::ALL.get(usize::from(index)).copied()
    }

    /// The least that the 500 MHz clock is divided by, both dividers
    /// together, for a half of the ADC.
    const fn least_division(self) -> u32 {
        match self {
            Self::Off => 1,
            Self::Grade100 => 5,
            Self::Grade80 => 7,
            Self::Grade40 => 13,
        }
    }

    /// The highest sample rate with one channel, in S/s: 500 MHz over
    /// the least division, twice that with the interleaved sampling, and
    /// 250 MS/s without a limit, the fastest time base.
    pub const fn max_rate(self) -> i64 {
        match self {
            Self::Off => 250_000_000,
            // To the nearest: 142 857 143 S/s for 500 MHz / 7 twice.
            _ => (1_000_000_000 + self.least_division() as i64 / 2) / self.least_division() as i64,
        }
    }

    /// The highest sample rate with one channel, as text.
    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "250 MS/s (over spec)",
            Self::Grade100 => "200 MS/s",
            Self::Grade80 => "142.9 MS/s",
            Self::Grade40 => "76.9 MS/s",
        }
    }
}

/// What the area of the traces shows, and how the captures are taken
/// for it: `F1` after `Time`, `TIM:MODE`.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum View {
    /// The traces over the time.
    Yt,
    /// Bit 1 of the start register is set, which is the roll mode of the
    /// stock firmware. Only from `timebase::SCAN_FROM` on.
    Roll,
    /// Channel 2 over channel 1 in place of both over the time. Only
    /// with both channels on. Nothing of the acquisition is other for it.
    Xy,
    /// The spectrum of the one channel that is on, in place of its
    /// trace: its FFT is done in the half of the memory of the samples
    /// that the other channel leaves free. Nothing of the acquisition is
    /// other for it.
    Fft,
}

impl View {
    /// The next one of `F1` after `Time`: the roll only where there is
    /// one.
    fn next(self, can_roll: bool) -> Self {
        match self {
            Self::Yt if can_roll => Self::Roll,
            Self::Yt | Self::Roll => Self::Xy,
            Self::Xy => Self::Fft,
            Self::Fft => Self::Yt,
        }
    }

    /// As the label of `F1` after `Time` says it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Yt => "Y-T",
            Self::Roll => "Roll",
            Self::Xy => "X-Y",
            Self::Fft => "FFT",
        }
    }
}

/// What can be set of the scope.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Settings {
    pub channels: [Input; 2],
    /// Time base, as `timebase` counts them: 16 is 1 ms/div.
    pub timebase: u8,
    pub view: View,
    pub trigger: Trigger,
    /// Where the trigger is on the screen, in columns right of the
    /// middle: `-POSITION_LIMIT` to `POSITION_LIMIT`.
    pub position: i16,
    /// How fast each half of the ADC may be clocked. `Grade100`, the
    /// default, keeps it at 100 MS/s, not at 125 MS/s, which leaves codes
    /// out: the time bases below 500 ns/div have the clock of that one
    /// then, 200 MS/s with one channel and 100 MS/s with two. `Grade80`
    /// keeps it at 71.4 MS/s, below 2 us/div, and `Grade40` at 38.5 MS/s,
    /// from 2 us/div down.
    pub rate_limit: RateLimit,
    /// The spectrum on a logarithmic frequency scale, and not on a
    /// linear one.
    pub log_frequency: bool,
    /// The window of the spectrum.
    pub fft_window: fft::Window,
    /// How many spectra are averaged, of `fft::AVERAGES`; 1 is none,
    /// `fft::MAX_HOLD` max hold.
    pub fft_average: u8,
    /// One channel alone is sampled by both halves of the ADC in turn
    /// below 1 us/div, at twice the rate. Off, by one half: the
    /// halves differ in gain, which puts an image of the signal at half
    /// the sample rate less its frequency into the spectrum, see "7. The
    /// interleaved samples do not match" in `docs/quirks.md`.
    pub interleave: bool,
    /// The level of the top of the grid of the spectrum, in hundredths
    /// of a dBV at the tip of the probe: `fft::REFERENCE_LOWEST` to
    /// `fft::REFERENCE_HIGHEST`. Not that of the input: V/div does not
    /// move the spectrum.
    pub fft_reference: i16,
    /// dB/div of the spectrum, of `fft::SCALES`.
    pub fft_scale: u8,
}

impl Settings {
    /// The settings at start: channel 1 alone, DC, 500 mV/div, 1 ms/div,
    /// the test signal at 1 kHz, and the trigger on its rising edge half
    /// way up, at 1 V, auto sweep, and the limit of the sample rate on.
    pub const START: Self = Self {
        channels: [
            Input {
                on: true,
                coupling: Coupling::Dc,
                scale: 5,
                position: 0,
                probe: 0,
                limit: false,
            },
            Input {
                on: false,
                coupling: Coupling::Dc,
                scale: 5,
                position: 0,
                probe: 0,
                limit: false,
            },
        ],
        timebase: timebase::START,
        view: View::Yt,
        trigger: Trigger {
            source: 0,
            slope: Slope::Rising,
            sweep: Sweep::Auto,
            level: 50,
            force: false,
        },
        position: 0,
        rate_limit: RateLimit::Grade100,
        log_frequency: false,
        fft_window: fft::Window::Hann,
        fft_average: 1,
        interleave: true,
        // `fft::top_dbv` at 500 mV/div with a 1X probe.
        fft_reference: 1000,
        fft_scale: 10,
    };

    /// The channel mode of the calibration: 0 with one channel on, 1 with
    /// both.
    /// The roll mode: bit 1 of the start register.
    pub fn roll(&self) -> bool {
        self.view == View::Roll
    }

    /// The X-Y mode.
    pub fn xy(&self) -> bool {
        self.view == View::Xy
    }

    /// The spectrum.
    pub fn fft(&self) -> bool {
        self.view == View::Fft
    }

    /// The channel of the spectrum: the one that is on.
    pub fn spectrum_channel(&self) -> usize {
        usize::from(!self.channels[0].on)
    }

    /// The level of the top of the grid of the spectrum in hundredths of
    /// a dBV, and the hundredths of a dB of a count of the screen.
    pub fn fft_grid(&self) -> (i32, i32) {
        (
            i32::from(self.fft_reference),
            fft::count_cdb(self.fft_scale),
        )
    }

    /// Moves the spectrum a fifth of a division up or down, as `Up` and
    /// `Down` move a trace, but by 1 dB at least, so that the top of the
    /// grid stays at a whole dB; or with `None` puts the top of the grid
    /// at `fft::top_dbv` of the channel, as `Enter` does.
    fn move_spectrum(&mut self, up: Option<bool>) {
        let (top, count) = self.fft_grid();
        let step = (5 * count).max(100);
        let top = match up {
            // Up: the top of the grid is lower.
            Some(up) => top + if up { -step } else { step },
            None => fft::top_dbv(self.channels[self.spectrum_channel()].division_mv()),
        };
        self.fft_reference = top.clamp(
            i32::from(fft::REFERENCE_LOWEST),
            i32::from(fft::REFERENCE_HIGHEST),
        ) as i16;
    }

    /// The frequencies along the screen with the spectrum, by the sample
    /// rate.
    pub fn axis(&self) -> fft::Axis {
        fft::Axis::new(
            1_000_000_000_000_000 / self.sample_period(),
            self.log_frequency,
        )
    }

    /// Leaves the X-Y mode if not both channels are on, the spectrum if
    /// both are, and the roll if the time base has none.
    fn keep_view(&mut self) {
        let both = self.channels.iter().all(|c| c.on);
        if (self.view == View::Xy && !both)
            || (self.view == View::Fft && both)
            || (self.view == View::Roll && self.timebase < timebase::SCAN_FROM)
        {
            self.view = View::Yt;
        }
    }

    /// Shows the spectrum of channel `keep`, or of the other one if that
    /// is off, and turns the other off.
    fn show_spectrum(&mut self, keep: usize) {
        let keep = if self.channels[keep.min(1)].on {
            keep.min(1)
        } else {
            1 - keep.min(1)
        };
        self.channels[1 - keep].on = false;
        self.view = View::Fft;
    }

    fn mode(&self) -> usize {
        usize::from(self.channels.iter().all(|c| c.on))
    }

    /// Where the samples of a channel are in a capture taken with these
    /// settings. `None` if the channel is off.
    fn layout(&self, ch: usize) -> Option<Layout> {
        if !self.channels[ch].on {
            None
        } else if self.mode() == 1 {
            Some(Layout { first: ch, step: 2 })
        } else {
            Some(Layout { first: 0, step: 1 })
        }
    }

    /// The channel the trigger is on: the one wanted if it is on, the
    /// other if not.
    pub fn trigger_channel(&self) -> usize {
        let wanted = usize::from(self.trigger.source).min(1);
        if self.channels[wanted].on {
            wanted
        } else {
            1 - wanted
        }
    }

    /// The trigger level in uV at the tip of the probe, by the V/div,
    /// the position and the probe of the channel the trigger is on. A
    /// count is 1/25 of a division, 400 uV at 10 mV/div: in uV it is
    /// whole.
    pub fn trigger_level_uv(&self) -> i64 {
        let input = &self.channels[self.trigger_channel()];
        (i64::from(self.trigger.level) - i64::from(input.position))
            * i64::from(input.division_mv())
            * 1000
            / 25
    }

    /// Moves channel `ch` to `position`. The trigger level of that
    /// channel moves with it and keeps its voltage, as on other scopes,
    /// unless it would go past `LEVEL_LIMIT`, where it stops.
    pub fn set_position(&mut self, ch: usize, position: i8) {
        let position = position.clamp(-VERTICAL_LIMIT, VERTICAL_LIMIT);
        if ch == self.trigger_channel() {
            let shift = i32::from(position) - i32::from(self.channels[ch].position);
            self.trigger.level = level(i32::from(self.trigger.level) + shift);
        }
        self.channels[ch].position = position;
    }

    /// Sets V/div of channel `ch`, an index of `SCALE_MV`. The trigger
    /// level of that channel keeps its voltage, to the nearest count,
    /// unless it would go past `LEVEL_LIMIT`, where it stops.
    pub fn set_scale(&mut self, ch: usize, scale: u8) {
        let scale = scale.min(SCALES as u8 - 1);
        let input = &self.channels[ch];
        if ch == self.trigger_channel() && scale != input.scale {
            let position = i32::from(input.position);
            let above = i32::from(self.trigger.level) - position;
            let (old, new) = (
                SCALE_MV[usize::from(input.scale).min(SCALES - 1)],
                SCALE_MV[usize::from(scale)],
            );
            let product = above * old;
            // To the nearest, half way away from 0.
            let above = (product + product.signum() * new / 2) / new;
            self.trigger.level = level(position + above);
        }
        self.channels[ch].scale = scale;
    }

    /// The trigger and control register without the bit of the
    /// generator, which `Fpga::control` adds: the channel and the edge
    /// of the trigger.
    fn trigger_register(&self) -> u8 {
        let source = if self.trigger_channel() == 0 {
            TRIGGER_CH1
        } else {
            0
        };
        let slope = match self.trigger.slope {
            Slope::Rising => 0,
            Slope::Falling => TRIGGER_FALLING,
            Slope::Either => TRIGGER_EITHER,
        };
        let force = if self.trigger.force { TRIGGER_FORCE } else { 0 };
        source | slope | force
    }

    /// How long a capture takes at the least: its samples at the sample
    /// rate.
    pub fn capture_time(&self) -> Duration {
        Duration::from_micros(DEPTH as u64 * self.sample_period() / 1_000_000)
    }

    /// The one channel that is on is sampled by both halves of the ADC
    /// in turn, at twice the rate, unless `interleave` is off.
    pub fn interleaved(&self) -> bool {
        self.interleave && self.mode() == 0 && self.timebase < timebase::INTERLEAVED_BELOW
    }

    /// The two dividers of the clock, what is written with `c8 07` and
    /// to register `0f`: those of the time base, or, where they would
    /// clock a half of the ADC faster than `rate_limit` lets it, the
    /// divider of the limit and no second one. With `Grade100` that is
    /// the clock of 500 ns/div.
    pub fn clock(&self) -> (u8, u32) {
        let clock = timebase::clock(self.timebase);
        let divider = timebase::divider(self.timebase);
        let least = self.rate_limit.least_division();
        if (u32::from(clock) + 1) * (divider + 1) < least {
            ((least - 1) as u8, 0)
        } else {
            (clock, divider)
        }
    }

    /// Which of `FAST_CLOCKS` the FPGA has, without the interleaved
    /// sampling, whose correction has what the clock moves already.
    /// `None` at the clock of the zero calibration, 10 MHz.
    pub fn fast_clock(&self) -> Option<usize> {
        if self.interleaved() {
            return None;
        }
        let clock = self.clock().0;
        FAST_CLOCKS.iter().position(|&c| c == clock)
    }

    /// The fastest clock, that of the time bases below 500 ns/div, for
    /// which bit 1 of the acquisition mode register is set.
    fn fast(&self) -> bool {
        self.clock().0 < timebase::clock(timebase::FAST_BELOW)
    }

    /// Which of the sample rates of `RateLimit::ALL` the interleaved
    /// sampling has, by the clock and not by the limit: without one it is
    /// 200 MS/s at 500 ns/div.
    pub fn interleaved_rate(&self) -> usize {
        let (clock, divider) = self.clock();
        let division = (u32::from(clock) + 1) * (divider + 1);
        RateLimit::ALL
            .iter()
            .rposition(|limit| limit.least_division() <= division)
            .unwrap_or(0)
    }

    /// Time from one sample of a channel to the next in ps.
    pub fn sample_period(&self) -> u64 {
        let (clock, divider) = self.clock();
        timebase::period(clock, divider, self.interleaved())
    }

    /// How many halves of a period of the clock of the ADC there are from
    /// one sample of a channel to the next with both channels on. The
    /// ADC takes channel 2 one of them before channel 1: see "The clocks
    /// of the two halves" in `docs/fpga.md`. `None` with one channel, and
    /// where that is less than a twentieth of a sample.
    fn half_clocks(&self) -> Option<i32> {
        let divider = self.clock().1;
        (self.mode() == 1 && divider < 10).then_some(2 * (divider as i32 + 1))
    }

    /// How much later the samples of a channel were taken than those of
    /// the channel of the trigger, which the time is counted by, in
    /// halves of a period of the clock of the ADC: 0, 1 or -1.
    fn later(&self, ch: usize) -> i32 {
        if self.half_clocks().is_none() || ch == self.trigger_channel() {
            0
        } else {
            1 - 2 * ch as i32
        }
    }

    /// The same in ps.
    pub fn later_ps(&self, ch: usize) -> i64 {
        i64::from(self.later(ch)) * 1000 * (i64::from(self.clock().0) + 1)
    }

    /// The acquisition mode register, see "Register 0e" in
    /// `docs/fpga.md`: the channels that are on, and what the fast time
    /// bases need.
    fn mode_register(&self) -> u8 {
        let channels = u8::from(self.channels[0].on) << 2 | u8::from(self.channels[1].on) << 3;
        let fast = u8::from(self.fast()) << 1;
        // Bit 0, and bit 4 or 5 for the channel that is sampled so.
        let interleaved = if self.interleaved() {
            MODE_INTERLEAVED | channels << 2
        } else {
            0
        };
        channels | fast | interleaved
    }

    /// How many samples of a capture are before the trigger; the rest of
    /// the `DEPTH` are after it. `PRE`, the half, where a capture is
    /// soon complete. From `timebase::SCAN_FROM` on, where it is the wait
    /// before anything is shown, only what is left of the trigger on the
    /// screen, by its position, and a little more: 0.6 s at 100 ms/div
    /// with the trigger in the middle, not 1.5 s. The stock firmware has
    /// its `pre` follow the position at every time base, around the half.
    /// Seen on a device with 632 and 332. At most 1532, nine divisions
    /// right.
    fn pre(&self) -> usize {
        if self.timebase < timebase::SCAN_FROM {
            return usize::from(PRE);
        }
        let columns = COLUMNS as i32 / 2 + i32::from(self.position);
        (columns * SLOW_SAMPLES_PER_COLUMN + 2 * EDGE_WINDOW as i32).max(PRE_LEAST as i32) as usize
    }

    /// What is written for the samples before and after the trigger. The
    /// stock firmware halves both below 1 us/div if a function that was
    /// not read says so. With the interleaved sampling the FPGA counts
    /// pairs of samples: with the halves the trigger is where it should
    /// be, seen on a device.
    fn pre_post(&self) -> (u16, u16) {
        let pre = self.pre() as u16;
        let post = DEPTH as u16 - pre;
        if self.interleaved() {
            (pre / 2, post / 2)
        } else {
            (pre, post)
        }
    }
}

pub enum Command {
    /// The `Run/Stop` key.
    RunStop,
    /// The next V/div of a channel, 0 or 1: the coarser or the finer.
    Scale { channel: usize, coarser: bool },
    /// The next coupling of a channel: DC, AC, GND and round again.
    Coupling { channel: usize },
    /// The next attenuation of the probe of a channel, round again
    /// after the last.
    Probe { channel: usize },
    /// The bandwidth limit on or off.
    Limit { channel: usize },
    /// The next limit of the sample rate, `Settings::rate_limit`, in the
    /// order of `RateLimit::ALL`: the slower one (`Left`) or the faster
    /// one (`Right`), and with `round` round again after the last
    /// (`Enter`, the faster one). The row of the settings list.
    RateLimit { slower: bool, round: bool },
    /// `Settings::interleave` on or off.
    Interleave,
    /// A channel a step up or down on the screen.
    Vertical { channel: usize, up: bool },
    /// A channel to the middle of the screen.
    VerticalMiddle { channel: usize },
    /// Turns a channel on or off. Not off if the other is off.
    Enable { channel: usize },
    /// The next time base: the slower or the faster.
    Timebase { slower: bool },
    /// The next of `TEST_FREQUENCIES` for the test signal, the higher
    /// (`Right`) or the lower (`Left`), and with `round` round again
    /// after the last (`Enter`, the higher). Nothing on a model with a
    /// generator.
    TestSignal { higher: bool, round: bool },
    /// The next mode: Y-T, the roll where there is one, X-Y and round
    /// again.
    Mode,
    /// The other frequency scale of the spectrum: linear or logarithmic.
    FrequencyScale,
    /// The next window of the spectrum.
    FftWindow,
    /// The next number of spectra that are averaged.
    FftAverage,
    /// The next dB/div of the spectrum, of `fft::SCALES`.
    FftScale,
    /// The spectrum of the other channel: it is turned on and the one
    /// of the spectrum off.
    FftSource,
    /// What `Vertical` and `VerticalMiddle` are with the spectrum: it
    /// moves up or down, see `Settings::move_spectrum`, and not the
    /// channel.
    MoveSpectrum(Option<bool>),
    /// A change of the trigger.
    Trigger(TriggerChange),
    /// From the remote control. `ANSWER` tells how it went.
    Remote(Remote),
    /// The trigger a division to the right or to the left on the screen.
    Position { right: bool },
    /// The trigger to the middle of the screen.
    PositionMiddle,
    /// The zero calibration, see `Fpga::calibrate_zero`.
    ZeroCalibration,
    /// The row `Reset settings` of the settings list: the scope and the
    /// generator as `*RST` sets them, and `Event::Reset` to the screen
    /// for what that keeps. The scope runs after it, unless the
    /// multimeter or the generator is on the screen.
    Reset,
    /// The `Auto` key, see `Fpga::auto_set`.
    AutoSet,
    /// The multimeter is entered, which stops the scope, or left, after
    /// which the scope runs again if it did before.
    Suspend(bool),
    /// The multimeter holds its reading, which the LED of the stop
    /// shows, or goes on.
    Hold(bool),
    /// The keys of the generator.
    Generator(GeneratorSet),
}

impl Command {
    /// Whether it is a key of the scope, which is dropped when it was
    /// pressed while the zero calibration or the auto set ran: just
    /// before `ui` heard of it and locked the keys. The rest
    /// is done as ever: the remote control waits for the answer, the
    /// multimeter for the scope to stand still, and the screen of the
    /// generator follows what the task tells.
    fn scope_key(&self) -> bool {
        !matches!(
            self,
            Command::Remote(_) | Command::Suspend(_) | Command::Hold(_) | Command::Generator(_)
        )
    }
}

/// What is asked of the generator, by the keys and by the remote
/// control.
#[derive(Clone, Copy)]
pub enum GeneratorSet {
    /// The screen of the generator, which stops the scope, or the scope
    /// again. A model without a generator has the screen too, for its
    /// test signal.
    Mode(bool),
    /// Takes the device for one with a generator, whatever the FPGA
    /// says, until it is turned off; or not any more. For trying the
    /// screen and the writes on a model without one.
    Force(bool),
    /// The settings of the start.
    Reset,
    /// The output on or off; the other of the two if `None`.
    Output(Option<bool>),
    /// A wave type; the next one if `None`. An arbitrary one without a
    /// table is refused, and passed over.
    Wave(Option<Wave>),
    /// The table of this wave, `Wave::Arbitrary` or one of the slots, is
    /// another: it is written again if that is the wave.
    Table(Wave),
    /// A parameter a step up or down, with the step of the frequency
    /// that is chosen.
    Step {
        parameter: Parameter,
        up: bool,
        step: u32,
    },
    /// A parameter in its unit, see `awg::Parameter`. Refused if it
    /// cannot be set with the others as they are.
    Value(Parameter, i32),
}

/// What there is of a generator and what it is set to, for the screen
/// and the remote control.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct GeneratorStatus {
    /// The device has a generator, or is taken for one that has.
    pub present: bool,
    /// It is only taken for one.
    pub forced: bool,
    /// The screen of the generator is on.
    pub on: bool,
    /// What is put out. Without a generator it is the test signal, of
    /// which the frequency and the duty cycle can be set.
    pub settings: Generator,
}

static GENERATOR: Mutex<CriticalSectionRawMutex, Cell<GeneratorStatus>> =
    Mutex::new(Cell::new(GeneratorStatus {
        present: false,
        forced: false,
        on: false,
        settings: Generator::test_signal(1000),
    }));

/// As of the last `Event::Generator`.
pub fn generator() -> GeneratorStatus {
    GENERATOR.lock(|g| g.get())
}

pub enum TriggerChange {
    /// The other channel, if it is on.
    Source,
    /// The next slope: rising, falling, either and round again.
    Slope,
    /// The next sweep: auto, normal, single and round again.
    Sweep,
    /// The level a step up or down.
    Level { up: bool },
    /// The level half way between the least and the greatest sample of
    /// the last capture.
    Middle,
    /// `TRIGGER_FORCE` on or off.
    Force,
}

pub static COMMANDS: Channel<CriticalSectionRawMutex, Command, 4> = Channel::new();

/// What the remote control asks for: settings as values, not as steps
/// from what is set, and the samples of a capture. Channels are 0 or 1.
#[derive(Clone, Copy)]
pub enum Remote {
    /// Runs or stops.
    Run(bool),
    /// Makes the sweep a single one and runs.
    Single,
    /// The settings of the start, and runs.
    Reset,
    /// Not off if the other channel is off.
    Display {
        channel: usize,
        on: bool,
    },
    Coupling {
        channel: usize,
        coupling: Coupling,
    },
    /// V/div as an index of `SCALE_MV`.
    Scale {
        channel: usize,
        scale: u8,
    },
    /// The attenuation of the probe of a channel, as an index of
    /// `PROBES`.
    Probe {
        channel: usize,
        probe: u8,
    },
    /// Where 0 V of a channel is, in counts of the screen above the
    /// middle.
    Vertical {
        channel: usize,
        position: i8,
    },
    /// As `timebase` counts them.
    Timebase(u8),
    /// The trigger on the screen, in columns right of the middle.
    Position(i16),
    /// Not on below `timebase::SCAN_FROM`. Ends the X-Y mode.
    Roll(bool),
    /// The X-Y mode, which turns both channels on and ends the roll.
    Xy(bool),
    /// The spectrum, which turns off the channel the keys do not act on
    /// and ends the roll.
    Fft(bool),
    /// The frequency scale of the spectrum: logarithmic or linear.
    LogFrequency(bool),
    /// The window of the spectrum.
    FftWindow(fft::Window),
    /// How many spectra are averaged, of `fft::AVERAGES`.
    FftAverage(u8),
    /// The level of the top of the grid of the spectrum, in hundredths
    /// of a dBV.
    FftReference(i16),
    /// dB/div of the spectrum, of `fft::SCALES`.
    FftScale(u8),
    Sweep(Sweep),
    /// Not a channel that is off.
    Source(usize),
    Slope(Slope),
    /// In counts of the screen from the middle.
    Level(i8),
    /// The zero calibration; refused if an input is not at 0 V.
    ZeroCalibration,
    /// Drops what the zero calibration found, in the flash too.
    ZeroClear,
    /// The auto set; refused if no channel that is on has a signal.
    AutoSet,
    /// `Settings::rate_limit`.
    RateLimit(RateLimit),
    /// `Settings::interleave`.
    Interleave(bool),
    /// Puts the samples of a channel of the capture that is held into
    /// `WAVEFORM`: with the corrections, or `raw`, as the FPGA gave
    /// them.
    Waveform {
        channel: usize,
        raw: bool,
    },
    Limit {
        channel: usize,
        on: bool,
    },
    /// Has the FPGA take one capture without a trigger. Not while
    /// stopped.
    Force,
    /// Puts the levels of the spectrum that is shown into `WAVEFORM`,
    /// see `Waveform::spectrum`. Refused if the spectrum is not shown,
    /// and with `NoData` if there is none yet.
    Spectrum,
    /// Keeps the capture that is held, so that both its channels can be
    /// taken with `Waveform`, one after the other: no other is read
    /// until this is taken back, or for `LEASE` at the most.
    Lease(bool),
    /// The remote mode was turned off: the capture that is held is drawn
    /// before the answer, so that `DISP:DATA?` after it has its traces.
    Redraw,
    Generator(GeneratorSet),
    /// Puts the IDs and the status of the FPGA's configuration port into
    /// `WAVEFORM`, see `ufm::IDS`.
    #[cfg(feature = "fpga-readback")]
    ConfigIds,
    /// Puts a piece of the FPGA's configuration flash into `WAVEFORM`,
    /// see `ufm::Port::config`; `NoData` past the end, and on the
    /// computer.
    #[cfg(feature = "fpga-readback")]
    ConfigRead(u8),
    /// Loads the gateware into the SRAM of the FPGA, or the design of its
    /// flash again: `gateware::REPORT` tells how it went.
    /// The scope does nothing more until the next start, but with
    /// `gateware/third.v`.
    #[cfg(feature = "fpga-load")]
    Gateware(crate::gateware::Task),
    /// Has `gateware/second.v` take its 6144 samples, with this offset of
    /// channel 1 and these bits of its register `16`.
    #[cfg(feature = "fpga-load")]
    GatewareTake {
        offset: u16,
        test: u8,
    },
    /// Puts half 0 or 1 of them into `WAVEFORM`.
    #[cfg(feature = "fpga-load")]
    GatewareRead(usize),
    /// Turns these bits of register `16` of `gateware/third.v`.
    #[cfg(feature = "fpga-load")]
    GatewareTest(u8),
    /// Reads the version and starts a capture so many times, with whichever
    /// design runs: `gateware::LINK` has what went wrong.
    #[cfg(feature = "fpga-load")]
    GatewareLink(u32),
}

/// Why a `Remote` was not done.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Refused {
    /// Not with what is set otherwise.
    Conflict,
    /// The zero calibration failed (`Zeroed::Failed`).
    Failed,
    /// The auto set found no signal.
    NoSignal,
    /// There is no capture, or not of that channel.
    NoData,
    /// The device has no generator.
    Missing,
    /// A value of the generator that cannot be set.
    Range,
}

/// How a zero calibration went.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Zeroed {
    /// Everything was found.
    Done,
    /// A capture did not come, or an input did not look as one with
    /// nothing connected: everything stays as it was before.
    Failed,
}

/// The zero calibration that was saved, as it is read at start.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum SavedZero {
    /// None is saved.
    Missing,
    /// One that ran on the battery.
    Battery,
    /// One that ran on external power.
    External,
    /// One that does not say which supply it ran on.
    Unknown,
}

/// The answer to the last `Remote`. One asks at a time.
pub static ANSWER: Signal<CriticalSectionRawMutex, Result<(), Refused>> = Signal::new();

/// What the scope is set to and what it is doing, for the remote control.
#[derive(Clone, Copy)]
pub struct Status {
    pub settings: Settings,
    pub running: bool,
    pub state: State,
    /// `None` until the UFM was read, and if it has none.
    pub serial: Option<Serial>,
    /// What the zero calibration found of the interleaved sampling, see
    /// `Fpga::zero`.
    pub interleave: Interleave,
    /// Of each channel as it is set, what the zero calibration found of
    /// the offset DAC, see `Fpga::found_offsets`.
    pub offsets: [Option<(u16, u16)>; 2],
    /// Where the samples of each channel are with coupling GND, in counts
    /// from the middle, in the channel mode and at the clock that are
    /// set, if the zero calibration found it (`Fpga::gnd_level`).
    pub gnd: [Option<i32>; 2],
    /// The supply the device is on, `true` external power, and the
    /// supply the zero calibration ran on and its shifts, see
    /// `Fpga::power_shift`.
    pub external: bool,
    pub power: Option<bool>,
    pub shift: [Option<i8>; 2],
    /// Of each channel as it is set, in the channel mode that is set:
    /// what is added to the offset DAC value of the middle at each of the
    /// fast clocks, see `Fpga::clock_shifts`.
    pub clocks: [[Option<i32>; CLOCKS]; 2],
    /// Counts the captures that were read: another number is another
    /// capture. The parts of a slow acquisition, and those of the roll
    /// while they begin at its first sample, have the number of their
    /// capture and more points each time; the roll that has all its
    /// points is another capture each time it is read.
    pub sequence: u32,
    /// How many points the capture that is held has: with `sequence`,
    /// which part of a capture it is.
    pub points: u16,
    /// There is a capture to read with `Remote::Waveform`.
    pub held: bool,
    /// The number and the points of the capture that went into the
    /// spectrum last, as `sequence` and `points`: `Remote::Spectrum`
    /// sends the average of it.
    pub spectrum: (u32, u16),
}

static STATUS: Mutex<CriticalSectionRawMutex, Cell<Status>> = Mutex::new(Cell::new(Status {
    settings: Settings::START,
    running: false,
    state: State::Stopped,
    serial: None,
    interleave: [None; 2],
    offsets: [None; 2],
    gnd: [None; 2],
    external: false,
    power: None,
    shift: [None; 2],
    clocks: [[None; CLOCKS]; 2],
    sequence: 0,
    points: 0,
    held: false,
    spectrum: (0, 0),
}));

/// How many points a capture that is held has, `Status::points`.
fn points_of(held: Option<&Capture>) -> u16 {
    held.map_or(0, |c| c.valid.1.saturating_sub(c.valid.0))
}

/// As of the last pass of the task, and of the last `ANSWER`.
pub fn status() -> Status {
    STATUS.lock(|s| s.get())
}

/// The samples of one channel of a capture, with the correction, as they
/// are shown: `MIDDLE` and the position of the channel is 0 V and a
/// division is 25.
pub struct Waveform {
    pub samples: [u8; DEPTH],
    /// How many of `samples` there are.
    pub points: usize,
    /// What the capture was taken with: see `settings`. Not a
    /// `Settings`, so that `WAVEFORM` is in `.bss`.
    settings: ZeroOption<Settings>,
    /// The number of the capture, as `Status::sequence` counts them.
    pub sequence: u32,
    /// Which of the samples the trigger is, were the first one 0;
    /// negative if the samples before the trigger are not there. 0 for
    /// a capture without a trigger, the roll and the auto sweep that
    /// did not wait for one: the time is counted from its first sample.
    pub trigger: i32,
    /// After `Remote::Spectrum`: how many spectra the levels are the
    /// average of, or `fft::MAX_HOLD` for max hold. 0 after
    /// `Remote::Waveform` too.
    pub spectra: u8,
}

// The levels of a spectrum take the place of the samples.
const _: () = assert!(DEPTH >= 2 * fft::BINS);

impl Waveform {
    /// What the capture was taken with; `Settings::START` before the
    /// first one.
    pub fn settings(&self) -> &Settings {
        self.settings.as_ref().unwrap_or(&Settings::START)
    }

    /// After `Remote::Spectrum`, in place of the samples: the level of
    /// each bin as `fft::level` gives it, two bytes each. `points` is
    /// `fft::BINS` and `settings` those the spectrum is of.
    pub fn spectrum(&self) -> &[u8; 2 * fft::BINS] {
        // Does not fail: the size is checked above.
        self.samples.first_chunk().unwrap()
    }

    fn spectrum_mut(&mut self) -> &mut [u8; 2 * fft::BINS] {
        self.samples.first_chunk_mut().unwrap()
    }

    /// The level of bin `k` of `spectrum`.
    pub fn level(&self, k: usize) -> i16 {
        let bytes = self.spectrum();
        i16::from_le_bytes([bytes[2 * k], bytes[2 * k + 1]])
    }
}

/// The calibration record as the start-up read it from the UFM; not set
/// if it could not be read. Never read again, nor changed: `DIAG:UFM?`
/// sends these bytes.
pub static CALIBRATION: OnceLock<Calibration> = OnceLock::new();

/// Makes `CALIBRATION` of the record of the UFM and of the copy in the
/// flash; for a device that has no copy and whose UFM has not all of
/// what the factory wrote, of what an older stock firmware left in the
/// flash, which is made the copy. Not inlined: the 1 KB of it and what
/// the reads of the flash need are on the stack only for as long as it
/// runs, not in the frame of the task.
#[inline(never)]
fn keep_calibration(record: &[u8; ufm::SIZE]) -> &'static Calibration {
    let (param, current) = Calibration::parts(record);
    let factory =
        crate::storage::factory().or_else(|| crate::storage::import_factory(!param, !current));
    CALIBRATION.get_or_init(|| Calibration::new(*record, factory))
}

/// Filled by `Remote::Waveform`, which is refused while it is locked.
pub static WAVEFORM: AsyncMutex<CriticalSectionRawMutex, Waveform> = AsyncMutex::new(Waveform {
    samples: [0; DEPTH],
    points: 0,
    settings: ZeroOption::NONE,
    sequence: 0,
    trigger: 0,
    spectra: 0,
});

/// What became of the reads so far. See "One transfer in two hundred is
/// not answered" in `docs/quirks.md`.
#[derive(Clone, Copy, Default)]
pub struct Counters {
    /// Transfers that read something, every attempt counted.
    pub transfers: u32,
    /// Transfers in which every byte read was `0xff`.
    pub unanswered: u32,
    /// Reads given up after `ATTEMPTS` transfers.
    pub failed: u32,
    /// Captures read and found good.
    pub captures: u32,
    /// Captures dropped: no end address in range, or zero in every second
    /// byte and not in the others.
    pub dropped: u32,
    /// Captures that were not read, since the screen had one too short a
    /// time before: see `SCREEN_PERIOD`.
    pub skipped: u32,
    /// Starts written again, since the status still said complete after
    /// them: see `Fpga::start`.
    pub unheard: u32,
}

/// The samples of one channel in a capture, as the FPGA gave them,
/// without the correction.
#[derive(Clone, Copy)]
pub struct Stats {
    pub min: u8,
    pub max: u8,
    pub mean: u8,
}

/// The same of a channel with the correction, as it is shown: in tenths
/// of a count above 0 V. A count is a 25th of a division.
#[derive(Clone, Copy)]
pub struct Levels {
    pub min: i32,
    pub max: i32,
    pub mean: i32,
    /// The root of the mean of the squares of the samples from 0 V.
    pub rms: i32,
}

/// What the edges of a channel through the middle of its signal tell,
/// see `measure`: the period and the rise and fall times in hundredths
/// of a sample, the duty cycle in tenths of a percent. `None` where the
/// capture has too few edges.
#[derive(Clone, Copy)]
pub struct Timing {
    pub period: Option<u32>,
    pub duty: Option<u16>,
    pub rise: Option<u32>,
    pub fall: Option<u32>,
}

impl Levels {
    /// A level in mV at the tip of the probe of `input`.
    pub fn mv(level: i32, input: &Input) -> i32 {
        (i64::from(level) * i64::from(input.division_mv()) / 250) as i32
    }
}

/// The highest bin of a spectrum, between the bins.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct Peak {
    /// Its frequency, in mHz.
    pub mhz: u64,
    /// Its level, in hundredths of a dBV.
    pub dbv: i32,
}

/// What is known of a capture besides its samples.
#[derive(Clone, Copy)]
pub struct Capture {
    /// What was set when the acquisition was started.
    pub settings: Settings,
    /// Which of its samples there are, the first and the one after the
    /// last: all of them, or only the first ones while a slow acquisition
    /// still runs, or only the last ones in a roll that began not long
    /// ago.
    pub valid: (u16, u16),
    /// Of each channel that was on.
    pub channels: [Option<Stats>; 2],
    pub levels: [Option<Levels>; 2],
    pub timing: [Option<Timing>; 2],
    /// Of the spectrum, which `to_trace` makes.
    pub peak: Option<Peak>,
    /// The first sample past the trigger level on an edge of the slope
    /// set, the nearest to where the trigger should be and within 16
    /// samples of it, counted from there. `None` if there is no such
    /// edge.
    pub edge: Option<i8>,
    /// The sample nearest to where the signal crossed the trigger level,
    /// on a straight line between that sample and the one before it;
    /// counted as `edge` is. 0 if there is no edge.
    pub crossing: i8,
    /// The mean distance of the rising edges through the trigger level
    /// in the whole capture, in tenths of a sample. `None` with fewer than
    /// two edges. With the test signal on the input it tells whether the
    /// sample rate is what the time base should give.
    pub period: Option<u16>,
    /// The first of those edges, counted from the start of the capture.
    /// With one edge in the capture it is where the trigger was.
    pub first_edge: Option<u16>,
    /// With the interleaved sampling, for the samples below the middle
    /// of the signal and for the others, as the FPGA gave them: their
    /// mean, and the mean of the even ones less that of the odd ones in
    /// tenths of a count. All are in the first if the signal is flat.
    pub halves: Option<[Option<(u8, i16)>; 2]>,
    /// The FPGA said that the trigger came: not in the roll, nor in an
    /// auto sweep that did not wait for it. The task sets it.
    pub triggered: bool,
}

impl Capture {
    /// Takes the settings of `settings` that are only of how a capture is
    /// shown, the probes, and of the spectrum the frequency scale, the
    /// window, the averaging, the top of the grid and dB/div, so that a
    /// capture held while stopped is shown with them, and one that was
    /// started before they changed too. The acquisition is not started
    /// anew for them.
    fn show_as(&mut self, settings: &Settings) {
        self.settings.log_frequency = settings.log_frequency;
        self.settings.fft_window = settings.fft_window;
        self.settings.fft_average = settings.fft_average;
        self.settings.fft_reference = settings.fft_reference;
        self.settings.fft_scale = settings.fft_scale;
        for (of, now) in self.settings.channels.iter_mut().zip(&settings.channels) {
            of.probe = now.probe;
        }
    }
}

struct Fpga {
    link: Link,
    counters: Counters,
    settings: Settings,
    /// The settings the acquisition that runs was started with.
    started: Settings,
    /// When it was started.
    began: Instant,
    /// A capture of the acquisition that began then has its number,
    /// `Status::sequence`: its other parts keep it.
    numbered: bool,
    /// In the roll: the write address that was read last, in pairs of
    /// bytes, and the samples taken since the start, `DEPTH` at most.
    roll_at: usize,
    rolled: usize,
    /// In the roll: samples of the part that was numbered last are no
    /// more in the newest `DEPTH`, so that the next part does not begin
    /// where that one did.
    roll_moved: bool,
    /// A register was written since the last start.
    wrote: bool,
    /// The last start came after other writes and may not have been
    /// heard.
    unsure: bool,
    /// What the zero calibration found: the offset DAC values by
    /// channel mode, channel and V/div, the level with coupling GND, and
    /// the interleaved sampling by channel and sample rate
    /// (`Settings::interleaved_rate`). What was not measured is taken
    /// from the nominal values here; the self-calibration of the stock
    /// firmware, in the UFM, is not used.
    zero: Zero,
    /// The device is on external power (USB), as the task saw it last:
    /// the offsets are for it.
    external: bool,
    /// What the generator is set to, on a model that has one.
    generator: Generator,
    /// The FPGA said at start that there is a generator.
    has_generator: bool,
    /// The device is taken for one with a generator.
    forced: bool,
    /// `gateware/third.v` runs, and not Hantek's design.
    #[cfg(feature = "fpga-load")]
    third: bool,
    /// What `Remote::GatewareTest` asked for.
    #[cfg(feature = "fpga-load")]
    test: u8,
}

impl Fpga {
    fn new(link: Link) -> Self {
        Self {
            link,
            counters: Counters::default(),
            settings: Settings::START,
            started: Settings::START,
            began: time::now(),
            numbered: false,
            roll_at: 0,
            rolled: 0,
            roll_moved: false,
            wrote: false,
            unsure: false,
            zero: Zero::NONE,
            external: false,
            generator: Generator::START,
            has_generator: false,
            forced: false,
            #[cfg(feature = "fpga-load")]
            third: false,
            #[cfg(feature = "fpga-load")]
            test: 0,
        }
    }

    /// Reads the UFM through the configuration port, again if that
    /// fails. `record` is where it is read to: memory the caller does
    /// not need yet, so that the task's memory has no room of its own
    /// for it.
    async fn read_calibration(
        &mut self,
        record: &mut [u8; ufm::SIZE],
    ) -> Result<&'static Calibration, ufm::Error> {
        let mut result = Ok(());
        for _ in 0..ATTEMPTS {
            result = self.link.read_ufm(record).await;
            if result.is_ok() {
                break;
            }
        }
        result.map(|()| keep_calibration(record))
    }

    /// `Remote::ConfigIds`.
    #[cfg(feature = "fpga-readback")]
    async fn config_ids(&mut self) -> Result<(), Refused> {
        let mut waveform = WAVEFORM.try_lock().map_err(|_| Refused::Conflict)?;
        waveform.points = 0;
        let ids = waveform.samples.first_chunk_mut().unwrap();
        self.link.read_ids(ids).await.map_err(|_| Refused::Failed)?;
        waveform.points = ufm::IDS;
        Ok(())
    }

    /// `Remote::ConfigRead`.
    #[cfg(feature = "fpga-readback")]
    async fn config_read(&mut self, chunk: u8) -> Result<(), Refused> {
        let mut waveform = WAVEFORM.try_lock().map_err(|_| Refused::Conflict)?;
        waveform.points = 0;
        let data = waveform.samples.first_chunk_mut().unwrap();
        let n = self
            .link
            .read_config(usize::from(chunk), data)
            .await
            .map_err(|_| Refused::Failed)?;
        if n == 0 {
            return Err(Refused::NoData);
        }
        waveform.points = n;
        Ok(())
    }

    /// That `gateware/second.v` is what runs, for its captures.
    #[cfg(feature = "fpga-load")]
    fn second(&mut self) -> Result<(), Refused> {
        match self.version() {
            Some(version) if version.starts_with(&crate::gateware::SECOND) => Ok(()),
            _ => Err(Refused::Conflict),
        }
    }

    /// `Remote::GatewareTake`.
    #[cfg(feature = "fpga-load")]
    async fn gateware_take(&mut self, offset: u16, test: u8) -> Result<(), Refused> {
        use crate::gateware::{FULL, REG_TEST, TAKING, TEST_BITS};
        self.second()?;
        self.write(REG_CH1_OFFSET, &offset.to_le_bytes());
        self.write(REG_TEST, &[test & TEST_BITS]);
        time::after(GATEWARE_SETTLE).await;
        for _ in 0..ATTEMPTS {
            // The status comes well within the 49 us of a capture: one that
            // is complete is that of before, and the start was not heard.
            self.write_start(0);
            if self.status() != Some(TAKING) {
                continue;
            }
            time::after(Duration::from_millis(1)).await;
            return match (self.status(), self.end()) {
                (Some(FULL), Some(0)) => Ok(()),
                _ => Err(Refused::Failed),
            };
        }
        Err(Refused::Failed)
    }

    /// `Remote::GatewareRead`.
    #[cfg(feature = "fpga-load")]
    fn gateware_read(&mut self, half: usize) -> Result<(), Refused> {
        self.second()?;
        let mut waveform = WAVEFORM.try_lock().map_err(|_| Refused::Conflict)?;
        self.samples((half * DEPTH) as u16, &mut waveform.samples);
        waveform.points = DEPTH;
        Ok(())
    }

    /// Writes register `16` of `gateware/third.v`: the edges of the clocks of
    /// the ADC that are right at this clock, and the bits of `test` turned.
    #[cfg(feature = "fpga-load")]
    fn write_test(&mut self, clock: u8) {
        let bits = crate::gateware::clock_edges(clock) ^ self.test;
        self.write(crate::gateware::REG_TEST, &[bits]);
    }

    /// `Remote::GatewareTest`.
    #[cfg(feature = "fpga-load")]
    fn gateware_test(&mut self, bits: u8, running: bool) -> Result<(), Refused> {
        if !self.third {
            return Err(Refused::Conflict);
        }
        self.test = bits & crate::gateware::THIRD_TEST_BITS;
        self.write_test(self.settings.clock().0);
        if running {
            self.start();
        }
        Ok(())
    }

    /// `Remote::GatewareLink`, while the scope runs: every read and every
    /// start once, without the second tries that `read` and `start` have. A
    /// capture has to take long enough for the status to tell that the start
    /// was heard, and not so long that this takes minutes.
    #[cfg(feature = "fpga-load")]
    async fn gateware_link(&mut self, count: u32) -> Result<(), Refused> {
        let mut test = crate::gateware::LinkTest::default();
        let takes = self.settings.capture_time();
        if !(Duration::from_micros(100)..=Duration::from_millis(1)).contains(&takes) {
            return Err(Refused::Conflict);
        }
        let version = self.version().ok_or(Refused::Failed)?;
        self.write(REG_TRIGGER, &[self.control() | TRIGGER_FORCE]);
        // The first start is not counted: a capture may be under way.
        self.start();
        for n in 0..=count {
            // Until the capture is complete.
            time::after(takes).await;
            let since = time::now();
            while self.status().is_none_or(|s| s & STATUS_COMPLETE == 0) {
                if since.elapsed() >= START_HEARD {
                    test.incomplete += 1;
                    break;
                }
                time::after(Duration::from_micros(50)).await;
            }
            if n == count {
                break;
            }
            let mut value = [0; 8];
            test.reads += 1;
            if !self.receive(&[READ, REG_VERSION, READ], &mut value) {
                test.unanswered += 1;
            } else if value[..7] != version[..7] {
                if test.wrong == 0 {
                    println!("gateware: version read as {:02x?}", value);
                }
                test.wrong += 1;
            }
            test.starts += 1;
            self.write_start(1);
            if self.status().is_some_and(|s| s & STATUS_COMPLETE != 0) {
                test.unheard += 1;
            }
        }
        crate::gateware::LINK.lock(|l| l.set(Some(test)));
        self.write_trigger();
        self.start();
        Ok(())
    }

    /// Of a channel at a channel mode and a V/div: the offset DAC value
    /// that puts its trace at the middle, and what that changes by when
    /// the trace goes four divisions up or down. What the zero
    /// calibration found, or the nominal values.
    fn bias_at(&self, mode: usize, ch: usize, scale: usize) -> (i32, i32) {
        let middle = match self.zero.middle[mode][ch][scale] {
            0 => i32::from(OFFSET_MIDDLE[scale]),
            found => i32::from(found) + self.power_shift(ch),
        };
        let nominal = i32::from(OFFSET_SPAN[scale]);
        let span = match self.zero.span[mode][ch][scale] {
            NOT_MEASURED_8 => nominal,
            part => nominal * (256 + i32::from(part)) / 256,
        };
        (middle, span)
    }

    /// What is added to the offset DAC values of the middle that the zero
    /// calibration found for a channel, for the supply the device is on
    /// now: nothing on the supply it ran on, or if that is not known.
    fn power_shift(&self, ch: usize) -> i32 {
        match self.zero.power {
            Some(on) if on != self.external => {
                let shift = self.zero.shift[ch].map_or(POWER_SHIFT, i32::from);
                if self.external { shift } else { -shift }
            }
            _ => 0,
        }
    }

    /// The same for a channel as it is set, with the shift of the fast
    /// clock it has (`clock_shift`).
    fn bias(&self, ch: usize) -> (i32, i32) {
        let scale = usize::from(self.settings.channels[ch].scale);
        let mode = self.settings.mode();
        let (middle, span) = self.bias_at(mode, ch, scale);
        (
            middle + self.clock_shift(&self.settings, ch).unwrap_or(0),
            span,
        )
    }

    /// What is added to the offset DAC value of the middle of a channel
    /// at the fast clock of `settings`, as the zero calibration found it:
    /// `None` at 10 MHz, with the interleaved sampling, and where it was
    /// not measured.
    fn clock_shift(&self, settings: &Settings, ch: usize) -> Option<i32> {
        let shift = self.zero.clock[settings.mode()][ch][settings.fast_clock()?];
        let scale = usize::from(settings.channels[ch].scale);
        let (_, span) = self.bias_at(settings.mode(), ch, scale);
        shift.measured().then(|| shift.at(span))
    }

    /// Offset DAC value that puts the trace of a channel at its
    /// position: that of the middle, and the span times the position, as
    /// the stock firmware has it with its self-calibration, see "How it
    /// is applied" in `docs/calibration.md`.
    fn offset(&self, ch: usize) -> u16 {
        let (middle, span) = self.bias(ch);
        let position = i32::from(self.settings.channels[ch].position);
        (middle + position * span / i32::from(VERTICAL_LIMIT)).clamp(0, 0xffff) as u16
    }

    /// One acquisition with what is set, and its capture. `None` if none
    /// came in a second more than its samples take.
    async fn single(&mut self, samples: &mut Memory) -> Option<Capture> {
        // The model hears every start, and the virtual device with
        // `--no-waits` asks for the end of the capture every 1 ms.
        let poll = || model_wait(START_HEARD, Duration::from_millis(1));
        self.start();
        poll().await;
        // A capture takes longer than that: one that is complete now is
        // the one of before, and the start was not heard.
        if self.status()? & STATUS_COMPLETE != 0 {
            self.start();
        }
        let patience = self.settings.capture_time() + Duration::from_secs(1);
        let since = time::now();
        while since.elapsed() < patience {
            poll().await;
            if self.status()? & STATUS_COMPLETE != 0 {
                return self.capture(samples);
            }
        }
        None
    }

    /// The auto set: finds V/div and the position of every channel that
    /// is on, the time base and the trigger for the signals at the
    /// inputs, and makes them the settings. It does not use the extremes
    /// of register `0c` as the stock firmware does, the order of which is
    /// a guess, but captures.
    ///
    /// V/div first, from the coarsest: the finest at which the signal
    /// takes no more than `AUTO_HEIGHT` with its middle at `AUTO_MIDDLE`
    /// and 0 V on the screen, measured again at what was found until it
    /// stays. Then the time base, with the trigger half way up the
    /// signal: the fastest of `AUTO_SEARCH` at which a capture has a
    /// period tells it, and the time base is the fastest that shows
    /// three periods. A channel without a signal is left as it was, and
    /// so is the time base if no period was found.
    ///
    /// False, and the settings as they were, if no channel has a signal
    /// or a capture did not come. The caller sets the scope up after it
    /// in any case.
    async fn auto_set(&mut self, samples: &mut Memory) -> bool {
        let keep = self.settings;
        let mode = keep.mode();
        let mut settings = keep;
        settings.timebase = AUTO_LEVELS_AT;
        if settings.roll() {
            settings.view = View::Yt;
        }
        settings.position = 0;
        settings.trigger.sweep = Sweep::Auto;
        // No trigger is needed for the levels, and none comes while the
        // level is not at the signal.
        settings.trigger.force = true;
        for (ch, input) in settings.channels.iter_mut().enumerate() {
            input.scale = SCALES as u8 - 1;
            input.position = AUTO_MIDDLE[mode][ch] as i8;
        }
        println!("scope: auto set");

        // The least and the greatest of each channel in mV at the input,
        // and the finest V/div to try: one that was too fine once is not
        // tried again, so that it ends.
        let mut found: [Option<(i32, i32)>; 2] = [None; 2];
        let mut least = [0usize; 2];
        for _ in 0..AUTO_PASSES {
            self.settings = settings;
            self.set_up().await;
            // The settings, and so the capture, still have the sample
            // period of `AUTO_LEVELS_AT`, 0.5 % less than it is: only
            // the levels are taken from this capture, no time.
            self.write_clock(AUTO_LEVELS_CLOCK).await;
            settle(OFFSET_SETTLE).await;
            let Some(capture) = self.single(samples).await else {
                println!("scope: auto set: no capture");
                self.settings = keep;
                return false;
            };
            let mut settled = true;
            for ch in 0..2 {
                let (Some(levels), Some(stats)) = (capture.levels[ch], capture.channels[ch]) else {
                    continue;
                };
                let input = &mut settings.channels[ch];
                let now = usize::from(input.scale);
                let mv = SCALE_MV[now];
                // Levels are in tenths of a count, 25 counts a division.
                let (lo, hi) = (levels.min * mv / 250, levels.max * mv / 250);
                found[ch] = Some((lo, hi));
                // Beyond the ADC: larger than what was measured.
                if stats.min == 0 || stats.max == 255 {
                    least[ch] = (now + 1).min(SCALES - 1);
                }
                let height = hi - lo + AUTO_MARGIN * mv / 25;
                let middle = (lo + hi) / 2;
                let place = |scale: usize| AUTO_MIDDLE[mode][ch] - middle * 25 / SCALE_MV[scale];
                let scale = (least[ch]..SCALES)
                    .find(|&scale| {
                        height * 25 <= AUTO_HEIGHT[mode] * SCALE_MV[scale]
                            && place(scale).abs() <= i32::from(VERTICAL_LIMIT)
                    })
                    .unwrap_or(SCALES - 1);
                if scale > now {
                    least[ch] = scale;
                }
                settled &= scale == now;
                input.scale = scale as u8;
                input.position =
                    place(scale).clamp(i32::from(-VERTICAL_LIMIT), i32::from(VERTICAL_LIMIT)) as i8;
                println!(
                    "scope: auto set: CH{} at {}/div {} to {} mV, to {}/div, position {}",
                    ch + 1,
                    Input {
                        scale: now as u8,
                        ..*input
                    }
                    .scale_name(),
                    lo,
                    hi,
                    input.scale_name(),
                    input.position
                );
            }
            if settled {
                break;
            }
        }

        // Which channels have a signal. The others stay as they were.
        let mut signal = [false; 2];
        for ch in 0..2 {
            let input = &mut settings.channels[ch];
            let counts = found[ch].map_or(0, |(lo, hi)| {
                (hi - lo) * 25 / SCALE_MV[usize::from(input.scale)]
            });
            signal[ch] = input.on && counts >= AUTO_SIGNAL;
            if !signal[ch] {
                *input = keep.channels[ch];
            }
        }
        let source = match (signal[keep.trigger_channel()], signal) {
            (true, _) => keep.trigger_channel(),
            (false, [true, _]) => 0,
            (false, [_, true]) => 1,
            _ => {
                println!("scope: auto set: no signal");
                self.settings = keep;
                return false;
            }
        };
        settings.trigger.source = source as u8;
        // Half way up the signal, in counts of the screen.
        if let Some((lo, hi)) = found[source] {
            let input = &settings.channels[source];
            let level =
                i32::from(input.position) + (lo + hi) / 2 * 25 / SCALE_MV[usize::from(input.scale)];
            settings.trigger.level =
                level.clamp(i32::from(-LEVEL_LIMIT), i32::from(LEVEL_LIMIT)) as i8;
        }

        // The period in ps.
        let mut period = None;
        for (n, timebase) in AUTO_SEARCH.into_iter().enumerate() {
            settings.timebase = timebase;
            self.settings = settings;
            if n == 0 {
                self.set_up().await;
                settle(OFFSET_SETTLE).await;
            } else {
                self.set_timebase().await;
            }
            let Some(capture) = self.single(samples).await else {
                break;
            };
            if let Some(samples) = capture.period {
                period = Some(u64::from(samples) * settings.sample_period() / 10);
                break;
            }
        }
        let last = timebase::SCAN_FROM - 1;
        settings.timebase = match period {
            // Twelve divisions are three periods and more, up to 7.5.
            Some(period) => (0..last)
                .find(|&t| timebase::per_division(t) * 4000 >= period)
                .unwrap_or(last),
            None if keep.timebase <= last => keep.timebase,
            None => timebase::START,
        };
        settings.trigger.force = false;
        println!(
            "scope: auto set: trigger on CH{} at {}, period {:?} ps, {}/div",
            source + 1,
            settings.trigger.level,
            period,
            timebase::name(settings.timebase)
        );
        self.settings = settings;
        true
    }

    /// The zero calibration of both channels, whichever are on: with the
    /// inputs open, nothing connected to them, it finds for every V/div,
    /// with each channel alone and with both on, the offset DAC value
    /// that puts the mean of a capture at the middle and what that value
    /// changes by for four divisions, then where the samples are with
    /// coupling GND, and the two halves of the ADC with the interleaved
    /// sampling. Nothing of the self-calibration of the stock firmware is
    /// needed: it starts from the nominal values, or from what it found
    /// before. The settings are those of before afterwards, the channels
    /// that were off off again. The UFM is not touched.
    ///
    /// All or nothing: an input that does not look as one with nothing
    /// connected, by its standard deviation, its mean or its span, ends
    /// the run at once, and everything stays as it was before. Such an
    /// input has a probe on it: a signal small enough to pass for 0 V at
    /// the coarse V/div would be taken for the zero there.
    ///
    /// What it finds is for the supply it runs on, battery or external
    /// power. What was found before is first taken over to that supply,
    /// with the shift of `power_shift`; if it was for the other one, the
    /// shift of each channel is then measured anew from the difference.
    /// If the supply changes while it runs, nothing found is kept.
    async fn calibrate_zero(&mut self, samples: &mut Memory) -> Zeroed {
        let keep = self.settings;
        let external = crate::usb::external_power();
        self.external = external;
        let was = self.zero.power;
        let applied = [0, 1].map(|ch| self.power_shift(ch));
        for by_mode in &mut self.zero.middle {
            for (middles, applied) in by_mode.iter_mut().zip(applied) {
                for middle in middles.iter_mut().filter(|m| **m != 0) {
                    *middle = (i32::from(*middle) + applied).clamp(1, 0xffff) as u16;
                }
            }
        }
        self.zero.power = Some(external);
        // What `measure_shift` needs of it.
        let before = (self.zero.middle, self.zero.shift);
        println!("scope: zero calibration");
        let mut found = self.find_zero(samples).await;
        if found && crate::usb::external_power() != external {
            println!("scope: zero: the supply changed meanwhile");
            found = false;
        }
        self.settings = keep;
        if !found {
            println!("scope: zero kept as it was");
            // As it was saved, which is as it was: every change of it
            // is saved at once. No copy of it is kept meanwhile.
            if !self.load_zero() {
                self.zero = Zero::NONE;
            }
            return Zeroed::Failed;
        }
        if was == Some(!external) {
            for ch in 0..2 {
                self.measure_shift(&before.0[..], before.1[ch], ch, external);
            }
        }
        Zeroed::Done
    }

    /// The steps of `calibrate_zero`, into `zero`: false as soon as one
    /// fails, with `zero` and the settings as they are then.
    async fn find_zero(&mut self, samples: &mut Memory) -> bool {
        // What is found at the fast clocks, and nothing of it used
        // meanwhile.
        let mut clocks = self.zero.clock;
        self.zero.clock = Zero::NONE.clock;
        let mut step = 0;
        for on in [[true, false], [false, true], [true, true]] {
            // The channel that is on alone, and what is found of the two
            // halves of the ADC with it.
            let alone = (0..2).find(|&ch| on[ch] && !on[1 - ch]);
            // By channel, fast clock and V/div, as `measure_clocks`
            // finds them.
            let mut means = [[[NO_MEAN; SCALES]; CLOCKS]; 2];
            let mut halves = [Halves {
                difference: 0,
                mean: [0; SCALES],
            }; RATES];
            for scale in 0..SCALES as u8 {
                // Before the captures of the step, so that the screen is
                // drawn while the offset settles. The screen can do
                // without one if it is busy.
                let _ = EVENTS.try_send(Event::Progress(step));
                step += 1;
                let mut settings = Settings::START;
                // No trigger comes from a flat line.
                settings.trigger.force = true;
                for (input, on) in settings.channels.iter_mut().zip(on) {
                    input.on = on;
                    input.scale = scale;
                }
                self.settings = settings;
                if !self.find_offset(samples, on).await {
                    return false;
                }
                let Some(at_scale) = self.measure_clocks(samples, on, false).await else {
                    return false;
                };
                for (means, at_scale) in means.iter_mut().zip(at_scale) {
                    for (means, mean) in means.iter_mut().zip(at_scale) {
                        means[usize::from(scale)] = mean;
                    }
                }
                if let Some(ch) = alone
                    && !self.measure_interleave(samples, ch, &mut halves).await
                {
                    return false;
                }
            }
            let mode = usize::from(on == [true, true]);
            for ch in (0..2).filter(|&ch| on[ch]) {
                if !self.fit_clocks(mode, ch, &means[ch], &mut clocks[mode][ch]) {
                    return false;
                }
            }
            if let Some(ch) = alone {
                for of_rate in &mut halves {
                    of_rate.difference /= SCALES as i16;
                }
                halves[usize::from(INTERLEAVE_UNMEASURED.index())] =
                    halves[usize::from(INTERLEAVE_LIKE.index())];
                println!(
                    "scope: interleave of CH{}: odd less even {:?} tenths of a count",
                    ch + 1,
                    halves.map(|of_rate| of_rate.difference)
                );
                self.zero.interleave[ch] = Some(halves);
                if !self.find_gnd(samples, on).await {
                    return false;
                }
            }
        }
        if !self.find_gnd(samples, [true, true]).await {
            return false;
        }
        self.zero.clock = clocks;
        true
    }

    /// The means of the channels that are `measured` at each of
    /// `FAST_CLOCKS`, without the interleaved sampling, at the channel
    /// mode and V/div that are set and with the offsets that put them at
    /// the middle at 10 MHz: in tenths of a count from the middle, the
    /// mean of `CLOCK_CAPTURES` captures, by channel and clock. With
    /// `interleave`, of the one channel that is on, with the interleaved
    /// sampling at each sample rate but `INTERLEAVE_UNMEASURED`, as the
    /// FPGA gives them, by rate. `NO_MEAN` for a channel that is not
    /// measured. `None` if a capture did not come, or the samples of a
    /// channel are not flat in a capture, or its means in the captures
    /// are more than `CLOCK_AGREE` apart. The FPGA is left at the last
    /// clock: what comes after it in the zero calibration, and the run,
    /// set the time base first.
    async fn measure_clocks(
        &mut self,
        samples: &mut Memory,
        measured: [bool; 2],
        interleave: bool,
    ) -> Option<[[i16; CLOCKS]; 2]> {
        let keep = self.settings;
        self.settings.interleave = interleave;
        self.settings.timebase = INTERLEAVE_TIMEBASE;
        let mut means = [[NO_MEAN; CLOCKS]; 2];
        for (clock, limit) in RateLimit::ALL.into_iter().enumerate() {
            self.settings.rate_limit = limit;
            let at = if interleave {
                limit != INTERLEAVE_UNMEASURED && self.settings.interleaved_rate() == clock
            } else {
                self.settings.fast_clock() == Some(clock)
            };
            if !at {
                continue;
            }
            // The wait of `write_clock` is enough: with 100 ms more the
            // trace afterwards was no closer to 0 V (seen on a 2C72).
            self.set_timebase().await;
            let mut sum = [0; 2];
            // The lowest and the highest mean of each channel.
            let mut range = [(i32::MAX, i32::MIN); 2];
            for _ in 0..CLOCK_CAPTURES {
                let Some(found) = self.flat_means(samples, measured, " at a fast clock").await
                else {
                    self.settings = keep;
                    return None;
                };
                for ((sum, range), mean) in sum.iter_mut().zip(&mut range).zip(found) {
                    *sum += mean;
                    *range = (range.0.min(mean), range.1.max(mean));
                }
            }
            for ch in (0..2).filter(|&ch| measured[ch]) {
                let (low, high) = range[ch];
                if high - low > CLOCK_AGREE {
                    println!(
                        "scope: zero of CH{}: the captures differ at clock {}, {} to {} tenths of a count",
                        ch + 1,
                        self.settings.clock().0,
                        low,
                        high
                    );
                    self.settings = keep;
                    return None;
                }
                // Within the 8 bits of the ADC, in tenths.
                means[ch][clock] = (sum[ch] / CLOCK_CAPTURES) as i16;
            }
        }
        print!(
            "scope: zero CH1 {} CH2 {}, {}/div: at the fast clocks",
            keep.channels[0].on,
            keep.channels[1].on,
            keep.channels[0].scale_name(),
        );
        for ch in (0..2).filter(|&ch| measured[ch]) {
            print!(" CH{}", ch + 1);
            for mean in means[ch] {
                print!(" {}", mean);
            }
        }
        println!(" tenths of a count");
        self.settings = keep;
        Some(means)
    }

    /// What brings a channel to the middle at each of the fast clocks, in
    /// a channel mode, from the means that `measure_clocks` found of it
    /// at every V/div: into `found`. False if a clock has no fit, as one
    /// whose shift is out of what is saved. Not in the future of the
    /// zero calibration, to keep the image small.
    #[inline(never)]
    fn fit_clocks(
        &self,
        mode: usize,
        ch: usize,
        means: &[[i16; SCALES]; CLOCKS],
        found: &mut [Shift; CLOCKS],
    ) -> bool {
        for (clock, means) in means.iter().enumerate() {
            let points = (0..SCALES)
                .filter(|&scale| means[scale] != NO_MEAN)
                .map(|scale| (i32::from(means[scale]), self.bias_at(mode, ch, scale).1));
            match Shift::fit(points) {
                Some(shift) => found[clock] = shift,
                None => {
                    println!(
                        "scope: zero of CH{}: no shift at clock {}",
                        ch + 1,
                        FAST_CLOCKS[clock]
                    );
                    return false;
                }
            }
        }
        print!(
            "scope: zero of CH{} {}: at the fast clocks, steps and tenths:",
            ch + 1,
            if mode == 1 { "with both on" } else { "alone" },
        );
        for shift in found.iter() {
            print!(" {} {}", shift.steps, shift.tenths);
        }
        println!();
        true
    }

    /// The shift of the middle of a channel on external power, from what
    /// the zero calibration found on one supply, now in `zero`, and what
    /// it found before on the other, taken over with the shift it had
    /// (`before`): that shift and the mean of the differences, weighted by
    /// how finely the middle is found, which is to a part of a count, so
    /// by the inverse square of the span: 10 mV/div and 500 mV/div count
    /// the most. Into `zero`, unless it is out of what is saved.
    fn measure_shift(
        &mut self,
        before: &[[[u16; SCALES]; 2]],
        used: Option<i8>,
        ch: usize,
        external: bool,
    ) {
        let (mut sum, mut weights) = (0i64, 0i64);
        for mode in 0..2 {
            for scale in 0..SCALES {
                let (new, old) = (self.zero.middle[mode][ch][scale], before[mode][ch][scale]);
                if new == 0 || old == 0 {
                    continue;
                }
                let span = i64::from(self.bias_at(mode, ch, scale).1.max(1));
                let weight = (1 << 30) / (span * span);
                sum += weight * (i64::from(new) - i64::from(old));
                weights += weight;
            }
        }
        if weights == 0 {
            return;
        }
        let moved = (2 * sum + sum.signum() * weights) / (2 * weights);
        let used = used.map_or(POWER_SHIFT, i32::from);
        let shift = i64::from(used) + if external { moved } else { -moved };
        match i8::try_from(shift) {
            Ok(shift) if shift != NOT_MEASURED_8 => {
                self.zero.shift[ch] = Some(shift);
                println!(
                    "scope: zero: CH{} on external power {} offset DAC steps",
                    ch + 1,
                    shift
                );
            }
            _ => println!(
                "scope: zero: CH{} on external power {} offset DAC steps, not kept",
                ch + 1,
                shift
            ),
        }
    }

    /// One capture with what is set, and of each channel that is on: the
    /// mean of its samples as they were read, in tenths of a count from
    /// the middle, and whether their standard deviation is within
    /// `ZERO_NOISE`, as that of an input at 0 V is: with the interleaved
    /// sampling, that of each half of the ADC, since the halves are
    /// 6 to 9 counts apart, which alone makes 3 to 4.5 of the standard
    /// deviation of all (seen on a 2C72). `None` if no capture came.
    async fn raw_means(&mut self, samples: &mut Memory) -> Option<[Option<(i32, bool)>; 2]> {
        self.single(samples).await?;
        let settings = self.started;
        let split = usize::from(settings.interleaved());
        Some([0, 1].map(|ch| {
            let layout = settings.layout(ch)?;
            let mut halves = [Sums::default(); 2];
            for i in 0..DEPTH {
                let at = layout.first + i * layout.step;
                halves[at % 2 * split].add(samples[at]);
            }
            let [a, b] = halves;
            let all = Sums {
                count: a.count + b.count,
                sum: a.sum + b.sum,
                squares: a.squares + b.squares,
            };
            Some((all.mean(), halves.iter().all(|h| h.count == 0 || h.quiet())))
        }))
    }

    /// The offset DAC values of the channels that are `measured`, at the
    /// channel mode and V/div that are set, with the inputs open: first
    /// where the mean is at the middle, then what the value changes by
    /// from `SPAN_POSITION` counts below the middle to as many above it,
    /// then the middle again with that span. Into `zero`. False if a
    /// capture did not come, or an input does not look as one with
    /// nothing connected: by the standard deviation of its samples
    /// (`ZERO_NOISE`), a voltage there, which is looked for at 10 mV/div
    /// (`ZERO_DC`, `voltage`), its span (`SPAN_FAR`) or
    /// what is left of its mean (`ZERO_LEFT`).
    async fn find_offset(&mut self, samples: &mut Memory, measured: [bool; 2]) -> bool {
        let mode = self.settings.mode();
        let scale = usize::from(self.settings.channels[0].scale);
        let chosen = || (0..2).filter(move |&ch| measured[ch]);
        // Measured from here, though the start may be right already.
        for ch in chosen() {
            self.zero.middle[mode][ch][scale] = self.bias_at(mode, ch, scale).0 as u16;
        }
        self.set_up().await;
        settle(SCALE_SETTLE).await;
        // What is left of each channel at the middle, in tenths of a
        // count.
        let mut left = [None; 2];
        // The middle, a span at a time while it is out of the ADC's
        // range, then by the span.
        for pass in 0..ZERO_PASSES {
            if pass > 0 {
                self.write_offsets();
                settle(OFFSET_SETTLE).await;
            }
            let Some(means) = self.flat_means(samples, measured, "").await else {
                return false;
            };
            let mut done = true;
            for ch in chosen() {
                let mean = means[ch];
                left[ch] = Some(mean);
                if mean.abs() > ZERO_CLOSE {
                    done = false;
                    self.move_middle(mode, ch, scale, mean);
                }
            }
            if done {
                break;
            }
        }
        // The span: the trace above the middle, then below.
        let mut ends = [[0; 2]; 2];
        for (end, position) in [SPAN_POSITION, -SPAN_POSITION].into_iter().enumerate() {
            for input in &mut self.settings.channels {
                input.position = position;
            }
            self.write_offsets();
            settle(OFFSET_SETTLE).await;
            let Some(means) = self.flat_means(samples, measured, " off the middle").await else {
                return false;
            };
            for ch in 0..2 {
                ends[ch][end] = means[ch];
            }
        }
        for input in &mut self.settings.channels {
            input.position = 0;
        }
        for ch in chosen() {
            let (_, span) = self.bias_at(mode, ch, scale);
            // What `offset` gave at the two positions.
            let moved = 2 * (i32::from(SPAN_POSITION) * span / i32::from(VERTICAL_LIMIT));
            let counts = ends[ch][0] - ends[ch][1];
            let nominal = i32::from(OFFSET_SPAN[scale]);
            // The span of 100 counts, as a part of the nominal one.
            let part = (counts > 0).then(|| {
                let found = i64::from(moved) * 1000 * 256 / i64::from(counts);
                ((found + i64::from(nominal) / 2) / i64::from(nominal) - 256) as i32
            });
            match part.filter(|part| part.abs() <= SPAN_FAR) {
                Some(part) => self.zero.span[mode][ch][scale] = part as i8,
                None => {
                    println!(
                        "scope: zero of CH{}: {} DAC moved it {} tenths of a count",
                        ch + 1,
                        moved,
                        counts
                    );
                    return false;
                }
            }
        }
        // The middle again, with the span found.
        self.write_offsets();
        settle(OFFSET_SETTLE).await;
        let Some(means) = self.flat_means(samples, measured, " at the end").await else {
            return false;
        };
        // At the finest V/div, where a voltage at the input shows the
        // most, and which comes first.
        if scale == 0 && self.voltage(samples, measured, means).await != Some(false) {
            return false;
        }
        for ch in chosen() {
            let mean = means[ch];
            left[ch] = Some(mean);
            if mean.abs() > ZERO_CLOSE {
                self.move_middle(mode, ch, scale, mean);
            }
            if mean.abs() > ZERO_LEFT {
                println!(
                    "scope: zero of CH{}: {} tenths of a count left",
                    ch + 1,
                    mean
                );
                return false;
            }
        }
        self.write_offsets();
        println!(
            "scope: zero CH1 {} CH2 {}, {}/div: left {:?} tenths of a count, middle {:?}",
            self.settings.channels[0].on,
            self.settings.channels[1].on,
            self.settings.channels[0].scale_name(),
            left,
            [0, 1].map(|ch| self.bias_at(mode, ch, scale)),
        );
        true
    }

    /// Whether there is a voltage at the input of a channel that is
    /// `measured`: its mean with coupling AC, which leaves a voltage out,
    /// is further than `ZERO_DC` from `means`, those with coupling DC at
    /// the same offsets. An input with nothing connected is at 0 V with
    /// both. Coupling DC again afterwards, and settled. `None` if a
    /// capture did not come or the samples are not flat.
    async fn voltage(
        &mut self,
        samples: &mut Memory,
        measured: [bool; 2],
        means: [i32; 2],
    ) -> Option<bool> {
        let mut blocked = None;
        for coupling in [Coupling::Ac, Coupling::Dc] {
            for (ch, reg) in [REG_CH1, REG_CH2].into_iter().enumerate() {
                self.settings.channels[ch].coupling = coupling;
                self.input_stage(ch, reg).await;
            }
            settle(SCALE_SETTLE).await;
            if coupling == Coupling::Ac {
                blocked = self
                    .flat_means(samples, measured, " with coupling AC")
                    .await;
            }
        }
        let blocked = blocked?;
        let mut voltage = false;
        for ch in (0..2).filter(|&ch| measured[ch]) {
            let apart = means[ch] - blocked[ch];
            if apart.abs() > ZERO_DC {
                println!(
                    "scope: zero of CH{}: a voltage at the input, {} tenths of a count at 10 mV/div",
                    ch + 1,
                    apart
                );
                voltage = true;
            }
        }
        Some(voltage)
    }

    /// `raw_means` of the channels that are `measured`, 0 for the others:
    /// `None` if no capture came or a channel's samples are not flat, as
    /// those of an input with nothing connected are, which is printed
    /// with `at`.
    async fn flat_means(
        &mut self,
        samples: &mut Memory,
        measured: [bool; 2],
        at: &str,
    ) -> Option<[i32; 2]> {
        let means = self.raw_means(samples).await?;
        let mut flat = [0; 2];
        for ch in (0..2).filter(|&ch| measured[ch]) {
            match means[ch] {
                Some((mean, true)) => flat[ch] = mean,
                _ => {
                    println!("scope: zero of CH{}: too noisy{}", ch + 1, at);
                    return None;
                }
            }
        }
        Some(flat)
    }

    /// Moves the offset DAC value of the middle of a channel by what
    /// brings a mean, in tenths of a count, to the middle: by the span,
    /// four divisions, if it is out of the ADC's range.
    fn move_middle(&mut self, mode: usize, ch: usize, scale: usize, mean: i32) {
        let (middle, span) = self.bias_at(mode, ch, scale);
        let by = if mean.abs() >= ZERO_OUT {
            mean.signum() * span
        } else {
            mean * span / 1000
        };
        self.zero.middle[mode][ch][scale] = (middle - by).clamp(1, 0xffff) as u16;
    }

    /// Where the samples of the channels that are `on` are with coupling
    /// GND, at 10 mV/div, as the self-calibration of the stock firmware
    /// measures it with both on: the offset does not move them (seen on a
    /// device). With a channel on alone they are higher, 1.5 counts for
    /// CH1 and 0.4 for CH2 on a 2C72, so it is measured in both channel
    /// modes. Then how far they are from that level at each of
    /// `FAST_CLOCKS` (`Zero::gnd_clock`). Into `zero`. A channel gets
    /// nothing at a fast clock where its samples are not flat. False if
    /// a capture did not come, or the samples of a channel are not flat
    /// or not near `GND_LEVEL` at 10 MHz.
    async fn find_gnd(&mut self, samples: &mut Memory, on: [bool; 2]) -> bool {
        let mut settings = Settings::START;
        settings.trigger.force = true;
        for (input, on) in settings.channels.iter_mut().zip(on) {
            input.on = on;
            input.scale = 0;
            input.coupling = Coupling::Gnd;
        }
        let mode = settings.mode();
        self.settings = settings;
        self.set_up().await;
        let near = |mean: i32| (mean / 10 - GND_LEVEL).abs() <= GND_FAR;
        let mut means = [None; 2];
        for _ in 0..2 {
            settle(SCALE_SETTLE).await;
            let Some(found) = self.raw_means(samples).await else {
                return false;
            };
            means = found;
            let far =
                (0..2).any(|ch| on[ch] && matches!(means[ch], Some((mean, true)) if !near(mean)));
            if !far {
                break;
            }
            println!("scope: zero: not at the level of coupling GND, measured again");
        }
        for ch in (0..2).filter(|&ch| on[ch]) {
            match means[ch] {
                Some((mean, true)) if near(mean) => {
                    // -128, the end of the ADC's range, is `NOT_MEASURED_8`.
                    let level = (mean + 5 * mean.signum()) / 10;
                    self.zero.gnd[mode][ch] = level.clamp(-127, 127) as i8;
                }
                _ => {
                    println!(
                        "scope: zero of CH{}: not at the level of coupling GND",
                        ch + 1
                    );
                    return false;
                }
            }
        }
        println!(
            "scope: zero: with coupling GND, CH1 {} CH2 {}, {:?} counts",
            on[0], on[1], self.zero.gnd[mode]
        );
        // At the fast clocks they are higher, 0.4 to 1.8 counts on a
        // 2C72: what the mean there is above the level at 10 MHz.
        let Some(means) = self.measure_clocks(samples, on, false).await else {
            return false;
        };
        let above = |mean: i16, level: i8| match mean {
            NO_MEAN => NOT_MEASURED_8,
            mean => (i32::from(mean) - 10 * i32::from(level)).clamp(-127, 127) as i8,
        };
        for ch in (0..2).filter(|&ch| on[ch]) {
            let level = self.zero.gnd[mode][ch];
            self.zero.gnd_clock[mode][ch] = means[ch].map(|mean| above(mean, level));
        }
        // With the interleaved sampling, of a channel alone: the mean of
        // the two halves is 3.5 counts higher than without it on a 2C72,
        // where at the middle it is the same.
        let Some(ch) = (0..2).find(|&ch| on[ch] && mode == 0) else {
            return true;
        };
        let Some(means) = self.measure_clocks(samples, on, true).await else {
            return false;
        };
        // What is above the level at the same clock without it: 250 MS/s,
        // not measured, gets that of 200 MS/s at its own clock.
        let level = self.zero.gnd[mode][ch];
        let at_clock = self.zero.gnd_clock[mode][ch];
        for (rate, found) in self.zero.gnd_interleave[ch].iter_mut().enumerate() {
            *found = match (above(means[ch][rate + 1], level), at_clock[rate + 1]) {
                (NOT_MEASURED_8, _) | (_, NOT_MEASURED_8) => NOT_MEASURED_8,
                (with, without) => with.saturating_sub(without).max(-127),
            };
        }
        println!(
            "scope: zero: with coupling GND, CH{} with the interleaved sampling {:?} tenths",
            ch + 1,
            self.zero.gnd_interleave[ch]
        );
        true
    }

    /// Where the two halves of the ADC are with the interleaved
    /// sampling of channel `ch`, at the V/div that is set, whose zero was
    /// calibrated just before, so that the channel is at the middle
    /// without the interleaved sampling: what brings the mean of the
    /// samples at the even addresses to the middle, and that of the ones
    /// at the odd addresses, in tenths of a count, of a capture at each
    /// sample rate but `INTERLEAVE_UNMEASURED`, which the caller fills
    /// in. Neither half
    /// is at the middle, they are not the same at every rate, and the
    /// mean of the two is another at every V/div, see "How it is applied"
    /// in `docs/calibration.md`. The mean goes into `found`, and the
    /// difference, which is nearly the same at every V/div, is added to
    /// the sum of them there. False if a capture did not come, if the
    /// standard deviation of a half is above `ZERO_NOISE`, or if a half
    /// is further from the middle than `INTERLEAVE_FAR`.
    async fn measure_interleave(
        &mut self,
        samples: &mut Memory,
        ch: usize,
        found: &mut [Halves; RATES],
    ) -> bool {
        let scale = usize::from(self.settings.channels[ch].scale);
        let mut adds = [[0; 2]; RATES];
        for (rate, limit) in RateLimit::ALL.into_iter().enumerate() {
            if limit == INTERLEAVE_UNMEASURED {
                continue;
            }
            // The input stays as it is: only the clock is another.
            self.settings.timebase = INTERLEAVE_TIMEBASE;
            self.settings.rate_limit = limit;
            self.set_timebase().await;
            settle(OFFSET_SETTLE).await;
            if self.single(samples).await.is_none() {
                return false;
            }
            // Alone, every byte is a sample of the channel, and the
            // capture begins at an even address.
            let mut sums = [Sums::default(); 2];
            for (i, &s) in samples[..DEPTH].iter().enumerate() {
                sums[i % 2].add(s);
            }
            if !sums.iter().all(Sums::quiet) {
                println!("scope: interleave of CH{}: too noisy", ch + 1);
                return false;
            }
            let add = sums.map(|of_half| -of_half.mean());
            adds[rate] = add;
            let [even, odd] = add;
            let mean = i8::try_from((even + odd) / 2).ok();
            let (Some(mean), true) = (mean, add.iter().all(|a| a.abs() <= INTERLEAVE_FAR)) else {
                println!("scope: interleave of CH{}: {:?}, too far", ch + 1, add);
                return false;
            };
            found[rate].mean[scale] = mean;
            found[rate].difference += (odd - even) as i16;
        }
        println!(
            "scope: interleave of CH{}, {}/div: to the even and the odd samples {:?} tenths of a count",
            ch + 1,
            self.settings.channels[ch].scale_name(),
            adds
        );
        true
    }

    /// The gain correction of a channel for a capture taken with
    /// `settings`, in 1/1024, which is the step of the values the factory
    /// writes. `GAIN_ONE` if the device has none.
    fn gain(&self, settings: &Settings, ch: usize) -> i32 {
        let scale = usize::from(settings.channels[ch].scale);
        CALIBRATION
            .try_get()
            .and_then(|c| c.gain(settings.mode(), ch, scale))
            .map_or(GAIN_ONE, |g| (g * GAIN_ONE as f32 + 0.5) as i32)
    }

    /// What makes the samples of a channel what is shown, for a capture
    /// taken with `settings`. With coupling GND the samples are far below
    /// the middle, at the level the self-calibration measured (seen on a
    /// device); a guess that the level is kept to put them at the middle.
    /// They stay there when the offset moves the trace (seen on a
    /// device), so the position is added to them.
    fn correction(&self, settings: &Settings, ch: usize) -> Correction {
        let interleave = self
            .interleave(settings, ch)
            .filter(|_| settings.interleaved());
        let position = i32::from(settings.channels[ch].position);
        let zero = MIDDLE + position;
        if settings.channels[ch].coupling == Coupling::Gnd {
            let level = self.gnd_level(settings, ch).unwrap_or(GND_LEVEL);
            Correction {
                shift: position - level,
                zero,
                gain: GAIN_ONE,
                interleave,
            }
        } else {
            Correction {
                shift: 0,
                zero,
                gain: self.gain(settings, ch),
                interleave,
            }
        }
    }

    /// Where the samples of a channel are with coupling GND, in counts
    /// from the middle, for a capture taken with `settings`, as the zero
    /// calibration found it: in its channel mode, or that with both on
    /// if it was not measured with the channel alone; and at its clock,
    /// with what they are higher at a fast one (`Zero::gnd_clock`).
    fn gnd_level(&self, settings: &Settings, ch: usize) -> Option<i32> {
        let mode = settings.mode();
        let (mode, level) = [mode, 1]
            .into_iter()
            .map(|mode| (mode, self.zero.gnd[mode][ch]))
            .find(|&(_, g)| g != NOT_MEASURED_8)?;
        let tenths = |t: i8| if t == NOT_MEASURED_8 { 0 } else { i32::from(t) };
        // With the interleaved sampling the rate is that of the clock,
        // and 250 MS/s has what is above it of 200 MS/s.
        let clock = if settings.interleaved() {
            Some(settings.interleaved_rate())
        } else {
            settings.fast_clock()
        };
        let higher = clock.map_or(0, |clock| tenths(self.zero.gnd_clock[mode][ch][clock]))
            + if settings.interleaved() {
                tenths(self.zero.gnd_interleave[ch][settings.interleaved_rate().max(1) - 1])
            } else {
                0
            };
        // The samples get the correction of the halves of the V/div too:
        // its mean, which is another at every V/div, moves them.
        let higher = higher
            + self
                .interleave(settings, ch)
                .filter(|_| settings.interleaved())
                .map_or(0, |[even, odd]| 5 * (even + odd));
        let tenths = 10 * i32::from(level) + higher;
        Some((tenths + 5 * tenths.signum()) / 10)
    }

    /// The correction of the interleaved samples of a channel at the
    /// sample rate and V/div of `settings`: what is added to the samples
    /// at the even addresses and to the ones at the odd addresses, as the
    /// zero calibration found it. `None` if it did not measure the
    /// channel: there are teeth on the trace then, see "How it is applied"
    /// in `docs/calibration.md`.
    fn interleave(&self, settings: &Settings, ch: usize) -> Option<[i32; 2]> {
        let found = self.zero.interleave[ch]?;
        let scale = usize::from(settings.channels[ch].scale);
        Some(found[settings.interleaved_rate()].counts(scale))
    }

    /// Takes the zero calibration that was saved, if there is one, and
    /// tells whether there is. A function of its own: the
    /// record read is in its own stack frame, not in that of the task,
    /// nor in the memory of the task.
    #[inline(never)]
    fn load_zero(&mut self) -> bool {
        match crate::storage::zero().filter(Zero::any) {
            Some(zero) => {
                self.zero = zero;
                true
            }
            None => false,
        }
    }

    /// Of each channel as it is set, what the zero calibration found of
    /// the offset DAC: the value of the middle and that of four
    /// divisions. `None` where it has nothing.
    fn found_offsets(&self) -> [Option<(u16, u16)>; 2] {
        let mode = self.settings.mode();
        [0, 1].map(|ch| {
            let scale = usize::from(self.settings.channels[ch].scale);
            let measured = self.zero.middle[mode][ch][scale] != 0
                && self.zero.span[mode][ch][scale] != NOT_MEASURED_8;
            let (middle, span) = self.bias_at(mode, ch, scale);
            measured.then_some((middle as u16, span as u16))
        })
    }

    /// Of each channel as it is set, without the interleaved sampling:
    /// what is added to the offset DAC value of the middle at each of
    /// `FAST_CLOCKS`, as the zero calibration found it. `None` where it
    /// has nothing.
    fn clock_shifts(&self) -> [[Option<i32>; CLOCKS]; 2] {
        let mut settings = self.settings;
        settings.interleave = false;
        settings.timebase = INTERLEAVE_TIMEBASE;
        let mut shifts = [[None; CLOCKS]; 2];
        for (clock, limit) in RateLimit::ALL.into_iter().enumerate() {
            settings.rate_limit = limit;
            for (ch, shifts) in shifts.iter_mut().enumerate() {
                shifts[clock] = self.clock_shift(&settings, ch);
            }
        }
        shifts
    }

    fn write_offsets(&mut self) {
        self.write(REG_CH1_OFFSET, &self.offset(0).to_le_bytes());
        self.write(REG_CH2_OFFSET, &self.offset(1).to_le_bytes());
    }

    /// One frame that only writes. The FPGA gives no sign of having heard
    /// it.
    fn send(&mut self, frame: &[u8]) {
        self.link.send(frame);
    }

    /// The same frame twice. Seen on a device: the FPGA does not hear
    /// one write in 214, and not one of 284000 that were sent twice was
    /// lost, see "A write may not be heard either" in `docs/quirks.md`.
    /// Not for what does something each time it is heard, as a start.
    fn send_twice(&mut self, frame: &[u8]) {
        self.send(frame);
        self.send(frame);
    }

    /// Writes a register of 1 to 4 bytes, low byte first. Not the start,
    /// see `write_start`.
    fn write(&mut self, reg: u8, value: &[u8]) {
        let mut frame = [WRITE, reg, 0, 0, 0, 0];
        frame[2..2 + value.len()].copy_from_slice(value);
        self.send_twice(&frame[..2 + value.len()]);
        self.wrote = true;
    }

    /// Writes register `17`, once: every write of it starts an
    /// acquisition, and `start` sees by the status whether it was heard.
    fn write_start(&mut self, value: u8) {
        self.send(&[WRITE, REG_START, value]);
    }

    /// One frame that reads: the head, then `value` clocked in with `ff`
    /// going out. False if every byte read was `0xff`, which is the FPGA
    /// not answering.
    fn receive(&mut self, head: &[u8], value: &mut [u8]) -> bool {
        value.fill(0xff);
        self.link.exchange(head, value);
        self.counters.transfers += 1;
        let answered = value.iter().any(|&b| b != 0xff);
        if !answered {
            self.counters.unanswered += 1;
        }
        answered
    }

    /// Reads a register, again if it is not answered. False if it never
    /// was; `value` is all `0xff` then.
    fn read(&mut self, reg: u8, value: &mut [u8]) -> bool {
        // The third byte is ignored by the FPGA; the stock firmware sends
        // the first again.
        let head = [READ, reg, READ];
        for _ in 0..ATTEMPTS {
            if self.receive(&head, value) {
                return true;
            }
        }
        self.counters.failed += 1;
        false
    }

    fn status(&mut self) -> Option<u8> {
        let mut value = [0];
        self.read(REG_STATUS, &mut value).then_some(value[0])
    }

    fn version(&mut self) -> Option<[u8; 8]> {
        let mut value = [0; 8];
        self.read(REG_VERSION, &mut value).then_some(value)
    }

    /// Where the capture ends, in pairs of bytes, 0 to 3072. Read again
    /// if it is anything else.
    fn end(&mut self) -> Option<u16> {
        for _ in 0..ATTEMPTS {
            let mut value = [0; 2];
            if self.read(REG_END, &mut value) {
                let end = u16::from_le_bytes(value);
                if usize::from(end) <= MEMORY / 2 {
                    return Some(end);
                }
            }
        }
        None
    }

    /// Reads samples from a byte address of the ring. Samples that are
    /// all `0xff` are read again, `SAMPLE_ATTEMPTS` times in all, and
    /// then taken as they are: a trace that is off the top reads so too.
    fn samples(&mut self, address: u16, samples: &mut [u8]) {
        let [low, high] = address.to_le_bytes();
        // The last four bytes are ignored by the FPGA.
        let head = [
            READ_SAMPLES[0],
            READ_SAMPLES[1],
            low,
            high,
            READ_SAMPLES[0],
            READ_SAMPLES[1],
            READ_SAMPLES[0],
            READ_SAMPLES[1],
        ];
        for _ in 0..SAMPLE_ATTEMPTS {
            if self.receive(&head, samples) {
                break;
            }
        }
    }

    /// The device has a generator, or is taken for one that has.
    fn present(&self) -> bool {
        self.has_generator || self.forced
    }

    /// What the generator is to put out. Without one it is kept a test
    /// signal, see `Generator::limit`.
    fn signal(&self) -> Generator {
        self.generator
    }

    /// The trigger and control register: that of the trigger, and the
    /// output of the generator on.
    fn control(&self) -> u8 {
        let output = if self.signal().output {
            GENERATOR_ON
        } else {
            0
        };
        self.settings.trigger_register() | output
    }

    /// Asks the FPGA whether the device has a generator, as the stock
    /// firmware does at start (`0x0801558c`): the output off, a wait,
    /// and bit 6 of the status. Not the two bytes of the stock firmware
    /// in the flash that say otherwise, see `docs/models.md`.
    async fn detect_generator(&mut self) -> bool {
        self.write(REG_TRIGGER, &[self.settings.trigger_register()]);
        time::after(GENERATOR_SETTLE).await;
        self.status().is_some_and(|s| s & STATUS_GENERATOR != 0)
    }

    fn write_frequency(&mut self) {
        let word = awg::frequency_word(self.signal().frequency);
        self.write(REG_GEN_FREQUENCY, &word.to_le_bytes());
    }

    /// The code of the amplitude, which is none while the output is off: the
    /// stock firmware writes 0 when it turns the output off.
    fn amplitude_code(&self) -> u16 {
        let signal = self.signal();
        if signal.output {
            awg::amplitude_code(signal.amplitude, self.generator_correction())
        } else {
            0
        }
    }

    fn offset_code(&self) -> u16 {
        awg::offset_code(self.signal().offset, self.generator_correction())
    }

    /// `gateware/third.v` does not have this register nor the one of the
    /// offset: `write_table`.
    fn write_amplitude(&mut self) {
        self.write(REG_GEN_AMPLITUDE, &self.amplitude_code().to_le_bytes());
    }

    fn write_offset(&mut self) {
        self.write(REG_GEN_OFFSET, &self.offset_code().to_le_bytes());
    }

    /// Writes one period of the wave: 16 bits a sample, the high byte
    /// first, negated. Twice, as `send_twice` does. For `gateware/third.v`
    /// with the amplitude and the offset in it.
    fn write_table(&mut self) {
        let signal = self.signal();
        #[cfg(feature = "fpga-load")]
        let codes = self
            .third
            .then(|| (self.amplitude_code(), self.offset_code()));
        for _ in 0..2 {
            let pairs = (0..awg::SAMPLES).map(|i| {
                let sample = crate::arbitrary::sample(&signal, i);
                #[cfg(feature = "fpga-load")]
                if let Some((amplitude, offset)) = codes {
                    return awg::code_bytes(sample, amplitude, offset);
                }
                awg::table_bytes(sample)
            });
            self.link.send_pairs(&WAVE_TABLE, pairs);
        }
    }

    /// Tells the screen and the remote control what there is of a
    /// generator; `on` is whether its screen is.
    async fn publish(&self, on: bool) {
        self.tell_generator(on);
        EVENTS.send(Event::Generator).await;
    }

    /// `publish` for the remote control alone.
    fn tell_generator(&self, on: bool) {
        let status = GeneratorStatus {
            present: self.present(),
            forced: self.forced,
            on,
            settings: self.signal(),
        };
        GENERATOR.lock(|g| g.set(status));
    }

    /// The factors of the generator from the calibration.
    fn generator_correction(&self) -> awg::Correction {
        CALIBRATION
            .try_get()
            .map_or(awg::Correction::NONE, |c| c.generator())
    }

    /// Writes what is other in the generator than `old` was, as the
    /// stock firmware does for each of its settings: the frequency, the
    /// amplitude or the offset alone; for another wave type the
    /// frequency, the table and the output bit; for another shape the
    /// table and the output bit; for the output the amplitude and the
    /// bit. The table of `gateware/third.v` has the amplitude and the offset
    /// in it, so it is written for these too.
    fn change_generator(&mut self, old: Generator) {
        let new = self.signal();
        let wave = new.wave != old.wave;
        if wave || new.frequency != old.frequency {
            self.write_frequency();
        }
        if new.amplitude != old.amplitude || new.output != old.output {
            self.write_amplitude();
        }
        if new.offset != old.offset {
            self.write_offset();
        }
        let shape = (new.duty, new.symmetry, new.trapezoid);
        #[cfg(feature = "fpga-load")]
        let level = self.third
            && (new.amplitude, new.offset, new.output) != (old.amplitude, old.offset, old.output);
        #[cfg(not(feature = "fpga-load"))]
        let level = false;
        if wave || level || shape != (old.duty, old.symmetry, old.trapezoid) {
            self.write_table();
            self.write_trigger();
        } else if new.output != old.output {
            self.write_trigger();
        }
    }

    /// Writes an input stage register the way the stock firmware does:
    /// with the bit of its relay coil, then without. The relay latches.
    async fn input_stage(&mut self, ch: usize, reg: u8) {
        let (value, coil) = self.settings.channels[ch].stage();
        self.write(reg, &[value | coil]);
        settle(RELAY_PULSE).await;
        self.write(reg, &[value]);
        settle(RELAY_REST).await;
    }

    /// Sets the sample rate of the time base, as the stock firmware does:
    /// the divider of the clock, a wait, the divider of the sample clock,
    /// the acquisition mode. And the samples before and after the
    /// trigger, which are counted otherwise with the interleaved sampling,
    /// and the offsets, which are others at a fast clock.
    async fn set_timebase(&mut self) {
        self.write_clock(self.settings.clock()).await;
        self.write(REG_MODE, &[self.settings.mode_register()]);
        self.write_pre_post();
        // At another clock 0 V is another (`clock_shift`).
        self.write_offsets();
        #[cfg(feature = "fpga-load")]
        if self.third {
            let wait = crate::gateware::auto_wait(AUTO_WAIT, self.settings.sample_period());
            self.write(crate::gateware::REG_AUTO_WAIT, &wait.to_le_bytes());
        }
    }

    /// Writes the two dividers of the clock, `c8 07` and register `0f`,
    /// with the wait between them.
    async fn write_clock(&mut self, (clock, divider): (u8, u32)) {
        self.send_twice(&[CLOCK[0], CLOCK[1], clock]);
        #[cfg(feature = "fpga-load")]
        if self.third {
            self.write_test(clock);
        }
        settle(CLOCK_SETTLE).await;
        self.write(REG_DIVIDER, &divider.to_le_bytes());
    }

    /// Writes how many samples to take before and after the trigger.
    fn write_pre_post(&mut self) {
        let (pre, post) = self.settings.pre_post();
        self.write(REG_PRE, &pre.to_le_bytes());
        self.write(REG_POST, &post.to_le_bytes());
    }

    /// Writes the trigger and control register.
    fn write_trigger(&mut self) {
        self.write(REG_TRIGGER, &[self.control()]);
    }

    /// The trigger level of `settings` as the FPGA is to have it, in ADC
    /// counts: what the correction of the channel the trigger is on makes
    /// the level on the screen of. The stock firmware writes the level of
    /// the screen as it is, which with a gain of 1.08 is a third of a
    /// division off at the top. Kept far enough from 0 and 255 for the
    /// hysteresis.
    fn trigger_level(&self, settings: &Settings) -> u8 {
        let correction = self.correction(settings, settings.trigger_channel());
        let from_zero = (MIDDLE + i32::from(settings.trigger.level) - correction.zero) * GAIN_ONE
            / correction.gain;
        (correction.zero + from_zero - correction.shift).clamp(
            i32::from(TRIGGER_HYSTERESIS),
            255 - i32::from(TRIGGER_HYSTERESIS),
        ) as u8
    }

    /// Writes the trigger level with its two thresholds.
    fn write_level(&mut self) {
        let level = self.trigger_level(&self.settings);
        self.write(
            REG_LEVEL,
            &[
                level - TRIGGER_HYSTERESIS,
                level,
                level + TRIGGER_HYSTERESIS,
            ],
        );
    }

    /// Sets what a change of the trigger changes.
    fn set_trigger(&mut self) {
        self.write_trigger();
        self.write_level();
    }

    /// Sets all of the generator, in the order of the stock firmware at
    /// start (`0x080155ce`): amplitude, offset, frequency, the table,
    /// and the output bit.
    fn set_generator(&mut self) {
        self.write_amplitude();
        self.write_offset();
        self.write_frequency();
        self.write_table();
        self.write_trigger();
    }

    /// The whole set-up, in the order of the stock firmware's run. See
    /// "Run and stop" in `docs/fpga.md`.
    async fn set_up(&mut self) {
        self.set_timebase().await;

        self.input_stage(0, REG_CH1).await;
        self.input_stage(1, REG_CH2).await;

        self.set_generator();
        self.write_level();
        self.write_offsets();
    }

    /// Sets what a new V/div or coupling of a channel changes, as the
    /// stock firmware does: the input stage with its relay pulse, and the
    /// offset. The trigger level too: it is in ADC counts, which the gain
    /// of another V/div makes others.
    async fn set_input(&mut self, ch: usize) {
        self.input_stage(ch, [REG_CH1, REG_CH2][ch]).await;
        self.write_offsets();
        self.write_level();
    }

    /// Sets what a new position of a channel changes: the offset, and
    /// the trigger level, which `Settings::set_position` moved with it.
    fn set_position(&mut self) {
        self.write_offsets();
        self.write_level();
    }

    /// Makes `new` the settings and, while running, writes what is other
    /// in them than before and starts anew, as the keys do for each
    /// setting. While stopped only the generator is written, which is
    /// not a part of an acquisition: the run sets up the rest.
    async fn apply(&mut self, new: Settings, running: bool) {
        let old = self.settings;
        self.settings = new;
        if !running {
            return;
        }
        let on = |s: &Settings| s.channels.map(|c| c.on);
        let mut start = true;
        if on(&new) != on(&old) {
            // The offsets and gains of both channels are others with
            // two channels on.
            self.set_up().await;
        } else {
            for ch in 0..2 {
                // A move alone is the offset and the trigger level,
                // without the relay, and another probe is nothing.
                let moved = Input {
                    position: new.channels[ch].position,
                    probe: new.channels[ch].probe,
                    ..old.channels[ch]
                };
                if new.channels[ch] == moved {
                    if new.channels[ch].position != old.channels[ch].position {
                        self.set_position();
                    }
                } else {
                    self.set_input(ch).await;
                }
            }
            let trigger = new.trigger != old.trigger;
            let roll = new.roll() != old.roll();
            // In the roll a move of the trigger writes nothing.
            let pre = !new.roll() && new.pre_post() != old.pre_post();
            let rate = new.rate_limit != old.rate_limit || new.interleave != old.interleave;
            if new.timebase != old.timebase || rate {
                self.set_timebase().await;
            } else if roll || pre {
                self.write_pre_post();
            }
            if trigger {
                self.set_trigger();
            }
            start = new.channels != old.channels
                || new.timebase != old.timebase
                || rate
                || trigger
                || roll
                || pre;
        }
        if start {
            self.start();
        }
    }

    /// Copies the samples of a channel of `capture`, which `samples`
    /// holds and which is numbered `sequence`, into `WAVEFORM`: as the
    /// screen has them, or, if `as_read`, the bytes of the FPGA without
    /// any correction.
    fn waveform(
        &self,
        samples: &[u8; MEMORY],
        capture: Option<&Capture>,
        sequence: u32,
        channel: usize,
        as_read: bool,
    ) -> Result<(), Refused> {
        let capture = capture.ok_or(Refused::NoData)?;
        let settings = &capture.settings;
        let layout = settings.layout(channel).ok_or(Refused::NoData)?;
        let correction = self.correction(settings, channel);
        // Being sent to the host.
        let mut waveform = WAVEFORM.try_lock().map_err(|_| Refused::Conflict)?;
        let (first, end) = (usize::from(capture.valid.0), usize::from(capture.valid.1));
        let points = end.saturating_sub(first).min(DEPTH);
        for (n, sample) in waveform.samples[..points].iter_mut().enumerate() {
            *sample = if as_read {
                samples[layout.first + (first + n) * layout.step]
            } else {
                corrected(raw(samples, layout, correction, first + n), correction)
            };
        }
        waveform.points = points;
        waveform.settings.set(*settings);
        waveform.sequence = sequence;
        waveform.spectra = 0;
        waveform.trigger = if settings.roll() || !capture.triggered {
            0
        } else {
            settings.pre() as i32 + i32::from(capture.crossing) - first as i32
        };
        Ok(())
    }

    /// Starts an acquisition: 1 for an auto sweep, 0 for one that waits
    /// for its trigger. A guess of `docs/fpga.md` that it is this write
    /// that does it.
    fn start(&mut self) {
        self.started = self.settings;
        self.began = time::now();
        self.numbered = false;
        // The write address begins at 0 with every start.
        self.roll_at = 0;
        self.rolled = 0;
        self.roll_moved = false;
        let auto = self.settings.trigger.sweep == Sweep::Auto;
        let roll = if self.settings.roll() { START_ROLL } else { 0 };
        // Seen on a device: a start that comes after other writes is
        // not always heard, and the acquisition of before goes on, with
        // what was set before. One that has nothing written before it
        // was always heard, so such a start is written once more, see
        // `START_HEARD`.
        self.unsure = self.wrote;
        self.write_start(u8::from(auto) | roll);
        // Seen on a device: one that has nothing written before it is
        // not heard either, about once in two hundred, as a read is not
        // answered. The capture of before then stays complete in the
        // FPGA, and was read once more and taken for a new one: 16 of
        // 4000 frames of `WAV:FRAM?` were the one before. A start that
        // was heard takes the bit of the status away at once, so one
        // after which it is still there is written again. At the
        // fastest time bases that may be the new capture, complete
        // already; then one more is started, and nothing is lost.
        for _ in 1..ATTEMPTS {
            if !self.status().is_some_and(|s| s & STATUS_COMPLETE != 0) {
                break;
            }
            self.counters.unheard += 1;
            self.write_start(u8::from(auto) | roll);
        }
        self.wrote = false;
    }

    /// A register of two bytes as it is, `None` if it is not answered.
    fn register16(&mut self, reg: u8) -> Option<u16> {
        let mut value = [0; 2];
        self.read(reg, &mut value)
            .then(|| u16::from_le_bytes(value))
    }

    /// Register 01, the address of the trigger in pairs of bytes: that of
    /// the pair after it. From `gateware/third.v` it is made of the address
    /// of the sample, which tells the end of a capture exactly.
    fn trigger_address(&mut self) -> Option<u16> {
        #[cfg(feature = "fpga-load")]
        if self.third {
            let single = self.started.mode() == 0 && !self.started.interleaved();
            return self
                .register16(crate::gateware::REG_EDGE)
                .and_then(|edge| crate::gateware::trigger_address(edge, single, MEMORY));
        }
        self.register16(REG_TRIGGER_ADDRESS)
    }

    /// Reads the capture that the status says is complete. `None` if the
    /// FPGA gave no end address or the samples are not what one channel
    /// gives.
    fn capture(&mut self, samples: &mut Memory) -> Option<Capture> {
        let Some(end) = self.end() else {
            self.counters.dropped += 1;
            return None;
        };
        let end = self.slow_end(end);
        let capture = self.capture_to(samples, end, 0..DEPTH);
        match capture {
            Some(_) => self.counters.captures += 1,
            None => self.counters.dropped += 1,
        }
        capture
    }

    /// Where a capture ends for the firmware, in pairs of bytes, by the
    /// address of its trigger: a pair less than `bak` after it. The FPGA
    /// writes that pair always, and with one channel one more in about
    /// every second capture, which is not known before the capture is
    /// complete. Seen on a device, see "The acquisition in the
    /// configuration" in `docs/fpga.md`.
    fn end_from(&self, trigger: usize) -> usize {
        let per_pair = if self.started.mode() == 1 { 1 } else { 2 };
        (trigger + (DEPTH - self.started.pre()) / per_pair - 1) % (MEMORY / 2)
    }

    /// The end of a complete capture, `end` as the FPGA gives it: where its
    /// parts were taken to end, if there were parts, so that a sample has
    /// the same number in all of them.
    fn slow_end(&mut self, end: u16) -> u16 {
        if self.started.timebase < timebase::SCAN_FROM {
            return end;
        }
        let pairs = MEMORY / 2;
        let Some(trigger) = self.trigger_address().map(usize::from) else {
            return end;
        };
        let by_trigger = self.end_from(trigger);
        // No more than was written.
        if trigger <= pairs && (usize::from(end) + pairs - by_trigger) % pairs <= 1 {
            by_trigger as u16
        } else {
            end
        }
    }

    /// What there is so far of a capture that was triggered and is not
    /// complete, of a slow time base: the scan of the stock firmware.
    /// `None` if the FPGA does not say where it is, or there is too
    /// little after the trigger yet: `samples` are as they were then.
    /// `Some(None)` if what was read into `samples` is not a capture.
    ///
    /// Seen on a device: the write address begins at 0 with every start
    /// and counts pairs of bytes, the address of the trigger is the write
    /// address at the trigger, and the capture is complete `bak` samples
    /// after it, or a pair of bytes less. So the capture begins `pre`
    /// samples and a pair before the trigger (`end_from`) and what is
    /// written of it is known.
    fn partial(&mut self, samples: &mut Memory) -> Option<Option<Capture>> {
        let pairs = MEMORY / 2;
        let valid = |address: u16| Some(usize::from(address)).filter(|&a| a <= pairs);
        let trigger = self.trigger_address().and_then(valid)?;
        let written = self.register16(REG_END).and_then(valid)?;
        // The two are not a moment's: up to two pairs are not written yet.
        #[cfg(feature = "fpga-load")]
        if self.third && (trigger + pairs - written - 1) % pairs < 2 {
            return None;
        }
        // A pair is a sample of each channel, or two samples of the one
        // that is on.
        let per_pair = if self.started.mode() == 1 { 1 } else { 2 };
        let pre = self.started.pre();
        let end = self.end_from(trigger);
        let since_trigger = (written + pairs - trigger) % pairs * per_pair;
        let available = (pre + per_pair + since_trigger).min(DEPTH);
        if available < pre + EDGE_WINDOW {
            return None;
        }
        Some(self.capture_to(samples, end as u16, 0..available))
    }

    /// How many samples after the trigger the capture that is complete
    /// has, by the two addresses, if it is not what was written for it.
    /// Seen on a device: after `pre` and `bak` were written three times
    /// in three seconds the captures went on with the `bak` of the
    /// second time, a write that was not heard, see `docs/quirks.md`.
    /// Only where the two change, at the slow time bases; the addresses
    /// were not looked at elsewhere.
    fn wrong_post(&mut self) -> Option<usize> {
        if self.started.timebase < timebase::SCAN_FROM {
            return None;
        }
        let pairs = MEMORY / 2;
        let trigger = usize::from(self.trigger_address()?);
        let end = usize::from(self.register16(REG_END)?);
        if trigger > pairs || end > pairs {
            return None;
        }
        let per_pair = if self.started.mode() == 1 { 1 } else { 2 };
        let post = (end + pairs - trigger) % pairs * per_pair;
        let written = DEPTH - self.started.pre();
        (post.abs_diff(written) > 2 * per_pair).then_some(post)
    }

    /// The newest samples of the roll mode, in which the FPGA writes
    /// into its ring without a trigger and without an end: the capture
    /// that would end where the FPGA writes now. `None` if the FPGA does
    /// not say where that is, or there is next to nothing yet; `None`
    /// and `Some(None)` as with `partial`.
    ///
    /// Seen on a device: the write address begins at 0 with the start,
    /// goes up with the sample rate and round the ring, and the bytes
    /// before it are the samples just taken. How many there are since
    /// the start is counted here, from one call to the next, which have
    /// to be closer than the ring is long: 3 s at the fastest roll.
    fn rolling(&mut self, samples: &mut Memory) -> Option<Option<Capture>> {
        let pairs = MEMORY / 2;
        let written = self
            .register16(REG_END)
            .map(usize::from)
            .filter(|&a| a <= pairs)?;
        let per_pair = if self.started.mode() == 1 { 1 } else { 2 };
        let new = (written + pairs - self.roll_at) % pairs * per_pair;
        self.roll_at = written;
        // Kept over a read that gives no capture, until a part is
        // numbered.
        self.roll_moved |= self.rolled + new > DEPTH;
        self.rolled = (self.rolled + new).min(DEPTH);
        if self.rolled < EDGE_WINDOW {
            return None;
        }
        Some(self.capture_to(samples, written as u16, DEPTH - self.rolled..DEPTH))
    }

    /// Reads the capture that ends at `end`, in pairs of bytes, and looks
    /// at its samples `valid`; the others are not written yet, or are
    /// from before the start.
    fn capture_to(
        &mut self,
        samples: &mut Memory,
        end: u16,
        valid: Range<usize>,
    ) -> Option<Capture> {
        let settings = self.started;
        let level = self.trigger_level(&settings);
        // One channel: every byte is a sample, and the capture is the
        // last `DEPTH` bytes before the end. Both: the whole ring, which
        // begins where it ends, channel 1 at the even addresses.
        let both = settings.mode() == 1;
        let bytes = if both { MEMORY } else { DEPTH };
        let start = (usize::from(end) * 2 + MEMORY - bytes) % MEMORY;
        let samples = &mut samples[..bytes];
        self.samples(start as u16, samples);

        // A capture the FPGA took of both channels in turn while one was
        // off, see "A write may not be heard either" in `docs/quirks.md`:
        // zero in every second byte and not in the others. Zero in every
        // byte is a signal below the ADC's range, and is kept.
        if !both && valid.len() == DEPTH {
            let (even, odd) = samples
                .as_chunks::<2>()
                .0
                .iter()
                .fold((true, true), |(e, o), pair| {
                    (e && pair[0] == 0, o && pair[1] == 0)
                });
            if even != odd {
                return None;
            }
        }

        let mut channels = [None; 2];
        let mut levels = [None; 2];
        let mut timing = [None; 2];
        for (ch, stats) in channels.iter_mut().enumerate() {
            let Some(layout) = settings.layout(ch) else {
                continue;
            };
            // Measured as the trace and `WAV:DATA?` have the samples:
            // with what is added to the even and to the odd ones with
            // the interleaved sampling, then the shift and the gain.
            let correction = self.correction(&settings, ch);
            let zero = correction.zero - correction.shift;
            let at = |i: usize| raw(samples, layout, correction, i).clamp(0, 255) as u8;
            let mut measured = measure::levels(&at, valid.clone(), zero);
            // A second pass over the samples, which a capture that is
            // only drawn can do without.
            if crate::ui::measuring() {
                measure::edges(&at, valid.clone(), &mut measured);
            }
            // The bytes as read, for what compares them with the ADC's
            // range, the trigger level or the other half: the same
            // without the interleaved sampling.
            let read = if correction.interleave.is_some() {
                let as_read = |i: usize| samples[layout.first + i * layout.step];
                measure::levels(&as_read, valid.clone(), zero)
            } else {
                measured
            };
            *stats = Some(Stats {
                min: read.min,
                max: read.max,
                mean: (read.mean / 10) as u8,
            });
            let scaled = |tenths: i32| (tenths * correction.gain + GAIN_ONE / 2) >> GAIN_BITS;
            let shown = |tenths: i32| scaled(tenths - 10 * zero);
            levels[ch] = Some(Levels {
                min: shown(10 * i32::from(measured.min)),
                max: shown(10 * i32::from(measured.max)),
                mean: shown(measured.mean),
                rms: scaled(measured.rms as i32),
            });
            timing[ch] = Some(Timing {
                period: measured.period,
                duty: measured.duty,
                rise: measured.rise,
                fall: measured.fall,
            });
        }

        // How the two halves of the ADC differ, at the low level of the
        // signal and at the high one: an offset between them is the same
        // at both, a gain is not.
        let halves = settings.interleaved().then(|| {
            let stats = channels.iter().flatten().next();
            let (min, max) = stats.map_or((0, 255), |s: &Stats| (s.min, s.max));
            let flat = max - min < 2 * TRIGGER_HYSTERESIS;
            let middle = min + (max - min) / 2;
            // By level and by half: the sum and the number of samples.
            let mut sums = [[(0i32, 0i32); 2]; 2];
            for (i, &s) in samples.iter().enumerate() {
                let sum = &mut sums[usize::from(!flat && s >= middle)][i % 2];
                *sum = (sum.0 + i32::from(s), sum.1 + 1);
            }
            sums.map(|[even, odd]| {
                (even.1 > 0 && odd.1 > 0).then(|| {
                    let level = (even.0 + odd.0) / (even.1 + odd.1);
                    let difference = even.0 * 10 / even.1 - odd.0 * 10 / odd.1;
                    (level as u8, difference as i16)
                })
            })
        });

        // The channel the trigger is on is on, so it has a layout.
        let layout = settings.layout(settings.trigger_channel())?;
        let at = |i: usize| samples[layout.first + i * layout.step];
        let pre = settings.pre();
        let slope = settings.trigger.slope;
        let crosses = |i: usize| {
            let (before, after) = (at(i - 1), at(i));
            let rising = before < level && after >= level;
            let falling = before > level && after <= level;
            match slope {
                Slope::Rising => rising,
                Slope::Falling => falling,
                Slope::Either => rising || falling,
            }
        };
        // None in the roll, which has no trigger.
        let window = pre - EDGE_WINDOW..pre + EDGE_WINDOW;
        let seen = valid.start < window.start && window.end <= valid.end && !settings.roll();
        let edge = window
            .filter(|&i| seen && crosses(i))
            .min_by_key(|&i| i.abs_diff(pre));
        let crossing = edge.map_or(pre, |i| {
            let to_level = level.abs_diff(at(i - 1));
            let step = at(i).abs_diff(at(i - 1));
            // Less than half way along the step: nearer to the sample
            // before.
            if u16::from(to_level) * 2 < u16::from(step) {
                i - 1
            } else {
                i
            }
        });
        let from_pre = |i: usize| (i as i32 - pre as i32) as i8;

        // Every rising edge of the capture: one is counted when a sample
        // is at the level or above after one was below the hysteresis.
        let mut armed = false;
        let mut first = 0;
        let mut last = 0;
        let mut edges = 0;
        for i in valid.clone() {
            let s = at(i);
            if s < level - TRIGGER_HYSTERESIS {
                armed = true;
            } else if armed && s >= level {
                armed = false;
                if edges == 0 {
                    first = i;
                }
                last = i;
                edges += 1;
            }
        }
        let period = (edges >= 2).then(|| ((last - first) * 10 / (edges - 1)) as u16);

        let mut capture = Capture {
            settings,
            valid: (valid.start as u16, valid.end as u16),
            edge: edge.map(from_pre),
            crossing: from_pre(crossing),
            period,
            first_edge: (edges >= 1).then_some(first as u16),
            halves,
            triggered: false,
            channels,
            levels,
            timing,
            peak: None,
        };
        // Those may have changed since the start.
        capture.show_as(&self.settings);
        Some(capture)
    }
}

/// What is done to a sample before it is shown: `shift` is added, then
/// the distance from `zero`, where 0 V is, is multiplied by `gain`, in
/// 1/1024.
#[derive(Clone, Copy)]
struct Correction {
    shift: i32,
    zero: i32,
    gain: i32,
    /// With the interleaved sampling: what is added before all else to
    /// the even samples and to the odd ones.
    interleave: Option<[i32; 2]>,
}

/// A sample with the correction. The gain as the stock firmware does it
/// for one channel, see "How it is applied" in `docs/calibration.md`.
fn corrected(sample: i32, correction: Correction) -> u8 {
    (counts(sample, correction) + correction.zero).clamp(0, 255) as u8
}

/// The sample `i` of a channel as the FPGA gave it, with what is added
/// to the even and to the odd ones with the interleaved sampling. The
/// capture begins at an even address, so `i` is odd where the address
/// is.
fn raw(samples: &[u8], layout: Layout, correction: Correction, i: usize) -> i32 {
    let s = i32::from(samples[layout.first + i * layout.step]);
    correction.interleave.map_or(s, |add| s + add[i % 2])
}

/// Shows on the two LEDs whether the scope runs, and sets it up and
/// starts it if it does: the relays too, as the stock firmware does on a
/// run.
async fn run(fpga: &mut Fpga, leds: &mut Leds, on: bool) {
    if on {
        fpga.set_up().await;
        fpga.start();
        leds.set(true);
        println!("scope: running");
    } else {
        leds.set(false);
        println!("scope: stopped");
    }
}

/// What the scope stands still for: the multimeter, the screen of the
/// generator, and whether it ran before and is to run again after.
struct Standby {
    meter: bool,
    awg: bool,
    resume: bool,
}

/// The LEDs of `Run/Stop` with the screen of the generator on, as in the
/// stock firmware: the one of the run while the output is on, the other
/// while it is off.
fn generator_leds(fpga: &Fpga, leds: &mut Leds) {
    leds.set(fpga.generator.output);
}

/// Does what is asked of the generator: sets it, writes what changed to
/// the FPGA, enters or leaves its screen, for which the scope stands
/// still as for the multimeter, and tells the screen.
async fn ask_generator(
    fpga: &mut Fpga,
    set: GeneratorSet,
    standby: &mut Standby,
    running: &mut bool,
    state: &mut State,
    leds: &mut Leds,
) -> Result<(), Refused> {
    let old = fpga.signal();
    let was = fpga.present();
    let mut on = standby.awg;
    // A new table of the arbitrary wave that plays: the output changes,
    // and the settings do not.
    let mut table = false;
    match set {
        GeneratorSet::Force(force) => {
            fpga.forced = force;
            println!(
                "generator: {}",
                if force {
                    "taken for one that is there"
                } else {
                    "as the FPGA says"
                }
            );
        }
        GeneratorSet::Reset => fpga.generator = Generator::START,
        GeneratorSet::Mode(mode) => on = mode,
        // Without a generator only what the test signal has: its
        // frequency and its duty cycle. What it is anyway is not
        // refused.
        GeneratorSet::Step { parameter, .. } | GeneratorSet::Value(parameter, _)
            if !was && !awg::TEST_PARAMETERS.contains(&parameter) =>
        {
            return Err(Refused::Missing);
        }
        GeneratorSet::Output(Some(true)) | GeneratorSet::Wave(Some(Wave::Square)) if !was => {}
        GeneratorSet::Output(_) | GeneratorSet::Wave(_) | GeneratorSet::Table(_) if !was => {
            return Err(Refused::Missing);
        }
        GeneratorSet::Output(output) => {
            fpga.generator.output = output.unwrap_or(!fpga.generator.output)
        }
        GeneratorSet::Wave(Some(wave)) if !crate::arbitrary::there(wave) => {
            return Err(Refused::Conflict);
        }
        GeneratorSet::Wave(wave) => {
            let next = || fpga.generator.wave.step(true, crate::arbitrary::there);
            let wave = wave.unwrap_or_else(next);
            fpga.generator.set_wave(wave);
        }
        GeneratorSet::Table(wave) => {
            if fpga.generator.wave == wave {
                fpga.write_table();
                fpga.write_trigger();
                table = true;
            }
        }
        GeneratorSet::Step {
            parameter,
            up,
            step,
        } => fpga.generator.step(parameter, up, step),
        GeneratorSet::Value(parameter, value) => fpga
            .generator
            .set(parameter, value)
            .map_err(|_| Refused::Range)?,
    }
    if !fpga.present() {
        fpga.generator.limit();
    }
    let new = fpga.signal();
    if new != old {
        println!(
            "generator: {} {} Hz, {} mV, offset {} mV, duty {} %, symmetry {} %, trapezoid {} {} {} %, output {}",
            new.wave.name(),
            new.frequency,
            new.amplitude,
            new.offset,
            new.duty,
            new.symmetry,
            new.trapezoid[0],
            new.trapezoid[1],
            new.trapezoid[2],
            if new.output { "on" } else { "off" }
        );
        // With or without a generator: all of it.
        if fpga.present() == was {
            fpga.change_generator(old);
        } else {
            fpga.set_generator();
        }
    }
    // Start a new acquisition, as a change of a scope setting does.
    // Without this, the acquisition under way goes on, and its capture,
    // made partly or wholly with the old signal, is the one that
    // `WAV:SNAP` takes (seen on a device). While the scope is stopped,
    // the next run starts one.
    if (new != old || table) && *running {
        fpga.start();
    }
    if on != standby.awg {
        standby.awg = on;
        if standby.meter {
            // The scope stands still already, and goes on when the
            // multimeter is left.
        } else if on {
            standby.resume = *running;
            *running = false;
            *state = State::Stopped;
            println!("scope: stopped for the generator");
        } else {
            if standby.resume && !*running {
                *running = true;
                *state = State::Waiting;
            }
            run(fpga, leds, *running).await;
        }
    }
    if standby.awg {
        generator_leds(fpga, leds);
    }
    fpga.publish(standby.awg).await;
    Ok(())
}

/// Does the zero calibration and goes on as before: tells the screen
/// that it runs and how it went. The keys pressed meanwhile are dropped
/// by the caller, see `Command::scope_key`.
async fn zero(fpga: &mut Fpga, samples: &mut Memory, running: bool) -> Zeroed {
    EVENTS.send(Event::State(State::Calibrating)).await;
    let zeroed = fpga.calibrate_zero(samples).await;
    println!(
        "scope: zero calibration {}",
        match zeroed {
            Zeroed::Done => "done",
            Zeroed::Failed => "failed",
        }
    );
    // After a failure nothing changed.
    if zeroed == Zeroed::Done {
        crate::storage::save_zero(&fpga.zero);
    }
    if running {
        fpga.set_up().await;
        fpga.start();
    }
    EVENTS.send(Event::Calibrated(zeroed)).await;
    zeroed
}

/// Does the auto set and runs, or goes on as before if it found no
/// signal: tells the screen that it searches and what is set after it.
/// The keys pressed meanwhile are dropped by the caller, see
/// `Command::scope_key`.
async fn auto_set(
    fpga: &mut Fpga,
    samples: &mut Memory,
    leds: &mut Leds,
    running: &mut bool,
) -> bool {
    EVENTS.send(Event::State(State::Searching)).await;
    let ok = fpga.auto_set(samples).await;
    if ok {
        *running = true;
        // The spectrum where `Enter` puts it for the V/div found.
        if fpga.settings.fft() {
            fpga.settings.move_spectrum(None);
        }
    }
    run(fpga, leds, *running).await;
    EVENTS.send(Event::Settings(fpga.settings)).await;
    EVENTS.send(Event::AutoSet(ok)).await;
    ok
}

/// A capture as columns of the screen, with the correction and with
/// the sample `crossing` after where the trigger should be as the first
/// of the column `position` right of the middle. A roll has its newest
/// sample in the last column.
///
/// The edge that triggered is not at a fixed sample: it falls on `pre` or
/// one before, as it comes against the sample clock (seen on a device).
/// Counting from where the edge was found keeps the trace still. The
/// crossing is put at the border of two columns: a square wave of 1 kHz
/// has an edge every 12.5 columns, so with the rising ones at a border
/// the falling ones are in the middle of a column, and neither changes
/// its column for a sample more or less.
///
/// A column is what the signal passes through in its time: the samples
/// in it, and the two points at its borders, each on the straight line
/// between the samples next to it. With four samples to a column that is
/// those four and the last of the column before, so that the trace is
/// one line and an edge is drawn however it falls; with a sample every
/// 40 columns it is that line.
///
/// With both channels on the ADC takes them half a period of its clock
/// apart. The trace of the channel that is not that of the trigger is
/// drawn by the times of its own samples, and in X-Y each sample of
/// channel 1 has channel 2 at the same time, on the straight line between
/// two of its samples: the same signal at both is one trace, and a
/// diagonal in X-Y.
///
/// False if the screen is left as it was: a part of a slow acquisition
/// that has nothing new for the spectrum.
fn to_trace(
    samples: &mut Memory,
    capture: &Capture,
    corrections: [Correction; 2],
    position: i16,
    view: View,
    average: &mut SpectrumAverage,
    shown: Shown,
) -> bool {
    if view == View::Fft {
        return to_spectrum(samples, capture, corrections, average, shown, true);
    }
    let samples = samples.as_slice();
    let xy = view == View::Xy;
    let settings = &capture.settings;
    // A column is `step` long and a sample `unit`, in the same measure.
    let (step, unit) = timebase::samples_per_column(settings.timebase, settings.sample_period());
    let position = i32::from(position.clamp(-POSITION_LIMIT, POSITION_LIMIT));
    // The sample that is the first of the column `middle`: the trigger,
    // or in the roll, which has none, the one after the newest, right of
    // the last column.
    let (trigger, middle) = if settings.roll() {
        (DEPTH as i32, COLUMNS as i32)
    } else {
        (
            settings.pre() as i32 + i32::from(capture.crossing),
            COLUMNS as i32 / 2 + position,
        )
    };
    SCREEN.lock(|screen| {
        let screen = &mut *screen.borrow_mut();
        let number = screen
            .capture
            .as_ref()
            .map_or(0, |(number, _)| number.wrapping_add(1));
        let mut capture = *capture;
        capture.settings.view = view;
        screen.capture.set((number, capture));
        let picture = &mut screen.picture;
        // No levels of a spectrum in it any more: `ui` would not draw
        // the trace of that channel.
        picture.levels = 0;
        if xy {
            picture.traces = false;
            picture.len = 0;
            let (Some(x), Some(y)) = (settings.layout(0), settings.layout(1)) else {
                return;
            };
            // The samples of the columns of the screen, of those there are.
            let at =
                |column: i32| ((trigger - 1) * unit + (column - middle) * step).div_euclid(unit);
            let first = at(0).max(i32::from(capture.valid.0)).max(0);
            let end = (at(COLUMNS as i32) + 1)
                .min(i32::from(capture.valid.1))
                .min(DEPTH as i32);
            if first >= end {
                return;
            }
            let every = ((end - first) as usize).div_ceil(XY_POINTS);
            for (n, i) in (first as usize..end as usize).step_by(every).enumerate() {
                let mut other = raw(samples, y, corrections[1], i);
                if let Some(halves) = settings.half_clocks() {
                    // The last one there is has none after it.
                    let next = (i + 1).min(end as usize - 1);
                    other += (raw(samples, y, corrections[1], next) - other) / halves;
                }
                picture.points[n] = (
                    corrected(raw(samples, x, corrections[0], i), corrections[0]),
                    corrected(other, corrections[1]),
                );
                picture.len = n as u16 + 1;
            }
            return;
        }
        picture.traces = true;
        picture.len = 0;
        // A finer measure, in which half a period of the clock of the ADC
        // is what a sample was.
        let half = unit;
        let halves = settings.half_clocks().unwrap_or(1);
        let (step, unit) = (step * halves, unit * halves);
        for (ch, correction) in corrections.into_iter().enumerate() {
            let columns = picture.trace_mut(ch);
            let Some(layout) = settings.layout(ch) else {
                columns.fill(NO_COLUMN);
                continue;
            };
            let later = settings.later(ch) * half;
            // Within the capture by `POSITION_LIMIT`; kept there anyway.
            let sample = |i: i32| {
                let i = i.clamp(0, DEPTH as i32 - 1) as usize;
                raw(samples, layout, correction, i)
            };
            let between = |point: i32| {
                let (i, part) = (point.div_euclid(unit), point.rem_euclid(unit));
                let (before, after) = (sample(i), sample(i + 1));
                before + (after - before) * part / unit
            };
            for (n, column) in columns.iter_mut().enumerate() {
                let from = (trigger - 1) * unit + (n as i32 - middle) * step - later;
                let to = from + step;
                // Not written yet, in a slow acquisition that still runs,
                // or from before the start of a roll.
                if from.div_euclid(unit) < i32::from(capture.valid.0)
                    || to.div_euclid(unit) >= i32::from(capture.valid.1)
                {
                    *column = NO_COLUMN;
                    continue;
                }
                let (first, last) = (between(from), between(to));
                let (min, max) = (from.div_euclid(unit) + 1..=to.div_euclid(unit))
                    .map(sample)
                    .fold((first.min(last), first.max(last)), |(lo, hi), s| {
                        (lo.min(s), hi.max(s))
                    });
                *column = (corrected(min, correction), corrected(max, correction));
            }
        }
    });
    true
}

/// How long the last spectrum took, in us, for the console: all of it,
/// and the FFT.
static SPECTRUM_US: AtomicU32 = AtomicU32::new(0);
static FFT_US: AtomicU32 = AtomicU32::new(0);

/// The sample of a trace at the top of the grid: four divisions above
/// the middle.
const GRID_TOP: i32 = MIDDLE + 100;

/// A sample with the gain correction, in counts from 0 V, without the
/// limits of the screen.
fn counts(sample: i32, correction: Correction) -> i32 {
    let from_zero = (sample + correction.shift - correction.zero) * correction.gain;
    (from_zero + GAIN_ONE / 2) >> GAIN_BITS
}

/// How a capture comes to `to_trace`, for the average of the spectrum.
/// The acquisition is told by `Fpga::began`, the time of its start; the
/// capture by its number, `Status::sequence`.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Shown {
    /// A new capture that is complete: it goes into the average, unless
    /// a part of it went in already.
    New(Instant, u32),
    /// The capture that is held, shown anew: the average as it is,
    /// unless the settings changed.
    Again(u32),
    /// A part of a slow acquisition, or the roll. With the spectrum, the
    /// first part that has all the samples of the FFT goes into the
    /// average as the capture would; the others leave the screen as it
    /// is.
    Partial(Instant, u32),
}

impl Shown {
    /// The number of the capture.
    fn sequence(self) -> u32 {
        match self {
            Shown::New(_, sequence) | Shown::Again(sequence) | Shown::Partial(_, sequence) => {
                sequence
            }
        }
    }
}

/// The average of the spectra of the captures, with the settings it is
/// of.
struct SpectrumAverage {
    bins: fft::Average,
    of: Settings,
    /// The acquisition a part of which went into the average, see
    /// `Shown::Partial`.
    counted: Option<Instant>,
    /// The number and the points of the capture that went in last,
    /// `Status::spectrum`.
    sequence: (u32, u16),
}

impl SpectrumAverage {
    const fn new() -> Self {
        Self {
            bins: fft::Average::new(),
            of: Settings::START,
            counted: None,
            sequence: (0, 0),
        }
    }

    /// Of the settings, those that change the levels of a spectrum: not
    /// the view, since a capture held while stopped may be of another
    /// one, nor the position of the trigger, nor the trigger, nor the
    /// frequency scale, nor where the spectrum is on the screen, nor the
    /// probes: the levels are in counts, and become dBV when they are
    /// drawn.
    fn key(settings: &Settings) -> Settings {
        Settings {
            channels: settings.channels.map(|c| Input { probe: 0, ..c }),
            view: View::Fft,
            position: 0,
            trigger: Settings::START.trigger,
            log_frequency: false,
            fft_reference: 0,
            fft_scale: 0,
            ..*settings
        }
    }

    /// Puts into `buf` what was shown last, for a capture with
    /// `settings` that has no spectrum of its own yet. False if there is
    /// none, or only one of other settings.
    fn again(&self, buf: &mut [u8; fft::BYTES], settings: &Settings) -> bool {
        let there = self.bins.count() > 0 && Self::key(settings) == self.of;
        if there {
            self.bins.show(buf);
        }
        there
    }

    /// Puts into `buf`, the spectrum of a capture with `settings`, what
    /// is to be shown of it: the spectrum averaged with those before,
    /// which start anew if the settings are others. `new` adds it to
    /// them; `sequence` is the number of the capture and its points.
    fn take(
        &mut self,
        buf: &mut [u8; fft::BYTES],
        settings: &Settings,
        new: bool,
        sequence: (u32, u16),
    ) {
        let key = Self::key(settings);
        if key != self.of {
            self.of = key;
            self.bins.clear();
        }
        if new || self.bins.count() == 0 {
            self.sequence = sequence;
            match settings.fft_average {
                fft::MAX_HOLD => self.bins.hold(buf),
                n => self.bins.add(buf, n),
            }
        } else {
            self.bins.show(buf);
        }
    }
}

impl SpectrumAverage {
    /// Copies the levels of the spectrum that is shown into `WAVEFORM`
    /// for the remote control, with the settings they are of and the
    /// number of the capture that went in last. Refused if `settings`,
    /// those of now, do not show the spectrum, and with `NoData` before
    /// the first of them: one of other settings is not shown any more.
    fn to_waveform(&self, settings: &Settings) -> Result<(), Refused> {
        if !settings.fft() {
            return Err(Refused::Conflict);
        }
        let count = self.bins.count();
        if count == 0 || Self::key(settings) != self.of {
            return Err(Refused::NoData);
        }
        let mut waveform = WAVEFORM.try_lock().map_err(|_| Refused::Conflict)?;
        for (k, bytes) in waveform
            .spectrum_mut()
            .as_chunks_mut::<2>()
            .0
            .iter_mut()
            .enumerate()
        {
            *bytes = self.bins.level(k).to_le_bytes();
        }
        waveform.points = fft::BINS;
        // With the probes as they are now, which the key leaves out.
        waveform.settings.set(Settings {
            channels: settings.channels,
            ..self.of
        });
        waveform.sequence = self.sequence.0;
        waveform.trigger = 0;
        waveform.spectra = match self.of.fft_average {
            fft::MAX_HOLD => fft::MAX_HOLD,
            _ => count,
        };
        Ok(())
    }
}

/// dB/div of the spectrum after `db`, for the key.
fn next_scale(db: u8) -> u8 {
    let at = fft::SCALES.iter().position(|&s| s == db).unwrap_or(0);
    fft::SCALES[(at + 1) % fft::SCALES.len()]
}

/// The number of spectra averaged after `n`, for the key.
fn next_average(n: u8) -> u8 {
    let at = fft::AVERAGES.iter().position(|&a| a == n).unwrap_or(0);
    fft::AVERAGES[(at + 1) % fft::AVERAGES.len()]
}

/// The spectrum of a capture for the screen, in place of the trace of
/// its channel: 1024 samples about the trigger, at the top of the grid
/// and dB/div of `Settings::fft_grid`, and at 1, 2 or 5 Hz/div times a power of ten up to half the sample
/// rate (`fft::division_mhz`), as the trace of a column is drawn: from
/// where the one before ended to the highest bin in it. With the peak
/// in the capture. Nothing if both channels are on, whose samples fill
/// the memory, or if the samples about the trigger are not all there and
/// no spectrum of the same settings was shown before.
///
/// A part of a slow acquisition is shown, and goes into the average, once
/// it has those samples, which are then those of the complete capture:
/// the spectrum is there long before the capture is complete. False, and
/// the screen as it is, for the parts before and after that.
///
/// Without `draw`, in the remote mode, only the average is made, for
/// `WAV:SPEC?`, and the screen is left as it is.
fn to_spectrum(
    samples: &mut Memory,
    capture: &Capture,
    corrections: [Correction; 2],
    average: &mut SpectrumAverage,
    shown: Shown,
    draw: bool,
) -> bool {
    let started = time::now();
    let mut capture = *capture;
    capture.peak = None;
    let settings = capture.settings;
    let ch = match settings.channels.map(|c| c.on) {
        [true, false] => Some(0),
        [false, true] => Some(1),
        _ => None,
    };
    let (valid, trigger) = (
        (usize::from(capture.valid.0), usize::from(capture.valid.1)),
        settings.pre() as i32 + i32::from(capture.crossing),
    );
    // The samples of the FFT, where they are in the complete capture.
    let first = (trigger.max(0) as usize)
        .saturating_sub(fft::POINTS / 2)
        .min(DEPTH - fft::POINTS);
    let there = valid.0 <= first && first + fft::POINTS <= valid.1;
    let new = match shown {
        Shown::Partial(began, _) => {
            if !there || average.counted == Some(began) {
                return false;
            }
            average.counted = Some(began);
            true
        }
        // Not again, if a part of it went in.
        Shown::New(began, _) => average.counted.take() != Some(began),
        Shown::Again(_) => false,
    };
    let (samples, buf) = samples.spectrum_parts();
    let done = ch.and_then(|ch| {
        let layout = settings.layout(ch)?;
        if !there {
            // The part of a scan that is held: the spectrum on the
            // screen is of the acquisition before, and is drawn as the
            // settings are now.
            return average.again(buf, &settings).then_some((ch, &*buf));
        }
        let correction = corrections[ch];
        let begun = time::now();
        fft::spectrum(buf, settings.fft_window, |n| {
            counts(raw(samples, layout, correction, first + n), correction)
        });
        FFT_US.store(begun.elapsed().as_micros() as u32, Ordering::Relaxed);
        let points = capture.valid.1.saturating_sub(capture.valid.0);
        average.take(buf, &settings, new, (shown.sequence(), points));
        Some((ch, &*buf))
    });
    if !draw {
        SPECTRUM_US.store(started.elapsed().as_micros() as u32, Ordering::Relaxed);
        return false;
    }
    // For `ui`: that its spectrum is on the screen, or nothing.
    capture.settings.view = if done.is_some() { View::Fft } else { View::Yt };
    SCREEN.lock(|screen| {
        let screen = &mut *screen.borrow_mut();
        let picture = &mut screen.picture;
        picture.clear(false);
        if let Some((ch, buf)) = done {
            let input = &settings.channels[ch];
            let offset = fft::dbv_offset(input.division_mv());
            let (top, count) = settings.fft_grid();
            // A level on the screen: `count` hundredths of a dB to a
            // count.
            let y = |k: usize| {
                let level = i32::from(fft::level(buf, k.min(fft::BINS - 1)));
                if level == i32::from(fft::SILENT) {
                    -1
                } else {
                    GRID_TOP - (top - level - offset).div_euclid(count)
                }
            };
            let axis = settings.axis();
            // The logarithmic scale ends at bin 512, which is not kept:
            // up to bin 511.
            let last_place = ((fft::BINS - 1) << 16) as u32;
            // At a place in bins, in 1/65536.
            let between = |place: u32| {
                let (k, part) = ((place >> 16) as usize, (place & 0xffff) as i32);
                let (before, after) = (y(k), y(k + 1));
                before + (((after - before) * part) >> 16)
            };
            // The trace, and the level of each column for the cursors
            // where the trace of the channel that is off would be: that
            // of the highest bin from the left edge of the column on, or
            // of the bin nearest to it if the column is narrower than a
            // bin. Without the DC, bin 0, if the column has bin 1 too.
            // One loop, so that each place is had once.
            let [trace, levels] = picture.traces_mut(ch);
            let mut to = axis.place(0);
            for n in 0..COLUMNS {
                let from = to;
                to = axis.place(n as u32 + 1);
                if from >= last_place {
                    levels[n] = fft::SILENT.to_le_bytes().into();
                    continue;
                }
                let to = to.min(last_place);
                let (first, last) = (between(from), between(to));
                let (min, max) = ((from >> 16) as usize + 1..=(to >> 16) as usize)
                    .map(y)
                    .fold((first.min(last), first.max(last)), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    });
                trace[n] = (min.clamp(0, 255) as u8, max.clamp(0, 255) as u8);
                let last_bin = ((to - 1) >> 16) as usize;
                let bins = (((from + 0xffff) >> 16) as usize).max(last_bin.min(1))..=last_bin;
                let nearest = ((from + 0x8000) >> 16) as usize;
                let level = bins
                    .map(|k| fft::level(buf, k.min(fft::BINS - 1)))
                    .max()
                    .unwrap_or_else(|| fft::level(buf, nearest.min(fft::BINS - 1)));
                let level = if level == fft::SILENT {
                    level
                } else {
                    (i32::from(level) + offset).clamp(-32767, 32767) as i16
                };
                levels[n] = level.to_le_bytes().into();
            }
            picture.levels = (2 - ch) as u8;
            let end = (axis.place(COLUMNS as u32) >> 16) as usize + 2;
            capture.peak = fft::peak(buf, end, settings.fft_window).map(|(at, level)| Peak {
                mhz: axis.bin_mhz(at),
                dbv: level + offset,
            });
        }
        let number = screen
            .capture
            .as_ref()
            .map_or(0, |(number, _)| number.wrapping_add(1));
        screen.capture.set((number, capture));
    });
    SPECTRUM_US.store(started.elapsed().as_micros() as u32, Ordering::Relaxed);
    true
}

/// The letter and the digit of the model, `C` and `7` of `2C72`: D with
/// a generator, which the FPGA tells, and 4 or 7 for 40 MHz or 70 MHz,
/// which only the end of the serial number tells, `-40` or `-70`; `x`
/// if there is none.
pub fn model(generator: bool, serial: &str) -> (char, char) {
    let letter = if generator { 'D' } else { 'C' };
    let digit = match serial.rsplit_once('-') {
        Some((_, "40")) => '4',
        Some((_, "70")) => '7',
        _ => 'x',
    };
    (letter, digit)
}

/// Loads the gateware, or the design of the flash again. Comes back when
/// `gateware/third.v` runs, for the scope to go on with it: nothing is set
/// up in it yet. After anything else it does nothing from then on but that
/// again when it is asked, and the captures of `gateware/second.v`: no other
/// capture, no calibration and no other write of a register, which are for
/// Hantek's design as `Fpga::set_up` left it. The next start of the firmware
/// ends it.
#[cfg(feature = "fpga-load")]
async fn gateware(fpga: &mut Fpga, leds: &mut Leds, mut task: crate::gateware::Task) {
    fpga.third = false;
    fpga.test = 0;
    leds.set(false);
    STATUS.lock(|s| {
        s.set(Status {
            running: false,
            state: State::Stopped,
            held: false,
            ..s.get()
        })
    });
    EVENTS.send(Event::State(State::Stopped)).await;
    // The output of the generator off, before its pads float too.
    fpga.write(REG_TRIGGER, &[fpga.settings.trigger_register()]);
    loop {
        // While the FPGA has no design the chip selects of the input
        // stages float, and their edge may take what is in the shift
        // registers: DC and GND, no coil of the relay. The byte of any
        // register goes there, so nothing is written after this.
        for register in [REG_CH1, REG_CH2] {
            fpga.write(register, &[STAGE_DC | STAGE_GAIN_GND]);
            time::after(Duration::from_millis(1)).await;
        }
        let mut report = fpga.link.gateware(task).await;
        time::after(Duration::from_millis(1)).await;
        report.version = fpga.version().unwrap_or([0xff; 8]);
        println!("gateware: {:08x?}", report);
        crate::gateware::REPORT.lock(|r| r.set(Some(report)));
        EVENTS.send(Event::Gateware(report.version)).await;
        ANSWER.signal(Ok(()));
        if report.good() && crate::gateware::is_third(&report.version) {
            fpga.third = true;
            return;
        }

        task = loop {
            match COMMANDS.receive().await {
                Command::Remote(Remote::Gateware(task)) => break task,
                Command::Remote(Remote::GatewareTake { offset, test }) => {
                    ANSWER.signal(fpga.gateware_take(offset, test).await);
                }
                Command::Remote(Remote::GatewareRead(half)) => {
                    ANSWER.signal(fpga.gateware_read(half));
                }
                Command::Remote(_) => ANSWER.signal(Err(Refused::Conflict)),
                _ => {}
            }
        };
    }
}

/// Sets the scope up and runs it: reads every capture, sends some to the
/// screen, starts the next. `Run/Stop` stops and starts it.
#[embassy_executor::task]
pub async fn task(pins: link::Pins, mut leds: Leds) {
    let mut fpga = Fpga::new(Link::new(pins));
    // As they were when the device was turned off.
    if let Some(saved) = crate::storage::settings() {
        fpga.settings = saved.settings;
        STATUS.lock(|s| {
            s.set(Status {
                settings: saved.settings,
                ..s.get()
            })
        });
    }
    let calibrated = match (fpga.load_zero(), fpga.zero.power) {
        (false, _) => SavedZero::Missing,
        (true, Some(true)) => SavedZero::External,
        (true, Some(false)) => SavedZero::Battery,
        (true, None) => SavedZero::Unknown,
    };
    fpga.external = crate::usb::external_power();
    let saved = crate::storage::settings();
    if let Some(saved) = saved {
        fpga.generator = saved.generator;
    }
    let mut samples = Memory::new();
    // 2 KB: in the memory of the task, which is static.
    let mut average = SpectrumAverage::new();

    // First, as in the stock firmware. Into the memory of the samples,
    // which no capture needs yet, and which is cleared again after.
    // Does not fail: the size is checked.
    const _: () = assert!(MEMORY >= ufm::SIZE);
    #[cfg(feature = "fpga-readback")]
    const _: () = assert!(DEPTH >= ufm::CHUNK && DEPTH >= ufm::IDS);
    let record = samples.first_chunk_mut().unwrap();
    let calibration = fpga.read_calibration(record).await;
    samples.fill(0);
    let (serial, found) = match calibration {
        Ok(calibration) => {
            let factors = calibration.current_factors();
            println!(
                "dmm: factors of the current ranges {}/1024, {}/1024, {}/1024",
                factors[0], factors[1], factors[2]
            );
            crate::dmm::set_factors(factors);
            let serial = calibration.serial();
            let found = calibration.found();
            let (param, current) = calibration.flash_parts();
            println!(
                "calibration: factors found: gain {}/{}, generator {}/{}, multimeter {}/{}; from the copy in the flash: CaliParam {}, current ranges {}",
                found.gain.found,
                found.gain.of,
                found.generator.found,
                found.generator.of,
                found.multimeter.found,
                found.multimeter.of,
                param,
                current
            );
            (serial, Some(found))
        }
        Err(e) => {
            println!("calibration: not read from the UFM: {:?}", e);
            (None, None)
        }
    };
    println!(
        "scope: offsets {} {}, gain {}/1024",
        fpga.offset(0),
        fpga.offset(1),
        fpga.gain(&fpga.settings, 0)
    );

    let version = fpga.version();
    match version {
        Some(v) => println!("FPGA version: {:02x?}", v),
        None => println!("FPGA version: no answer"),
    }
    EVENTS
        .send(Event::Fpga {
            version,
            serial,
            found,
            zero: calibrated,
        })
        .await;
    match fpga.status() {
        Some(s) => println!("FPGA status at start: {:02x}", s),
        None => println!("FPGA status at start: no answer"),
    }

    fpga.has_generator = fpga.detect_generator().await;
    println!(
        "generator: {}",
        if fpga.has_generator {
            "there is one"
        } else {
            "none, the output has the test signal"
        }
    );

    if !fpga.present() {
        fpga.generator.limit();
    }

    // A program may ask `*IDN?` as soon as the device is on the bus.
    fpga.tell_generator(false);
    STATUS.lock(|s| s.set(Status { serial, ..s.get() }));
    // USB waits for this, see `usb::identify`.
    crate::usb::identify(serial, fpga.has_generator);
    // After it: the 5 KB take the console 0.4 s, which USB would wait
    // for too (seen on a device).
    if let Some(calibration) = CALIBRATION.try_get() {
        calibration.print();
    }

    fpga.set_up().await;
    fpga.start();
    let mut running = true;
    leds.set(true);
    println!("scope: running");
    // What the scope stands still for.
    let mut standby = Standby {
        meter: false,
        awg: false,
        resume: false,
    };
    let mut state = State::Waiting;
    // The screen of the generator, if it was on when the device was
    // turned off.
    let at_start = GeneratorSet::Mode(saved.is_some_and(|s| s.awg));
    let _ = ask_generator(
        &mut fpga,
        at_start,
        &mut standby,
        &mut running,
        &mut state,
        &mut leds,
    )
    .await;

    let mut status = None;
    let mut last: Option<Capture> = None;
    // The capture that `samples` holds, if it is a good one.
    let mut held: Option<Capture> = None;
    let mut sequence = 0u32;
    // `Remote::Force` set the bit of the trigger for one capture.
    let mut force_once = false;
    // Since when `Remote::Lease` keeps it.
    let mut leased: Option<Instant> = None;
    // How many of the commands that wait in `COMMANDS` came while the
    // zero calibration or the auto set ran: of these the keys of the
    // scope are dropped.
    let mut stale = 0usize;
    // What the screen was told, and when.
    let mut state_sent = (State::Stopped, time::now());
    // When the last capture came, or a command.
    let mut heard = time::now();
    let mut shown = time::now();
    let mut reported = time::now();
    // Where the edge was in the captures since the last report: the
    // earliest, the latest, and how many had none.
    let mut edges = (i8::MAX, i8::MIN, 0u32);
    // `ui::remote` in the pass before.
    let mut was_remote = false;
    loop {
        // A wait, not a tick: a tick that is late already does not let
        // the other tasks run, and with a capture to read in every pass,
        // 10 ms of work at 125 MS/s with both channels on, every tick
        // was late and the screen and the keys stood still (seen on a
        // device).
        //
        // A command ends the wait: the remote control waits for the
        // answer to each, and a frame takes four of them.
        select(time::after(POLL), COMMANDS.ready_to_receive()).await;

        // The offsets of the zero calibration are another on external
        // power, see `Fpga::power_shift`.
        let external = crate::usb::external_power();
        if external != fpga.external {
            fpga.external = external;
            println!(
                "scope: external power {}, offsets {} {}",
                external,
                fpga.offset(0),
                fpga.offset(1)
            );
            if running {
                fpga.write_offsets();
                fpga.start();
            }
        }

        while let Ok(command) = COMMANDS.try_receive() {
            heard = time::now();
            if stale > 0 {
                stale -= 1;
                if command.scope_key() {
                    continue;
                }
            }
            // `gateware/first.v` and `gateware/second.v` were made for a
            // model without a generator.
            #[cfg(feature = "fpga-load")]
            if let Command::Remote(Remote::Gateware(task)) = command
                && (!fpga.present() || crate::gateware::GENERATOR)
            {
                gateware(&mut fpga, &mut leds, task).await;
                // The design begins with nothing set but the inputs at GND.
                // While stopped only the generator is written, which is
                // not a part of an acquisition: the run sets up the rest.
                if running {
                    run(&mut fpga, &mut leds, true).await;
                    state = State::Waiting;
                } else {
                    fpga.set_generator();
                    if standby.awg {
                        generator_leds(&fpga, &mut leds);
                    } else {
                        leds.set(standby.meter);
                    }
                }
                heard = time::now();
                // What `gateware` told the screen.
                state_sent.0 = State::Stopped;
                continue;
            }
            // The keys of the scope are not for the multimeter nor for
            // the generator. The test signal is in the settings list,
            // which they have too.
            let suspended = standby.meter || standby.awg;
            if suspended
                && !matches!(
                    command,
                    Command::Suspend(_)
                        | Command::Hold(_)
                        | Command::Remote(_)
                        | Command::Reset
                        | Command::TestSignal { .. }
                        | Command::Generator(_)
                )
            {
                continue;
            }
            // The arrows of a channel move the spectrum and not the
            // channel, whose offset would take the signal out of the
            // range of the ADC.
            let command = match command {
                Command::Vertical { up, .. } if fpga.settings.fft() => {
                    Command::MoveSpectrum(Some(up))
                }
                Command::VerticalMiddle { .. } if fpga.settings.fft() => {
                    Command::MoveSpectrum(None)
                }
                command => command,
            };
            match command {
                Command::RunStop => {
                    running = !running;
                    state = if running {
                        State::Waiting
                    } else {
                        State::Stopped
                    };
                    run(&mut fpga, &mut leds, running).await;
                }
                // The LEDs are as in the stock firmware: the multimeter
                // measures, so the one of the run is on.
                Command::Suspend(true) if !standby.meter => {
                    standby.meter = true;
                    // The multimeter takes the place of the generator's
                    // screen, for which the scope stands still already.
                    if standby.awg {
                        standby.awg = false;
                        fpga.publish(false).await;
                    } else {
                        standby.resume = running;
                        running = false;
                        state = State::Stopped;
                    }
                    leds.set(true);
                    crate::battery::set_meter(true);
                    println!("scope: stopped for the multimeter");
                }
                Command::Suspend(false) if standby.meter => {
                    standby.meter = false;
                    crate::battery::set_meter(false);
                    if standby.awg {
                        // The screen of the generator was asked for
                        // meanwhile.
                        generator_leds(&fpga, &mut leds);
                    } else {
                        if standby.resume && !running {
                            running = true;
                            state = State::Waiting;
                        }
                        run(&mut fpga, &mut leds, running).await;
                    }
                }
                Command::Suspend(_) => {}
                Command::Hold(hold) => {
                    if standby.meter {
                        leds.set(!hold);
                    }
                }
                Command::Generator(set) => {
                    // What a model without a generator does not have is
                    // not on its keys.
                    let _ = ask_generator(
                        &mut fpga,
                        set,
                        &mut standby,
                        &mut running,
                        &mut state,
                        &mut leds,
                    )
                    .await;
                }
                Command::ZeroCalibration => {
                    zero(&mut fpga, &mut samples, running).await;
                    stale = COMMANDS.len();
                    held = None;
                    heard = time::now();
                    state_sent.0 = State::Calibrating;
                }
                Command::AutoSet => {
                    auto_set(&mut fpga, &mut samples, &mut leds, &mut running).await;
                    stale = COMMANDS.len();
                    state = if running {
                        State::Waiting
                    } else {
                        State::Stopped
                    };
                    held = None;
                    heard = time::now();
                    state_sent.0 = State::Searching;
                }
                Command::Remote(_) | Command::Reset => {
                    // The row of the settings list is `Remote::Reset`
                    // with nobody who waits for an answer, and the
                    // generator with it.
                    let (remote, answer) = match command {
                        Command::Remote(remote) => (remote, true),
                        _ => (Remote::Reset, false),
                    };
                    if !answer {
                        let _ = ask_generator(
                            &mut fpga,
                            GeneratorSet::Reset,
                            &mut standby,
                            &mut running,
                            &mut state,
                            &mut leds,
                        )
                        .await;
                    }
                    let old = fpga.settings;
                    let mut new = old;
                    // Whether it is to run after this, if that is asked.
                    let mut run_to = None;
                    // Whether what is held is drawn though nothing of it
                    // changed.
                    let mut redraw = false;
                    let result = match remote {
                        Remote::Generator(set) => {
                            ask_generator(
                                &mut fpga,
                                set,
                                &mut standby,
                                &mut running,
                                &mut state,
                                &mut leds,
                            )
                            .await
                        }
                        // Not while the multimeter or the generator is
                        // on the screen.
                        Remote::Run(true)
                        | Remote::Single
                        | Remote::ZeroCalibration
                        | Remote::AutoSet
                            if suspended =>
                        {
                            Err(Refused::Conflict)
                        }
                        Remote::Run(on) => {
                            run_to = Some(on);
                            Ok(())
                        }
                        Remote::Single => {
                            new.trigger.sweep = Sweep::Single;
                            run_to = Some(true);
                            Ok(())
                        }
                        Remote::Reset => {
                            new = Settings::START;
                            // `*RST` left the multimeter and the
                            // generator before; the row does not.
                            run_to = (answer || !suspended).then_some(true);
                            Ok(())
                        }
                        Remote::Display { channel, on } => {
                            if !on && !new.channels[1 - channel].on {
                                Err(Refused::Conflict)
                            } else {
                                new.channels[channel].on = on;
                                new.keep_view();
                                Ok(())
                            }
                        }
                        Remote::Coupling { channel, coupling } => {
                            new.channels[channel].coupling = coupling;
                            Ok(())
                        }
                        Remote::Limit { channel, on } => {
                            new.channels[channel].limit = on;
                            Ok(())
                        }
                        Remote::RateLimit(on) => {
                            new.rate_limit = on;
                            Ok(())
                        }
                        Remote::Interleave(on) => {
                            new.interleave = on;
                            Ok(())
                        }
                        Remote::LogFrequency(on) => {
                            new.log_frequency = on;
                            Ok(())
                        }
                        Remote::FftWindow(window) => {
                            new.fft_window = window;
                            Ok(())
                        }
                        Remote::FftAverage(n) => {
                            new.fft_average = n;
                            Ok(())
                        }
                        Remote::FftReference(cdb) => {
                            new.fft_reference =
                                cdb.clamp(fft::REFERENCE_LOWEST, fft::REFERENCE_HIGHEST);
                            Ok(())
                        }
                        Remote::FftScale(db) => {
                            new.fft_scale = db;
                            Ok(())
                        }
                        // One capture without a trigger: the bit is
                        // taken back when it came.
                        Remote::Force => {
                            if !running {
                                Err(Refused::Conflict)
                            } else {
                                force_once |= !new.trigger.force;
                                new.trigger.force = true;
                                Ok(())
                            }
                        }
                        Remote::Scale { channel, scale } => {
                            new.set_scale(channel, scale);
                            Ok(())
                        }
                        Remote::Probe { channel, probe } => {
                            new.channels[channel].probe = probe.min(PROBES.len() as u8 - 1);
                            Ok(())
                        }
                        Remote::Vertical { channel, position } => {
                            new.set_position(channel, position);
                            Ok(())
                        }
                        Remote::Timebase(timebase) => {
                            new.timebase = timebase.min(timebase::SLOWEST);
                            new.keep_view();
                            Ok(())
                        }
                        Remote::Position(position) => {
                            new.position = position.clamp(-POSITION_LIMIT, POSITION_LIMIT);
                            Ok(())
                        }
                        Remote::Roll(on) => {
                            if on && new.timebase < timebase::SCAN_FROM {
                                Err(Refused::Conflict)
                            } else {
                                if on {
                                    new.view = View::Roll;
                                } else if new.roll() {
                                    new.view = View::Yt;
                                }
                                Ok(())
                            }
                        }
                        Remote::Fft(on) => {
                            if on {
                                new.show_spectrum(crate::ui::keys_channel());
                            } else if new.fft() {
                                new.view = View::Yt;
                            }
                            Ok(())
                        }
                        Remote::Xy(on) => {
                            if on {
                                new.view = View::Xy;
                                new.channels[0].on = true;
                                new.channels[1].on = true;
                            } else if new.xy() {
                                new.view = View::Yt;
                            }
                            Ok(())
                        }
                        Remote::Sweep(sweep) => {
                            new.trigger.sweep = sweep;
                            Ok(())
                        }
                        Remote::Source(channel) => {
                            if new.channels[channel].on {
                                new.trigger.source = channel as u8;
                                Ok(())
                            } else {
                                Err(Refused::Conflict)
                            }
                        }
                        Remote::Slope(slope) => {
                            new.trigger.slope = slope;
                            Ok(())
                        }
                        Remote::Level(level) => {
                            new.trigger.level = level.clamp(-LEVEL_LIMIT, LEVEL_LIMIT);
                            Ok(())
                        }
                        Remote::Waveform { channel, raw } => {
                            fpga.waveform(&samples, held.as_ref(), sequence, channel, raw)
                        }
                        Remote::Spectrum => average.to_waveform(&old),
                        #[cfg(feature = "fpga-readback")]
                        Remote::ConfigIds => fpga.config_ids().await,
                        #[cfg(feature = "fpga-readback")]
                        Remote::ConfigRead(chunk) => fpga.config_read(chunk).await,
                        // Done above, unless the device has a generator and
                        // the gateware of this image has none.
                        #[cfg(feature = "fpga-load")]
                        Remote::GatewareTest(bits) => fpga.gateware_test(bits, running),
                        #[cfg(feature = "fpga-load")]
                        Remote::GatewareLink(count) if running => {
                            let result = fpga.gateware_link(count).await;
                            heard = time::now();
                            result
                        }
                        #[cfg(feature = "fpga-load")]
                        Remote::Gateware(_)
                        | Remote::GatewareLink(_)
                        | Remote::GatewareTake { .. }
                        | Remote::GatewareRead(_) => Err(Refused::Conflict),
                        Remote::Lease(on) => {
                            leased = on.then(Instant::now);
                            Ok(())
                        }
                        // Not if the pass before saw the end of the
                        // remote mode and drew it.
                        Remote::Redraw => {
                            redraw = core::mem::take(&mut was_remote);
                            Ok(())
                        }
                        Remote::ZeroClear => {
                            fpga.zero = Zero::NONE;
                            crate::storage::save_zero(&fpga.zero);
                            if running {
                                fpga.write_offsets();
                            }
                            EVENTS.send(Event::Uncalibrated).await;
                            Ok(())
                        }
                        Remote::ZeroCalibration => {
                            let zeroed = zero(&mut fpga, &mut samples, running).await;
                            stale = COMMANDS.len();
                            held = None;
                            heard = time::now();
                            state_sent.0 = State::Calibrating;
                            match zeroed {
                                Zeroed::Done => Ok(()),
                                Zeroed::Failed => Err(Refused::Failed),
                            }
                        }
                        Remote::AutoSet => {
                            let ok =
                                auto_set(&mut fpga, &mut samples, &mut leds, &mut running).await;
                            stale = COMMANDS.len();
                            state = if running {
                                State::Waiting
                            } else {
                                State::Stopped
                            };
                            // Set already, and told to the screen.
                            new = fpga.settings;
                            held = None;
                            heard = time::now();
                            state_sent.0 = State::Searching;
                            if ok { Ok(()) } else { Err(Refused::NoSignal) }
                        }
                    };
                    if result.is_ok() {
                        match run_to {
                            Some(false) if running => {
                                running = false;
                                state = State::Stopped;
                                run(&mut fpga, &mut leds, false).await;
                            }
                            // The run sets everything up.
                            Some(true) if !running => {
                                fpga.settings = new;
                                running = true;
                                state = State::Waiting;
                                run(&mut fpga, &mut leds, true).await;
                            }
                            _ => fpga.apply(new, running).await,
                        }
                        if new != old {
                            println!(
                                "scope: set by remote: CH1 {} {} {}, CH2 {} {} {}, {}/div, trigger on CH{}, {}, {}, level {}, position {}, {}",
                                if new.channels[0].on { "on" } else { "off" },
                                new.channels[0].scale_name(),
                                new.channels[0].coupling.name(),
                                if new.channels[1].on { "on" } else { "off" },
                                new.channels[1].scale_name(),
                                new.channels[1].coupling.name(),
                                timebase::name(new.timebase),
                                new.trigger_channel() + 1,
                                new.trigger.slope.name(),
                                new.trigger.sweep.name(),
                                new.trigger.level,
                                new.position,
                                new.view.name()
                            );
                            EVENTS.send(Event::Settings(new)).await;
                        }
                        // The capture that is here is shown anew, as
                        // after the keys that move the trigger.
                        let shown_as = |s: &Settings| {
                            (
                                s.log_frequency,
                                s.fft_window,
                                s.fft_average,
                                s.fft_reference,
                                s.fft_scale,
                                s.channels.map(|c| c.probe),
                            )
                        };
                        if shown_as(&new) != shown_as(&old)
                            && let Some(capture) = held.as_mut()
                        {
                            capture.show_as(&new);
                        }
                        if (redraw
                            || new.position != old.position
                            || new.view != old.view
                            || shown_as(&new) != shown_as(&old))
                            && let Some(capture) = held
                        {
                            to_trace(
                                &mut samples,
                                &capture,
                                [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                                new.position,
                                new.view,
                                &mut average,
                                Shown::Again(sequence),
                            );
                            EVENTS.send(Event::Capture).await;
                        }
                    }
                    STATUS.lock(|s| {
                        s.set(Status {
                            settings: fpga.settings,
                            running,
                            state,
                            serial,
                            interleave: fpga.zero.interleave,
                            offsets: fpga.found_offsets(),
                            gnd: [0, 1].map(|ch| fpga.gnd_level(&fpga.settings, ch)),
                            external: fpga.external,
                            power: fpga.zero.power,
                            shift: fpga.zero.shift,
                            clocks: fpga.clock_shifts(),
                            sequence,
                            points: points_of(held.as_ref()),
                            held: held.is_some(),
                            spectrum: average.sequence,
                        })
                    });
                    if answer {
                        ANSWER.signal(result);
                    } else {
                        EVENTS.send(Event::Reset).await;
                    }
                }
                Command::Scale { channel, coarser } => {
                    let old = fpga.settings.channels[channel].scale;
                    let new = if coarser {
                        (old + 1).min(SCALES as u8 - 1)
                    } else {
                        old.saturating_sub(1)
                    };
                    if new == old {
                        continue;
                    }
                    fpga.settings.set_scale(channel, new);
                    // While stopped nothing is written: the run sets
                    // everything up anew.
                    if running {
                        fpga.set_input(channel).await;
                        fpga.start();
                    }
                    println!(
                        "scope: CH{} {}/div, offset {}, gain {}/1024",
                        channel + 1,
                        fpga.settings.channels[channel].scale_name(),
                        fpga.offset(channel),
                        fpga.gain(&fpga.settings, channel)
                    );
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                Command::Coupling { channel } => {
                    let input = &mut fpga.settings.channels[channel];
                    input.coupling = input.coupling.next();
                    let (stage, _) = input.stage();
                    println!(
                        "scope: CH{} {}, input stage {:02x}",
                        channel + 1,
                        input.coupling.name(),
                        stage
                    );
                    if running {
                        fpga.set_input(channel).await;
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                Command::RateLimit { slower, round } => {
                    let last = RateLimit::ALL.len() as u8 - 1;
                    let now = fpga.settings.rate_limit.index();
                    let next = match (slower, round) {
                        (true, true) if now == last => 0,
                        (true, _) => (now + 1).min(last),
                        (false, true) if now == 0 => last,
                        (false, _) => now.saturating_sub(1),
                    };
                    fpga.settings.rate_limit =
                        RateLimit::from_index(next).unwrap_or(RateLimit::Grade100);
                    println!(
                        "scope: max sample rate {}, now {}, clock divider {}, sample divider {}, mode register {:02x}",
                        fpga.settings.rate_limit.name(),
                        timebase::rate(fpga.settings.sample_period()),
                        fpga.settings.clock().0,
                        fpga.settings.clock().1,
                        fpga.settings.mode_register()
                    );
                    if running {
                        fpga.set_timebase().await;
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                Command::Interleave => {
                    fpga.settings.interleave = !fpga.settings.interleave;
                    println!(
                        "scope: interleaved sampling {}, now {}, mode register {:02x}",
                        fpga.settings.interleave,
                        timebase::rate(fpga.settings.sample_period()),
                        fpga.settings.mode_register()
                    );
                    if running {
                        fpga.set_timebase().await;
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                Command::Limit { channel } => {
                    let input = &mut fpga.settings.channels[channel];
                    input.limit = !input.limit;
                    let (stage, _) = input.stage();
                    println!(
                        "scope: CH{} bandwidth limit {}, input stage {:02x}",
                        channel + 1,
                        input.limit,
                        stage
                    );
                    if running {
                        fpga.set_input(channel).await;
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                // Nothing is written: the scope goes on as it is.
                Command::Probe { channel } => {
                    let input = &mut fpga.settings.channels[channel];
                    input.probe = (input.probe + 1) % PROBES.len() as u8;
                    println!("scope: CH{} probe {}X", channel + 1, input.probe());
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                    if let Some(capture) = held.as_mut() {
                        capture.show_as(&fpga.settings);
                    }
                    // The levels of the spectrum are others; the traces
                    // are not, and `ui` measures with the probe as it is
                    // now.
                    if fpga.settings.fft()
                        && let Some(capture) = held
                    {
                        to_trace(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            fpga.settings.position,
                            fpga.settings.view,
                            &mut average,
                            Shown::Again(sequence),
                        );
                        EVENTS.send(Event::Capture).await;
                    }
                }
                Command::Vertical { channel, .. } | Command::VerticalMiddle { channel } => {
                    let old = fpga.settings.channels[channel].position;
                    let new = match command {
                        Command::Vertical { up: true, .. } => old + VERTICAL_STEP,
                        Command::Vertical { up: false, .. } => old - VERTICAL_STEP,
                        _ => 0,
                    }
                    .clamp(-VERTICAL_LIMIT, VERTICAL_LIMIT);
                    if new == old {
                        continue;
                    }
                    fpga.settings.set_position(channel, new);
                    if running {
                        fpga.set_position();
                        fpga.start();
                    }
                    println!(
                        "scope: CH{} {} counts above the middle, offset {}",
                        channel + 1,
                        new,
                        fpga.offset(channel)
                    );
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                Command::Enable { channel } => {
                    let on = !fpga.settings.channels[channel].on;
                    if !on && !fpga.settings.channels[1 - channel].on {
                        println!("scope: CH{} stays on, the other is off", channel + 1);
                        continue;
                    }
                    fpga.settings.channels[channel].on = on;
                    fpga.settings.keep_view();
                    println!(
                        "scope: CH{} {}, mode register {:02x}, trigger on CH{}, offsets {} {}",
                        channel + 1,
                        if on { "on" } else { "off" },
                        fpga.settings.mode_register(),
                        fpga.settings.trigger_channel() + 1,
                        fpga.offset(0),
                        fpga.offset(1)
                    );
                    // All of it: the offsets and gains of both channels
                    // are others with two channels on.
                    if running {
                        fpga.set_up().await;
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                Command::Timebase { slower } => {
                    let old = fpga.settings.timebase;
                    let new = if slower {
                        (old + 1).min(timebase::SLOWEST)
                    } else {
                        old.saturating_sub(1)
                    };
                    if new == old {
                        continue;
                    }
                    fpga.settings.timebase = new;
                    fpga.settings.keep_view();
                    println!(
                        "scope: {}/div, {}, clock divider {}, sample divider {}, mode register {:02x}, pre {}",
                        timebase::name(new),
                        timebase::rate(fpga.settings.sample_period()),
                        fpga.settings.clock().0,
                        fpga.settings.clock().1,
                        fpga.settings.mode_register(),
                        fpga.settings.pre_post().0
                    );
                    if running {
                        fpga.set_timebase().await;
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
                // The output has the generator's signal, if there is one.
                Command::TestSignal { .. } if fpga.present() => {}
                // The generator is not part of an acquisition: it is set
                // while stopped too, and nothing is started anew.
                Command::TestSignal { higher, round } => {
                    let now = fpga.generator.frequency;
                    let found = if higher {
                        TEST_FREQUENCIES.into_iter().find(|&hz| hz > now)
                    } else {
                        TEST_FREQUENCIES.into_iter().rev().find(|&hz| hz < now)
                    };
                    let next = match (found, round, higher) {
                        (Some(hz), _, _) => hz,
                        (None, true, true) => TEST_FREQUENCIES[0],
                        (None, true, false) => TEST_FREQUENCIES[TEST_FREQUENCIES.len() - 1],
                        (None, false, _) => continue,
                    };
                    let set = GeneratorSet::Value(Parameter::Frequency, next as i32);
                    let _ = ask_generator(
                        &mut fpga,
                        set,
                        &mut standby,
                        &mut running,
                        &mut state,
                        &mut leds,
                    )
                    .await;
                }
                Command::Position { .. } | Command::PositionMiddle => {
                    let old = fpga.settings.position;
                    let new = match command {
                        Command::Position { right: true } => old + POSITION_STEP,
                        Command::Position { right: false } => old - POSITION_STEP,
                        _ => 0,
                    }
                    .clamp(-POSITION_LIMIT, POSITION_LIMIT);
                    if new == old {
                        continue;
                    }
                    let pre = fpga.settings.pre();
                    fpga.settings.position = new;
                    println!(
                        "scope: trigger {} columns right of the middle, pre {}",
                        new,
                        fpga.settings.pre()
                    );
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                    // At the slow time bases the samples before the
                    // trigger go by the position: a new acquisition.
                    if running && !fpga.settings.roll() && fpga.settings.pre() != pre {
                        fpga.write_pre_post();
                        fpga.start();
                    }
                    // Otherwise nothing for the FPGA. The capture that
                    // is here is shown anew, which works while stopped
                    // too.
                    if let Some(capture) = held {
                        to_trace(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            new,
                            fpga.settings.view,
                            &mut average,
                            Shown::Again(sequence),
                        );
                        EVENTS.send(Event::Capture).await;
                    }
                }
                Command::Mode
                | Command::FrequencyScale
                | Command::FftWindow
                | Command::FftAverage
                | Command::FftScale
                | Command::FftSource
                | Command::MoveSpectrum(_) => {
                    let old = fpga.settings;
                    let mut new = old;
                    match command {
                        Command::FrequencyScale => new.log_frequency = !old.log_frequency,
                        Command::FftWindow => new.fft_window = old.fft_window.next(),
                        Command::FftAverage => new.fft_average = next_average(old.fft_average),
                        Command::FftScale => new.fft_scale = next_scale(old.fft_scale),
                        Command::FftSource if old.fft() => {
                            let ch = old.spectrum_channel();
                            new.channels[ch].on = false;
                            new.channels[1 - ch].on = true;
                        }
                        Command::FftSource => continue,
                        Command::MoveSpectrum(up) => new.move_spectrum(up),
                        _ => new.view = old.view.next(old.timebase >= timebase::SCAN_FROM),
                    }
                    if new == old {
                        continue;
                    }
                    if new.xy() {
                        new.channels[0].on = true;
                        new.channels[1].on = true;
                    }
                    if new.fft() && old.view != View::Fft {
                        new.show_spectrum(crate::ui::keys_channel());
                    }
                    if new.fft() {
                        println!(
                            "scope: FFT of CH{}, {}, {}, average of {}{}, top {} cdBV, {} dB/div",
                            new.spectrum_channel() + 1,
                            if new.log_frequency { "log" } else { "linear" },
                            new.fft_window.name(),
                            new.fft_average,
                            if new.fft_average == fft::MAX_HOLD {
                                " (max hold)"
                            } else {
                                ""
                            },
                            new.fft_reference,
                            new.fft_scale
                        );
                    } else {
                        println!("scope: {}", new.view.name());
                    }
                    // The other channel on, or the roll, where the
                    // trigger may have been moved, which writes nothing.
                    fpga.apply(new, running).await;
                    EVENTS.send(Event::Settings(new)).await;
                    // Nothing for the FPGA otherwise: the capture that
                    // is here is shown anew, also while stopped.
                    if let Some(capture) = held.as_mut() {
                        capture.show_as(&new);
                    }
                    if let Some(capture) = held {
                        to_trace(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            new.position,
                            new.view,
                            &mut average,
                            Shown::Again(sequence),
                        );
                        EVENTS.send(Event::Capture).await;
                    }
                }
                Command::Trigger(change) => {
                    let channel = fpga.settings.trigger_channel();
                    let correction = fpga.correction(&fpga.settings, channel);
                    let other_on = fpga.settings.channels[1 - channel].on;
                    let trigger = &mut fpga.settings.trigger;
                    match change {
                        TriggerChange::Source if other_on => trigger.source = 1 - channel as u8,
                        TriggerChange::Source => {
                            println!(
                                "scope: trigger stays on CH{}, the other is off",
                                channel + 1
                            );
                            continue;
                        }
                        TriggerChange::Slope => trigger.slope = trigger.slope.next(),
                        TriggerChange::Sweep => trigger.sweep = trigger.sweep.next(),
                        TriggerChange::Level { up } => {
                            let step = if up { LEVEL_STEP } else { -LEVEL_STEP };
                            trigger.level = (trigger.level + step).clamp(-LEVEL_LIMIT, LEVEL_LIMIT);
                        }
                        TriggerChange::Middle => {
                            let Some(stats) = last.and_then(|l| l.channels[channel]) else {
                                continue;
                            };
                            let middle = ((u16::from(stats.min) + u16::from(stats.max)) / 2) as u8;
                            let level =
                                i32::from(corrected(i32::from(middle), correction)) - MIDDLE;
                            trigger.level =
                                level.clamp(i32::from(-LEVEL_LIMIT), i32::from(LEVEL_LIMIT)) as i8;
                        }
                        TriggerChange::Force => trigger.force = !trigger.force,
                    }
                    let trigger = fpga.settings.trigger;
                    println!(
                        "scope: trigger on CH{}, {}, {}, level {} = {} uV = {} counts, register 02 {:02x}",
                        fpga.settings.trigger_channel() + 1,
                        trigger.slope.name(),
                        trigger.sweep.name(),
                        trigger.level,
                        fpga.settings.trigger_level_uv(),
                        fpga.trigger_level(&fpga.settings),
                        fpga.control()
                    );
                    if running {
                        fpga.set_trigger();
                        fpga.start();
                    }
                    EVENTS.send(Event::Settings(fpga.settings)).await;
                }
            }
        }

        // The scope runs without the spectrum: the max hold is not to
        // have the peaks of before when the spectrum is there again.
        // Not while stopped: the average stays for a look at the trace.
        if running && !fpga.settings.fft() {
            average.bins.clear();
        }

        let slow = fpga.started.timebase >= timebase::SCAN_FROM;
        // The traces are not drawn, see `ui::remote`: every capture is
        // read as soon as it is complete, for `WAV:FRAM?`, and none
        // goes to the screen.
        let remote = crate::ui::remote();
        // When it ends the screen has the traces of before it began,
        // drawn with the settings of then. The capture that is held is
        // drawn in their place: while stopped no other comes. After
        // `SYST:REM OFF` `Remote::Redraw` did it, if it came first; this
        // is for the ends of the mode that nobody waits for.
        if was_remote
            && !remote
            && let Some(capture) = held
        {
            to_trace(
                &mut samples,
                &capture,
                [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                fpga.settings.position,
                fpga.settings.view,
                &mut average,
                Shown::Again(sequence),
            );
            EVENTS.send(Event::Capture).await;
        }
        was_remote = remote;
        // A capture cannot be complete before its samples were taken.
        // Seen on a device: 25 ms after a start of a normal sweep at
        // 100 ms/div the status still said so, the capture of before was
        // read again, and the next start was heard.
        //
        // Nor before a start that may not have been heard is written
        // again: until then the status may be that of the capture
        // before. Seen on a device: a single sweep at 200 us/div, where
        // a capture takes 6 ms, started while the scope was stopped,
        // gave the samples of the capture before with the new time
        // base.
        let early = fpga.unsure || fpga.began.elapsed() < fpga.started.capture_time() * 9 / 10;
        if running && fpga.unsure && fpga.began.elapsed() >= START_HEARD {
            fpga.start();
        }
        if leased.is_some_and(|since| since.elapsed() < LEASE) {
            // What is held is being sent: a capture that is complete
            // waits in the FPGA.
        } else if running && fpga.started.roll() {
            if shown.elapsed() >= SCAN_PERIOD {
                shown = time::now();
                status = fpga.status();
                let read = fpga.rolling(&mut samples);
                if let Some(read) = read {
                    // `samples` are not those of the capture held before.
                    held = read;
                }
                if let Some(capture) = read.flatten() {
                    // Another capture when the roll began anew, and
                    // when the one before had all its points: it grows
                    // no more, the trace only moves. So it does in the
                    // part that fills the capture with more samples
                    // than it had room for: its first point is not that
                    // of the parts before, which a program that puts
                    // the parts of a number together relies on.
                    let full = |c: Capture| usize::from(c.valid.1 - c.valid.0) == DEPTH;
                    if !fpga.numbered || last.is_some_and(full) || fpga.roll_moved {
                        sequence = sequence.wrapping_add(1);
                        fpga.numbered = true;
                    }
                    fpga.roll_moved = false;
                    last = Some(capture);
                    heard = time::now();
                    state = State::Roll;
                    if !remote {
                        to_trace(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            fpga.settings.position,
                            fpga.settings.view,
                            &mut average,
                            Shown::Partial(fpga.began, sequence),
                        );
                        let _ = EVENTS.try_send(Event::Capture);
                    } else if fpga.settings.view == View::Fft {
                        // Not drawn, but `WAV:SPEC?` has it.
                        to_spectrum(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            &mut average,
                            Shown::Partial(fpga.began, sequence),
                            false,
                        );
                    }
                }
            }
        } else if running {
            status = fpga.status();
            let complete = status.is_some_and(|s| s & STATUS_COMPLETE != 0);
            let triggered = status.is_some_and(|s| s & STATUS_TRIGGERED != 0);
            if complete && early {
                if fpga.began.elapsed() >= START_HEARD {
                    println!(
                        "scope: status {:02x?} {} ms after the start, started again",
                        status,
                        fpga.began.elapsed().as_millis()
                    );
                    fpga.start();
                }
            } else if let Some(post) = complete.then(|| fpga.wrong_post()).flatten() {
                println!(
                    "scope: {} samples after the trigger, not {}: written again",
                    post,
                    DEPTH - fpga.started.pre()
                );
                fpga.counters.dropped += 1;
                fpga.write_pre_post();
                fpga.start();
            } else if complete
                && fpga.started.trigger.sweep != Sweep::Single
                && !remote
                && shown.elapsed() < SCREEN_PERIOD
            {
                // Too soon for the screen: see `SCREEN_PERIOD`.
                let left = SCREEN_PERIOD.checked_sub(shown.elapsed());
                if left.is_some_and(|left| left > fpga.started.capture_time() + POLL * 2) {
                    fpga.counters.skipped += 1;
                    fpga.start();
                }
                heard = time::now();
                state = if triggered {
                    State::Triggered
                } else {
                    State::Auto
                };
            } else if complete {
                // Before the next start.
                let began = fpga.began;
                let capture = fpga
                    .capture(&mut samples)
                    .map(|c| Capture { triggered, ..c });
                held = capture;
                // The parts of a scan had its number already.
                if capture.is_some() && !fpga.numbered {
                    sequence = sequence.wrapping_add(1);
                    fpga.numbered = true;
                }
                // The one capture `Remote::Force` asked for. The start
                // that follows, or the next run, has the trigger again.
                if force_once && capture.is_some_and(|c| c.settings.trigger.force) {
                    force_once = false;
                    fpga.settings.trigger.force = false;
                    fpga.set_trigger();
                    let _ = EVENTS.try_send(Event::Settings(fpga.settings));
                }
                // A single sweep ends with its capture, if that is good.
                let done = capture.is_some_and(|c| c.settings.trigger.sweep == Sweep::Single);
                if done {
                    running = false;
                    leds.set(false);
                    println!("scope: stopped after a single sweep");
                } else {
                    // Not the whole restart of the stock firmware: no
                    // relay pulses, as when it runs on its own screen.
                    fpga.start();
                }
                if let Some(capture) = capture {
                    last = Some(capture);
                    heard = time::now();
                    state = if done {
                        State::Stopped
                    } else if triggered {
                        State::Triggered
                    } else {
                        State::Auto
                    };
                    match capture.edge {
                        Some(e) => edges = (edges.0.min(e), edges.1.max(e), edges.2),
                        None => edges.2 += 1,
                    }
                    if !remote && (done || shown.elapsed() >= SCREEN_PERIOD) {
                        shown = time::now();
                        to_trace(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            fpga.settings.position,
                            fpga.settings.view,
                            &mut average,
                            Shown::New(began, sequence),
                        );
                        if done {
                            EVENTS.send(Event::Capture).await;
                        } else {
                            // The screen can do without one if it is busy.
                            let _ = EVENTS.try_send(Event::Capture);
                        }
                    } else if remote
                        && fpga.settings.view == View::Fft
                        && (done || shown.elapsed() >= SCREEN_PERIOD)
                    {
                        // Not drawn, but `WAV:SPEC?` has it: as often
                        // as the screen would, not with every capture
                        // that is read.
                        shown = time::now();
                        to_spectrum(
                            &mut samples,
                            &capture,
                            [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                            &mut average,
                            Shown::New(began, sequence),
                            false,
                        );
                    }
                }
            } else {
                // The scan: what there is of a slow acquisition, once it
                // was triggered.
                let state_now = status.map_or(0, |s| s >> 2 & 7);
                if slow && state_now >= STATE_TRIGGERED && shown.elapsed() >= SCAN_PERIOD {
                    shown = time::now();
                    let read = fpga
                        .partial(&mut samples)
                        .map(|read| read.map(|c| Capture { triggered, ..c }));
                    if let Some(read) = read {
                        // As in the roll above.
                        held = read;
                    }
                    if let Some(capture) = read.flatten() {
                        // The first part of this acquisition: the
                        // others, and the whole capture, keep its number.
                        if !fpga.numbered {
                            sequence = sequence.wrapping_add(1);
                            fpga.numbered = true;
                        }
                        last = Some(capture);
                        heard = time::now();
                        state = if triggered {
                            State::Triggered
                        } else {
                            State::Auto
                        };
                        if !remote
                            && to_trace(
                                &mut samples,
                                &capture,
                                [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                                fpga.settings.position,
                                fpga.settings.view,
                                &mut average,
                                Shown::Partial(fpga.began, sequence),
                            )
                        {
                            let _ = EVENTS.try_send(Event::Capture);
                        } else if remote && fpga.settings.view == View::Fft {
                            // As in the roll above.
                            to_spectrum(
                                &mut samples,
                                &capture,
                                [0, 1].map(|ch| fpga.correction(&capture.settings, ch)),
                                &mut average,
                                Shown::Partial(fpga.began, sequence),
                                false,
                            );
                        }
                    }
                }
                if heard.elapsed() >= fpga.started.capture_time() + PATIENCE {
                    state = State::Waiting;
                }
            }
        }
        STATUS.lock(|s| {
            s.set(Status {
                settings: fpga.settings,
                running,
                state,
                serial,
                interleave: fpga.zero.interleave,
                offsets: fpga.found_offsets(),
                gnd: [0, 1].map(|ch| fpga.gnd_level(&fpga.settings, ch)),
                external: fpga.external,
                power: fpga.zero.power,
                shift: fpga.zero.shift,
                clocks: fpga.clock_shifts(),
                sequence,
                points: points_of(held.as_ref()),
                held: held.is_some(),
                spectrum: average.sequence,
            })
        });

        // Not more often than captures: with a signal that triggers now
        // and then the state changes with every one.
        if state != state_sent.0
            && (state == State::Stopped || state_sent.1.elapsed() >= SCREEN_PERIOD)
            && EVENTS.try_send(Event::State(state)).is_ok()
        {
            state_sent = (state, time::now());
        }

        if reported.elapsed() >= Duration::from_secs(1) {
            reported = time::now();
            let c = fpga.counters;
            // Only while it runs: stopped, it is the same line again.
            if running {
                match (status, last) {
                    (Some(s), Some(l)) => {
                        print!(
                            "scope: status {:02x}, {} captures, {} dropped, {} skipped, {} starts unheard,",
                            s, c.captures, c.dropped, c.skipped, c.unheard
                        );
                        for (ch, stats) in l.channels.iter().enumerate() {
                            if let Some(stats) = stats {
                                print!(
                                    " CH{} {}..{} mean {},",
                                    ch + 1,
                                    stats.min,
                                    stats.max,
                                    stats.mean
                                );
                            }
                        }
                        if let Some(p) = l.period {
                            print!(
                                " period {}.{} samples, {} ns,",
                                p / 10,
                                p % 10,
                                u64::from(p) * l.settings.sample_period() / 10_000
                            );
                        }
                        if let Some(first) = l.first_edge {
                            print!(" first edge {},", first);
                        }
                        if l.settings.fft() {
                            print!(
                                " spectrum {} us, FFT {} us,",
                                SPECTRUM_US.load(Ordering::Relaxed),
                                FFT_US.load(Ordering::Relaxed)
                            );
                        }
                        if let Some(halves) = l.halves {
                            print!(" even less odd");
                            for (level, difference) in halves.iter().flatten() {
                                print!(" {}/10 at {},", difference, level);
                            }
                            print!(
                                " calibration {:?},",
                                fpga.interleave(&l.settings, l.settings.trigger_channel())
                            );
                        }
                        println!(
                            " edge {}..{} ({} without); {} transfers, {} unanswered, {} failed",
                            edges.0, edges.1, edges.2, c.transfers, c.unanswered, c.failed
                        );
                    }
                    _ => println!(
                        "scope: status {:02x?}, no capture; {} transfers, {} unanswered, {} failed",
                        status, c.transfers, c.unanswered, c.failed
                    ),
                }
            }
            edges = (i8::MAX, i8::MIN, 0);
            let _ = EVENTS.try_send(Event::FpgaStatus {
                status,
                counters: c,
            });
        }
    }
}
