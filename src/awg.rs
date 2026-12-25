//! The signal generator of the D models: what can be set of it, within
//! which limits, and what the FPGA is given for it. All of it is the
//! stock firmware's, see "The generator" in `docs/fpga.md`; nothing here
//! touches the hardware, `fpga` writes what this file makes.
//!
//! Voltages are in mV, parts of a period in percent, and nothing is a
//! float: the stock firmware keeps floats and changes them by 0.1 V and
//! 0.01, which are these steps.

/// Samples of one period.
pub const SAMPLES: usize = 512;
/// The greatest sample; the least is the same below zero.
const PEAK: i32 = 32767;
/// The output at the greatest code, in mV: both the amplitude and the
/// offset are counted in this.
const FULL_SCALE: i64 = 2500;
/// The amplitude, which is the peak, and the offset together are no
/// more than this, in mV.
pub const LEVEL_LIMIT: i32 = 2500;
/// What a key changes the amplitude and the offset by, in mV.
const LEVEL_STEP: i32 = 100;
/// The steps of the frequency that can be chosen, in Hz.
pub const FREQUENCY_STEPS: [u32; 7] = [1, 10, 100, 1_000, 10_000, 100_000, 1_000_000];

/// The first quarter of the period of the sine and the sample after it,
/// as the stock firmware computes them: `sin(i / 512 * 2 pi) * 32767`
/// without what is after the decimal point.
const SINE: [i16; SAMPLES / 4 + 1] = [
    0, 402, 804, 1206, 1607, 2009, 2410, 2811, 3211, 3611, //
    4011, 4409, 4807, 5205, 5601, 5997, 6392, 6786, 7179, 7571, //
    7961, 8351, 8739, 9126, 9511, 9895, 10278, 10659, 11038, 11416, //
    11792, 12166, 12539, 12909, 13278, 13645, 14009, 14372, 14732, 15090, //
    15446, 15799, 16150, 16499, 16845, 17189, 17530, 17868, 18204, 18537, //
    18867, 19194, 19519, 19840, 20159, 20474, 20787, 21096, 21402, 21705, //
    22004, 22301, 22594, 22883, 23169, 23452, 23731, 24006, 24278, 24546, //
    24811, 25072, 25329, 25582, 25831, 26077, 26318, 26556, 26789, 27019, //
    27244, 27466, 27683, 27896, 28105, 28309, 28510, 28706, 28897, 29085, //
    29268, 29446, 29621, 29790, 29955, 30116, 30272, 30424, 30571, 30713, //
    30851, 30984, 31113, 31236, 31356, 31470, 31580, 31684, 31785, 31880, //
    31970, 32056, 32137, 32213, 32284, 32350, 32412, 32468, 32520, 32567, //
    32609, 32646, 32678, 32705, 32727, 32744, 32757, 32764, 32767,
];

/// The wave types: the first four in the order and with the numbers of
/// the stock firmware, then the table loaded over the remote control
/// (`SOUR:ARB:DATA`), then the four arbitrary waves, made as the shapes
/// that the slots of the stock firmware held from the factory
/// (`slot_sample`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    Square,
    Ramp,
    Sine,
    Trapezoid,
    Arbitrary,
    Stock1,
    Stock2,
    Stock3,
    Stock4,
}

