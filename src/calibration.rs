//! The calibration and the serial number, as the stock firmware keeps
//! them in the UFM of the FPGA. See `docs/calibration.md` for the layout;
//! the names are those of the stock debug texts.
//!
//! Read only: this firmware does not write the record. Of it this
//! firmware uses what the factory writes, `CaliParam`, and the factors
//! of the current ranges. What the stock self-calibration makes,
//! `CaliResult`, is only printed: the zero calibration of this firmware
//! takes its place (`Fpga::calibrate_zero`).

use core::fmt;

use crate::ufm;
use crate::{print, println};

/// Where the parts of the record are.
const RESULT: usize = 0;
const PARAM: usize = 504;
const CURRENT: usize = 740;
/// The flags: 1 if the part was written to the UFM.
const PARAM_FLAG: usize = 756;
const RESULT_FLAG: usize = 757;
const CURRENT_FLAG: usize = 758;

/// Within `CaliResult`.
const BIAS_ZERO: usize = 0;
const BIAS_UP: usize = 160;
const BIAS_DN: usize = 320;
const GND: usize = 480;
const INTERLEAVE_HALF: usize = 488;
const INTERLEAVE: usize = 492;
const INTERLEAVE_VALID: usize = 500;

/// Within `CaliParam`.
const VOLT_FLAG: usize = 0;
const VOLT: usize = 4;
const DDS_FLAG: usize = 164;
const DDS: usize = 168;
const DDS_HORIZ: usize = 172;
const DMM_FLAG: usize = 176;
const A_FACTOR: usize = 180;
const SERIAL: usize = 184;
const SERIAL_SIZE: usize = 52;

/// Channel modes (one channel on, both on), channels, V/div settings.
const MODES: usize = 2;
const CHANNELS: usize = 2;
const SCALES: usize = 10;

/// The start of a serial number, for the screen. Zero after its end.
#[derive(Clone, Copy)]
pub struct Serial([u8; 24]);

impl Serial {
    pub fn as_str(&self) -> &str {
        let len = self.0.iter().position(|&b| b == 0).unwrap_or(self.0.len());
        core::str::from_utf8(&self.0[..len]).unwrap_or("")
    }
}

/// How many of a group of factors the UFM has, `found` of `of`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Count {
    pub found: u8,
    pub of: u8,
}

/// What `Calibration::found` tells: of the gains of the channels, of the
/// generator and of the current ranges of the multimeter.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub gain: Count,
    pub generator: Count,
    pub multimeter: Count,
}

/// A float with four decimals, without the float formatting of `core`.
struct Fixed(f32);

impl fmt::Display for Fixed {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        if !self.0.is_finite() || self.0.abs() >= 100_000.0 {
            return f.write_str("?");
        }
        let scaled = (self.0.abs() * 10_000.0 + 0.5) as u32;
        let sign = if self.0 < 0.0 && scaled != 0 { "-" } else { "" };
        write!(f, "{}{}.{:04}", sign, scaled / 10_000, scaled % 10_000)
    }
}

pub struct Calibration {
    record: [u8; ufm::SIZE],
}

impl Calibration {
    pub fn new(record: [u8; ufm::SIZE]) -> Self {
        Self { record }
    }

    /// The record as read from the UFM.
    pub fn bytes(&self) -> &[u8; ufm::SIZE] {
        &self.record
    }

    fn i32_at(&self, at: usize) -> i32 {
        i32::from_le_bytes([
            self.record[at],
            self.record[at + 1],
            self.record[at + 2],
            self.record[at + 3],
        ])
    }

    fn f32_at(&self, at: usize) -> f32 {
        f32::from_bits(self.i32_at(at) as u32)
    }

    /// The UFM has a `CaliResult`: what the self-calibration makes.
    pub fn has_result(&self) -> bool {
        self.record[RESULT_FLAG] == 1
    }

    /// The UFM has a `CaliParam`: what the factory writes, the serial
    /// number in it.
    pub fn has_param(&self) -> bool {
        self.record[PARAM_FLAG] == 1
    }

