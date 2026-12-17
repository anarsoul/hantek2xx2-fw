//! The tables of the arbitrary waves of the generator: the one loaded
//! over the remote control (`SOUR:ARB:DATA`), kept in RAM until the
//! device is off, and the four of the stock firmware, read from its
//! flash. The arithmetic is in `awg.rs`; `fpga` sends the samples made
//! here, and the screen draws them.
//!
//! The stock firmware keeps its four arbitrary waves at `0x0805a000`,
//! one to a page of 2 KB, as the 1024 bytes that go to the FPGA ("Arbitrary
//! waveforms" in `docs/fpga.md`). That flash is the stock firmware's:
//! this firmware only reads it, with `flash::stock_wave`, and has no way
//! to write it.

use core::cell::RefCell;

use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

use crate::awg::{self, Generator, SAMPLES, Wave};
use crate::flash;

// A stock wave is one period of the generator's table.
const _: () = assert!(flash::STOCK_SAMPLES == SAMPLES);

/// The table loaded over the remote control.
struct Table {
    codes: [u16; *awg::POINTS.end()],
    /// How many of `codes` there are; 0 for none.
    points: usize,
    /// One more after each table, or none, that was loaded: so that the
    /// screen draws the picture again.
    revision: u32,
}

static TABLE: Mutex<CriticalSectionRawMutex, RefCell<Table>> = Mutex::new(RefCell::new(Table {
    codes: [0; *awg::POINTS.end()],
    points: 0,
    revision: 0,
}));

/// The two bytes of the sample `i` of the stock firmware's slot.
fn stock_bytes(slot: usize, i: usize) -> [u8; 2] {
    flash::stock_wave(slot, i % SAMPLES)
}

/// Whether the wave can be put out: an arbitrary one has a table. A slot
/// of the stock firmware that it never wrote is blank.
pub fn there(wave: Wave) -> bool {
    match wave {
        Wave::Arbitrary => points() > 0,
        _ => match wave.stock_slot() {
            Some(slot) => (0..SAMPLES).any(|i| stock_bytes(slot, i) != [0xff; 2]),
            None => true,
        },
    }
}

/// The sample `i` of the period, from `-32767` to `32767`, of any wave.
pub fn sample(generator: &Generator, i: usize) -> i16 {
    match generator.wave {
        Wave::Arbitrary => TABLE.lock(|table| {
            let table = table.borrow();
            awg::table_sample(&table.codes[..table.points], i)
        }),
        wave => match wave.stock_slot() {
            Some(slot) => awg::stock_sample(stock_bytes(slot, i)),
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