impl Wave {
    pub const ALL: [Self; 9] = [
        Self::Square,
        Self::Ramp,
        Self::Sine,
        Self::Trapezoid,
        Self::Arbitrary,
        Self::Stock1,
        Self::Stock2,
        Self::Stock3,
        Self::Stock4,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Self::Square => "Square",
            Self::Ramp => "Ramp",
            Self::Sine => "Sine",
            Self::Trapezoid => "Trapezoid",
            Self::Arbitrary => "Arbitrary",
            Self::Stock1 => "Arb 1",
            Self::Stock2 => "Arb 2",
            Self::Stock3 => "Arb 3",
            Self::Stock4 => "Arb 4",
        }
    }

    /// Its place in `ALL`.
    pub fn index(self) -> u8 {
        self as u8
    }

    /// The slot, 0 to 3, of one of the four arbitrary waves.
    pub fn stock_slot(self) -> Option<usize> {
        match self {
            Self::Stock1 => Some(0),
            Self::Stock2 => Some(1),
            Self::Stock3 => Some(2),
            Self::Stock4 => Some(3),
            _ => None,
        }
    }

    /// The next one after it, or before it, round again at the ends,
    /// that is `there`: an arbitrary wave is there only with a table.
    /// Itself if no other one is.
    pub fn step(self, forward: bool, there: impl Fn(Self) -> bool) -> Self {
        let count = Self::ALL.len();
        let step = if forward { 1 } else { count - 1 };
        let mut at = usize::from(self.index());
        for _ in 1..count {
            at = (at + step) % count;
            if there(Self::ALL[at]) {
                return Self::ALL[at];
            }
        }
        self
    }

    /// The highest frequency that can be set, in Hz. The lowest is 1 Hz
    /// for all.
    pub fn max_frequency(self) -> u32 {
        match self {
            Self::Square => 10_000_000,
            Self::Ramp => 1_000_000,
            Self::Sine => 25_000_000,
            Self::Trapezoid => 5_000_000,
            // As the stock firmware has it for its arbitrary waves.
            _ => 25_000_000,
        }
    }

    /// What can be set of it besides the wave type itself, in the order
    /// of the screen.
    pub fn parameters(self) -> &'static [Parameter] {
        use Parameter::*;
        match self {
            Self::Square => &[Frequency, Amplitude, Offset, Duty],
            Self::Ramp => &[Frequency, Amplitude, Offset, Symmetry],
            Self::Sine => &[Frequency, Amplitude, Offset],
            Self::Trapezoid => &[Frequency, Amplitude, Offset, Rise, High, Fall],
            _ => &[Frequency, Amplitude, Offset],
        }
    }
}

/// What can be set of the test signal of a model without a generator.
pub const TEST_PARAMETERS: [Parameter; 2] = [Parameter::Frequency, Parameter::Duty];

/// A number that can be set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Parameter {
    /// In Hz.
    Frequency,
    /// The peak, in mV.
    Amplitude,
    /// In mV.
    Offset,
    /// The part of the period the square wave is high for, in percent.
    Duty,
    /// The part of the period the ramp rises for, in percent.
    Symmetry,
    /// The parts of the period the trapezoid rises, is high and falls
    /// for, in percent.
    Rise,
    High,
    Fall,
}

impl Parameter {
    pub fn name(self) -> &'static str {
        match self {
            Self::Frequency => "Frequency",
            Self::Amplitude => "Amplitude",
            Self::Offset => "Offset",
            Self::Duty => "Duty cycle",
            Self::Symmetry => "Symmetry",
            Self::Rise => "Rise",
            Self::High => "High",
            Self::Fall => "Fall",
        }
    }
}

/// A value that cannot be set.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OutOfRange;

/// What is set of the generator.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Generator {
    pub output: bool,
    pub wave: Wave,
    /// In Hz.
    pub frequency: u32,
    /// The peak, in mV: the output goes this far either way of the
    /// offset.
    pub amplitude: u16,
    /// In mV.
    pub offset: i16,
    /// Of the square wave, in percent.
    pub duty: u8,
    /// Of the ramp, in percent.
    pub symmetry: u8,
    /// Of the trapezoid: rise, high and fall, in percent. The rest of
    /// the period it is low.
    pub trapezoid: [u8; 3],
}

impl Generator {
    /// As the stock firmware has it at first (`0x08019aec`): a square
    /// wave of 1 kHz, 2 V, without an offset, the output off.
    pub const START: Self = Self {
        output: false,
        wave: Wave::Square,
        frequency: 1000,
        amplitude: 2000,
        offset: 0,
        duty: 50,
        symmetry: 50,
        trapezoid: [20, 40, 20],
    };

    /// What the stock firmware makes of the generator on a model without
    /// one, with the frequency `hz`: a square wave from 0 V to 2 V, for
    /// the compensation of a probe.
    pub const fn test_signal(hz: u32) -> Self {
        Self {
            output: true,
            frequency: hz,
            amplitude: 1000,
            offset: 1000,
            ..Self::START
        }
    }

