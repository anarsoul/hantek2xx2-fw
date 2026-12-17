//! The battery of the virtual device: a fixed voltage, on external power,
//! since there is nothing that would empty it.

/// As on the scope: conversions of each channel in one reading.
pub const AVERAGE: u32 = 20;

/// Readings of the ADC that the formula of `battery.rs` makes 3.9 V of,
/// with the reference of 1.2 V of an STM32.
const REFERENCE: u32 = 1500;
const BATTERY: u32 = 3250;

pub struct Pins;

pub struct Adc;

impl Adc {
    pub async fn new(_: Pins) -> Self {
        Self
    }

    pub fn measure(&mut self) -> Option<(u32, u32)> {
        Some((BATTERY * AVERAGE, REFERENCE * AVERAGE))
    }

    pub fn charging(&self) -> bool {
        false
    }
}
