//! The calibration and the serial number, as the stock firmware keeps
//! them in the UFM of the FPGA. See `docs/calibration.md` for the layout;
//! the names are those of the stock debug texts.
//!
//! Read only: this firmware does not write the record. Of it this
//! firmware uses what the factory writes, `CaliParam`, and the factors
//! of the current ranges. What the stock self-calibration makes,
//! `CaliResult`, is only printed: the zero calibration of this firmware
//! takes its place (`Fpga::calibrate_zero`).
//!
//! A device calibrated by an older stock firmware may have `CaliParam`
//! and the factors of the current ranges in the flash of the processor
//! and not in the UFM ("The copies in the flash of the MCU" in
//! `docs/calibration.md`). `Factory` is a copy of those two parts, which
//! `storage.rs` keeps in pages of this firmware. A part of it that is
//! good is used in place of that of the UFM: the copy is also how a
//! user puts in a calibration of their own, over the remote control.

use core::fmt;
use core::sync::atomic::{AtomicBool, Ordering};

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

/// The sizes of `CaliParam` and of the part of the current ranges.
pub const PARAM_SIZE: usize = 236;
pub const CURRENT_SIZE: usize = 16;
/// Both, one after the other: `Factory`.
const FACTORY_SIZE: usize = PARAM_SIZE + CURRENT_SIZE;
/// Within the part of the current ranges: a flag and a factor, of DC mA
/// and of AC mA.
const DC_MA_FLAG: usize = 0;
const DC_MA: usize = 4;
const AC_MA_FLAG: usize = 8;
const AC_MA: usize = 12;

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

/// How many of a group of factors the device has, `found` of `of`, and
/// whether any of them is of the copy in the flash, not of the UFM.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Count {
    pub found: u8,
    pub of: u8,
    pub flash: bool,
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

fn f32_of(bytes: &[u8], at: usize) -> f32 {
    f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

/// The limits the stock firmware has for the factors of the multimeter,
/// taken here for the gains too.
fn near_one(factor: f32) -> bool {
    (0.8..=1.2).contains(&factor)
}

/// The factors of the generator of a `CaliParam`, if they are such that
/// a generator may need them: within 0.5 to 2 and 2.5 V.
fn generator_of(param: &[u8]) -> Option<(f32, f32)> {
    let gain = f32_of(param, DDS);
    let offset = f32_of(param, DDS_HORIZ);
    ((0.5..=2.0).contains(&gain) && (-2.5..=2.5).contains(&offset)).then_some((gain, offset))
}

/// The serial number of a `CaliParam`, if it has one that is text.
fn serial_of(param: &[u8]) -> Option<&str> {
    let field = &param[SERIAL..SERIAL + SERIAL_SIZE];
    let len = field.iter().position(|&b| b == 0)?;
    let text = &field[..len];
    if text.is_empty() || !text.iter().all(|b| b.is_ascii_graphic()) {
        return None;
    }
    core::str::from_utf8(text).ok()
}

/// Whether this is a flag of a part: 1 where the factory measured it,
/// 0 or, as it was erased, `0xff` where it did not. Seen on a device:
/// a 2C72 has `0xff` for the AC mA range next to 1 for the DC one.
fn flag_good(flag: u8) -> bool {
    matches!(flag, 0 | 1 | 0xff)
}

/// Whether 236 bytes are a `CaliParam` that a factory wrote, for a copy
/// from the flash of the processor, where no flag beside them tells:
/// each of its flags is one (`flag_good`), what a flag of 1 stands for is within
/// its limits, all the gains at once, and it has gains or a serial
/// number. A blank page is none, and neither is a part of a program.
fn param_good(param: &[u8]) -> bool {
    let flags = [VOLT_FLAG, DDS_FLAG, DMM_FLAG].map(|at| param[at]);
    if !flags.iter().all(|&flag| flag_good(flag)) {
        return false;
    }
    let [volt, dds, dmm] = flags.map(|flag| flag == 1);
    let gains = (0..MODES * CHANNELS * SCALES).all(|n| near_one(f32_of(param, VOLT + 4 * n)));
    (!volt || gains)
        && (!dds || generator_of(param).is_some())
        && (!dmm || near_one(f32_of(param, A_FACTOR)))
        && (volt || serial_of(param).is_some())
}

/// The same for the 16 bytes of the current ranges: one factor at the
/// least, and each that is there within its limits.
fn current_good(current: &[u8]) -> bool {
    let flags = [DC_MA_FLAG, AC_MA_FLAG].map(|at| current[at]);
    let factors = [DC_MA, AC_MA].map(|at| near_one(f32_of(current, at)));
    flags.iter().all(|&flag| flag_good(flag))
        && flags.contains(&1)
        && flags
            .iter()
            .zip(factors)
            .all(|(&flag, good)| flag != 1 || good)
}

/// A copy of what the factory wrote, from the flash of the processor:
/// `CaliParam` and the part of the current ranges after it, as the
/// stock firmware has them at `0x08059800` and `0x0805c000`. It has
/// the bytes where they are, not a copy of them: that of `Calibration`
/// has them in the flash. A copy of them in `Calibration` would take
/// 256 bytes of the RAM for good, a quarter of what the stack has to
/// spare (`least` in `tools/size.sh`), for bytes that the flash has in
/// any case. The price: they are gone when the copy is erased or its
/// page is taken for a later one, and a later copy may then be written
/// to the same place. `Calibration::retire` is called before a page of
/// the copy is erased, and no part of the copy is used from then until
/// the next start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Factory<'a> {
    bytes: &'a [u8; FACTORY_SIZE],
    param: bool,
    current: bool,
}

