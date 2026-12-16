//! The battery voltage. See "Battery" and "Charging" in `docs/power.md`.
//!
//! Measured as the stock firmware does: the battery on channel 15 of ADC1
//! against the internal reference on channel 17, so that the supply of the
//! processor drops out of the result.

use embassy_stm32::gpio::{Input, Pull};
use embassy_stm32::pac;
use embassy_stm32::pac::adc::vals::SampleTime;
use embassy_stm32::pac::gpio::vals::{CnfIn, Mode};
use embassy_stm32::peripherals::{ADC1, PB7, PC5};
use embassy_stm32::{Peri, rcc};
use embassy_time::{Duration, Ticker, Timer};

use crate::mcu::Kind;
use crate::power;
use crate::println;
use crate::ui::{EVENTS, Event};
use crate::usb;

const BATTERY_CHANNEL: u8 = 15;
const REFERENCE_CHANNEL: u8 = 17;

/// Conversions of each channel that go into one reading, as in the stock
/// firmware.
const AVERAGE: u32 = 20;
const PERIOD: Duration = Duration::from_secs(1);

/// What the stock firmware takes off the result on battery power.
const ON_BATTERY_DROP_MV: u32 = 103;

/// How far the voltage has to move from the one printed last to be
/// printed again.
const PRINT_STEP_MV: u32 = 20;

/// Where the stock firmware turns off: below 3.1 V after the drop above
/// is taken off (`0x080153fa`, "Battery" in `docs/power.md`).
const EMPTY_MV: u32 = 3100;
/// Readings below `EMPTY_MV` in a row before the device turns off. The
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

/// The battery voltage in mV: the input is 2/3 of it.
fn battery_mv(battery: u32, reference: u32, kind: Kind) -> u32 {
    if reference == 0 {
        return 0;
    }
    battery * reference_mv(kind) * 3 / 2 / reference
}

/// ADC1, for single conversions that are waited for.
///
/// Not embassy's driver. Seen on a device with it: about one reading in
/// ten had some conversions of the reference in place of those of the
/// battery, or the reverse. `docs/clones.md` has the likely reason.
struct Adc {
    _adc: Peri<'static, ADC1>,
    _battery: Peri<'static, PC5>,
}

impl Adc {
    async fn new(adc: Peri<'static, ADC1>, battery: Peri<'static, PC5>) -> Self {
        // PC5 analog, as the stock firmware has it.
        pac::GPIOC.cr(0).modify(|w| {
            w.set_mode(5, Mode::INPUT);
            w.set_cnf_in(5, CnfIn::ANALOG);
        });

        rcc::enable_and_reset::<ADC1>();
        let r = pac::ADC1;
        r.smpr1().modify(|w| {
            w.set_smp(BATTERY_CHANNEL as usize - 10, SampleTime::CYCLES71_5);
            w.set_smp(REFERENCE_CHANNEL as usize - 10, SampleTime::CYCLES71_5);
        });
        // On, the internal reference on, started by SWSTART. Other bits
        // change in this write, so it does not start a conversion.
        r.cr2().modify(|w| {
            w.set_adon(true);
            w.set_tsvrefe(true);
            w.set_exttrig(true);
            w.set_extsel(7);
        });
        // The ADC has to be on for two of its cycles before it is
        // calibrated, and the reference takes a while to start.
        Timer::after_millis(10).await;

        r.cr2().modify(|w| w.set_rstcal(true));
        while r.cr2().read().rstcal() {}
        r.cr2().modify(|w| w.set_cal(true));
        while r.cr2().read().cal() {}

        Self {
            _adc: adc,
            _battery: battery,
        }
    }

    /// One conversion, some 30 us. `None` if the ADC does not finish it.
    fn convert(&mut self, channel: u8) -> Option<u16> {
        let r = pac::ADC1;
        r.sqr3().write(|w| w.set_sq(0, channel));
        // Reading the result is what clears EOC, so that whatever ended
        // before is not taken for this conversion. Writing 0 to the flag
        // does not do it on a processor of kind 3: seen on a device, every
        // result was that of the conversion before.
        let _ = r.dr().read();
        r.cr2().modify(|w| w.set_swstart(true));
        // A conversion is 84 cycles of 9 MHz, 9.3 us. Waiting longer than
        // that first makes the result the right one whatever EOC says.
        cortex_m::asm::delay(72 * 20);
        for _ in 0..10_000 {
            if r.sr().read().eoc() {
                return Some(r.dr().read().0 as u16);
            }
        }
        None
    }

    /// The sums of `AVERAGE` conversions of the battery and of the
    /// reference.
    fn measure(&mut self) -> Option<(u32, u32)> {
        let (mut battery, mut reference) = (0, 0);
        for _ in 0..AVERAGE {
            battery += self.convert(BATTERY_CHANNEL)? as u32;
            reference += self.convert(REFERENCE_CHANNEL)? as u32;
        }
        Some((battery, reference))
    }
}

pub struct Pins {
    pub adc: Peri<'static, ADC1>,
    /// The battery, through a divider.
    pub battery: Peri<'static, PC5>,
    /// Low while the charger charges.
    pub charging: Peri<'static, PB7>,
}

/// Measures the battery once a second, prints it when it changes, and
/// turns the device off when the battery is empty.
#[embassy_executor::task]
pub async fn task(pins: Pins, kind: Kind) {
    let charging = Input::new(pins.charging, Pull::Up);
    let mut adc = Adc::new(pins.adc, pins.battery).await;

    let mut ticker = Ticker::every(PERIOD);
    let mut empty = 0;
    let mut printed: Option<(u32, bool, bool)> = None;

    loop {
        ticker.next().await;

        let Some((sum_battery, sum_reference)) = adc.measure() else {
            println!("battery: the ADC does not answer");
            continue;
        };
        let raw_battery = sum_battery / AVERAGE;
        let raw_reference = sum_reference / AVERAGE;

        // PC1, which the USB task looks at.
        let on_external = usb::external_power();
        let mut mv = battery_mv(raw_battery, raw_reference, kind);
        if !on_external {
            mv = mv.saturating_sub(ON_BATTERY_DROP_MV);
        }

        // Printed when it changes: a reading is a few mV off the one
        // before it with nothing going on.
        let state = (mv, on_external, charging.is_low());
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
                "battery = {} mV, adc = {}, ref = {}, external = {}, charging = {}",
                mv, raw_battery, raw_reference, state.1 as u8, state.2 as u8,
            );
            // The screen can do without a reading if it is busy.
            let _ = EVENTS.try_send(Event::Battery {
                mv,
                external: state.1,
                charging: state.2,
            });
        }

        // On external power the reading is not compared with anything:
        // with no battery in, it means nothing.
        if on_external || mv >= EMPTY_MV {
            empty = 0;
        } else {
            empty += 1;
            if empty >= EMPTY_READINGS {
                println!("battery empty, power off");
                // Not waited for: the device turns off whether or not
                // the screen takes the notice.
                let _ = EVENTS.try_send(Event::BatteryEmpty);
                Timer::after(EMPTY_NOTICE).await;
                crate::storage::save_settings();
                power::off();
            }
        }
    }
}
