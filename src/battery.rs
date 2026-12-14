//! The battery voltage. See "Battery" and "Charging" in `docs/power.md`.
//!
//! Measured as the stock firmware does: the battery on channel 15 of ADC1
//! against the internal reference on channel 17, so that the supply of the
//! processor drops out of the result.

use embassy_stm32::adc::{Adc, InterruptHandler, SampleTime};
use embassy_stm32::gpio::{Input, Pull};
use embassy_stm32::peripherals::{ADC1, PB7, PC1, PC5};
use embassy_stm32::{Peri, bind_interrupts};
use embassy_time::{Duration, Ticker, Timer};

use crate::mcu::Kind;
use crate::power;
use crate::println;

bind_interrupts!(struct Irqs {
    ADC1_2 => InterruptHandler<ADC1>;
});

/// Conversions of each channel that go into one reading, as in the stock
/// firmware.
const AVERAGE: u32 = 20;
const PERIOD: Duration = Duration::from_secs(1);

/// What the stock firmware takes off the result on battery power.
const ON_BATTERY_DROP_MV: u32 = 103;

/// The lowest of the steps the stock firmware compares the voltage with.
/// That this is where it turns off was not read from its code.
const EMPTY_MV: u32 = 3100;
/// Readings below `EMPTY_MV` in a row before the device turns off; the
/// stock firmware counts 5 as well.
const EMPTY_READINGS: u32 = 5;

/// The internal reference in mV. See "Kind 3" in `docs/clones.md`.
fn reference_mv(kind: Kind) -> u32 {
    match kind {
        Kind::NoJep106 => 800,
        _ => 1200,
    }
}

/// The battery voltage in mV: the input is 2/3 of it.
fn battery_mv(battery: u32, reference: u32, kind: Kind) -> u32 {
    if reference == 0 {
        return 0;
    }
    battery * reference_mv(kind) * 3 / 2 / reference
}

pub struct Pins {
    pub adc: Peri<'static, ADC1>,
    /// The battery, through a divider.
    pub battery: Peri<'static, PC5>,
    /// High with external power.
    pub external: Peri<'static, PC1>,
    /// Low while the charger charges.
    pub charging: Peri<'static, PB7>,
}

/// Measures the battery once a second, prints it, and turns the device
/// off when the battery is empty.
#[embassy_executor::task]
pub async fn task(pins: Pins, kind: Kind) {
    let mut battery = pins.battery;
    let external = Input::new(pins.external, Pull::Down);
    let charging = Input::new(pins.charging, Pull::Up);

    let mut adc = Adc::new(pins.adc);
    let mut reference = adc.enable_vref();
    // The reference takes a while to start.
    Timer::after_millis(10).await;

    let mut ticker = Ticker::every(PERIOD);
    let mut empty = 0;

    loop {
        let (mut sum_battery, mut sum_reference) = (0u32, 0u32);
        for _ in 0..AVERAGE {
            sum_battery += adc.read(&mut battery, SampleTime::CYCLES71_5).await as u32;
            sum_reference += adc.read(&mut reference, SampleTime::CYCLES71_5).await as u32;
        }
        let raw_battery = sum_battery / AVERAGE;
        let raw_reference = sum_reference / AVERAGE;

        let on_external = external.is_high();
        let mut mv = battery_mv(raw_battery, raw_reference, kind);
        if !on_external {
            mv = mv.saturating_sub(ON_BATTERY_DROP_MV);
        }

        println!(
            "battery = {} mV, adc = {}, ref = {}, external = {}, charging = {}",
            mv,
            raw_battery,
            raw_reference,
            on_external as u8,
            charging.is_low() as u8,
        );

        // On external power the reading is not compared with anything:
        // with no battery in, it means nothing.
        if on_external || mv >= EMPTY_MV {
            empty = 0;
        } else {
            empty += 1;
            if empty >= EMPTY_READINGS {
                println!("battery empty, power off");
                power::off();
            }
        }

        ticker.next().await;
    }
}
