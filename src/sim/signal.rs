//! What is at the inputs of the virtual device, and what its inputs make
//! of it: the volts of a moment become a sample of the ADC.

use std::f64::consts::TAU;
use std::fmt;
use std::str::FromStr;

use crate::awg;
use crate::calibration::Calibration;
use crate::ufm;

/// Up to where the inputs let a signal through, and with the bandwidth
/// limit. One pole each, which is a guess.
const BANDWIDTH_HZ: f64 = 70e6;
const LIMITED_HZ: f64 = 22e6;
/// The frequencies a signal can have: of a lower one nothing would ever
/// be seen to change.
pub const MIN_HZ: f64 = 0.001;
pub const MAX_HZ: f64 = 1e9;
/// Counts of a division before the gain of the calibration.
const COUNTS_PER_DIVISION: f64 = 25.0;
/// V/div by scale.
const SCALES: [f64; 10] = [0.01, 0.02, 0.05, 0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0];
/// Looks for the trigger in a period of a signal.
const LOOKS_PER_PERIOD: f64 = 512.0;
/// The noise of the ADC, in counts either way.
const NOISE: f64 = 0.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wave {
    Sine,
    Square,
    Triangle,
}

/// A signal at an input, in Hz and V.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Signal {
    /// The output of the device: the generator or the test signal.
    Output,
    /// A level.
    Level(f64),
    Periodic {
        wave: Wave,
        hz: f64,
        /// Peak to peak.
        vpp: f64,
        offset: f64,
    },
    /// White noise, peak to peak.
    Noise(f64),
    /// The bits of `PDM`, from 0 V to this level.
    Pdm(f64),
}

/// The bits of a sound as PDM, 0.48 s over and over: recorded with a
/// Hantek 6022 for the virtual device of rusty6022, of which this is
/// `rusty6022_gui/assets/pdm/bits.bin`. The first bit is the highest of
/// the first byte.
static PDM: &[u8] = include_bytes!("pdm.bin");
/// Bits a second, as they were measured in the recording.
const PDM_RATE: f64 = 30e6 / 7.500435;
/// The supply of the microphone.
const PDM_VOLTS: f64 = 3.3;

fn pdm_bit(at: usize) -> bool {
    PDM[at / 8 % PDM.len()] >> (7 - at % 8) & 1 == 1
}

impl FromStr for Signal {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        let mut parts = text.split(',');
        let name = parts.next().unwrap_or("");
        let numbers: Vec<f64> = parts
            .map(|part| part.trim().parse::<f64>().ok().filter(|n| n.is_finite()))
            .collect::<Option<_>>()
            .ok_or_else(|| format!("{text}: not a number"))?;
        let wave = match name {
            "sine" => Wave::Sine,
            "square" => Wave::Square,
            "triangle" => Wave::Triangle,
            _ => {
                return match (name, numbers[..].as_ref()) {
                    ("out", []) => Ok(Self::Output),
                    ("off", []) => Ok(Self::Level(0.0)),
                    ("dc", &[volts]) => Ok(Self::Level(volts)),
                    ("noise", &[vpp]) => Ok(Self::Noise(vpp)),
                    ("pdm", []) => Ok(Self::Pdm(PDM_VOLTS)),
                    ("pdm", &[volts]) => Ok(Self::Pdm(volts)),
                    _ => Err(format!("{text}: not a signal")),
                };
            }
        };
        let (hz, vpp, offset) = match numbers[..] {
            [hz, vpp] => (hz, vpp, 0.0),
            [hz, vpp, offset] => (hz, vpp, offset),
            _ => return Err(format!("{text}: {name},HZ,VPP[,OFFSET]")),
        };
        if !(MIN_HZ..=MAX_HZ).contains(&hz) {
            return Err(format!(
                "{text}: the frequency has to be {MIN_HZ} to {MAX_HZ} Hz"
            ));
        }
        Ok(Self::Periodic {
            wave,
            hz,
            vpp,
            offset,
        })
    }
}

