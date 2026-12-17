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
//!
//! Which bytes are what is in `record.rs`, with the rules for adding a
//! setting.

use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_stm32::pac;
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::awg::{Generator, Wave};
use crate::cursors::{self, Cursors};
use crate::fpga::{self, Coupling, Input, RateLimit, Settings, Slope, Sweep, Trigger, View};
use crate::println;
use crate::record::{self, HEADER, Halves, LONGEST, NOT_MEASURED, PAGE, Page, RATES, SIGNATURE};
use crate::timebase;
use crate::{buzzer, dmm, ui};

/// The first of the pages: the start of what the stock firmware leaves
/// blank after its saved data.
const BASE: u32 = 0x0805_e000;
const PAGES: usize = 4;
const END: u32 = BASE + (PAGE * PAGES) as u32;

// Within the blank area of "Flash layout" in `AGENTS.md`, which ends at
// the stock copy of the calibration, and on whole pages.
const _: () = assert!(BASE >= 0x0805_e000 && END <= 0x0806_f000);
const _: () = assert!(BASE.is_multiple_of(PAGE as u32));

/// The pages of the settings and those of the zero calibration.
const SETTINGS: usize = 0;
const ZERO: usize = 1;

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

/// A record in the flash: the page, and where it is there.
#[derive(Clone, Copy)]
struct Record {
    page: usize,
    found: record::Found,
}

impl Record {
    /// Its bytes, of which it has no more than `LONGEST`.
    fn copy<'a>(&self, to: &'a mut [u8; LONGEST]) -> &'a [u8] {
        let len = self.found.len;
        for (i, pair) in to[..len.next_multiple_of(2)].chunks_mut(2).enumerate() {
            pair.copy_from_slice(&read(self.page, self.found.offset + 2 * i).to_le_bytes());
        }
        &to[..len]
    }
}

fn look(page: usize) -> Page {
    record::look(|offset| read(page, offset))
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
    pair(which).iter().find_map(|&(page, state)| match state {
        Page::Ours { last, .. } => last.map(|found| Record { page, found }),
        _ => None,
    })
}

static BUSY: AtomicBool = AtomicBool::new(false);

