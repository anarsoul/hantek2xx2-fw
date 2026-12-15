//! What is kept in the processor's flash while the device is off: the
//! settings, written when the device is turned off, and what the zero
//! calibration found, written after it. See `docs/storage.md`.
//!
//! It is in four pages that the stock firmware leaves blank, away from
//! what it saves, so that going back to it works. The bootloader is in
//! the same flash and is not write-protected: a write to a wrong address
//! can brick the device. So nothing here takes an address. A page is a
//! number, 0 to 3, `address` makes the address of it and refuses any
//! that is not in the four pages, and nothing but `erase` and `program`
//! writes, both by way of `address`. Keep it so.

use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_stm32::pac;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::awg::{Generator, Wave};
use crate::cursors::{self, Cursors};
use crate::fpga::{self, Coupling, Input, Settings, Slope, Sweep, Trigger};
use crate::println;
use crate::timebase;
use crate::{buzzer, dmm, ui};

/// The first of the pages: the start of what the stock firmware leaves
/// blank after its saved data.
const BASE: u32 = 0x0805_e000;
const PAGE: usize = 0x800;
const PAGES: usize = 4;
const END: u32 = BASE + (PAGE * PAGES) as u32;

// Within the blank area of "Flash layout" in `AGENTS.md`, which ends at
// the stock copy of the calibration, and on whole pages.
const _: () = assert!(BASE >= 0x0805_e000 && END <= 0x0806_f000);
const _: () = assert!(BASE.is_multiple_of(PAGE as u32));

/// The pages of the settings and those of the zero calibration.
const SETTINGS: usize = 0;
const ZERO: usize = 1;

/// The first word of a page that is in use, then a word that counts the
/// pages of its pair as they are taken into use.
const SIGNATURE: u16 = 0x4853;
const HEADER: usize = 4;
/// The high byte of the first word of a record; the low one is the
/// version of what it holds. Then its length in bytes, the bytes, filled
/// up to a word, and the CRC of all that.
const RECORD: u16 = 0xa500;
const LONGEST: usize = 96;

/// After each word, with interrupts off. The stock firmware waits 1 ms,
/// for no reason that is known ("Flash" in `docs/clones.md`); the word
/// is read back here, which tells more.
const WORD_WAIT_US: u32 = 50;
/// Reads of the busy flag before a write is given up: a page erase takes
/// 40 ms at the most.
const PATIENCE: u32 = 2_000_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// A page has something in it that this firmware did not write:
    /// nothing is written.
    Foreign,
    /// The flash did not take a word, or did not get blank.
    Flash,
    /// Another save is going on.
    Busy,
}

/// The address of a word of a page. The one place an address is made.
fn address(page: usize, offset: usize) -> u32 {
    assert!(page < PAGES && offset < PAGE && offset.is_multiple_of(2));
    let address = BASE + (page * PAGE + offset) as u32;
    assert!((BASE..END).contains(&address));
    address
}

fn read(page: usize, offset: usize) -> u16 {
    // SAFETY: an aligned word of the flash, which is always readable.
    unsafe { core::ptr::read_volatile(address(page, offset) as *const u16) }
}

/// Waits for the flash to be done and tells whether it went well.
fn done() -> bool {
    let flash = pac::FLASH;
    let mut left = PATIENCE;
    while flash.sr().read().bsy() && left != 0 {
        left -= 1;
    }
    let sr = flash.sr().read();
    // Written back, the flags are cleared.
    flash.sr().write_value(sr);
    left != 0 && !sr.pgerr() && !sr.wrprterr()
}

/// Lets the flash be written. Programming needs the internal oscillator,
/// which nothing else uses.
fn unlock() {
    pac::RCC.cr().modify(|w| w.set_hsion(true));
    while !pac::RCC.cr().read().hsirdy() {}
    let flash = pac::FLASH;
    if flash.cr().read().lock() {
        flash.keyr().write_value(0x4567_0123);
        flash.keyr().write_value(0xcdef_89ab);
    }
}

fn lock() {
    pac::FLASH.cr().modify(|w| w.set_lock(true));
}