impl fmt::Display for Signal {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            Self::Output => f.write_str("out"),
            Self::Level(volts) if *volts == 0.0 => f.write_str("off"),
            Self::Level(volts) => write!(f, "dc,{volts}"),
            Self::Noise(vpp) => write!(f, "noise,{vpp}"),
            Self::Pdm(volts) => write!(f, "pdm,{volts}"),
            Self::Periodic {
                wave,
                hz,
                vpp,
                offset,
            } => {
                let name = match wave {
                    Wave::Sine => "sine",
                    Wave::Square => "square",
                    Wave::Triangle => "triangle",
                };
                write!(f, "{name},{hz},{vpp},{offset}")
            }
        }
    }
}

/// A number from 0 to 1 that looks random, the same for the same `n`.
fn hash(n: u64) -> f64 {
    let mut x = n.wrapping_add(0x9e37_79b9_7f4a_7c15);
    x = (x ^ x >> 30).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    x = (x ^ x >> 27).wrapping_mul(0x94d0_49bb_1331_11eb);
    (x ^ x >> 31) as f64 / u64::MAX as f64
}

/// The output of the device, from the registers of the generator.
#[derive(Clone)]
pub struct Generator {
    /// Register `18`, the phase increment at 250 MHz.
    pub word: u32,
    /// Register `1c`.
    pub amplitude: u16,
    /// Register `1e`.
    pub offset: u16,
    pub on: bool,
    /// One period as it was written, -1 to 1: the output stage inverts.
    pub table: [f64; awg::SAMPLES],
}

impl Generator {
    pub fn new() -> Self {
        Self {
            word: 0,
            amplitude: 0,
            offset: 0x7fff,
            on: false,
            table: [0.0; awg::SAMPLES],
        }
    }

    fn hz(&self) -> f64 {
        f64::from(self.word) * 250e6 / 2f64.powi(32)
    }

    /// The volts of a sample of the table.
    fn volts(&self, sample: f64) -> f64 {
        if !self.on {
            return 0.0;
        }
        let full = |code: f64| code / 32767.0 * 2.5;
        -sample * full(f64::from(self.amplitude)) + full(32767.0 - f64::from(self.offset))
    }
}

/// One period of a signal as the input lets it through, in steps that
/// are let through by one pole each.
struct Steps {
    hz: f64,
    /// The level of each step, all of the same length, and where the
    /// output of the pole is when it begins.
    steps: Vec<(f64, f64)>,
    /// 1 / time constant of the pole.
    rate: f64,
}

impl Steps {
    fn new(hz: f64, levels: impl Iterator<Item = f64>, bandwidth: f64) -> Self {
        let mut steps: Vec<(f64, f64)> = levels.map(|level| (level, 0.0)).collect();
        let rate = TAU * bandwidth;
        let decay = (-rate / (hz * steps.len() as f64)).exp();
        // Once round from 0: what is left of a start anywhere else is
        // known then, and with it the start that comes back to itself.
        let mut at = 0.0;
        for &(level, _) in &steps {
            at = level + (at - level) * decay;
        }
        at /= 1.0 - decay.powi(steps.len() as i32);
        for (level, start) in &mut steps {
            *start = at;
            at = *level + (at - *level) * decay;
        }
        Self { hz, steps, rate }
    }

    fn at(&self, time: f64) -> f64 {
        let place = (time * self.hz).rem_euclid(1.0) * self.steps.len() as f64;
        let n = (place as usize).min(self.steps.len() - 1);
        let (level, start) = self.steps[n];
        let since = (place - n as f64) / (self.hz * self.steps.len() as f64);
        level + (start - level) * (-self.rate * since).exp()
    }
}

/// A signal after the bandwidth of the input.
enum Filtered {
    Level(f64),
    Noise(f64),
    /// The level of a 1, and 1 / time constant of the pole. A bit is far
    /// longer than that, so each begins where the one before it settled.
    Pdm {
        volts: f64,
        rate: f64,
    },
    Sine {
        hz: f64,
        amplitude: f64,
        phase: f64,
        offset: f64,
    },
    Steps(Steps),
}

