//! The pages at the end of the processor's flash that this firmware
//! writes, for `storage.rs`. See `docs/storage.md`.
//!
//! The bootloader is in the same flash and is not write-protected: a
//! write to a wrong address can brick the device. So nothing here takes
//! an address. A page is a number, 0 to 7, `address` makes the address of
//! it and refuses any that is not in the eight pages, and nothing but
//! `erase` and `program` writes, both by way of `address`. Keep it so.
//!
//! On the computer `src/sim/flash.rs` takes the place of this file, with
//! the pages in a file.

use embassy_stm32::pac;

use crate::record::PAGE;

/// The first of the pages: four for the settings and four for the zero
/// calibration, to the end of the flash. The four pages before them are
/// kept for the arbitrary waves, and `address` gives none of them.
const BASE: u32 = 0x0807_c000;
pub const PAGES: usize = 8;
const END: u32 = BASE + (PAGE * PAGES) as u32;

// The last eight pages of the 512 KB of "Flash layout" in `AGENTS.md`,
// after the image and the pages of the arbitrary waves, on whole pages.
const _: () = assert!(BASE >= 0x0807_c000 && END == 0x0808_0000);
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
        // SAFETY: `address` gave it, so it is in the eight pages.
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