/// Adds a record to a pair of pages, unless the last one is the same, or
/// the same with more after it: a later build wrote that, and what it
/// has there stays for it as long as nothing else changes. A page is
/// erased only when the other one is full.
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
        if record.found.version == version && record.copy(&mut old).starts_with(bytes) {
            return Ok(false);
        }
    }
    let size = record::size(bytes.len());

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
        for (i, word) in record::words(version, bytes).enumerate() {
            if !program(page, offset + 2 * i, word) {
                return Err(Error::Flash);
            }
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

/// The version of the record of the settings. A new setting is not a new
/// version: see the rules at `record::Settings`. A record of another
/// version is not read.
const SETTINGS_VERSION: u8 = 8;

fn flag(byte: u8) -> Option<bool> {
    match byte {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

impl Saved {
    /// What a setting is that is not in the record, or has a value there
    /// that cannot be set: as it is at start with nothing saved.
    const START: Self = Self {
        settings: Settings::START,
        backlight: ui::BACKLIGHT_STEPS,
        sound: true,
        measure: 0,
        channel: 0,
        persistence: 0,
        meter: false,
        function: 0,
        awg: false,
        generator: Generator::START,
        cursors: Cursors::START,
    };

    fn record(&self) -> record::Settings {
        let s = &self.settings;
        let generator = &self.generator;
        record::Settings {
            channels: s.channels.map(|input| record::Input {
                on: u8::from(input.on),
                coupling: match input.coupling {
                    Coupling::Dc => 0,
                    Coupling::Ac => 1,
                    Coupling::Gnd => 2,
                },
                scale: input.scale,
                position: input.position,
                probe: input.probe,
                limit: u8::from(input.limit),
            }),
            timebase: s.timebase,
            mode: match s.view {
                View::Yt => 0,
                View::Roll => 1,
                View::Xy => 2,
                View::Fft => 3,
            },
            source: s.trigger.source,
            slope: match s.trigger.slope {
                Slope::Rising => 0,
                Slope::Falling => 1,
                Slope::Either => 2,
            },
            // A single sweep is over when the device is turned on again.
            sweep: match s.trigger.sweep {
                Sweep::Auto => 0,
                Sweep::Normal | Sweep::Single => 1,
            },
            level: s.trigger.level,
            position: s.position,
            backlight: self.backlight,
            sound: u8::from(self.sound),
            measure: self.measure,
            channel: self.channel,
            persistence: self.persistence,
            meter: u8::from(self.meter),
            function: self.function,
            rate_limit: s.rate_limit.index(),
            cursor_mode: self.cursors.mode.index(),
            cursor_x: self.cursors.x,
            cursor_y: self.cursors.y.map(|y| y as i8),
            awg: u8::from(self.awg),
            output: u8::from(generator.output),
            wave: generator.wave.index(),
            frequency: generator.frequency,
            amplitude: generator.amplitude,
            offset: generator.offset,
            duty: generator.duty,
            symmetry: generator.symmetry,
            trapezoid: generator.trapezoid,
            frequency_scale: u8::from(s.log_frequency),
            fft_window: s.fft_window.index(),
            fft_average: s.fft_average,
            interleave: u8::from(s.interleave),
            fft_reference: s.fft_reference,
            fft_scale: s.fft_scale,
        }
    }

    /// The settings of a record. A value that cannot be set is the one
    /// of `START`, and no other is lost for it.
    fn of(bytes: &[u8]) -> Self {
        let start = Self::START;
        let r = record::Settings::read(bytes, &start.record());
        let mut channels = start.settings.channels;
        for (input, r) in channels.iter_mut().zip(&r.channels) {
            *input = Input {
                on: flag(r.on).unwrap_or(input.on),
                coupling: match r.coupling {
                    0 => Coupling::Dc,
                    1 => Coupling::Ac,
                    2 => Coupling::Gnd,
                    _ => input.coupling,
                },
                scale: if usize::from(r.scale) < fpga::SCALES {
                    r.scale
                } else {
                    input.scale
                },
                position: if r.position.unsigned_abs() <= fpga::VERTICAL_LIMIT as u8 {
                    r.position
                } else {
                    input.position
                },
                probe: if usize::from(r.probe) < fpga::PROBES.len() {
                    r.probe
                } else {
                    input.probe
                },
                limit: flag(r.limit).unwrap_or(input.limit),
            };
        }
        // One of them is on at all times.
        channels[0].on |= !channels[1].on;
        let timebase = if r.timebase <= timebase::SLOWEST {
            r.timebase
        } else {
            start.settings.timebase
        };
        let trigger = start.settings.trigger;
        let settings = Settings {
            channels,
            timebase,
            view: match r.mode {
                1 if timebase >= timebase::SCAN_FROM => View::Roll,
                2 if channels[0].on && channels[1].on => View::Xy,
                3 if channels[0].on != channels[1].on => View::Fft,
                _ => View::Yt,
            },
            trigger: Trigger {
                source: if r.source < 2 {
                    r.source
                } else {
                    trigger.source
                },
                slope: match r.slope {
                    0 => Slope::Rising,
                    1 => Slope::Falling,
                    2 => Slope::Either,
                    _ => trigger.slope,
                },
                sweep: match r.sweep {
                    0 => Sweep::Auto,
                    1 => Sweep::Normal,
                    _ => trigger.sweep,
                },
                level: if r.level.unsigned_abs() <= fpga::LEVEL_LIMIT as u8 {
                    r.level
                } else {
                    trigger.level
                },
                force: false,
            },
            position: if r.position.unsigned_abs() <= fpga::POSITION_LIMIT as u16 {
                r.position
            } else {
                start.settings.position
            },
            rate_limit: RateLimit::from_index(r.rate_limit).unwrap_or(start.settings.rate_limit),
            log_frequency: flag(r.frequency_scale).unwrap_or(start.settings.log_frequency),
            fft_window: crate::fft::Window::from_index(r.fft_window)
                .unwrap_or(start.settings.fft_window),
            fft_average: if crate::fft::AVERAGES.contains(&r.fft_average) {
                r.fft_average
            } else {
                start.settings.fft_average
            },
            interleave: flag(r.interleave).unwrap_or(start.settings.interleave),
            fft_reference: if (crate::fft::REFERENCE_LOWEST..=crate::fft::REFERENCE_HIGHEST)
                .contains(&r.fft_reference)
            {
                r.fft_reference
            } else {
                start.settings.fft_reference
            },
            fft_scale: if crate::fft::SCALES.contains(&r.fft_scale) {
                r.fft_scale
            } else {
                start.settings.fft_scale
            },
        };
        // The numbers of the generator go together, and so do those of
        // the cursors.
        let generator = Wave::ALL
            .get(usize::from(r.wave))
            .map(|&wave| Generator {
                output: r.output == 1,
                wave,
                frequency: r.frequency,
                amplitude: r.amplitude,
                offset: r.offset,
                duty: r.duty,
                symmetry: r.symmetry,
                trapezoid: r.trapezoid,
            })
            .filter(Generator::valid)
            .unwrap_or(start.generator);
        let cursors = cursors::Mode::ALL
            .get(usize::from(r.cursor_mode))
            .map(|&mode| Cursors {
                mode,
                moved: start.cursors.moved,
                x: r.cursor_x,
                y: r.cursor_y.map(i16::from),
            })
            .filter(Cursors::valid)
            .unwrap_or(start.cursors);
        Self {
            settings,
            backlight: if (1..=ui::BACKLIGHT_STEPS).contains(&r.backlight) {
                r.backlight
            } else {
                start.backlight
            },
            sound: flag(r.sound).unwrap_or(start.sound),
            measure: if r.measure < ui::MEASURE_SETS {
                r.measure
            } else {
                start.measure
            },
            channel: if r.channel < 2 {
                r.channel
            } else {
                start.channel
            },
            persistence: if usize::from(r.persistence) < ui::PERSISTENCE.len() {
                r.persistence
            } else {
                start.persistence
            },
            meter: flag(r.meter).unwrap_or(start.meter),
            function: if usize::from(r.function) < dmm::Function::ALL.len() {
                r.function
            } else {
                start.function
            },
            awg: flag(r.awg).unwrap_or(start.awg),
            generator,
            cursors,
        }
    }
}

/// What the zero calibration adds to the offset DAC values, as
/// `fpga::Fpga` has it.
pub type ZeroTrim = [[[i16; fpga::SCALES]; 2]; 2];
/// What the zero calibration found of the interleaved sampling, by
/// channel and sample rate, as `fpga::Fpga` has it: `None` if it was not
/// measured.
pub type Interleave = [Option<[Halves; RATES]>; 2];
/// What is saved of the zero calibration, in a record of its own, which a
/// change of the settings does not touch: `record::Zero`.
#[derive(Clone, Copy)]
pub struct Zero {
    pub trim: ZeroTrim,
    pub interleave: Interleave,
}
const ZERO_VERSION: u8 = 2;
/// Version 1 was the trim alone; a record of it is still read.
const TRIM_VERSION: u8 = 1;
const _: () = assert!(fpga::SCALES == record::SCALES && RateLimit::ALL.len() == RATES);

impl Zero {
    const HALVES_NOT_MEASURED: [Halves; RATES] = [Halves {
        difference: NOT_MEASURED,
        mean: [0; record::SCALES],
    }; RATES];
    /// What is not in a record.
    const NOTHING: record::Zero = record::Zero {
        trim: [[[0; record::SCALES]; 2]; 2],
        pairs: [[[NOT_MEASURED; 2]; 2]; 2],
        halves: [Self::HALVES_NOT_MEASURED; 2],
    };

    fn record(&self) -> record::Zero {
        let scale = usize::from(Settings::START.channels[0].scale);
        record::Zero {
            trim: self.trim,
            pairs: self.interleave.map(|channel| {
                channel.map_or([[NOT_MEASURED; 2]; 2], |found| {
                    [found[0].pair(scale), found[1].pair(scale)]
                })
            }),
            halves: self
                .interleave
                .map(|channel| channel.unwrap_or(Self::HALVES_NOT_MEASURED)),
        }
    }

    /// Of a record of an older build, which has two sample rates at one
    /// V/div, the first value is for 250 MS/s and the second for all
    /// others, as that build used them.
    fn of(bytes: &[u8]) -> Self {
        let r = record::Zero::read(bytes, &Self::NOTHING);
        let mut interleave: Interleave = [None; 2];
        for (ch, found) in interleave.iter_mut().enumerate() {
            let halves = r.halves[ch];
            *found = if halves.iter().all(|h| h.difference != NOT_MEASURED) {
                Some(halves)
            } else {
                let [first, other] = r.pairs[ch].map(Halves::of_pair);
                first
                    .zip(other)
                    .map(|(first, other)| [first, other, other, other])
            };
        }
        Self {
            trim: r.trim,
            interleave,
        }
    }
}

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
        .filter(|record| record.found.version == SETTINGS_VERSION)
        .map(|record| Saved::of(record.copy(&mut bytes)));
    let zero = newest(ZERO)
        .filter(|record| {
            matches!(record.found.version, TRIM_VERSION | ZERO_VERSION)
                && record.found.len >= record::ZERO_LEAST
        })
        .map(|record| Zero::of(record.copy(&mut bytes)));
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
    report(
        "settings",
        save(SETTINGS, SETTINGS_VERSION, &saved.record().bytes()),
    );
}

/// Saves what the zero calibration found.
pub fn save_zero(zero: &Zero) {
    report(
        "zero calibration",
        save(ZERO, ZERO_VERSION, &zero.record().bytes()),
    );
}

fn report(what: &str, result: Result<bool, Error>) {
    match result {
        Ok(true) => println!("storage: {} saved", what),
        Ok(false) => println!("storage: {} as saved before", what),
        Err(e) => println!("storage: {} not saved: {:?}", what, e),
    }
}
