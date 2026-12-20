//! The tables of the arbitrary waves of the generator: the one loaded
//! over the remote control (`SOUR:ARB:DATA`), kept in RAM until the
//! device is off, and the four slots of `Arb 1` to `Arb 4`. A slot plays
//! the table that was saved in it (`save`), in the flash by `storage`,
//! or its shape made by `awg::slot_sample` if it holds none. The
//! arithmetic is in `awg.rs`; `fpga` sends the samples made here, and
//! the screen draws them.

use core::cell::RefCell;

use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::awg::{self, Generator, Wave};
use crate::storage;

/// The slots, `Arb 1` to `Arb 4`.
pub const SLOTS: usize = storage::TABLES;
/// What `Table::slots` has for a slot that was not read yet: 0, so that
/// `TABLE` starts all zero and stays out of `.data`.
const NOT_READ: u16 = 0;

/// The table loaded over the remote control.
struct Table {
    codes: [u16; *awg::POINTS.end()],
    /// How many of `codes` there are; 0 for none.
    points: usize,
    /// One more after each table, or none, that was loaded, and after
    /// each change of a slot: so that the screen draws the picture again.
    revision: u32,
    /// One more than the number of codes of the table saved in each
    /// slot, 1 for none, as `storage` read it once: the flash is not read
    /// through for each sample. `NOT_READ` before.
    slots: [u16; SLOTS],
}

static TABLE: Mutex<CriticalSectionRawMutex, RefCell<Table>> = Mutex::new(RefCell::new(Table {
    codes: [0; *awg::POINTS.end()],
    points: 0,
    revision: 0,
    slots: [NOT_READ; SLOTS],
}));

/// The number of codes of the table saved in `slot`, 0 to 3; 0 if it
/// holds none and plays its shape.
pub fn slot_points(slot: usize) -> usize {
    let known = TABLE.lock(|table| table.borrow().slots[slot]);
    if known != NOT_READ {
        return usize::from(known - 1);
    }
    let points = storage::table_points(slot);
    set_slot(slot, points);
    points
}

/// The code `n` of the table saved in `slot`, 0 to 3, which
/// `slot_points` counts; read from the flash.
pub fn slot_code(slot: usize, n: usize) -> u16 {
    storage::table_code(slot, n)
}

/// The code `n` of the `awg::SAMPLES` that the shape of `slot`, 0 to 3,
/// is read as when it holds no table (`SOUR:ARB:DATA? <slot>`): the one
/// nearest to the sample, made here and kept nowhere.
pub fn shape_code(slot: usize, n: usize) -> u16 {
    awg::sample_code(awg::slot_sample(slot, n))
}

/// What a slot holds now, and the picture is drawn again.
fn set_slot(slot: usize, points: usize) {
    TABLE.lock(|table| {
        let mut table = table.borrow_mut();
        table.slots[slot] = points as u16 + 1;
        table.revision = table.revision.wrapping_add(1);
    });
}

/// Reads what a slot holds after a write, which may have failed half
/// way.
fn reread(slot: usize) {
    TABLE.lock(|table| table.borrow_mut().slots[slot] = NOT_READ);
    slot_points(slot);
}

/// What went wrong with a slot.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SlotError {
    /// No table to save, or none in the slot to load.
    Empty,
    /// The flash did not take it.
    Flash,
}

/// Saves the loaded table in `slot`, 0 to 3, which plays it from then
/// on. Its number of codes.
pub fn save(slot: usize) -> Result<usize, SlotError> {
    let points = points();
    if points == 0 {
        return Err(SlotError::Empty);
    }
    let result = storage::save_table(slot, code, points);
    reread(slot);
    result.map(|()| points).map_err(|_| SlotError::Flash)
}

/// Erases the table of `slot`, 0 to 3, which plays its shape again.
pub fn erase(slot: usize) -> Result<(), SlotError> {
    let result = storage::clear_table(slot);
    reread(slot);
    result.map_err(|_| SlotError::Flash)
}