impl<'a> Factory<'a> {
    pub const SIZE: usize = FACTORY_SIZE;

    /// Of `SIZE` bytes, if one of the two parts at the least is good.
    /// The other one is kept as it came and not used.
    pub fn of(bytes: &'a [u8]) -> Option<Self> {
        let bytes: &[u8; FACTORY_SIZE] = bytes.try_into().ok()?;
        let param = param_good(&bytes[..PARAM_SIZE]);
        let current = current_good(&bytes[PARAM_SIZE..]);
        (param || current).then_some(Self {
            bytes,
            param,
            current,
        })
    }

    pub fn bytes(&self) -> &'a [u8; FACTORY_SIZE] {
        self.bytes
    }

    /// Whether it has a good `CaliParam`.
    pub fn has_param(&self) -> bool {
        self.param
    }

    /// Whether it has good factors of the current ranges.
    pub fn has_current(&self) -> bool {
        self.current
    }
}

pub struct Calibration {
    record: [u8; ufm::SIZE],
    /// The copy in the flash of the processor, whose good parts are
    /// used in place of those of the UFM.
    factory: Option<Factory<'static>>,
    /// A page of the copy was erased since: what is at its place is
    /// not what `factory` was made of. See `retire`.
    retired: AtomicBool,
}

impl Calibration {
    pub fn new(record: [u8; ufm::SIZE], factory: Option<Factory<'static>>) -> Self {
        Self {
            record,
            factory,
            retired: AtomicBool::new(false),
        }
    }

    /// Stops the use of the copy in the flash, until the next start: a
    /// page of it is about to be erased, and what is written to the
    /// place of its bytes after that is another copy, which the flags
    /// of this one do not hold for. A part that the copy had is not
    /// taken from the UFM in its place.
    pub fn retire(&self) {
        self.retired.store(true, Ordering::Relaxed);
    }

    /// The copy in the flash, if it has the part that `has` tells and
    /// its bytes are still there.
    fn copy(&self, has: impl Fn(&Factory) -> bool) -> Option<Option<&Factory<'static>>> {
        let factory = self.factory.as_ref().filter(|f| has(f))?;
        Some((!self.retired.load(Ordering::Relaxed)).then_some(factory))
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

