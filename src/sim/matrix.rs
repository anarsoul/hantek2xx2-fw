//! The keys of the virtual device: those that the window has down.

use std::sync::atomic::{AtomicU32, Ordering};

/// A bit for every key that is down, by its number.
static DOWN: AtomicU32 = AtomicU32::new(0);

/// Which keys are down, a bit for each, by `keys::code`.
#[cfg_attr(not(feature = "window"), expect(dead_code))]
pub fn set(keys: u32) {
    DOWN.store(keys, Ordering::Relaxed);
}

pub struct Pins;

pub struct Matrix;

impl Matrix {
    pub fn new(_: Pins) -> Self {
        Self
    }

    pub async fn scan(&mut self) -> u32 {
        DOWN.load(Ordering::Relaxed)
    }
}
