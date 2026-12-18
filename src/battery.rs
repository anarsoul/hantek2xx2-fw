//! The battery voltage. See "Battery" and "Charging" in `docs/power.md`.
//!
//! Measured by `adc.rs` as the stock firmware does: the battery against
//! the internal reference, so that the supply of the processor drops out
//! of the result.

use core::sync::atomic::{AtomicBool, Ordering};

use embassy_time::{Duration, Ticker};

use crate::adc::{self, AVERAGE, Adc};
use crate::mcu::Kind;
use crate::power;
use crate::println;
use crate::time;
use crate::ui::{EVENTS, Event};
use crate::usb;

const PERIOD: Duration = Duration::from_secs(1);

/// What the stock firmware takes off the result on battery power. Kept
/// for the kinds of processor that were not compared with a multimeter.
const STOCK_DROP_MV: u32 = 103;

/// How far the voltage has to move from the one printed last to be
/// printed again.
const PRINT_STEP_MV: u32 = 20;

/// Where the stock firmware turns off: below 3.1 V after the drop above
/// is taken off (`0x080153fa`, "Battery" in `docs/power.md`). About 3.36 V
/// on the cells of a device of kind 3.
const STOCK_EMPTY_MV: u32 = 3100;
/// Where a device of kind 3 turns off, by the corrected voltage of its
/// cells. Seen on a device: below about 3.38 V the cells fall some 20 mV
/// in 2 minutes with the scope running, and the supply of the board with
/// them (the backlight dims); 3.3 V came 4 minutes after 3.35 V.
const CORRECTED_EMPTY_MV: u32 = 3350;

/// How much less the drop between the cells and the divider is while the
/// scope stands still for the multimeter, on kind 3. Seen on a device at
/// six voltages from 3.97 V to 3.37 V, within 4 mV, and the same at the
/// brightest and the lowest backlight ("Charging" in `docs/power.md`).
const METER_LESS_DROP_MV: u32 = 80;

/// Set while the scope stands still for the multimeter: `fpga::task`.
static METER: AtomicBool = AtomicBool::new(false);

/// Tells the battery whether the scope stands still for the multimeter,
/// which draws less current through what lies between the cells and
/// the divider.
pub fn set_meter(on: bool) {
    METER.store(on, Ordering::Relaxed);
}
/// Readings below `empty_mv` in a row before the device turns off. The
/// stock firmware counts 5 as well, but passes of its main loop, and
/// not in a row: its count is cleared only by external power.
const EMPTY_READINGS: u32 = 5;
/// How long the screen says that the battery is empty before the
/// device is turned off. Waited for also when the screen had no room
/// for the notice.
pub const EMPTY_NOTICE: Duration = Duration::from_secs(3);

/// The internal reference in mV. See "Kind 3" in `docs/clones.md`.
fn reference_mv(kind: Kind) -> u32 {
    match kind {
        Kind::NoJep106 => 800,
        _ => 1200,
    }
}

/// The battery voltage in mV by the formula of the stock firmware: the
/// input is 2/3 of it.
fn formula_mv(battery: u32, reference: u32, kind: Kind) -> u32 {
    if reference == 0 {
        return 0;
    }
    battery * reference_mv(kind) * 3 / 2 / reference
}

/// The voltage of the cells from that of the formula.
///
/// Kind 3: from a multimeter on the cells of one device ("Charging" in
/// `docs/power.md`). On battery the formula reads 0.11..0.15 V low, less
/// so at a higher voltage; a line through the seven points is within
/// 7 mV of each, from 3.38 V to 4.11 V, with the backlight at its
/// brightest and the scope capturing; seen within 0.01 V of a multimeter
/// down to 3.40 V later, and some 0.015 V high at 3.36 V. The backlight
/// hardly matters; the scope does: with the multimeter on the screen
/// `METER_LESS_DROP_MV` less. While charging it reads 0.05..0.06 V high,
/// at the end of a charge 0.03 V high.
///
/// Other kinds: as the stock firmware, 0.103 V off on battery power.
fn battery_mv(formula: u32, external: bool, charging: bool, meter: bool, kind: Kind) -> u32 {
    match (kind, external) {
        (Kind::NoJep106, false) => {
            let mv = formula * 952 / 1000 + 306;
            if meter {
                mv.saturating_sub(METER_LESS_DROP_MV)
            } else {
                mv
            }
        }
        (Kind::NoJep106, true) if charging => formula.saturating_sub(50),
        (Kind::NoJep106, true) => formula.saturating_sub(30),
        (_, false) => formula.saturating_sub(STOCK_DROP_MV),
        (_, true) => formula,
    }
}

/// Below this, in mV by `battery_mv`, the battery is empty.
fn empty_mv(kind: Kind) -> u32 {
    match kind {
        Kind::NoJep106 => CORRECTED_EMPTY_MV,
        _ => STOCK_EMPTY_MV,
    }
}

/// Measures the battery once a second, prints it when it changes, and
/// turns the device off when the battery is empty.
#[embassy_executor::task]
pub async fn task(pins: adc::Pins, kind: Kind) {
    let mut adc = Adc::new(pins).await;

    let mut ticker = Ticker::every(PERIOD);
    let mut empty = 0;
    let mut printed: Option<(u32, bool, bool)> = None;
    // Whether the screen took the reading printed last.
    let mut sent = false;
    // Seen on a device: the first reading after a start is some 0.25 V
    // higher than the next ones and than the cells ("Charging" in
    // `docs/power.md`). It is not used.
    let mut first = true;

    loop {
        ticker.next().await;

        let Some((sum_battery, sum_reference)) = adc.measure() else {
            println!("battery: the ADC does not answer");
            continue;
        };
        if core::mem::take(&mut first) {
            continue;
        }
        let raw_battery = sum_battery / AVERAGE;
        let raw_reference = sum_reference / AVERAGE;

        // PC1, which the USB task looks at.
        let on_external = usb::external_power();
        let is_charging = adc.charging();
        let formula = formula_mv(raw_battery, raw_reference, kind);
        let meter = METER.load(Ordering::Relaxed);
        let mv = battery_mv(formula, on_external, is_charging, meter, kind);

        // Printed when it changes: a reading is a few mV off the one
        // before it with nothing going on.
        let state = (mv, on_external, is_charging);
        let changed = match printed {
            Some((old_mv, old_external, old_charging)) => {
                mv.abs_diff(old_mv) >= PRINT_STEP_MV
                    || on_external != old_external
                    || state.2 != old_charging
            }
            None => true,
        };
        if changed {
            printed = Some(state);
            println!(
                "battery = {} mV, formula = {} mV, adc = {}, ref = {}, external = {}, charging = {}, meter = {}",
                mv, formula, raw_battery, raw_reference, state.1 as u8, state.2 as u8, meter as u8,
            );
        }
        // The screen can do without a reading if it is busy; it gets the
        // one printed last at the next reading then.
        if changed || !sent {
            let (mv, external, charging) = printed.unwrap_or(state);
            sent = EVENTS
                .try_send(Event::Battery {
                    mv,
                    external,
                    charging,
                })
                .is_ok();
        }

        // On external power the reading is not compared with anything:
        // with no battery in, it means nothing.
        if on_external || mv >= empty_mv(kind) {
            empty = 0;
        } else {
            empty += 1;
            if empty >= EMPTY_READINGS {
                println!("battery empty, power off");
                // Not waited for: the device turns off whether or not
                // the screen takes the notice.
                let _ = EVENTS.try_send(Event::BatteryEmpty);
                time::after(EMPTY_NOTICE).await;
                crate::storage::save_settings();
                power::off();
            }
        }
    }
}
