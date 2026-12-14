//! How much of the stack was never used.
//!
//! The stack is what the RAM has left above `.bss`, from the top
//! downwards, and all executors and interrupts are on it. `paint` fills
//! what is free of it with a pattern at start, and `unused` counts how
//! much of the pattern is still there: what something new may take of
//! the RAM, less a reserve.

use core::ptr::addr_of_mut;

const PATTERN: u32 = 0x5a5a_a5a5;
/// Left alone below the stack pointer when the pattern is written.
const BELOW: usize = 256;

unsafe extern "C" {
    /// The end of `.bss`, where the stack must not get: of `link.x`.
    static mut _stack_end: u32;
}

fn bottom() -> *mut u32 {
    addr_of_mut!(_stack_end)
}

/// Fills the stack that is not in use. To be called once, early.
pub fn paint() {
    let end = cortex_m::register::msp::read() as usize - BELOW;
    let mut at = bottom();
    while (at as usize) < end {
        // SAFETY: between the end of `.bss` and what the stack holds
        // now, less a reserve: memory that nothing uses.
        unsafe {
            at.write_volatile(PATTERN);
            at = at.add(1);
        }
    }
}

/// The bytes of the stack that were never written since `paint`.
pub fn unused() -> usize {
    let top = cortex_m::register::msp::read() as usize;
    let mut at = bottom();
    // SAFETY: reads of RAM below the stack pointer.
    while (at as usize) < top && unsafe { at.read_volatile() } == PATTERN {
        at = unsafe { at.add(1) };
    }
    at as usize - bottom() as usize
}
