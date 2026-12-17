//! The four pages of the processor's flash that this firmware writes, for
//! `storage.rs`. See `docs/storage.md`.
//!
//! The bootloader is in the same flash and is not write-protected: a
//! write to a wrong address can brick the device. So nothing here takes
//! an address. A page is a number, 0 to 3, `address` makes the address of
//! it and refuses any that is not in the four pages, and nothing but
//! `erase` and `program` writes, both by way of `address`. Keep it so.
//!
//! `stock_wave` reads the arbitrary waves of the stock firmware in its
//! own flash, which nothing here writes.
//!
//! On the computer `src/sim/flash.rs` takes the place of this file, with
//! the pages in a file.

use embassy_stm32::pac;

use crate::record::PAGE;

/// The first of the pages: the start of what the stock firmware leaves
/// blank after its saved data.
const BASE: u32 = 0x0805_e000;
pub const PAGES: usize = 4;
const END: u32 = BASE + (PAGE * PAGES) as u32;

// Within the blank area of "Flash layout" in `AGENTS.md`, which ends at
// the stock copy of the calibration, and on whole pages.
const _: () = assert!(BASE >= 0x0805_e000 && END <= 0x0806_f000);
const _: () = assert!(BASE.is_multiple_of(PAGE as u32));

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

/// The four arbitrary waves of the stock firmware, one to a page of 2 KB,
/// as the 1024 bytes that go to the FPGA ("Arbitrary waveforms" in
/// `docs/fpga.md`), in its saved data.
const STOCK_WAVES: [u32; 4] = [0x0805_a000, 0x0805_a800, 0x0805_b000, 0x0805_b800];
pub const STOCK_SAMPLES: usize = 512;
// Exactly the area of `AGENTS.md`, `0x0805a000..0x0805bc00`.
const _: () = assert!(
    STOCK_WAVES[0] == 0x0805_a000 && STOCK_WAVES[3] + 2 * STOCK_SAMPLES as u32 == 0x0805_bc00
);

/// The two bytes of the sample `i` of the stock firmware's arbitrary wave
/// `slot`, 0 to 3, as they are in its flash: 0xff, 0xff where it never
/// wrote one. Read only.
pub fn stock_wave(slot: usize, i: usize) -> [u8; 2] {
    assert!(slot < STOCK_WAVES.len() && i < STOCK_SAMPLES);
    let address = STOCK_WAVES[slot] + 2 * i as u32;
    // SAFETY: two bytes of the flash, which is always readable.
    unsafe { core::ptr::read_volatile(address as *const [u8; 2]) }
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