    /// Makes it what a model without a generator can put out: the
    /// frequency and the duty cycle as they are, the rest that of
    /// `test_signal`. Such a model takes the frequency and the table,
    /// and puts out 0 V where the table is below zero and 2 V where it
    /// is above, seen on a device.
    pub fn limit(&mut self) {
        *self = Self {
            frequency: self.frequency.min(Wave::Square.max_frequency()),
            duty: self.duty,
            ..Self::test_signal(1000)
        };
    }

    /// Whether every value is one that can be set.
    pub fn valid(&self) -> bool {
        (1..=self.wave.max_frequency()).contains(&self.frequency)
            && i32::from(self.amplitude) + i32::from(self.offset).abs() <= LEVEL_LIMIT
            && self.duty <= 100
            && self.symmetry <= 100
            && self.trapezoid.iter().map(|&p| u32::from(p)).sum::<u32>() <= 100
    }

    /// The value of a parameter, in its unit.
    pub fn get(&self, parameter: Parameter) -> i32 {
        match parameter {
            Parameter::Frequency => self.frequency as i32,
            Parameter::Amplitude => i32::from(self.amplitude),
            Parameter::Offset => i32::from(self.offset),
            Parameter::Duty => i32::from(self.duty),
            Parameter::Symmetry => i32::from(self.symmetry),
            Parameter::Rise => i32::from(self.trapezoid[0]),
            Parameter::High => i32::from(self.trapezoid[1]),
            Parameter::Fall => i32::from(self.trapezoid[2]),
        }
    }

    /// Sets a parameter to a value, if that can be set with the others
    /// as they are.
    pub fn set(&mut self, parameter: Parameter, value: i32) -> Result<(), OutOfRange> {
        let mut new = *self;
        let percent = u8::try_from(value).map_err(|_| OutOfRange);
        match parameter {
            Parameter::Frequency => new.frequency = u32::try_from(value).map_err(|_| OutOfRange)?,
            Parameter::Amplitude => new.amplitude = u16::try_from(value).map_err(|_| OutOfRange)?,
            Parameter::Offset => new.offset = i16::try_from(value).map_err(|_| OutOfRange)?,
            Parameter::Duty => new.duty = percent?,
            Parameter::Symmetry => new.symmetry = percent?,
            Parameter::Rise => new.trapezoid[0] = percent?,
            Parameter::High => new.trapezoid[1] = percent?,
            Parameter::Fall => new.trapezoid[2] = percent?,
        }
        if !new.valid() {
            return Err(OutOfRange);
        }
        *self = new;
        Ok(())
    }

    /// Another wave type, and the frequency no higher than it can be for
    /// that one, as the stock firmware does.
    pub fn set_wave(&mut self, wave: Wave) {
        self.wave = wave;
        self.frequency = self.frequency.min(wave.max_frequency());
    }

    /// A parameter a step up or down, as a key changes it, and no
    /// farther than it can be set. The step of the frequency is given;
    /// the others have the steps of the stock firmware: 0.1 V and 1 %.
    pub fn step(&mut self, parameter: Parameter, up: bool, frequency_step: u32) {
        let sign = if up { 1 } else { -1 };
        let old = self.get(parameter);
        let (step, least, most) = match parameter {
            Parameter::Frequency => (
                frequency_step.min(i32::MAX as u32) as i32,
                1,
                self.wave.max_frequency() as i32,
            ),
            Parameter::Amplitude => (LEVEL_STEP, 0, LEVEL_LIMIT - i32::from(self.offset).abs()),
            Parameter::Offset => {
                let most = LEVEL_LIMIT - i32::from(self.amplitude);
                (LEVEL_STEP, -most, most)
            }
            Parameter::Duty | Parameter::Symmetry => (1, 0, 100),
            // The three parts together are a period at the most.
            Parameter::Rise | Parameter::High | Parameter::Fall => {
                let others = self.trapezoid.iter().map(|&p| i32::from(p)).sum::<i32>() - old;
                (1, 0, 100 - others)
            }
        };
        let new = old.saturating_add(sign * step).clamp(least, most);
        // Within the limits, so it can be set.
        let _ = self.set(parameter, new);
    }