/// Makes the table saved in `slot`, 0 to 3, the loaded one. Its number
/// of codes.
pub fn load(slot: usize) -> Result<usize, SlotError> {
    let points = slot_points(slot);
    if points == 0 {
        return Err(SlotError::Empty);
    }
    for n in 0..points {
        let code = storage::table_code(slot, n);
        TABLE.lock(|table| table.borrow_mut().codes[n] = code);
    }
    TABLE.lock(|table| {
        let mut table = table.borrow_mut();
        table.points = points;
        table.revision = table.revision.wrapping_add(1);
    });
    Ok(points)
}

/// Whether the wave can be put out: the arbitrary one has a table. The
/// others always can.
pub fn there(wave: Wave) -> bool {
    wave != Wave::Arbitrary || points() > 0
}

/// The sample `i` of the period, from `-32767` to `32767`, of any wave.
pub fn sample(generator: &Generator, i: usize) -> i16 {
    match generator.wave {
        Wave::Arbitrary => TABLE.lock(|table| {
            let table = table.borrow();
            awg::table_sample(&table.codes[..table.points], i)
        }),
        wave => match wave.stock_slot() {
            Some(slot) => match slot_points(slot) {
                0 => awg::slot_sample(slot, i),
                points => awg::code_sample(storage::table_code(slot, awg::table_point(points, i))),
            },
            None => generator.sample(i),
        },
    }
}

/// How many codes the loaded table has; 0 if there is none.
pub fn points() -> usize {
    TABLE.lock(|table| table.borrow().points)
}

/// Changes with every table that is loaded, or emptied.
pub fn revision() -> u32 {
    TABLE.lock(|table| table.borrow().revision)
}

/// The code `n` of the loaded table.
pub fn code(n: usize) -> u16 {
    TABLE.lock(|table| table.borrow().codes[n])
}

/// What went wrong with a table that was sent.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// Not a whole number of codes, or fewer or more than `awg::POINTS`.
    Length,
    /// A code above `awg::CODE_MAX`.
    Code,
    /// Fewer bytes came than the block said.
    Short,
}

/// Empties the table: a block that is refused before its bytes, or a
/// line with more than one, leaves none, as `Loader` does.
pub fn clear() {
    TABLE.lock(|table| {
        let mut table = table.borrow_mut();
        table.points = 0;
        table.revision = table.revision.wrapping_add(1);
    });
}

/// A table that comes in a byte at a time, as the remote control has
/// it, two bytes to a code, the low byte first. The table that was there
/// is gone from the first byte on; a table that is refused leaves none.
pub struct Loader {
    bytes: usize,
    received: usize,
    low: u8,
    refused: Option<Refused>,
}

impl Loader {
    /// For a block of `bytes` bytes.
    pub fn new(bytes: usize) -> Self {
        let points = bytes / 2;
        let refused =
            (!bytes.is_multiple_of(2) || !awg::POINTS.contains(&points)).then_some(Refused::Length);
        clear();
        Self {
            bytes,
            received: 0,
            low: 0,
            refused,
        }
    }

    /// Whether all bytes of the block came.
    pub fn complete(&self) -> bool {
        self.received == self.bytes
    }

    pub fn push(&mut self, byte: u8) {
        let n = self.received;
        self.received += 1;
        if self.refused.is_some() {
            return;
        }
        if n.is_multiple_of(2) {
            self.low = byte;
            return;
        }
        let code = u16::from_le_bytes([self.low, byte]);
        if code > awg::CODE_MAX {
            self.refused = Some(Refused::Code);
            return;
        }
        TABLE.lock(|table| table.borrow_mut().codes[n / 2] = code);
    }

    /// Makes the table the one there is, if all of it came and it is
    /// one.
    pub fn finish(self) -> Result<usize, Refused> {
        let refused = match self.refused {
            Some(refused) => Some(refused),
            None if !self.complete() => Some(Refused::Short),
            None => None,
        };
        TABLE.lock(|table| {
            let mut table = table.borrow_mut();
            table.revision = table.revision.wrapping_add(1);
            if refused.is_none() {
                table.points = self.bytes / 2;
            }
        });
        refused.map_or(Ok(self.bytes / 2), Err)
    }
}