    /// The UFM has the factors of the multimeter's current ranges.
    pub fn has_current(&self) -> bool {
        self.record[CURRENT_FLAG] == 1
    }

    /// `volt_cali_data` as it is in the record, not checked for being a
    /// sensible number. Indices as for `gain`, and in range.
    fn volt(&self, mode: usize, ch: usize, scale: usize) -> f32 {
        self.f32_at(PARAM + VOLT + 4 * ((mode * CHANNELS + ch) * SCALES + scale))
    }

    /// Gain correction of the samples. `mode` is 0 with one channel on
    /// and 1 with both, `ch` 0 or 1, `scale` 0 (10 mV/div) to 9
    /// (10 V/div). `None`
    /// if the UFM has no `CaliParam` or the value is not within 0.8 to
    /// 1.2, which are the limits the stock firmware has for the factors
    /// of the multimeter; whether it checks this one was not looked at.
    pub fn gain(&self, mode: usize, ch: usize, scale: usize) -> Option<f32> {
        if !self.has_param() || mode >= MODES || ch >= CHANNELS || scale >= SCALES {
            return None;
        }
        let gain = self.volt(mode, ch, scale);
        (0.8..=1.2).contains(&gain).then_some(gain)
    }

    /// The factors of the current ranges of the multimeter, in 1/1024:
    /// of A, of DC mA and of AC mA. As in the stock firmware, one that
    /// the UFM does not have, by its flag, or that is not within 0.8 to
    /// 1.2 is 1.
    pub fn current_factors(&self) -> [u16; 3] {
        self.current().map(|factor| factor.unwrap_or(1024))
    }

    /// The factors of `current_factors`, `None` where the UFM has none.
    fn current(&self) -> [Option<u16>; 3] {
        let factor = |has: bool, at: usize| {
            let factor = self.f32_at(at);
            (has && (0.8..=1.2).contains(&factor)).then_some((factor * 1024.0 + 0.5) as u16)
        };
        let current = self.has_current();
        [
            factor(
                self.has_param() && self.record[PARAM + DMM_FLAG] == 1,
                PARAM + A_FACTOR,
            ),
            factor(current && self.record[CURRENT] == 1, CURRENT + 4),
            factor(current && self.record[CURRENT + 8] == 1, CURRENT + 12),
        ]
    }

    /// The factors of the generator: the gain and what is added to the
    /// offset. As in the stock firmware, those of `Correction::NONE` if
    /// the UFM does not have them, by its flag; and here also if they
    /// are not within 0.5 to 2 and 2.5 V, which no generator needs.
    pub fn generator(&self) -> crate::awg::Correction {
        self.generator_factors()
            .unwrap_or(crate::awg::Correction::NONE)
    }

    /// The factors of `generator`, `None` if the UFM has none.
    fn generator_factors(&self) -> Option<crate::awg::Correction> {
        if !self.has_param() || self.record[PARAM + DDS_FLAG] != 1 {
            return None;
        }
        let gain = self.f32_at(PARAM + DDS);
        let offset = self.f32_at(PARAM + DDS_HORIZ);
        if !(0.5..=2.0).contains(&gain) || !(-2.5..=2.5).contains(&offset) {
            return None;
        }
        Some(crate::awg::Correction {
            gain: (gain * 65536.0 + 0.5) as u32,
            offset: (offset * 1000.0 + if offset < 0.0 { -0.5 } else { 0.5 }) as i32,
        })
    }

    /// How many of the factors this firmware uses the UFM has, for the
    /// page `Info`: those of `gain`, `generator` and `current_factors`.
    /// The others are 1, or 0 for the offset of the generator.
    pub fn found(&self) -> Found {
        let mut gain = 0;
        for mode in 0..MODES {
            for ch in 0..CHANNELS {
                for scale in 0..SCALES {
                    gain += u8::from(self.gain(mode, ch, scale).is_some());
                }
            }
        }
        Found {
            gain: Count {
                found: gain,
                of: (MODES * CHANNELS * SCALES) as u8,
            },
            generator: Count {
                found: u8::from(self.generator_factors().is_some()),
                of: 1,
            },
            multimeter: Count {
                found: self.current().iter().filter(|f| f.is_some()).count() as u8,
                of: 3,
            },
        }
    }