    /// The sample `i` of the period as the output has it: from `-32767`
    /// to `32767`. The shapes are those of the stock firmware
    /// (`0x08019ca6`), which counts in samples what the settings have
    /// as a part of the period. An arbitrary wave is 0 here: its table is
    /// elsewhere (`crate::arbitrary::sample`, `slot_sample` and
    /// `table_sample`).
    pub fn sample(&self, i: usize) -> i16 {
        let i = i as i32;
        let part = |percent: u8| i32::from(percent) * SAMPLES as i32 / 100;
        // From the least at the first of `count` samples to the greatest
        // at the last, and the other way.
        let rising = |at: i32, count: i32| match count - 1 {
            0 => -PEAK,
            last => (2 * at - last) * PEAK / last,
        };
        let falling = |at: i32, steps: i32| match steps {
            0 => PEAK,
            steps => (steps - 2 * at) * PEAK / steps,
        };
        let value = match self.wave {
            Wave::Square => {
                if i * 100 <= i32::from(self.duty) * SAMPLES as i32 {
                    PEAK
                } else {
                    -PEAK
                }
            }
            Wave::Ramp => {
                let rise = part(self.symmetry);
                if i < rise {
                    rising(i, rise)
                } else {
                    falling(i - rise, part(100 - self.symmetry))
                }
            }
            Wave::Sine => i32::from(sine(i as usize)),
            Wave::Trapezoid => {
                let [rise, high, fall] = self.trapezoid.map(part);
                if i < rise {
                    rising(i, rise)
                } else if i < rise + high {
                    PEAK
                } else if i < rise + high + fall {
                    falling(i - rise - high, fall - 1)
                } else {
                    -PEAK
                }
            }
            _ => 0,
        };
        value as i16
    }
}

/// The two bytes of a sample as the wave table of the FPGA has them:
/// negated, since the output stage inverts, the high byte first.
pub fn table_bytes(sample: i16) -> [u8; 2] {
    (-sample).to_be_bytes()
}

/// The two bytes of a sample as the wave table of `gateware/third.v` has
/// them, the high byte first: bits 15 to 4 are the code of the DAC, which
/// Hantek's design makes of the table and of its registers of the amplitude
/// and the offset (`amplitude_code`, `offset_code`), and bit 0 is the level of
/// the test signal, high above zero as with Hantek's design.
#[cfg(any(test, feature = "fpga-load"))]
pub fn code_bytes(sample: i16, amplitude: u16, offset: u16) -> [u8; 2] {
    let swing = (-i32::from(sample) * i32::from(amplitude)) >> 15;
    let code = (i32::from(offset) + swing).clamp(0, i32::from(u16::MAX)) as u16;
    (code & 0xfff0 | u16::from(sample > 0)).to_be_bytes()
}

/// The sample `i` of `SAMPLES` of the sine, from `SINE`.
fn sine(i: usize) -> i16 {
    let quarter = SAMPLES / 4;
    let i = i % SAMPLES;
    let at = i % (2 * quarter);
    let at = if at <= quarter { at } else { 2 * quarter - at };
    if i < 2 * quarter { SINE[at] } else { -SINE[at] }
}

/// `exp(-3 * 2^k / 512)` for each bit `k` of a sample's number, in
/// units of `2^-31`: their product over the bits of `i` is
/// `exp(-3 * i / 512)`.
const DECAY: [u32; 9] = [
    2134937528, 2122464706, 2097737243, 2049143212, 1955306112, 1780326475, 1475942488, 1014399448,
    479168370,
];

/// The levels of the pulses of `Arb 4`, 0.32, 0.60, 0.847 and 1 of the
/// span from the least, and the same again down.
const PULSES: [i16; 8] = [-11796, 6553, 22740, 32767, 32767, 22740, 6553, -11796];