/// Erases a page. Interrupts are off meanwhile, 20 to 40 ms, as the
/// stock firmware has it on one kind of processor; the processor cannot
/// read its program then in any case.
fn erase(page: usize) -> bool {
    let at = address(page, 0);
    let flash = pac::FLASH;
    let ok = cortex_m::interrupt::free(|_| {
        flash.cr().modify(|w| w.set_per(true));
        flash.ar().write(|w| w.set_far(at));
        flash.cr().modify(|w| w.set_strt(true));
        let ok = done();
        flash.cr().modify(|w| w.set_per(false));
        ok
    });
    ok && blank(page, 0)
}

/// Writes a word and reads it back.
fn program(page: usize, offset: usize, word: u16) -> bool {
    let at = address(page, offset);
    let flash = pac::FLASH;
    let ok = cortex_m::interrupt::free(|_| {
        flash.cr().modify(|w| w.set_pg(true));
        // SAFETY: `address` gave it, so it is in the four pages.
        unsafe { core::ptr::write_volatile(at as *mut u16, word) };
        let ok = done();
        flash.cr().modify(|w| w.set_pg(false));
        cortex_m::asm::delay(72 * WORD_WAIT_US);
        ok
    });
    ok && read(page, offset) == word
}

/// Whether a page is blank from `offset` on.
fn blank(page: usize, offset: usize) -> bool {
    (offset..PAGE).step_by(2).all(|o| read(page, o) == 0xffff)
}

/// CRC-16 as of CCITT, a word at a time, low byte first.
fn crc(crc: u16, word: u16) -> u16 {
    word.to_le_bytes().iter().fold(crc, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte) << 8, |crc, _| {
            if crc & 0x8000 != 0 {
                crc << 1 ^ 0x1021
            } else {
                crc << 1
            }
        })
    })
}

/// A record in a page: where its bytes are, how many, and its version.
#[derive(Clone, Copy)]
struct Record {
    page: usize,
    offset: usize,
    len: usize,
    version: u8,
}

impl Record {
    fn copy(&self, to: &mut [u8; LONGEST]) -> usize {
        for (i, pair) in to[..self.len.next_multiple_of(2)].chunks_mut(2).enumerate() {
            pair.copy_from_slice(&read(self.page, self.offset + 2 * i).to_le_bytes());
        }
        self.len
    }
}

#[derive(Clone, Copy)]
enum Page {
    Blank,
    /// One of this firmware: its count, where the next record goes
    /// (`PAGE` if there is no more room, or something is wrong after the
    /// records), and the last good record.
    Ours {
        count: u16,
        free: usize,
        last: Option<Record>,
    },
    Foreign,
}

fn look(page: usize) -> Page {
    if blank(page, 0) {
        return Page::Blank;
    }
    if read(page, 0) != SIGNATURE {
        return Page::Foreign;
    }
    let count = read(page, 2);
    let mut last = None;
    let mut offset = HEADER;
    let free = loop {
        if offset + 6 > PAGE {
            break PAGE;
        }
        let head = read(page, offset);
        if head == 0xffff {
            // What a write that was cut short left is not written over.
            break if blank(page, offset) { offset } else { PAGE };
        }
        let len = usize::from(read(page, offset + 2));
        let end = offset + 4 + len.next_multiple_of(2);
        if head & 0xff00 != RECORD || len > LONGEST || end + 2 > PAGE {
            break PAGE;
        }
        let sum = (offset..end)
            .step_by(2)
            .fold(0xffff, |sum, o| crc(sum, read(page, o)));
        if sum == read(page, end) {
            last = Some(Record {
                page,
                offset: offset + 4,
                len,
                version: head as u8,
            });
        }
        offset = end + 2;
    };
    Page::Ours { count, free, last }
}

/// The two pages of a pair, the one taken into use last first.
fn pair(which: usize) -> [(usize, Page); 2] {
    let pages = [2 * which, 2 * which + 1].map(|page| (page, look(page)));
    match (pages[0].1, pages[1].1) {
        (Page::Ours { count: a, .. }, Page::Ours { count: b, .. })
            if (b.wrapping_sub(a) as i16) > 0 =>
        {
            [pages[1], pages[0]]
        }
        (Page::Ours { .. }, _) => pages,
        (_, Page::Ours { .. }) => [pages[1], pages[0]],
        _ => pages,
    }
}

