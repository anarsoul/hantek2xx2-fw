//! What is kept in the processor's flash while the device is off: the
//! settings, written when the device is turned off, what the zero
//! calibration found, written after it, the tables of the arbitrary
//! waves saved over the remote control, and a copy of the calibration
//! of the factory for a device that has none in the UFM. See
//! `docs/storage.md`.
//!
//! It is in the last fourteen pages of the flash: two for the copy of
//! the calibration of the factory, one for each of the four tables,
//! then four for the settings and four for the zero calibration, of
//! which the first two of each are used and the others kept for later.
//! The bootloader is in the same flash and is not write-protected: a
//! write to a wrong address can brick the device. So nothing here takes
//! an address: a page is a number, 0 to 13, and `flash.rs` alone writes,
//! to those fourteen.
//!
//! Which bytes are what is in `record.rs`, with the rules for adding a
//! setting.

use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::awg::{Generator, Wave};
use crate::calibration::{Factory, PARAM_SIZE};
use crate::cursors::{self, Cursors};
use crate::flash::{self, PAGES, Stock};
use crate::fpga::{self, Coupling, Input, RateLimit, Settings, Slope, Sweep, Trigger, View};
use crate::println;
use crate::record::{
    self, CLOCKS, Halves, LONGEST, NOT_MEASURED, NOT_MEASURED_8, PAGE, Page, RATES, SAVED_RATES,
    Shift,
};
use crate::timebase;
use crate::{buzzer, dmm, ui};

/// The pages of the settings and those of the zero calibration: four
/// each, of which the first two are a pair of `record`, after the four
/// of the tables.
const SETTINGS: usize = 0;
const ZERO: usize = 1;
const EACH: usize = 4;
/// The pair of the copy of the calibration of the factory, which is
/// not one of those of four: pages 0 and 1.
const FACTORY: usize = 2;
const COPY: usize = 2;
/// The tables of the arbitrary waves, a page each, pages 2 to 5.
pub const TABLES: usize = 4;
const _: () = assert!(PAGES == COPY + TABLES + 2 * EACH);

/// The page of the table of `slot`, 0 to 3.
fn table(slot: usize) -> usize {
    assert!(slot < TABLES);
    COPY + slot
}
/// The pages in use, as `SYST:STOR?` lists them.
const USED: usize = 4;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    /// A page has something in it that this firmware did not write:
    /// nothing is written.
    Foreign,
    /// The flash did not take a word, or did not get blank.
    Flash,
    /// Another save is going on.
    Busy,
    /// The flash is smaller than 512 KB, by what the processor says.
    Small,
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
            pair.copy_from_slice(&flash::read(self.page, self.found.offset + 2 * i).to_le_bytes());
        }
        &to[..len]
    }
}

/// The pair of pages of the settings, of the zero calibration or of the
/// copy of the calibration of the factory, as `record` has it: pages 0
/// and 1 of the pair, the first two of the four.
struct Pages(usize);

impl Pages {
    fn page(&self, page: usize) -> usize {
        assert!(page < 2);
        match self.0 {
            FACTORY => page,
            which => COPY + TABLES + EACH * which + page,
        }
    }
}

impl record::Pair for Pages {
    fn read(&self, page: usize, offset: usize) -> u16 {
        flash::read(self.page(page), offset)
    }

    fn erase(&mut self, page: usize) -> bool {
        if self.0 == FACTORY {
            retire_factory();
        }
        flash::erase(self.page(page))
    }

    fn program(&mut self, page: usize, offset: usize, word: u16) -> bool {
        flash::program(self.page(page), offset, word)
    }
}

/// What is in each of the four pages in use, as `record::pages` has it,
/// and their numbers for `flash`. `None` if the flash is too small to
/// have them.
fn look() -> Option<[(usize, Page); USED]> {
    if !flash::present() {
        return None;
    }
    let pairs = [SETTINGS, ZERO].map(|which| record::pages(&Pages(which)));
    Some(core::array::from_fn(|n| {
        let (which, page) = (n / 2, n % 2);
        (Pages(which).page(page), pairs[which][page])
    }))
}