/// The sample `i` of `SAMPLES` of the arbitrary wave of `slot`, 0 to 3,
/// from `-32767` to `32767`: the shapes that the four slots of the stock
/// firmware held from the factory ("Arbitrary waveforms" in
/// `docs/fpga.md`), which it had no shapes of its own for.
/// 1. Eight steps up, of 64 samples each.
/// 2. The same down.
/// 3. Ten periods of a sine that starts at -45° and decays to
///    `exp(-3)` of its height over the period.
/// 4. Eight pulses of 16 samples, one every 32 from sample 128, up to
///    the greatest and down again; the least between them.
pub fn slot_sample(slot: usize, i: usize) -> i16 {
    let i = i % SAMPLES;
    let steps = -PEAK + (2 * PEAK / 7) * (i / 64) as i32;
    match slot {
        0 => steps as i16,
        1 => -steps as i16,
        2 => {
            let decay = DECAY
                .iter()
                .enumerate()
                .filter(|&(k, _)| i >> k & 1 != 0)
                .fold(1u64 << 31, |r, (_, &d)| {
                    (r * u64::from(d) + (1 << 30)) >> 31
                });
            let phase = (10 * i + SAMPLES - SAMPLES / 8) % SAMPLES;
            (decay as i64 * i64::from(sine(phase)) / (1 << 31)) as i16
        }
        3 => match i.checked_sub(128) {
            Some(at) if at / 32 < PULSES.len() && at % 32 < 16 => PULSES[at / 32],
            _ => -PEAK as i16,
        },
        _ => panic!("no arbitrary wave {slot}"),
    }
}

/// The codes of a table loaded with `SOUR:ARB:DATA`, as OpenOSC has
/// them: 0 is the least of the output and `CODE_MAX` the greatest.
pub const CODE_MAX: u16 = 4095;
/// How many codes a table has: at least 2, at the most as many as
/// OpenOSC takes on the ZT703S.
pub const POINTS: core::ops::RangeInclusive<usize> = 2..=1024;

/// The sample of a code: `-32767` for 0, `32767` for `CODE_MAX`.
pub fn code_sample(code: u16) -> i16 {
    let code = i32::from(code.min(CODE_MAX));
    let max = i32::from(CODE_MAX);
    ((2 * code - max) * PEAK / max) as i16
}

/// The code whose sample (`code_sample`) is the nearest to `sample`:
/// the other way, rounded. With it a shape made here is read as a table
/// (`SOUR:ARB:DATA? <slot>`).
pub fn sample_code(sample: i16) -> u16 {
    let max = i32::from(CODE_MAX);
    // (sample + PEAK) * max / (2 * PEAK), to the nearest: nothing is cut
    // off before the division, or a code would not be that of its own
    // sample.
    let code = ((i32::from(sample) + PEAK) * max + PEAK).div_euclid(2 * PEAK);
    code.clamp(0, max) as u16
}

/// The sample `i` of `SAMPLES` of one period made of `codes`, a table of
/// any length from `POINTS` that is one period: the code of the point
/// that `i` is in, each held until the next, as OpenOSC plays a table. A
/// table of 512 codes is the samples as they are, one of 1024 every
/// other code. 0 without codes.
pub fn table_sample(codes: &[u16], i: usize) -> i16 {
    match codes.len() {
        0 => 0,
        points => code_sample(codes[table_point(points, i)]),
    }
}

/// Which of `points` codes of a table the sample `i` plays.
pub fn table_point(points: usize, i: usize) -> usize {
    i % SAMPLES * points / SAMPLES
}

/// The factors of the generator from the calibration: its gain in
/// 1/65536 and what is added to the offset, in mV.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Correction {
    pub gain: u32,
    pub offset: i32,
}

impl Correction {
    /// As the stock firmware has them without a calibration.
    pub const NONE: Self = Self {
        gain: 1 << 16,
        offset: 0,
    };
}

/// The phase increment of a frequency: `hz * 2^32 / 250 MHz`.
pub const fn frequency_word(hz: u32) -> u32 {
    (hz as u64 * (1 << 32) / 250_000_000) as u32
}

