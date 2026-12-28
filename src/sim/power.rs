//! The power key of the virtual device, which ends the program.

use std::sync::atomic::{AtomicBool, Ordering};

use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;

use crate::println;
use crate::storage;

static PRESSED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// A press of the power key, also when the window is closed.
#[cfg_attr(not(feature = "window"), expect(dead_code))]
pub fn press() {
    PRESSED.signal(());
}

/// Turns the device off as a press of the power key does.
pub fn request_off() {
    PRESSED.signal(());
}

static OFF: AtomicBool = AtomicBool::new(false);

/// The device turned itself off: the window is to close.
#[cfg_attr(not(feature = "window"), expect(dead_code))]
pub fn is_off() -> bool {
    OFF.load(Ordering::Acquire)
}

/// Ends the program, through the window if there is one.
pub fn off() -> ! {
    if crate::sim::options().headless {
        std::process::exit(0);
    }
    OFF.store(true, Ordering::Release);
    loop {
        std::thread::park();
    }
}

/// As on the scope: the settings are saved first. Here the signals at the
/// inputs too.
#[embassy_executor::task]
pub async fn off_task() {
    PRESSED.wait().await;
    println!("power off");
    storage::save_settings();
    crate::sim::save_signals();
    off();
}