/// The last record that was saved in a pair of pages.
fn newest(which: usize) -> Option<Record> {
    if !flash::present() {
        return None;
    }
    let pages = Pages(which);
    record::newest(&record::order(&pages)).map(|(page, found)| Record {
        page: pages.page(page),
        found,
    })
}

static BUSY: AtomicBool = AtomicBool::new(false);

/// Before a page of the copy of the calibration of the factory is
/// erased: the copy in use, which is read where it is in the flash, may
/// be in it, and a later one may be written to its place. Whichever of
/// the two pages it is: a copy saved or erased is for the next start in
/// any case.
fn retire_factory() {
    if let Some(calibration) = fpga::CALIBRATION.try_get() {
        calibration.retire();
    }
}

/// Adds a record to a pair of pages, unless the last one is the same, or
/// the same with more after it: a later build wrote that, and what it
/// has there stays for it as long as nothing else changes. Which page
/// it goes to is `record::place`.
fn save(which: usize, version: u8, bytes: &[u8]) -> Result<bool, Error> {
    alone(|| save_locked(which, version, bytes))
}

/// Does a write, unless another one is going on.
fn alone<T>(write: impl FnOnce() -> Result<T, Error>) -> Result<T, Error> {
    if BUSY.swap(true, Ordering::Acquire) {
        return Err(Error::Busy);
    }
    let result = write();
    BUSY.store(false, Ordering::Release);
    result
}

/// The number of codes of the table saved in `slot`, 0 to 3; 0 for none,
/// or one that is not good. Reads all of it.
pub fn table_points(slot: usize) -> usize {
    assert!(slot < TABLES);
    if !flash::present() {
        return 0;
    }
    record::table_points(|offset| flash::read(table(slot), offset)).unwrap_or(0)
}

/// The code `n` of the table saved in `slot`, which `table_points` found.
pub fn table_code(slot: usize, n: usize) -> u16 {
    assert!(slot < TABLES);
    record::table_code(|offset| flash::read(table(slot), offset), n)
}

/// Saves a table of `points` codes, which `code` gives, in `slot`, 0 to
/// 3, over what was there, and reads it back.
pub fn save_table(
    slot: usize,
    code: impl Fn(usize) -> u16 + Copy,
    points: usize,
) -> Result<(), Error> {
    assert!(slot < TABLES);
    let result = alone(|| {
        if !flash::present() {
            return Err(Error::Small);
        }
        flash::unlock();
        let done = flash::erase(table(slot))
            && record::table_words(code, points)
                .enumerate()
                .all(|(w, word)| flash::program(table(slot), 2 * w, word));
        flash::lock();
        if done && table_points(slot) == points {
            Ok(())
        } else {
            Err(Error::Flash)
        }
    });
    println!("storage: table {} {:?}", slot + 1, result);
    result
}

/// Erases the table in `slot`, 0 to 3, unless the page is blank already.
pub fn clear_table(slot: usize) -> Result<(), Error> {
    assert!(slot < TABLES);
    let result = alone(|| {
        if !flash::present() {
            return Err(Error::Small);
        }
        if (0..PAGE)
            .step_by(2)
            .all(|o| flash::read(table(slot), o) == 0xffff)
        {
            return Ok(());
        }
        flash::unlock();
        let done = flash::erase(table(slot));
        flash::lock();
        if done { Ok(()) } else { Err(Error::Flash) }
    });
    println!("storage: table {} cleared, {:?}", slot + 1, result);
    result
}

fn save_locked(which: usize, version: u8, bytes: &[u8]) -> Result<bool, Error> {
    assert!(bytes.len() <= LONGEST);
    if !flash::present() {
        return Err(Error::Small);
    }
    let mut pages = Pages(which);
    if record::order(&pages)
        .iter()
        .any(|(_, page)| matches!(page, Page::Foreign))
    {
        return Err(Error::Foreign);
    }
    if let Some(record) = newest(which) {
        let mut old = [0; LONGEST];
        if record.found.version == version && record.copy(&mut old).starts_with(bytes) {
            return Ok(false);
        }
    }
    flash::unlock();
    let done = record::add(&mut pages, version, bytes);
    flash::lock();
    if done { Ok(true) } else { Err(Error::Flash) }
}

const FACTORY_VERSION: u8 = 1;
const _: () = assert!(Factory::SIZE <= LONGEST);