/// An input: the signal, and the registers that set its stage, worked
/// out for the samples.
pub struct Input {
    signal: Filtered,
    /// The mean of the signal, which AC takes off.
    mean: f64,
    ac: bool,
    /// Counts of a volt.
    gain: f64,
    /// Where 0 V is, in counts.
    zero: f64,
    /// The samples stand at this level whatever the signal is.
    fixed: Option<f64>,
    /// What the samples at the even addresses have over those at the odd
    /// ones, half of it either way, with the interleaved sampling.
    halves: f64,
}

/// The registers of an input.
#[derive(Clone, Copy, Debug)]
pub struct Stage {
    /// Register `00` or `01`.
    pub byte: u8,
    /// The relay was last put to the scales from 500 mV/div.
    pub high: bool,
    /// Register `0a` or `0c`.
    pub offset: u16,
    /// Both channels are on.
    pub both: bool,
    /// One channel is sampled by both halves of the ADC.
    pub interleaved: bool,
    /// What is written with `c8 07`, the divider of the 500 MHz clock,
    /// less 1.
    pub clock: u8,
}

impl Stage {
    /// The scale that the gain code and the relay make, by the table of
    /// "Registers 00 and 01" in `docs/fpga.md`.
    fn scale(&self) -> Option<usize> {
        let low = match self.byte & 0xe0 {
            0x80 => 0,
            0xc0 => 1,
            0x20 if !self.high => 2,
            0x40 if self.high => 2,
            0x00 => 3,
            0x60 => 4,
            _ => return None,
        };
        Some(low + if self.high { 5 } else { 0 })
    }
}

impl Input {
    pub fn new(ch: usize, signal: Signal, generator: &Generator, stage: Stage) -> Self {
        let bandwidth = if stage.byte & 0x04 != 0 {
            LIMITED_HZ
        } else {
            BANDWIDTH_HZ
        };
        let (filtered, mean) = match signal {
            Signal::Level(volts) => (Filtered::Level(volts), volts),
            Signal::Noise(vpp) => (Filtered::Noise(vpp), 0.0),
            Signal::Pdm(volts) => {
                let ones: u32 = PDM.iter().map(|byte| byte.count_ones()).sum();
                let rate = TAU * bandwidth;
                let mean = volts * f64::from(ones) / (8 * PDM.len()) as f64;
                (Filtered::Pdm { volts, rate }, mean)
            }
            Signal::Output if generator.word == 0 || !generator.on => {
                let volts = generator.volts(generator.table[0]);
                (Filtered::Level(volts), volts)
            }
            Signal::Output => {
                let levels = generator.table.iter().map(|&s| generator.volts(s));
                let mean = levels.clone().sum::<f64>() / awg::SAMPLES as f64;
                let steps = Steps::new(generator.hz(), levels, bandwidth);
                (Filtered::Steps(steps), mean)
            }
            Signal::Periodic {
                wave: Wave::Sine,
                hz,
                vpp,
                offset,
            } => {
                let ratio = hz / bandwidth;
                let filtered = Filtered::Sine {
                    hz,
                    amplitude: vpp / 2.0 / (1.0 + ratio * ratio).sqrt(),
                    phase: -ratio.atan(),
                    offset,
                };
                (filtered, offset)
            }
            Signal::Periodic {
                wave,
                hz,
                vpp,
                offset,
            } => {
                let levels: Vec<f64> = match wave {
                    Wave::Square => vec![0.5, -0.5],
                    // Finer than the ADC sees.
                    _ => (0..4096)
                        .map(|i| (f64::from(i) + 0.5) / 4096.0)
                        .map(|x| 0.5 - (2.0 * x - 1.0).abs())
                        .collect(),
                };
                let levels = levels.into_iter().map(|x| offset + x * vpp);
                (Filtered::Steps(Steps::new(hz, levels, bandwidth)), offset)
            }
        };

        // How this unit is, as `ufm` has it; the gain as the record of
        // its UFM has it, which the firmware uses.
        let calibration = Calibration::new(ufm::whole(), None);
        let mode = usize::from(stage.both);
        let gnd = 128.0
            + f64::from(ufm::GND[ch])
            + if stage.both {
                0.0
            } else {
                f64::from(ufm::GND_ALONE)
            }
            + ufm::fast_clock_gnd(stage.clock)
            + if stage.interleaved {
                ufm::GND_INTERLEAVED
            } else {
                0.0
            };
        let scale = stage.scale();
        let (gain, zero) = scale.map_or((0.0, 128.0), |scale| {
            let (middle, span) = ufm::offset(mode, ch, scale);
            // Those of `ufm` are on external power, the default.
            let middle = middle
                - if crate::usb::external_power() {
                    0
                } else {
                    ufm::POWER_SHIFT[ch]
                };
            // At a fast clock 0 V is lower.
            let (steps, counts) = ufm::fast_clock(stage.clock);
            let factor = f64::from(calibration.gain(mode, ch, scale).unwrap_or(1.0));
            (
                COUNTS_PER_DIVISION / SCALES[scale] / factor,
                128.0
                    + (f64::from(stage.offset) - f64::from(middle) + steps) * 100.0
                        / f64::from(span)
                    + counts,
            )
        });
        let halves = match ufm::INTERLEAVE[ch] {
            (half, add) if stage.interleaved => f64::from(if half == 1 { -add } else { add }),
            _ => 0.0,
        };
        Self {
            signal: filtered,
            mean,
            ac: stage.byte & 0x10 == 0,
            gain,
            zero,
            // Grounded, or turned off.
            fixed: (stage.byte & 0xe0 == 0xe0 || stage.byte & 0x02 != 0).then_some(gnd),
            halves,
        }
    }