/// The last record that was saved in a pair of pages.
fn newest(which: usize) -> Option<Record> {
    pair(which).iter().find_map(|(_, page)| match page {
        Page::Ours { last, .. } => *last,
        _ => None,
    })
}

static BUSY: AtomicBool = AtomicBool::new(false);

/// Adds a record to a pair of pages, unless the last one is the same.
/// A page is erased only when the other one is full.
fn save(which: usize, version: u8, bytes: &[u8]) -> Result<bool, Error> {
    if BUSY.swap(true, Ordering::Acquire) {
        return Err(Error::Busy);
    }
    let result = save_locked(which, version, bytes);
    BUSY.store(false, Ordering::Release);
    result
}

fn save_locked(which: usize, version: u8, bytes: &[u8]) -> Result<bool, Error> {
    assert!(bytes.len() <= LONGEST);
    let pages = pair(which);
    if pages.iter().any(|(_, page)| matches!(page, Page::Foreign)) {
        return Err(Error::Foreign);
    }
    if let Some(record) = newest(which) {
        let mut old = [0; LONGEST];
        let len = record.copy(&mut old);
        if record.version == version && old[..len] == *bytes {
            return Ok(false);
        }
    }
    let size = 4 + bytes.len().next_multiple_of(2) + 2;

    unlock();
    let result = (|| {
        let (page, offset) = match pages[0] {
            (page, Page::Ours { free, .. }) if free + size <= PAGE => (page, free),
            (_, newest) => {
                // The other one, or the first if none is in use.
                let (page, state) = match newest {
                    Page::Ours { .. } => pages[1],
                    _ => pages[0],
                };
                if !matches!(state, Page::Blank) && !erase(page) {
                    return Err(Error::Flash);
                }
                let count = match newest {
                    Page::Ours { count, .. } => count.wrapping_add(1),
                    _ => 0,
                };
                if !program(page, 0, SIGNATURE) || !program(page, 2, count) {
                    return Err(Error::Flash);
                }
                (page, HEADER)
            }
        };
        let head = [RECORD | u16::from(version), bytes.len() as u16];
        let words = head.into_iter().chain(
            bytes
                .chunks(2)
                .map(|pair| u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)])),
        );
        let mut sum = 0xffff;
        let mut at = offset;
        for word in words {
            sum = crc(sum, word);
            if !program(page, at, word) {
                return Err(Error::Flash);
            }
            at += 2;
        }
        if !program(page, at, sum) {
            return Err(Error::Flash);
        }
        Ok(true)
    })();
    lock();
    result
}

/// The settings that are saved: those of the scope, and those of the
/// screen and the sound.
#[derive(Clone, Copy)]
pub struct Saved {
    pub settings: Settings,
    /// 1 to 10.
    pub backlight: u8,
    pub sound: bool,
    /// Which set of measurements is shown.
    pub measure: u8,
    /// The channel the keys act on.
    pub channel: u8,
    /// Which of `ui::PERSISTENCE`.
    pub persistence: u8,
    /// The multimeter is on, and not the scope.
    pub meter: bool,
    /// The function of the multimeter: which of `dmm::Function::ALL`.
    pub function: u8,
    /// The screen of the generator is on, and not the scope.
    pub awg: bool,
    /// What the generator is set to, or the test signal of a model
    /// without one.
    pub generator: Generator,
    /// Which cursors are on and where they are; not which of them the
    /// keys move.
    pub cursors: Cursors,
}

/// The version of the record of the settings: another one when what
/// `Saved::bytes` writes changes. A record of another version is not
/// read, and the settings are those of the start.
const SETTINGS_VERSION: u8 = 8;
const SETTINGS_BYTES: usize = 2 * INPUT_BYTES + SCOPE_BYTES + GENERATOR_BYTES;
const INPUT_BYTES: usize = 6;
/// The bytes after those of the inputs, to those of the generator.
const SCOPE_BYTES: usize = 23;
const GENERATOR_BYTES: usize = 16;