/// The copy of the calibration of the factory that is saved, if it is
/// one that is good, with its bytes where they are in the flash.
pub fn factory() -> Option<Factory<'static>> {
    newest(FACTORY)
        .filter(|record| record.found.version == FACTORY_VERSION)
        .and_then(|record| {
            Factory::of(flash::bytes(
                record.page,
                record.found.offset,
                record.found.len,
            ))
        })
}

/// Saves a copy of the calibration of the factory. It is used from the
/// next start.
pub fn save_factory(factory: &Factory) -> Result<bool, Error> {
    // The record is read where it is in the flash, byte by byte.
    const _: () = assert!(record::HEADER.is_multiple_of(2));
    let result = save(FACTORY, FACTORY_VERSION, factory.bytes());
    report("factory calibration", result);
    result
}

/// Erases the two pages of the copy, whatever they hold, unless they
/// are blank.
pub fn clear_factory() -> Result<(), Error> {
    let result = alone(|| {
        if !flash::present() {
            return Err(Error::Small);
        }
        let pages = Pages(FACTORY);
        let used = |page: usize| {
            (0..PAGE)
                .step_by(2)
                .any(|o| flash::read(pages.page(page), o) != 0xffff)
        };
        retire_factory();
        flash::unlock();
        let done = (0..2).all(|page| !used(page) || flash::erase(pages.page(page)));
        flash::lock();
        if done { Ok(()) } else { Err(Error::Flash) }
    });
    println!("storage: factory calibration cleared, {:?}", result);
    result
}

/// What an older stock firmware left of the calibration of the factory
/// in the flash of the processor, as it is there and not checked:
/// `CaliParam` and the part of the current ranges after it. A part that
/// the image of this firmware has grown over is blank; `None` if both
/// are. See `flash::stock`.
pub fn stock_factory() -> Option<[u8; Factory::SIZE]> {
    let mut bytes = [0xff; Factory::SIZE];
    let (param, current) = bytes.split_at_mut(PARAM_SIZE);
    let read = [
        flash::stock(Stock::Param, param),
        flash::stock(Stock::Current, current),
    ];
    read.contains(&true).then_some(bytes)
}

/// For a device that has no copy saved and whose UFM has not all of the
/// calibration of the factory: takes the parts that it has not,
/// `CaliParam` or the current ranges, of what an older stock firmware
/// left in the flash of the processor, if they are there and good, and
/// saves them as the copy. A part that the UFM has is left blank in it.
/// What was saved is what is given: nothing if the flash did not take
/// it.
pub fn import_factory(param: bool, current: bool) -> Option<Factory<'static>> {
    if !param && !current {
        return None;
    }
    let wanted = [
        (param, Stock::Param, "CaliParam"),
        (current, Stock::Current, "the current ranges"),
    ];
    for (_, part, name) in wanted.into_iter().filter(|(wanted, ..)| *wanted) {
        if flash::covered(part) {
            println!(
                "storage: the image ends at {:#010x}, over the place of {} of the stock firmware: not read",
                flash::image_end(),
                name
            );
        }
    }
    let mut bytes = stock_factory()?;
    if !param {
        bytes[..PARAM_SIZE].fill(0xff);
    }
    if !current {
        bytes[PARAM_SIZE..].fill(0xff);
    }
    let Some(found) = Factory::of(&bytes) else {
        println!("storage: no factory calibration of the stock firmware in the flash");
        return None;
    };
    println!(
        "storage: factory calibration of the stock firmware found in the flash: CaliParam {}, current ranges {}",
        found.has_param(),
        found.has_current()
    );
    save_factory(&found).ok().and_then(|_| factory())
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
    /// The open gateware is loaded at start.
    pub gateware: bool,
    /// Which of `ui::BACKLIGHT_TIMES`.
    pub backlight_timer: u8,
    /// Which of `ui::POWER_OFF_TIMES`.
    pub auto_off: u8,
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
        gateware: false,
        backlight_timer: 0,
        auto_off: 0,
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
            gateware: u8::from(self.gateware),
            backlight_timer: self.backlight_timer,
            auto_off: self.auto_off,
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
        // the cursors. The table of `SOUR:ARB:DATA` is gone after the
        // device was off: a square wave in its place, at no more than its
        // highest frequency, so that the rest is kept. A wave that is
        // there keeps its frequency, and its check.
        let generator = Wave::ALL
            .get(usize::from(r.wave))
            .map(|&wave| {
                if crate::arbitrary::there(wave) {
                    (wave, r.frequency)
                } else {
                    (Wave::Square, r.frequency.min(Wave::Square.max_frequency()))
                }
            })
            .map(|(wave, frequency)| Generator {
                output: r.output == 1,
                wave,
                frequency,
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
            gateware: flag(r.gateware).unwrap_or(start.gateware),
            backlight_timer: if usize::from(r.backlight_timer) < ui::BACKLIGHT_TIMES.len() {
                r.backlight_timer
            } else {
                start.backlight_timer
            },
            auto_off: if usize::from(r.auto_off) < ui::POWER_OFF_TIMES.len() {
                r.auto_off
            } else {
                start.auto_off
            },
        }
    }
}

