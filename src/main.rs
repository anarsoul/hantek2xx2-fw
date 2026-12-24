//! Open firmware for the Hantek 2C42, 2C72, 2D42 and 2D72.
//!
//! Started by Hantek's bootloader at `0x08005000`, see `memory.x` and
//! `docs/bootloader.md`. What is known of the hardware is in `docs/`.
//!
//! Built for the computer it is a virtual device: the same firmware, with
//! the modules of `sim/` in place of the drivers. See "The virtual
//! device" in `ARCHITECTURE.md`.

#![cfg_attr(target_os = "none", no_std, no_main)]

mod arbitrary;
mod awg;
mod battery;
mod calibration;
mod cursors;
mod dmm;
mod fft;
mod fpga;
#[cfg(feature = "fpga-load")]
mod gateware;
mod keys;
mod mcu;
mod measure;
mod port;
mod print;
mod record;
mod reduce;
mod scpi;
mod storage;
mod time;
mod timebase;
mod ui;

// The drivers. Those of the computer have the same names and functions.
#[cfg_attr(not(target_os = "none"), path = "sim/adc.rs")]
mod adc;
#[cfg_attr(not(target_os = "none"), path = "sim/buzzer.rs")]
mod buzzer;
#[cfg_attr(not(target_os = "none"), path = "sim/console.rs")]
mod console;
#[cfg_attr(not(target_os = "none"), path = "sim/cs7721.rs")]
mod cs7721;
#[cfg_attr(not(target_os = "none"), path = "sim/flash.rs")]
mod flash;
#[cfg_attr(not(target_os = "none"), path = "sim/lcd.rs")]
mod lcd;
#[cfg_attr(not(target_os = "none"), path = "sim/leds.rs")]
mod leds;
#[cfg_attr(not(target_os = "none"), path = "sim/link.rs")]
mod link;
#[cfg_attr(not(target_os = "none"), path = "sim/matrix.rs")]
mod matrix;
#[cfg_attr(not(target_os = "none"), path = "sim/power.rs")]
mod power;
#[cfg_attr(not(target_os = "none"), path = "sim/stack.rs")]
mod stack;
#[cfg_attr(not(target_os = "none"), path = "sim/ufm.rs")]
mod ufm;
#[cfg_attr(not(target_os = "none"), path = "sim/usb.rs")]
mod usb;

#[cfg(target_os = "none")]
mod board;
#[cfg(target_os = "none")]
mod usb_driver;

#[cfg(not(target_os = "none"))]
mod sim;

// Used by build.rs; here for its tests.
#[cfg(all(test, feature = "fpga-load"))]
mod bitstream;

/// The version of the firmware, from `git describe`: see `build.rs`.
pub const VERSION: &str = env!("FW_VERSION");

#[cfg(not(target_os = "none"))]
fn main() -> std::process::ExitCode {
    sim::main()
}
