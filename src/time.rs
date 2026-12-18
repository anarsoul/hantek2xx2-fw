//! `Instant::now` and `Timer::after` of embassy, each in one place.
//!
//! Inlined, the read of the time driver (TIM2 and its overflow count,
//! in a critical section) is copied into every caller: about 100 bytes
//! a call, 2.5 KB of the image at 60 calls. Called through these, it is
//! there once. Neither is in a path that runs for each sample or pixel.
//! The drivers of the computer in `sim/` call embassy directly.

use embassy_time::{Duration, Instant, Timer};

/// The time now: `Instant::now`.
#[inline(never)]
pub fn now() -> Instant {
    Instant::now()
}

/// A timer that ends `duration` from now: `Timer::after`.
#[inline(never)]
pub fn after(duration: Duration) -> Timer {
    Timer::after(duration)
}
