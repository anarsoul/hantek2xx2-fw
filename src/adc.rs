//! The battery on channel 15 of ADC1 and the internal reference on
//! channel 17, and the pin of the charger, for `battery.rs`. See "Battery"
//! and "Charging" in `docs/power.md`.

use embassy_stm32::gpio::{Input, Pull};
use embassy_stm32::pac;
use embassy_stm32::pac::adc::vals::SampleTime;
use embassy_stm32::pac::gpio::vals::{CnfIn, Mode};
use embassy_stm32::peripherals::{ADC1, PB7, PC5};
use embassy_stm32::{Peri, rcc};
use embassy_time::Duration;

use crate::time;

const BATTERY_CHANNEL: u8 = 15;
const REFERENCE_CHANNEL: u8 = 17;

/// Conversions of each channel that go into one reading, as in the stock
/// firmware.
pub const AVERAGE: u32 = 20;

pub struct Pins {
    pub adc: Peri<'static, ADC1>,
    /// The battery, through a divider.
    pub battery: Peri<'static, PC5>,
    /// Low while the charger charges.
    pub charging: Peri<'static, PB7>,
}

/// ADC1, for single conversions that are waited for.
///
/// Not embassy's driver. Seen on a device with it: about one reading in
/// ten had some conversions of the reference in place of those of the
/// battery, or the reverse. `docs/clones.md` has the likely reason.
pub struct Adc {
    _adc: Peri<'static, ADC1>,
    _battery: Peri<'static, PC5>,
    charging: Input<'static>,
}

impl Adc {
    pub async fn new(pins: Pins) -> Self {
        let charging = Input::new(pins.charging, Pull::Up);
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
        time::after(Duration::from_millis(10)).await;

        r.cr2().modify(|w| w.set_rstcal(true));
        while r.cr2().read().rstcal() {}
        r.cr2().modify(|w| w.set_cal(true));
        while r.cr2().read().cal() {}

        Self {
            _adc: pins.adc,
            _battery: pins.battery,
            charging,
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
    pub fn measure(&mut self) -> Option<(u32, u32)> {
        let (mut battery, mut reference) = (0, 0);
        for _ in 0..AVERAGE {
            battery += self.convert(BATTERY_CHANNEL)? as u32;
            reference += self.convert(REFERENCE_CHANNEL)? as u32;
        }
        Some((battery, reference))
    }

    /// Whether the charger charges.
    pub fn charging(&self) -> bool {
        self.charging.is_low()
    }
}