    /// `CaliParam`: that of the copy in the flash, or else that of the
    /// UFM, and whether it is of the flash.
    fn param(&self) -> Option<(&[u8], bool)> {
        if let Some(factory) = self.copy(|f| f.param) {
            return factory.map(|f| (&f.bytes[..PARAM_SIZE], true));
        }
        self.has_param()
            .then_some((&self.record[PARAM..PARAM + PARAM_SIZE], false))
    }

    /// The part of the current ranges, as `param`.
    fn current_part(&self) -> Option<(&[u8], bool)> {
        if let Some(factory) = self.copy(|f| f.current) {
            return factory.map(|f| (&f.bytes[PARAM_SIZE..], true));
        }
        self.has_current()
            .then_some((&self.record[CURRENT..CURRENT + CURRENT_SIZE], false))
    }

    /// Which of the two parts a record of the UFM has, by its flags:
    /// `CaliParam`, the current ranges.
    pub fn parts(record: &[u8; ufm::SIZE]) -> (bool, bool) {
        (record[PARAM_FLAG] == 1, record[CURRENT_FLAG] == 1)
    }

    /// Whether a part is taken from the copy in the flash: `CaliParam`,
    /// the current ranges.
    pub fn flash_parts(&self) -> (bool, bool) {
        (
            self.param().is_some_and(|(_, flash)| flash),
            self.current_part().is_some_and(|(_, flash)| flash),
        )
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

    /// `volt_cali_data` as it is in a `CaliParam`, not checked for being
    /// a sensible number. Indices as for `gain`, and in range.
    fn volt(param: &[u8], mode: usize, ch: usize, scale: usize) -> f32 {
        f32_of(param, VOLT + 4 * ((mode * CHANNELS + ch) * SCALES + scale))
    }

    /// Gain correction of the samples. `mode` is 0 with one channel on
    /// and 1 with both, `ch` 0 or 1, `scale` 0 (10 mV/div) to 9
    /// (10 V/div). `None`
    /// if the device has no `CaliParam` or the value is not within 0.8
    /// to 1.2, which are the limits the stock firmware has for the
    /// factors of the multimeter; whether it checks this one was not
    /// looked at.
    pub fn gain(&self, mode: usize, ch: usize, scale: usize) -> Option<f32> {
        if mode >= MODES || ch >= CHANNELS || scale >= SCALES {
            return None;
        }
        let gain = Self::volt(self.param()?.0, mode, ch, scale);
        near_one(gain).then_some(gain)
    }

    /// The factors of the current ranges of the multimeter, in 1/1024:
    /// of A, of DC mA and of AC mA. As in the stock firmware, one that
    /// the device does not have, by its flag, or that is not within 0.8
    /// to 1.2 is 1.
    pub fn current_factors(&self) -> [u16; 3] {
        self.current().map(|factor| factor.unwrap_or(1024))
    }

    /// The factors of `current_factors`, `None` where the device has
    /// none.
    fn current(&self) -> [Option<u16>; 3] {
        let factor = |part: Option<(&[u8], bool)>, flag: usize, at: usize| {
            let (part, _) = part?;
            let factor = f32_of(part, at);
            (part[flag] == 1 && near_one(factor)).then_some((factor * 1024.0 + 0.5) as u16)
        };
        let current = self.current_part();
        [
            factor(self.param(), DMM_FLAG, A_FACTOR),
            factor(current, DC_MA_FLAG, DC_MA),
            factor(current, AC_MA_FLAG, AC_MA),
        ]
    }

    /// The factors of the generator: the gain and what is added to the
    /// offset. As in the stock firmware, those of `Correction::NONE` if
    /// the device does not have them, by its flag; and here also if
    /// they are not within 0.5 to 2 and 2.5 V, which no generator needs.
    pub fn generator(&self) -> crate::awg::Correction {
        self.generator_factors()
            .unwrap_or(crate::awg::Correction::NONE)
    }

    /// The factors of `generator`, `None` if the device has none.
    fn generator_factors(&self) -> Option<crate::awg::Correction> {
        let (param, _) = self.param()?;
        if param[DDS_FLAG] != 1 {
            return None;
        }
        let (gain, offset) = generator_of(param)?;
        Some(crate::awg::Correction {
            gain: (gain * 65536.0 + 0.5) as u32,
            offset: (offset * 1000.0 + if offset < 0.0 { -0.5 } else { 0.5 }) as i32,
        })
    }

    /// How many of the factors this firmware uses the device has, and
    /// whether in the UFM or in the copy in the flash, for the page
    /// `Info`: those of `gain`, `generator` and `current_factors`. The
    /// others are 1, or 0 for the offset of the generator.
    pub fn found(&self) -> Found {
        let (param, current) = self.flash_parts();
        let multimeter = self.current();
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
                flash: param && gain != 0,
            },
            generator: Count {
                found: u8::from(self.generator_factors().is_some()),
                of: 1,
                flash: param && self.generator_factors().is_some(),
            },
            multimeter: Count {
                found: multimeter.iter().filter(|f| f.is_some()).count() as u8,
                of: 3,
                flash: param && multimeter[0].is_some()
                    || current && multimeter[1..].iter().any(Option::is_some),
            },
        }
    }

    /// The serial number, if the device has one that is text.
    pub fn serial_number(&self) -> Option<&str> {
        serial_of(self.param()?.0)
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
    /// copy, since nothing else has these bytes, and the copy in the
    /// flash if a part of it is used, then what they mean.
    pub fn print(&self) {
        let dump = |name: &str, bytes: &[u8]| {
            for (n, page) in bytes.chunks(16).enumerate() {
                print!("{} {:03x}:", name, n * 16);
                for b in page {
                    print!(" {:02x}", b);
                }
                println!();
            }
        };
        dump("ufm", &self.record);
        let (param_flash, current_flash) = self.flash_parts();
        if let Some(factory) = self
            .factory
            .as_ref()
            .filter(|_| param_flash || current_flash)
        {
            dump("flash", factory.bytes);
        }

        println!(
            "calibration: in the UFM: CaliParam {}, CaliResult {}, current ranges {}",
            self.record[PARAM_FLAG], self.record[RESULT_FLAG], self.record[CURRENT_FLAG]
        );
        println!(
            "calibration: from the copy in the flash: CaliParam {}, current ranges {}",
            u8::from(param_flash),
            u8::from(current_flash)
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

        if let Some((param, _)) = self.param() {
            println!("volt_cali_flag = {}", param[VOLT_FLAG]);
            for mode in 0..MODES {
                for ch in 0..CHANNELS {
                    print!("volt_cali_data[{}][{}] =", mode, ch);
                    for scale in 0..SCALES {
                        print!(" {}", Fixed(Self::volt(param, mode, ch, scale)));
                    }
                    println!();
                }
            }
            println!(
                "dds_cali_flag = {}, dds_cali_data = {}, dds_horiz_cali_data = {}",
                param[DDS_FLAG],
                Fixed(f32_of(param, DDS)),
                Fixed(f32_of(param, DDS_HORIZ)),
            );
            println!(
                "dmm_cali_flag = {}, A_Cal_Factor = {}",
                param[DMM_FLAG],
                Fixed(f32_of(param, A_FACTOR)),
            );
        }

        if let Some((current, _)) = self.current_part() {
            println!(
                "dmm_dcma_cali_flag = {}, DCMA_Cal_Factor = {}, flag {}, ACMA_Cal_Factor = {}",
                current[DC_MA_FLAG],
                Fixed(f32_of(current, DC_MA)),
                current[AC_MA_FLAG],
                Fixed(f32_of(current, AC_MA)),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A `CaliParam` as an older stock firmware left it at `0x08059800`
    /// of a 2D72 (`docs/calibration.md`): 216 bytes written, the flags
    /// with `0xff` after them, the rest of the page blank. With another
    /// serial number.
    fn param(gain: f32) -> [u8; PARAM_SIZE] {
        let mut param = [0xff; PARAM_SIZE];
        param[VOLT_FLAG] = 1;
        for n in 0..MODES * CHANNELS * SCALES {
            param[VOLT + 4 * n..][..4].copy_from_slice(&gain.to_le_bytes());
        }
        param[DDS_FLAG] = 1;
        param[DDS..][..4].copy_from_slice(&0.8867f32.to_le_bytes());
        param[DDS_HORIZ..][..4].copy_from_slice(&(-0.0172f32).to_le_bytes());
        param[DMM_FLAG] = 1;
        param[A_FACTOR..][..4].copy_from_slice(&1.0732f32.to_le_bytes());
        param[SERIAL..][..32].fill(0);
        param[SERIAL..][..19].copy_from_slice(b"CN00000000000000-70");
        param
    }

    fn current(dc: f32, ac: f32) -> [u8; CURRENT_SIZE] {
        let mut current = [0; CURRENT_SIZE];
        current[DC_MA_FLAG] = 1;
        current[DC_MA..][..4].copy_from_slice(&dc.to_le_bytes());
        current[AC_MA_FLAG] = 1;
        current[AC_MA..][..4].copy_from_slice(&ac.to_le_bytes());
        current
    }

    /// Kept for the rest of the test, as the flash keeps a copy.
    fn copy(param: &[u8], current: &[u8]) -> &'static [u8; Factory::SIZE] {
        let mut bytes = [0; Factory::SIZE];
        bytes[..PARAM_SIZE].copy_from_slice(param);
        bytes[PARAM_SIZE..].copy_from_slice(current);
        Box::leak(Box::new(bytes))
    }

    const BLANK: [u8; CURRENT_SIZE] = [0xff; CURRENT_SIZE];

    /// A record of the UFM with a `CaliParam` of that gain and no
    /// factors of the current ranges.
    fn ufm(gain: f32) -> [u8; ufm::SIZE] {
        let mut record = [0; ufm::SIZE];
        record[PARAM..PARAM + PARAM_SIZE].copy_from_slice(&param(gain));
        record[PARAM_FLAG] = 1;
        record
    }

    #[test]
    fn copies_that_are_good() {
        let factory = Factory::of(copy(&param(1.05), &BLANK)).unwrap();
        assert!(factory.has_param() && !factory.has_current());
        let factory = Factory::of(copy(&[0xff; PARAM_SIZE], &current(0.9, 1.1))).unwrap();
        assert!(!factory.has_param() && factory.has_current());
        let factory = Factory::of(copy(&param(1.2), &current(0.8, 1.2))).unwrap();
        assert!(factory.has_param() && factory.has_current());
        // A serial number alone.
        let mut serial = param(1.05);
        serial[VOLT_FLAG] = 0;
        serial[DDS_FLAG] = 0;
        serial[DMM_FLAG] = 0;
        assert!(Factory::of(copy(&serial, &BLANK)).unwrap().has_param());
        // A flag as it was erased, for a part that the factory did not
        // measure, as a 2C72 has it for the AC mA range.
        let mut ranges = current(1.0, 1.0);
        ranges[AC_MA_FLAG..][..4].fill(0xff);
        let mut erased = param(1.05);
        erased[DDS_FLAG] = 0xff;
        let factory = Factory::of(copy(&erased, &ranges)).unwrap();
        assert!(factory.has_param() && factory.has_current());
    }

    #[test]
    fn copies_that_are_not() {
        let none = |param: &[u8], current: &[u8]| Factory::of(copy(param, current)).is_none();
        // A blank page, zeros, a part of a program.
        assert!(none(&[0xff; PARAM_SIZE], &BLANK));
        assert!(none(&[0; PARAM_SIZE], &[0; CURRENT_SIZE]));
        let code: [u8; PARAM_SIZE] = core::array::from_fn(|n| (n * 37 + 1) as u8);
        assert!(none(&code, &BLANK));
        // Of another length.
        assert!(Factory::of(&param(1.05)).is_none());
        // A gain, a factor of the generator or of the multimeter that
        // is not within its limits.
        assert!(none(&param(1.3), &BLANK));
        let mut one = param(1.05);
        one[VOLT + 4 * 39..][..4].copy_from_slice(&0.7f32.to_le_bytes());
        assert!(none(&one, &BLANK));
        let mut dds = param(1.05);
        dds[DDS..][..4].copy_from_slice(&3.0f32.to_le_bytes());
        assert!(none(&dds, &BLANK));
        let mut dmm = param(1.05);
        dmm[A_FACTOR..][..4].copy_from_slice(&f32::NAN.to_le_bytes());
        assert!(none(&dmm, &BLANK));
        // A flag that is no flag.
        let mut flag = param(1.05);
        flag[DDS_FLAG] = 2;
        assert!(none(&flag, &BLANK));
        let mut ranges = current(0.9, 1.0);
        ranges[AC_MA_FLAG] = 2;
        assert!(none(&[0xff; PARAM_SIZE], &ranges));
        // No gains and no serial number.
        let mut nothing = param(1.05);
        nothing[VOLT_FLAG] = 0;
        nothing[SERIAL] = 0;
        assert!(none(&nothing, &BLANK));
        assert!(none(&[0xff; PARAM_SIZE], &current(0.9, 1.3)));
    }

    #[test]
    fn copy_before_the_ufm() {
        // The UFM alone.
        let calibration = Calibration::new(ufm(1.0), None);
        assert_eq!(calibration.gain(0, 0, 0), Some(1.0));
        assert_eq!(calibration.flash_parts(), (false, false));
        assert!(!calibration.found().gain.flash);
        assert_eq!(calibration.current_factors(), [1099, 1024, 1024]);

        // A copy with both parts is used in place of it.
        let factory = Factory::of(copy(&param(1.1), &current(0.9, 1.1)));
        let calibration = Calibration::new(ufm(1.0), factory);
        assert_eq!(calibration.gain(1, 1, 9), Some(1.1));
        assert_eq!(calibration.flash_parts(), (true, true));
        assert_eq!(calibration.current_factors(), [1099, 922, 1126]);
        let found = calibration.found();
        assert_eq!((found.gain.found, found.gain.flash), (40, true));
        assert!(found.generator.flash && found.multimeter.flash);
        assert_eq!(calibration.serial_number(), Some("CN00000000000000-70"));
        // The record of the UFM is as it was read.
        assert_eq!(calibration.bytes(), &ufm(1.0));
        // Once a page of the copy is erased, its parts are not used,
        // and neither are those of the UFM in their place.
        calibration.retire();
        assert_eq!(calibration.gain(1, 1, 9), None);
        assert_eq!(calibration.flash_parts(), (false, false));
        assert_eq!(calibration.current_factors(), [1024, 1024, 1024]);
        assert_eq!(calibration.serial_number(), None);

        // A copy of the current ranges alone leaves the UFM's gains.
        let factory = Factory::of(copy(&[0xff; PARAM_SIZE], &current(0.9, 1.1)));
        let calibration = Calibration::new(ufm(1.0), factory);
        assert_eq!(calibration.gain(0, 0, 0), Some(1.0));
        assert_eq!(calibration.flash_parts(), (false, true));
        assert_eq!(calibration.current_factors(), [1099, 922, 1126]);
        let found = calibration.found();
        assert!(!found.gain.flash && found.multimeter.flash);

        // A UFM without a `CaliParam`.
        let factory = Factory::of(copy(&param(1.1), &BLANK));
        let calibration = Calibration::new([0; ufm::SIZE], factory);
        assert_eq!(calibration.gain(0, 1, 5), Some(1.1));
        assert_eq!(calibration.generator().gain, 58111);
        let calibration = Calibration::new([0; ufm::SIZE], None);
        assert_eq!(calibration.gain(0, 1, 5), None);
        assert_eq!(calibration.serial_number(), None);
    }
}
