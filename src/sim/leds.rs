//! The LEDs of the `Run/Stop` key of the virtual device, for the window.

use std::sync::atomic::{AtomicBool, Ordering};

static RUN: AtomicBool = AtomicBool::new(false);

/// Whether the one of the run is on, and not the one of the stop.
#[cfg_attr(not(feature = "window"), expect(dead_code))]
pub fn run() -> bool {
    RUN.load(Ordering::Relaxed)
}

pub struct Leds;

impl Leds {
    pub fn set(&mut self, run: bool) {
        RUN.store(run, Ordering::Relaxed);
    }
}