    /// The serial number, if the UFM has one that is text.
    pub fn serial_number(&self) -> Option<&str> {
        if !self.has_param() {
            return None;
        }
        let field = &self.record[PARAM + SERIAL..PARAM + SERIAL + SERIAL_SIZE];
        let len = field.iter().position(|&b| b == 0)?;
        let text = &field[..len];
        if text.is_empty() || !text.iter().all(|b| b.is_ascii_graphic()) {
            return None;
        }
        core::str::from_utf8(text).ok()
    }

    /// The serial number, cut to what the screen has room for.
    pub fn serial(&self) -> Option<Serial> {
        let text = self.serial_number()?.as_bytes();
        let mut serial = [0; 24];
        let len = text.len().min(serial.len());
        serial[..len].copy_from_slice(&text[..len]);
        Some(Serial(serial))
    }

    /// Prints the record on the console: first as it is, to be kept as a
    /// copy, since nothing else has these bytes, then what it means.
    pub fn print(&self) {
        for (n, page) in self.record.chunks(16).enumerate() {
            print!("ufm {:03x}:", n * 16);
            for b in page {
                print!(" {:02x}", b);
            }
            println!();
        }

        println!(
            "calibration: CaliParam {}, CaliResult {}, current ranges {}",
            self.record[PARAM_FLAG], self.record[RESULT_FLAG], self.record[CURRENT_FLAG]
        );
        println!("Serial_Number = {}", self.serial_number().unwrap_or("none"));

        if self.has_result() {
            let tables = [
                ("bias_zero", BIAS_ZERO),
                ("bias_up", BIAS_UP),
                ("bias_dn", BIAS_DN),
            ];
            for (name, table) in tables {
                for mode in 0..MODES {
                    for ch in 0..CHANNELS {
                        print!("{}[{}][{}] =", name, mode, ch);
                        for scale in 0..SCALES {
                            let at = RESULT + table + 4 * ((mode * CHANNELS + ch) * SCALES + scale);
                            print!(" {}", self.i32_at(at));
                        }
                        println!();
                    }
                }
            }
            println!(
                "gnd = {} {}, interleave: half {} {}, correction {} {}, valid {}",
                self.i32_at(RESULT + GND),
                self.i32_at(RESULT + GND + 4),
                self.record[RESULT + INTERLEAVE_HALF],
                self.record[RESULT + INTERLEAVE_HALF + 1],
                self.i32_at(RESULT + INTERLEAVE),
                self.i32_at(RESULT + INTERLEAVE + 4),
                self.record[RESULT + INTERLEAVE_VALID],
            );
        }

        if self.has_param() {
            println!("volt_cali_flag = {}", self.record[PARAM + VOLT_FLAG]);
            for mode in 0..MODES {
                for ch in 0..CHANNELS {
                    print!("volt_cali_data[{}][{}] =", mode, ch);
                    for scale in 0..SCALES {
                        print!(" {}", Fixed(self.volt(mode, ch, scale)));
                    }
                    println!();
                }
            }
            println!(
                "dds_cali_flag = {}, dds_cali_data = {}, dds_horiz_cali_data = {}",
                self.record[PARAM + DDS_FLAG],
                Fixed(self.f32_at(PARAM + DDS)),
                Fixed(self.f32_at(PARAM + DDS_HORIZ)),
            );
            println!(
                "dmm_cali_flag = {}, A_Cal_Factor = {}",
                self.record[PARAM + DMM_FLAG],
                Fixed(self.f32_at(PARAM + A_FACTOR)),
            );
        }

        if self.has_current() {
            println!(
                "dmm_dcma_cali_flag = {}, DCMA_Cal_Factor = {}, flag {}, ACMA_Cal_Factor = {}",
                self.record[CURRENT],
                Fixed(self.f32_at(CURRENT + 4)),
                self.record[CURRENT + 8],
                Fixed(self.f32_at(CURRENT + 12)),
            );
        }
    }
}