    /// How the trigger is to be looked for, in s: in steps of the first,
    /// between two of which the level goes one way, over the second, in
    /// which the signal passes every level it ever does. `None` for one
    /// of which every sample has to be looked at.
    pub fn pace(&self) -> Option<(f64, f64)> {
        match &self.signal {
            _ if self.fixed.is_some() => None,
            Filtered::Level(_) | Filtered::Noise(_) => None,
            // No more than a few bits in a row are the same.
            Filtered::Pdm { .. } => Some((0.25 / PDM_RATE, 1000.0 / PDM_RATE)),
            Filtered::Sine { hz, .. } | Filtered::Steps(Steps { hz, .. }) => {
                Some((1.0 / (LOOKS_PER_PERIOD * hz), 2.5 / hz))
            }
        }
    }

    /// The level stands still.
    pub fn flat(&self) -> bool {
        self.fixed.is_some() || matches!(self.signal, Filtered::Level(_))
    }

    /// The level at a time, in counts, without the noise of the ADC and
    /// not limited to its range. `n` tells one sample from another, for
    /// the noise.
    pub fn level(&self, time: f64, n: u64) -> f64 {
        if let Some(level) = self.fixed {
            return level;
        }
        let volts = match &self.signal {
            Filtered::Level(volts) => *volts,
            Filtered::Noise(vpp) => (hash(n ^ 0x5555_5555) - 0.5) * vpp,
            Filtered::Pdm { volts, rate } => {
                let bits = 8 * PDM.len();
                let place = (time * PDM_RATE).rem_euclid(bits as f64);
                let at = place as usize % bits;
                let level = |at: usize| if pdm_bit(at) { *volts } else { 0.0 };
                let (before, now) = (level((at + bits - 1) % bits), level(at));
                now + (before - now) * (-rate * place.fract() / PDM_RATE).exp()
            }
            Filtered::Sine {
                hz,
                amplitude,
                phase,
                offset,
            } => offset + amplitude * ((time * hz).rem_euclid(1.0) * TAU + phase).sin(),
            Filtered::Steps(steps) => steps.at(time),
        };
        let volts = if self.ac { volts - self.mean } else { volts };
        self.zero + volts * self.gain
    }