impl Saved {
    fn bytes(&self) -> [u8; SETTINGS_BYTES] {
        let s = &self.settings;
        let mut bytes = [0; SETTINGS_BYTES];
        for (input, bytes) in s.channels.iter().zip(bytes.chunks_mut(INPUT_BYTES)) {
            bytes.copy_from_slice(&[
                u8::from(input.on),
                match input.coupling {
                    Coupling::Dc => 0,
                    Coupling::Ac => 1,
                    Coupling::Gnd => 2,
                },
                input.scale,
                input.position as u8,
                input.probe,
                u8::from(input.limit),
            ]);
        }
        let position = s.position.to_le_bytes();
        let cursor_x = self.cursors.x.map(i16::to_le_bytes);
        let generator = &self.generator;
        let frequency = generator.frequency.to_le_bytes();
        let amplitude = generator.amplitude.to_le_bytes();
        let offset = generator.offset.to_le_bytes();
        bytes[2 * INPUT_BYTES + SCOPE_BYTES..].copy_from_slice(&[
            u8::from(self.awg),
            u8::from(generator.output),
            generator.wave.index(),
            frequency[0],
            frequency[1],
            frequency[2],
            frequency[3],
            amplitude[0],
            amplitude[1],
            offset[0],
            offset[1],
            generator.duty,
            generator.symmetry,
            generator.trapezoid[0],
            generator.trapezoid[1],
            generator.trapezoid[2],
        ]);
        bytes[2 * INPUT_BYTES..2 * INPUT_BYTES + SCOPE_BYTES].copy_from_slice(&[
            s.timebase,
            // One byte for the mode: 2 is X-Y.
            if s.xy { 2 } else { u8::from(s.roll) },
            s.trigger.source,
            match s.trigger.slope {
                Slope::Rising => 0,
                Slope::Falling => 1,
                Slope::Either => 2,
            },
            // A single sweep is over when the device is turned on again.
            match s.trigger.sweep {
                Sweep::Auto => 0,
                Sweep::Normal | Sweep::Single => 1,
            },
            s.trigger.level as u8,
            position[0],
            position[1],
            self.backlight,
            u8::from(self.sound),
            self.measure,
            self.channel,
            self.persistence,
            u8::from(self.meter),
            self.function,
            u8::from(s.rate_limit),
            self.cursors.mode.index(),
            cursor_x[0][0],
            cursor_x[0][1],
            cursor_x[1][0],
            cursor_x[1][1],
            self.cursors.y[0] as i8 as u8,
            self.cursors.y[1] as i8 as u8,
        ]);
        bytes
    }