/// The amplitude register for a peak in mV: `volts * gain / 2.5 * 32767`.
pub fn amplitude_code(mv: u16, correction: Correction) -> u16 {
    let code =
        u64::from(mv) * u64::from(correction.gain) * PEAK as u64 / (FULL_SCALE as u64 * (1 << 16));
    code.min(u64::from(u16::MAX)) as u16
}

/// The offset register for an offset in mV:
/// `32767 - (volts + offset of the calibration) * gain / 2.5 * 32767`.
/// A positive offset takes the code down.
pub fn offset_code(mv: i16, correction: Correction) -> u16 {
    let one = FULL_SCALE * (1 << 16);
    let level = (i64::from(mv) + i64::from(correction.offset)) * i64::from(correction.gain);
    let code = (i64::from(PEAK) * one - level * i64::from(PEAK)).div_euclid(one);
    code.clamp(0, i64::from(u16::MAX)) as u16
}

/// Run on the computer, not on the device:
/// `rustc --edition 2024 --test src/awg.rs -o /tmp/awg && /tmp/awg`.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signal_codes() {
        // What the stock firmware computes for 1.0 V and 1.0 V.
        assert_eq!(amplitude_code(1000, Correction::NONE), 13106);
        assert_eq!(offset_code(1000, Correction::NONE), 19660);
        assert_eq!(offset_code(0, Correction::NONE), 32767);
        assert_eq!(frequency_word(1000), 17179);
        assert_eq!(frequency_word(25_000_000), 429_496_729);
    }

    /// The table of `gateware/third.v`, by "The generator" in `docs/fpga.md`.
    #[test]
    fn codes() {
        let word = |sample, mv, offset| {
            let none = Correction::NONE;
            u16::from_be_bytes(code_bytes(
                sample,
                amplitude_code(mv, none),
                offset_code(offset, none),
            ))
        };
        // The output stage inverts: +2.5 V is the least code, -2.5 V the
        // greatest, and the middle is 0 V. Bit 0 is not of the DAC.
        assert_eq!(word(32767, 2500, 0), 0x0001);
        assert_eq!(word(-32767, 2500, 0), 0xfff0);
        assert_eq!(word(0, 2500, 0), 0x7ff0);
        assert_eq!(word(1, 0, 0), 0x7ff1);
        assert_eq!(word(-32767, 0, 0), 0x7ff0);
        // The test signal: 2 V and 0 V.
        assert_eq!(word(32767, 1000, 1000), 0x1991);
        assert_eq!(word(-32767, 1000, 1000), 0x7ff0);
        // Hantek's registers and table give the same volts within a step of
        // the DAC, 1.2 mV, and what the registers are cut off by.
        for (mv, offset) in [(1000, 0), (300, -2200), (2000, 500), (0, 2500)] {
            for i in 0..SAMPLES {
                let sample = super::sine(i);
                let code = f64::from(word(sample, mv, offset) & 0xfff0);
                let volts = (32767.0 - code) * 2.5 / 32.767;
                let want = f64::from(sample) * f64::from(mv) / 32767.0 + f64::from(offset);
                assert!(
                    (volts - want).abs() < 1.5,
                    "{mv} {offset} {i}: {volts} {want}"
                );
            }
        }
        // A calibration that takes it past the end stops there.
        let more = Correction {
            gain: 3 << 15,
            offset: 0,
        };
        let far = |sample| code_bytes(sample, amplitude_code(2500, more), offset_code(0, more));
        assert_eq!(far(32767), [0x00, 0x01]);
        assert_eq!(far(-32767), [0xff, 0xf0]);
    }

    #[test]
    fn square() {
        let g = Generator::test_signal(1000);
        assert!(g.valid());
        // High while `i <= duty * 512`, written negated.
        assert_eq!(table_bytes(g.sample(0)), (-32767i16).to_be_bytes());
        assert_eq!(table_bytes(g.sample(256)), (-32767i16).to_be_bytes());
        assert_eq!(table_bytes(g.sample(257)), 32767i16.to_be_bytes());
    }

    #[test]
    fn arbitrary() {
        assert_eq!(code_sample(0), -32767);
        assert_eq!(code_sample(CODE_MAX), 32767);
        assert_eq!(code_sample(2048), 8);
        assert_eq!(code_sample(u16::MAX), 32767);
        // Two codes: the first half of the period low, the rest high.
        let codes = [0, CODE_MAX];
        assert_eq!(table_sample(&codes, 0), -32767);
        assert_eq!(table_sample(&codes, 255), -32767);
        assert_eq!(table_sample(&codes, 256), 32767);
        assert_eq!(table_sample(&codes, 511), 32767);
        assert_eq!(table_sample(&[], 7), 0);
        // 512 codes are the samples; 1024 every other one; 3 a third
        // each, 171, 170 and 171 samples.
        let ramp: [u16; 1024] = core::array::from_fn(|n| (n * 4) as u16);
        for i in 0..SAMPLES {
            assert_eq!(table_sample(&ramp[..512], i), code_sample(ramp[i]));
            assert_eq!(table_sample(&ramp, i), code_sample(ramp[2 * i]));
        }
        let three = [0, 2048, CODE_MAX];
        assert_eq!(table_sample(&three, 170), -32767);
        assert_eq!(table_sample(&three, 171), 8);
        assert_eq!(table_sample(&three, 341), 8);
        assert_eq!(table_sample(&three, 342), 32767);
    }

    /// A few samples of each slot of the flash of a 2D72 as it came from
    /// the factory, `2D72_dump.bin` of `../hanteker`, 512 samples of 16
    /// bits, as `table_bytes` has them.
    #[test]
    fn slots() {
        let samples: [&[(usize, i16)]; 4] = [
            &[
                (0, -32767),
                (63, -32767),
                (64, -23405),
                (200, -4681),
                (383, 14043),
                (511, 32767),
            ],
            &[
                (0, 32767),
                (63, 32767),
                (64, 23405),
                (200, 4681),
                (383, -14043),
                (511, -32767),
            ],
            &[
                (0, -23169),
                (7, 2313),
                (13, 21990),
                (100, -16084),
                (250, -7563),
                (511, -1293),
            ],
            &[
                (0, -32767),
                (127, -32767),
                (128, -11796),
                (143, -11796),
                (144, -32767),
                (160, 6553),
                (239, 32767),
                (240, -32767),
                (256, 32767),
                (383, -32767),
            ],
        ];
        for (slot, samples) in samples.iter().enumerate() {
            for &(i, sample) in *samples {
                let made = slot_sample(slot, i);
                // The third within 2 counts, the others exactly.
                let within = if slot == 2 { 2 } else { 0 };
                assert!(
                    (i32::from(made) - i32::from(sample)).abs() <= within,
                    "slot {slot}, sample {i}: {made}, not {sample}"
                );
            }
        }
        for slot in 0..4 {
            assert_eq!(slot_sample(slot, SAMPLES), slot_sample(slot, 0));
        }
        // The levels of the pulses, of the span from the least.
        for (level, thousandths) in PULSES
            .iter()
            .zip([320, 600, 847, 1000, 1000, 847, 600, 320])
        {
            let of = (i32::from(*level) + PEAK) * 1000 / (2 * PEAK);
            assert!((of - thousandths).abs() <= 1, "{level}");
        }
    }

    #[test]
    fn slot_codes() {
        // Half a step of the codes, in samples, rounded up, and one for
        // what `code_sample` cuts off: well within one step.
        let step = PEAK / i32::from(CODE_MAX) + 2;
        for slot in 0..4 {
            for i in 0..SAMPLES {
                let sample = slot_sample(slot, i);
                let code = sample_code(sample);
                assert!(code <= CODE_MAX);
                let back = code_sample(code);
                assert!(
                    (i32::from(back) - i32::from(sample)).abs() <= step,
                    "slot {slot}, sample {i}: {sample}, code {code}, {back}"
                );
            }
        }
        assert_eq!(sample_code(-32767), 0);
        assert_eq!(sample_code(i16::MIN), 0);
        assert_eq!(sample_code(0), 2048);
        assert_eq!(sample_code(32767), CODE_MAX);
        // Each code is the one of its own sample.
        for code in 0..=CODE_MAX {
            assert_eq!(sample_code(code_sample(code)), code);
        }
    }

    #[test]
    fn wave_steps() {
        let all = |_| true;
        assert_eq!(Wave::Trapezoid.step(true, all), Wave::Arbitrary);
        assert_eq!(Wave::Stock4.step(true, all), Wave::Square);
        assert_eq!(Wave::Square.step(false, all), Wave::Stock4);
        // Without tables the arbitrary waves are passed over.
        let built_in = |w: Wave| w.index() < 4;
        assert_eq!(Wave::Trapezoid.step(true, built_in), Wave::Square);
        assert_eq!(Wave::Square.step(false, built_in), Wave::Trapezoid);
        let stock3 = |w: Wave| w == Wave::Stock3;
        assert_eq!(Wave::Sine.step(true, stock3), Wave::Stock3);
        assert_eq!(Wave::Stock3.step(true, stock3), Wave::Stock3);
        for (n, w) in Wave::ALL.iter().enumerate() {
            assert_eq!(usize::from(w.index()), n);
        }
    }

    #[test]
    fn sine() {
        let g = Generator {
            wave: Wave::Sine,
            ..Generator::START
        };
        assert_eq!(g.sample(0), 0);
        assert_eq!(g.sample(128), 32767);
        assert_eq!(g.sample(256), 0);
        assert_eq!(g.sample(384), -32767);
        assert_eq!(g.sample(1), 402);
        assert_eq!(g.sample(511), -402);
    }

    #[test]
    fn ramp_and_trapezoid() {
        let mut g = Generator {
            wave: Wave::Ramp,
            ..Generator::START
        };
        assert_eq!(g.sample(0), -32767);
        assert_eq!(g.sample(255), 32767);
        assert_eq!(g.sample(256), 32767);
        assert_eq!(g.sample(384), 0);
        for symmetry in 0..=100 {
            g.symmetry = symmetry;
            for i in 0..SAMPLES {
                let _ = g.sample(i);
            }
        }
        g.wave = Wave::Trapezoid;
        // 102, 204 and 102 samples.
        assert_eq!(g.sample(0), -32767);
        assert_eq!(g.sample(101), 32767);
        assert_eq!(g.sample(305), 32767);
        assert_eq!(g.sample(306), 32767);
        assert_eq!(g.sample(407), -32767);
        assert_eq!(g.sample(408), -32767);
        for rise in 0..=100 {
            for fall in 0..=100 - rise {
                g.trapezoid = [rise, 0, fall];
                for i in 0..SAMPLES {
                    let _ = g.sample(i);
                }
            }
        }
    }

    #[test]
    fn limits() {
        let mut g = Generator::START;
        for _ in 0..10 {
            g.step(Parameter::Amplitude, true, 1);
        }
        assert_eq!(g.amplitude, 2500);
        g.step(Parameter::Offset, true, 1);
        assert_eq!(g.offset, 0);
        g.step(Parameter::Amplitude, false, 1);
        g.step(Parameter::Offset, false, 1);
        g.step(Parameter::Offset, false, 1);
        assert_eq!((g.amplitude, g.offset), (2400, -100));
        assert_eq!(g.set(Parameter::Amplitude, 2401), Err(OutOfRange));
        g.frequency = 9_999_999;
        g.step(Parameter::Frequency, true, 1_000_000);
        assert_eq!(g.frequency, 10_000_000);
        g.set_wave(Wave::Ramp);
        assert_eq!(g.frequency, 1_000_000);
        g.step(Parameter::Frequency, false, 1_000_000);
        assert_eq!(g.frequency, 1);
        g.set_wave(Wave::Trapezoid);
        for _ in 0..100 {
            g.step(Parameter::High, true, 1);
        }
        assert_eq!(g.trapezoid, [20, 60, 20]);
        assert!(g.valid());
    }
}
