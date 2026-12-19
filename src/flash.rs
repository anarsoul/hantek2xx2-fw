//! The pages at the end of the processor's flash that this firmware
//! writes, for `storage.rs`. See `docs/storage.md`.
//!
//! The bootloader is in the same flash and is not write-protected: a
//! write to a wrong address can brick the device. So nothing here takes
//! an address. A page is a number, 0 to 13, `address` makes the address of
//! it and refuses any that is not in the fourteen pages, and nothing but
//! `erase` and `program` writes, both by way of `address`. Keep it so.
//!
//! `stock` reads, and only reads, the two places where an older stock
//! firmware kept the calibration of the factory, as long as the image of
//! this firmware does not reach them.
//!
//! On the computer `src/sim/flash.rs` takes the place of this file, with
//! the pages in a file.

use embassy_stm32::pac;

use crate::record::PAGE;

/// The first of the pages: two for the copy of the calibration of the
/// factory, four for the tables of the arbitrary waves, four for the
/// settings and four for the zero calibration, to the end of the flash.
const BASE: u32 = 0x0807_9000;
pub const PAGES: usize = 14;
const END: u32 = BASE + (PAGE * PAGES) as u32;

// The last fourteen pages of the 512 KB of "Flash layout" in
// `AGENTS.md`, after the image, on whole pages.
const _: () = assert!(BASE >= 0x0807_9000 && END == 0x0808_0000);
const _: () = assert!(BASE.is_multiple_of(PAGE as u32));

/// The size of the flash in KB, as the processor has it at
/// `0x1ffff7e0` (F_SIZE). What the copies answer there is not known
/// ("For a new firmware" in `docs/clones.md`).
const FLASH_SIZE: u32 = 0x1fff_f7e0;
/// The least it has to be for the pages to be there.
const LEAST_KB: u16 = ((END - 0x0800_0000) / 1024) as u16;

/// The size of the flash in KB that the processor gives.
pub fn size_kb() -> u16 {
    // SAFETY: a word of the system memory, which is always readable.
    unsafe { core::ptr::read_volatile(FLASH_SIZE as *const u16) }
}

/// Whether the flash reaches to the end of the pages. A read past its
/// end would be a fault: nothing reads or writes them if it does not.
pub fn present() -> bool {
    size_kb() >= LEAST_KB
}

/// What an older stock firmware kept in the flash of the processor and
/// the stock firmware still reads there if the UFM has none: see "The
/// copies in the flash of the MCU" in `docs/calibration.md`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Stock {
    /// `CaliParam`, at `0x08059800`.
    Param,
    /// The factors of the current ranges, at `0x0805c000`.
    Current,
}

impl Stock {
    const fn at(self) -> u32 {
        match self {
            Stock::Param => 0x0805_9800,
            Stock::Current => 0x0805_c000,
        }
    }
}

/// The address after the last byte of the image of this firmware: the
/// end of the initial values of `.data`, which are the last of it
/// (`link.x` of cortex-m-rt).
pub fn image_end() -> u32 {
    unsafe extern "C" {
        static __sidata: u8;
        static __sdata: u8;
        static __edata: u8;
    }
    // Symbols of the linker script, of which only the addresses are
    // taken.
    (&raw const __sidata) as u32 + ((&raw const __edata) as u32 - (&raw const __sdata) as u32)
}

/// Whether the image of this firmware has grown over a place of the
/// stock firmware, which then holds a part of this program.
pub fn covered(part: Stock) -> bool {
    image_end() > part.at()
}

/// Reads what the stock firmware kept at `part` into `to`, which is no
/// longer than what is left of its page. `false`, with nothing read, if
/// the image of this firmware reaches that place or the flash is too
/// small. Only a read, of the two addresses of `Stock`.
pub fn stock(part: Stock, to: &mut [u8]) -> bool {
    assert!(to.len() <= PAGE - part.at() as usize % PAGE);
    if covered(part) || !present() {
        return false;
    }
    for (n, byte) in to.iter_mut().enumerate() {
        // SAFETY: a byte of the flash, which is always readable, and
        // within the flash, as `present` told.
        *byte = unsafe { core::ptr::read_volatile((part.at() + n as u32) as *const u8) };
    }
    true
}

/// After each word, with interrupts off. The stock firmware waits 1 ms,
/// for no reason that is known ("Flash" in `docs/clones.md`); the word
/// is read back here, which tells more.
const WORD_WAIT_US: u32 = 50;
/// Reads of the busy flag before a write is given up: a page erase takes
/// 40 ms at the most.
const PATIENCE: u32 = 2_000_000;

/// The address of a word of a page. The one place an address is made.
pub fn address(page: usize, offset: usize) -> u32 {
    assert!(page < PAGES && offset < PAGE && offset.is_multiple_of(2));
    let address = BASE + (page * PAGE + offset) as u32;
    assert!((BASE..END).contains(&address));
    address
}

pub fn read(page: usize, offset: usize) -> u16 {
    // SAFETY: an aligned word of the flash, which is always readable.
    unsafe { core::ptr::read_volatile(address(page, offset) as *const u16) }
}

/// `len` bytes of a page from `offset` on, where they are. What is read
/// there changes when the page is written or erased.
pub fn bytes(page: usize, offset: usize, len: usize) -> &'static [u8] {
    assert!(offset + len <= PAGE);
    // SAFETY: within a page of the flash, which is always readable.
    unsafe { core::slice::from_raw_parts(address(page, offset) as *const u8, len) }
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
pub fn unlock() {
    pac::RCC.cr().modify(|w| w.set_hsion(true));
    while !pac::RCC.cr().read().hsirdy() {}
    let flash = pac::FLASH;
    if flash.cr().read().lock() {
        flash.keyr().write_value(0x4567_0123);
        flash.keyr().write_value(0xcdef_89ab);
    }
}

pub fn lock() {
    pac::FLASH.cr().modify(|w| w.set_lock(true));
}

/// Erases a page. Interrupts are off meanwhile, 20 to 40 ms, as the
/// stock firmware has it on one kind of processor; the processor cannot
/// read its program then in any case.
pub fn erase(page: usize) -> bool {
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
pub fn program(page: usize, offset: usize, word: u16) -> bool {
    let at = address(page, offset);
    let flash = pac::FLASH;
    let ok = cortex_m::interrupt::free(|_| {
        flash.cr().modify(|w| w.set_pg(true));
        // SAFETY: `address` gave it, so it is in the fourteen pages.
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