    /// `None` if a value is not one that can be set.
    fn of(bytes: &[u8]) -> Option<Self> {
        let bytes: &[u8; SETTINGS_BYTES] = bytes.try_into().ok()?;
        let flag = |byte: u8| match byte {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        };
        let input = |bytes: &[u8]| {
            let position = bytes[3] as i8;
            Some(Input {
                on: flag(bytes[0])?,
                coupling: match bytes[1] {
                    0 => Coupling::Dc,
                    1 => Coupling::Ac,
                    2 => Coupling::Gnd,
                    _ => return None,
                },
                scale: Some(bytes[2]).filter(|&s| usize::from(s) < fpga::SCALES)?,
                position: Some(position).filter(|p| p.abs() <= fpga::VERTICAL_LIMIT)?,
                probe: Some(bytes[4]).filter(|&p| usize::from(p) < fpga::PROBES.len())?,
                limit: flag(bytes[5])?,
            })
        };
        let channels = [input(&bytes[..INPUT_BYTES])?, input(&bytes[INPUT_BYTES..])?];
        let [
            timebase,
            roll,
            source,
            slope,
            sweep,
            level,
            position_low,
            position_high,
            backlight,
            sound,
            measure,
            channel,
            persistence,
            meter,
            function,
            rate_limit,
            cursor_mode,
            xa_low,
            xa_high,
            xb_low,
            xb_high,
            ya,
            yb,
        ] = bytes[2 * INPUT_BYTES..2 * INPUT_BYTES + SCOPE_BYTES]
        else {
            return None;
        };
        let [
            awg,
            output,
            wave,
            f0,
            f1,
            f2,
            f3,
            a0,
            a1,
            o0,
            o1,
            duty,
            symmetry,
            rise,
            high,
            fall,
        ] = bytes[2 * INPUT_BYTES + SCOPE_BYTES..]
        else {
            return None;
        };
        let generator = Generator {
            output: flag(output)?,
            wave: *Wave::ALL.get(usize::from(wave))?,
            frequency: u32::from_le_bytes([f0, f1, f2, f3]),
            amplitude: u16::from_le_bytes([a0, a1]),
            offset: i16::from_le_bytes([o0, o1]),
            duty,
            symmetry,
            trapezoid: [rise, high, fall],
        };
        generator.valid().then_some(())?;
        let cursors = Cursors {
            mode: *cursors::Mode::ALL.get(usize::from(cursor_mode))?,
            moved: Cursors::START.moved,
            x: [[xa_low, xa_high], [xb_low, xb_high]].map(i16::from_le_bytes),
            y: [ya, yb].map(|y| i16::from(y as i8)),
        };
        cursors.valid().then_some(())?;
        let level = level as i8;
        let position = i16::from_le_bytes([position_low, position_high]);
        let (roll, xy) = match roll {
            2 => (false, true),
            mode => (flag(mode)?, false),
        };
        let good = (channels[0].on || channels[1].on)
            && (!xy || (channels[0].on && channels[1].on))
            && timebase <= timebase::SLOWEST
            && (!roll || timebase >= timebase::SCAN_FROM)
            && source < 2
            && level.abs() <= fpga::LEVEL_LIMIT
            && position.abs() <= fpga::POSITION_LIMIT
            && (1..=ui::BACKLIGHT_STEPS).contains(&backlight)
            && measure < ui::MEASURE_SETS
            && channel < 2
            && usize::from(persistence) < ui::PERSISTENCE.len()
            && usize::from(function) < dmm::Function::ALL.len();
        good.then_some(())?;
        Some(Self {
            settings: Settings {
                channels,
                timebase,
                roll,
                xy,
                trigger: Trigger {
                    source,
                    slope: match slope {
                        0 => Slope::Rising,
                        1 => Slope::Falling,
                        2 => Slope::Either,
                        _ => return None,
                    },
                    sweep: match sweep {
                        0 => Sweep::Auto,
                        1 => Sweep::Normal,
                        _ => return None,
                    },
                    level,
                    force: false,
                },
                position,
                rate_limit: flag(rate_limit)?,
            },
            backlight,
            sound: flag(sound)?,
            measure,
            channel,
            persistence,
            meter: flag(meter)?,
            function,
            awg: flag(awg)?,
            generator,
            cursors,
        })
    }
}

/// What the zero calibration adds to the offset DAC values, as
/// `fpga::Fpga` has it.
pub type ZeroTrim = [[[i16; fpga::SCALES]; 2]; 2];
/// What the zero calibration found of the interleaved sampling, by
/// channel, as `fpga::Fpga` has it: `None` if it was not measured.
pub type Interleave = [Option<[[i16; 2]; 2]>; 2];
/// What is saved of the zero calibration.
#[derive(Clone, Copy)]
pub struct Zero {
    pub trim: ZeroTrim,
    pub interleave: Interleave,
}
const ZERO_VERSION: u8 = 2;
/// Version 1 was the trim alone; a record of it is still read.
const TRIM_VERSION: u8 = 1;
const TRIM_BYTES: usize = 2 * 2 * 2 * fpga::SCALES;
const ZERO_BYTES: usize = TRIM_BYTES + 2 * 2 * 2 * 2;
/// In place of a value of the interleaved sampling that was not
/// measured.
const NOT_MEASURED: i16 = i16::MIN;
const _: () = assert!(ZERO_BYTES <= LONGEST && SETTINGS_BYTES <= LONGEST);

/// What `init` found, for the tasks that start after it.
type Found = (Option<Saved>, Option<Zero>);
static FOUND: Mutex<CriticalSectionRawMutex, Cell<Found>> = Mutex::new(Cell::new((None, None)));

