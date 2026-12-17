//! The two LEDs of the `Run/Stop` key: PE5 on while running, PE3 on
//! while stopped. One of them is on at all times.

use embassy_stm32::Peri;
use embassy_stm32::gpio::{Level, Output, Speed};
use embassy_stm32::peripherals::{PE3, PE5};

pub struct Leds {
    run: Output<'static>,
    stop: Output<'static>,
}

impl Leds {
    /// Stopped.
    pub fn new(run: Peri<'static, PE5>, stop: Peri<'static, PE3>) -> Self {
        Self {
            run: Output::new(run, Level::Low, Speed::Low),
            stop: Output::new(stop, Level::High, Speed::Low),
        }
    }

    pub fn set(&mut self, run: bool) {
        self.run.set_level(run.into());
        self.stop.set_level((!run).into());
    }
}
