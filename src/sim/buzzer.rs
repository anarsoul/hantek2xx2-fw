//! The buzzer of the virtual device: the setting, and no sound.

use std::sync::atomic::{AtomicBool, Ordering};

static SOUND: AtomicBool = AtomicBool::new(true);

pub fn set_sound(on: bool) {
    SOUND.store(on, Ordering::Relaxed);
}

pub fn sound() -> bool {
    SOUND.load(Ordering::Relaxed)
}

pub fn beep() {}