/// Reads what was saved and says on the console what is in the pages.
/// Writes nothing.
pub fn init() {
    for page in 0..PAGES {
        let at = address(page, 0);
        match look(page) {
            Page::Blank => println!("storage: page {:#010x} blank", at),
            Page::Foreign => println!(
                "storage: page {:#010x} has something else in it, nothing will be saved there",
                at
            ),
            Page::Ours { count, free, last } => println!(
                "storage: page {:#010x} number {}, {} bytes used, {}",
                at,
                count,
                free,
                if last.is_some() {
                    "has a record"
                } else {
                    "no good record"
                }
            ),
        }
    }
    let mut bytes = [0; LONGEST];
    let saved = newest(SETTINGS)
        .filter(|record| record.version == SETTINGS_VERSION)
        .and_then(|record| {
            let len = record.copy(&mut bytes);
            Saved::of(&bytes[..len])
        });
    let zero = newest(ZERO)
        .filter(|record| {
            (record.version == ZERO_VERSION && record.len == ZERO_BYTES)
                || (record.version == TRIM_VERSION && record.len == TRIM_BYTES)
        })
        .map(|record| {
            let len = record.copy(&mut bytes);
            let mut values = bytes[..len]
                .chunks(2)
                .map(|pair| i16::from_le_bytes([pair[0], pair[1]]));
            let mut trim: ZeroTrim = [[[0; fpga::SCALES]; 2]; 2];
            for value in trim.iter_mut().flatten().flatten() {
                *value = values.next().unwrap_or(0);
            }
            let mut interleave: Interleave = [None; 2];
            for channel in interleave.iter_mut() {
                let found = [(); 2].map(|_| [(); 2].map(|_| values.next().unwrap_or(NOT_MEASURED)));
                *channel = (!found.as_flattened().contains(&NOT_MEASURED)).then_some(found);
            }
            Zero { trim, interleave }
        });
    println!(
        "storage: settings {}, zero calibration {}",
        if saved.is_some() {
            "read"
        } else {
            "not saved, those of the start"
        },
        if zero.is_some() { "read" } else { "not saved" }
    );
    FOUND.lock(|found| found.set((saved, zero)));
}

/// What is in the four pages, for the remote control: `blank`,
/// `foreign`, or the number of the page in its pair and the bytes used.
pub fn describe(to: &mut impl core::fmt::Write) {
    for page in 0..PAGES {
        let _ = to.write_str(if page == 0 { "" } else { "," });
        let _ = match look(page) {
            Page::Blank => to.write_str("blank"),
            Page::Foreign => to.write_str("foreign"),
            Page::Ours { count, free, .. } => write!(to, "{}:{}", count, free),
        };
    }
}

/// The settings that were saved, `None` if there are none that are good.
pub fn settings() -> Option<Saved> {
    FOUND.lock(|found| found.get().0)
}

/// What the last zero calibration found, if it was saved.
pub fn zero() -> Option<Zero> {
    FOUND.lock(|found| found.get().1)
}

/// Saves the settings as they are now. For the moment before the device
/// is turned off; it takes a few ms, and 40 ms more when a page is full.
pub fn save_settings() {
    let (backlight, measure, channel, persistence) = ui::saved();
    let meter = dmm::status();
    let generator = fpga::generator();
    let saved = Saved {
        awg: generator.on && !meter.on,
        generator: generator.settings,
        cursors: ui::cursors(),
        meter: meter.on,
        function: meter.function.index(),
        settings: fpga::status().settings,
        backlight,
        sound: buzzer::sound(),
        measure,
        channel,
        persistence,
    };
    report("settings", save(SETTINGS, SETTINGS_VERSION, &saved.bytes()));
}

/// Saves what the zero calibration found.
pub fn save_zero(zero: &Zero) {
    let mut bytes = [0; ZERO_BYTES];
    let trim = zero.trim.iter().flatten().flatten().copied();
    let interleave = zero
        .interleave
        .iter()
        .flat_map(|channel| channel.unwrap_or([[NOT_MEASURED; 2]; 2]))
        .flatten();
    for (value, pair) in trim.chain(interleave).zip(bytes.chunks_mut(2)) {
        pair.copy_from_slice(&value.to_le_bytes());
    }
    report("zero calibration", save(ZERO, ZERO_VERSION, &bytes));
}

fn report(what: &str, result: Result<bool, Error>) {
    match result {
        Ok(true) => println!("storage: {} saved", what),
        Ok(false) => println!("storage: {} as saved before", what),
        Err(e) => println!("storage: {} not saved: {:?}", what, e),
    }
}