    /// The sample at a time. `odd` is the half of the ADC that takes it.
    pub fn sample(&self, time: f64, n: u64, odd: bool) -> u8 {
        let half = self.halves / 2.0 * if odd { -1.0 } else { 1.0 };
        let noise = (hash(n) + hash(n ^ 0xaaaa_aaaa) - 1.0) * NOISE;
        (self.level(time, n) + half + noise)
            .round()
            .clamp(0.0, 255.0) as u8
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn signals_by_name() {
        for text in [
            "out",
            "off",
            "dc,1.5",
            "noise,0.1",
            "pdm,3.3",
            "sine,1000,2,0.5",
        ] {
            assert_eq!(text.parse::<Signal>().unwrap().to_string(), text);
        }
        for text in [
            "", "sine", "sine,1", "sine,0,1", "off,1", "dc,x", "ramp,1,1",
        ] {
            assert!(text.parse::<Signal>().is_err(), "{text}");
        }
    }

    fn stage(byte: u8, high: bool, offset: u16) -> Stage {
        Stage {
            byte,
            high,
            offset,
            both: false,
            interleaved: false,
            clock: 49,
        }
    }

    #[test]
    fn scales_and_position() {
        let at = |byte, high, offset, volts| {
            let stage = stage(byte, high, offset);
            Input::new(0, Signal::Level(volts), &Generator::new(), stage).level(0.0, 0)
        };
        // 500 mV/div, 2 V: four divisions by the gain of 1.05.
        assert!((at(0x90, true, 33399, 2.0) - 128.0 - 100.0 / 1.05).abs() < 0.01);
        // 50 mV/div, a division is 25 counts.
        assert!((at(0x30, false, 35711, 0.05) - 128.0 - 25.0 / 1.05).abs() < 0.01);
        // Four divisions up by the offset.
        assert!((at(0x90, true, 33399 + 520, 0.0) - 228.0).abs() < 0.01);
        // AC, and GND.
        assert!((at(0x80, true, 33399, 2.0) - 128.0).abs() < 0.01);
        // With channel 1 on alone, `ufm::GND_ALONE` higher than with both.
        assert_eq!(at(0xf0, true, 33399, 2.0), 14.0);
    }

    #[test]
    fn square_through_a_pole() {
        let slow = Steps::new(1e3, [1.0, -1.0].into_iter(), 70e6);
        assert!((slow.at(0.2e-3) - 1.0).abs() < 1e-9);
        assert!((slow.at(0.7e-3) + 1.0).abs() < 1e-9);
        // One time constant after the edge.
        let time = 1.0 / (TAU * 70e6);
        assert!((slow.at(time) - (1.0 - 2.0 * (-1f64).exp())).abs() < 1e-3);
        // Far above the bandwidth next to nothing is left.
        let fast = Steps::new(1e9, [1.0, -1.0].into_iter(), 1e6);
        assert!(fast.at(0.1e-9).abs() < 0.01);
    }

    #[test]
    fn pdm() {
        // As in the recording: more than a few bits of both kinds, and
        // never many alike in a row, on which `pace` relies.
        let bits: Vec<bool> = (0..8 * PDM.len()).map(pdm_bit).collect();
        let longest = bits.chunk_by(|a, b| a == b).map(<[bool]>::len).max();
        assert!(longest.unwrap() < 100, "{longest:?}");

        let stage = stage(0x90, true, 33399);
        let input = Input::new(0, Signal::Pdm(2.0), &Generator::new(), stage);
        for (at, &bit) in bits.iter().enumerate().take(1000) {
            // At the end of each bit it is settled.
            let level = input.level((at as f64 + 0.95) / PDM_RATE, 0);
            let expected = 128.0 + if bit { 100.0 / 1.05 } else { 0.0 };
            assert!((level - expected).abs() < 0.1, "bit {at}");
        }
    }
}