/// What the zero calibration found of the interleaved sampling, by
/// channel and sample rate, as `fpga::Fpga` has it: `None` if it was not
/// measured.
pub type Interleave = [Option<[Halves; RATES]>; 2];
/// By channel mode, channel and V/div, as `fpga::Fpga` has it.
pub type ByScale<T> = [[[T; fpga::SCALES]; 2]; 2];
/// What is saved of the zero calibration, in a record of its own, which a
/// change of the settings does not touch: `record::Zero`, where the
/// fields are told.
#[derive(Clone, Copy)]
pub struct Zero {
    pub middle: ByScale<u16>,
    pub span: ByScale<i8>,
    /// By channel mode and channel.
    pub gnd: [[i8; 2]; 2],
    pub interleave: Interleave,
    /// The supply that `middle` is for: `Some(true)` external power,
    /// `Some(false)` the battery, `None` not known (a record of an older
    /// build, or nothing measured).
    pub power: Option<bool>,
    /// By channel, what the middle changes by on external power, from
    /// that on the battery, in offset DAC steps; `None` if it was not
    /// measured.
    pub shift: [Option<i8>; 2],
    /// By channel mode, channel and fast clock, `Shift::NOT_MEASURED` if
    /// it was not measured.
    pub clock: ByClock,
    /// By channel mode, channel and fast clock, in tenths of a count:
    /// what the samples with coupling GND are higher than at 10 MHz.
    /// `NOT_MEASURED_8` if it was not measured.
    pub gnd_clock: [[[i8; CLOCKS]; 2]; 2],
    /// By channel and sample rate of `record::SAVED_RATES`, in tenths of
    /// a count: what the samples with coupling GND are higher with the
    /// interleaved sampling than without it at the same clock.
    /// `NOT_MEASURED_8` if it was not measured.
    pub gnd_interleave: [[i8; SAVED_RATES]; 2],
}
/// By channel mode, channel and fast clock of the FPGA, as `fpga::Fpga`
/// has it.
pub type ByClock = [[[Shift; CLOCKS]; 2]; 2];
const ZERO_VERSION: u8 = 4;
const _: () = assert!(fpga::SCALES == record::SCALES && RateLimit::ALL.len() == RATES);

impl Zero {
    /// Nothing measured.
    pub const NONE: Self = Self {
        middle: [[[0; fpga::SCALES]; 2]; 2],
        span: [[[NOT_MEASURED_8; fpga::SCALES]; 2]; 2],
        gnd: [[NOT_MEASURED_8; 2]; 2],
        interleave: [None; 2],
        power: None,
        shift: [None; 2],
        clock: [[[Shift::NOT_MEASURED; CLOCKS]; 2]; 2],
        gnd_clock: [[[NOT_MEASURED_8; CLOCKS]; 2]; 2],
        gnd_interleave: [[NOT_MEASURED_8; SAVED_RATES]; 2],
    };
    const HALVES_NOT_MEASURED: [Halves; SAVED_RATES] = [Halves {
        difference: NOT_MEASURED,
        mean: [0; record::SCALES],
    }; SAVED_RATES];
    /// What is not in a record.
    const NOTHING: record::Zero = record::Zero {
        middle: Self::NONE.middle,
        span: Self::NONE.span,
        gnd: Self::NONE.gnd,
        halves: [Self::HALVES_NOT_MEASURED; 2],
        power: record::POWER_UNKNOWN,
        shift: [NOT_MEASURED_8; 2],
        clock: Self::NONE.clock,
        gnd_clock: Self::NONE.gnd_clock,
        gnd_interleave: Self::NONE.gnd_interleave,
    };

    fn record(&self) -> record::Zero {
        record::Zero {
            middle: self.middle,
            span: self.span,
            gnd: self.gnd,
            // 250 MS/s, the first, has what 200 MS/s has.
            halves: self.interleave.map(|channel| {
                channel.map_or(Self::HALVES_NOT_MEASURED, |rates| {
                    core::array::from_fn(|i| rates[i + 1])
                })
            }),
            power: match self.power {
                Some(true) => record::POWER_EXTERNAL,
                Some(false) => record::POWER_BATTERY,
                None => record::POWER_UNKNOWN,
            },
            shift: self.shift.map(|s| s.unwrap_or(NOT_MEASURED_8)),
            clock: self.clock,
            gnd_clock: self.gnd_clock,
            gnd_interleave: self.gnd_interleave,
        }
    }

    fn of(bytes: &[u8]) -> Self {
        let r = record::Zero::read(bytes, &Self::NOTHING);
        Self {
            middle: r.middle,
            span: r.span,
            gnd: r.gnd,
            interleave: r.halves.map(|halves| {
                halves
                    .iter()
                    .all(|h| h.difference != NOT_MEASURED)
                    .then(|| core::array::from_fn(|i| halves[i.max(1) - 1]))
            }),
            power: match r.power {
                record::POWER_EXTERNAL => Some(true),
                record::POWER_BATTERY => Some(false),
                _ => None,
            },
            shift: r.shift.map(|s| (s != NOT_MEASURED_8).then_some(s)),
            clock: r.clock,
            gnd_clock: r.gnd_clock,
            gnd_interleave: r.gnd_interleave,
        }
    }

    /// Whether anything was measured.
    pub fn any(&self) -> bool {
        self.middle.iter().flatten().flatten().any(|&m| m != 0)
    }
}

/// What `init` found, for the tasks that start after it.
/// The settings, read once at start. The zero calibration is not kept
/// here: it is read from the flash when it is asked for, so that RAM has
/// no copy of it for the rest of the time.
static FOUND: Mutex<CriticalSectionRawMutex, Cell<Option<Saved>>> = Mutex::new(Cell::new(None));

/// The last record of the zero calibration, and whether the last one is
/// of an older version, which is not read: those of versions 1 and 2
/// were added to the values of the stock self-calibration, which are not
/// used any more.
fn read_zero() -> (Option<Zero>, bool) {
    let mut bytes = [0; LONGEST];
    let last = newest(ZERO);
    let older = last.is_some_and(|record| record.found.version < ZERO_VERSION);
    let zero = last
        .filter(|record| record.found.version == ZERO_VERSION)
        .map(|record| Zero::of(record.copy(&mut bytes)));
    (zero, older)
}

/// Reads what was saved and says on the console what is in the pages.
/// Writes nothing.
pub fn init() {
    let Some(pages) = look() else {
        println!(
            "storage: the flash has {} KB, not 512: nothing is read or saved",
            flash::size_kb()
        );
        return;
    };
    for slot in 0..TABLES {
        match table_points(slot) {
            0 => println!("storage: table {} none, its shape", slot + 1),
            points => println!("storage: table {} of {} codes", slot + 1, points),
        }
    }
    for (page, state) in pages {
        let at = flash::address(page, 0);
        match state {
            Page::Blank => println!("storage: page {:#010x} blank", at),
            Page::Damaged => println!(
                "storage: page {:#010x} cut short, erased when a record goes there",
                at
            ),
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
    let (zero, older) = read_zero();
    println!(
        "storage: settings {}, zero calibration {}",
        if saved.is_some() {
            "read"
        } else {
            "not saved, those of the start"
        },
        match (zero.is_some(), older) {
            (true, _) => "read",
            (false, true) => "of an older build, not used",
            (false, false) => "not saved",
        }
    );
    FOUND.lock(|found| found.set(saved));
}

/// What is in the four pages in use, for the remote control: `blank`,
/// `damaged`, `foreign`, or the number of the page in its pair and the
/// bytes used; `absent` for each if the flash is too small to have them.
pub fn describe(to: &mut impl core::fmt::Write) {
    let Some(pages) = look() else {
        for n in 0..USED {
            let _ = to.write_str(if n == 0 { "absent" } else { ",absent" });
        }
        return;
    };
    for (n, (_, state)) in pages.into_iter().enumerate() {
        let _ = to.write_str(if n == 0 { "" } else { "," });
        let _ = match state {
            Page::Blank => to.write_str("blank"),
            Page::Damaged => to.write_str("damaged"),
            Page::Foreign => to.write_str("foreign"),
            Page::Ours { count, free, .. } => write!(to, "{}:{}", count, free),
        };
    }
}

/// The settings that were saved, `None` if there are none that are good.
pub fn settings() -> Option<Saved> {
    FOUND.lock(|found| found.get())
}

/// What the last zero calibration found, if it was saved: read from the
/// flash.
pub fn zero() -> Option<Zero> {
    read_zero().0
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
        gateware: crate::gateware::wanted(),
        backlight_timer: ui::backlight_timer(),
        auto_off: ui::auto_off(),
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A saved wave that is not there after the start, the arbitrary one
    /// without a table, at a frequency a square wave cannot have: the
    /// square wave at its highest, and the rest of the generator as
    /// saved. `Arb 1` to `Arb 4` are always there.
    #[test]
    fn wave_not_there() {
        let mut saved = Saved::START;
        saved.generator = Generator {
            wave: Wave::Arbitrary,
            frequency: 20_000_000,
            amplitude: 500,
            offset: -300,
            duty: 30,
            output: true,
            ..Generator::START
        };
        let loaded = Saved::of(&saved.record().bytes()).generator;
        assert_eq!(
            loaded,
            Generator {
                wave: Wave::Square,
                frequency: Wave::Square.max_frequency(),
                ..saved.generator
            }
        );
        saved.generator.wave = Wave::Stock2;
        assert_eq!(
            Saved::of(&saved.record().bytes()).generator,
            saved.generator
        );
    }

    /// Off with a record of an older build, which ends before it, and with
    /// a value that is neither.
    #[test]
    fn gateware() {
        let mut saved = Saved::START;
        assert!(!saved.gateware);
        saved.gateware = true;
        let mut record = saved.record();
        let bytes = record.bytes();
        assert!(Saved::of(&bytes).gateware);
        // Without the fields that came with it or after it.
        assert!(!Saved::of(&bytes[..bytes.len() - 3]).gateware);
        record.gateware = 2;
        assert!(!Saved::of(&record.bytes()).gateware);
    }

    /// `Off` with a record of an older build, and with a number that no
    /// time has.
    #[test]
    fn idle_times() {
        let times = |bytes: &[u8]| {
            let saved = Saved::of(bytes);
            (saved.backlight_timer, saved.auto_off)
        };
        let mut saved = Saved::START;
        assert_eq!((saved.backlight_timer, saved.auto_off), (0, 0));
        let last = (
            ui::BACKLIGHT_TIMES.len() as u8 - 1,
            ui::POWER_OFF_TIMES.len() as u8 - 1,
        );
        (saved.backlight_timer, saved.auto_off) = last;
        let bytes = saved.record().bytes();
        assert_eq!(times(&bytes), last);
        assert_eq!(times(&bytes[..bytes.len() - 1]), (last.0, 0));
        assert_eq!(times(&bytes[..bytes.len() - 2]), (0, 0));
        saved.backlight_timer += 1;
        saved.auto_off += 1;
        assert_eq!(times(&saved.record().bytes()), (0, 0));
    }

    /// A wave that is there, at a frequency it cannot have: the
    /// generator of `START`, as for any value that cannot be set.
    #[test]
    fn frequency_too_high() {
        let mut saved = Saved::START;
        saved.generator = Generator {
            wave: Wave::Sine,
            frequency: 40_000_000,
            amplitude: 500,
            ..Generator::START
        };
        let loaded = Saved::of(&saved.record().bytes()).generator;
        assert_eq!(loaded, Generator::START);
    }
}
