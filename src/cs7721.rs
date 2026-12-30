//! The pins of the multimeter's chip, for `dmm.rs`. See `docs/dmm.md`.
//!
//! The two shift registers it is set by, its serial output, USART2 on PA3
//! at 2400 baud, and a square wave of TIM1 on PB15, which the stock
//! firmware has there while the multimeter is on. It probably drives the
//! transformer of the isolated supply of the multimeter, so the pin must
//! not stand high: see "Entering the multimeter" in `docs/dmm.md`.
//!
//! On the computer `src/sim/cs7721.rs` takes the place of this file, with
//! a model of the chip.

use embassy_stm32::Peri;
use embassy_stm32::gpio::{AfType, Flex, Level, Output, OutputType, Speed};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::pac;
use embassy_stm32::peripherals::{PA3, PB0, PB15, PC4, PE0, PE6, USART2};
use embassy_stm32::usart::{Config, UartRx};
use embassy_time::Duration;

use crate::dmm;
use crate::time;

/// The compare value of the stock firmware for the wave, of its period
/// of 651.
const WAVE_HALF: u32 = 300;
const WAVE_PERIOD: u32 = 651;

/// Hands a byte of the chip to `dmm`.
#[interrupt]
fn USART2() {
    let usart = pac::USART2;
    // Reading the status and then the data takes the errors away too.
    let status = usart.sr().read();
    let byte = usart.dr().read().dr() as u8;
    if status.fe() || status.ne() {
        dmm::received(None);
    } else if status.rxne() {
        dmm::received(Some(byte));
    }
}

pub struct Pins {
    pub usart: Peri<'static, USART2>,
    pub rx: Peri<'static, PA3>,
    /// The two shift registers: data and clock of both, and a latch
    /// each.
    pub data: Peri<'static, PE0>,
    pub clock: Peri<'static, PC4>,
    pub latch_a: Peri<'static, PE6>,
    pub latch_b: Peri<'static, PB0>,
    /// Channel 3N of TIM1, which `lcd` has running for the backlight.
    pub wave: Peri<'static, PB15>,
}

pub struct Chip {
    data: Output<'static>,
    clock: Output<'static>,
    latch_a: Output<'static>,
    latch_b: Output<'static>,
}

/// Puts the wave on PB15 or holds the pin low. The timer runs for the
/// backlight, with the period of the stock firmware.
fn wave(on: bool) {
    let timer = pac::TIM1;
    let period = u32::from(timer.arr().read().arr()) + 1;
    // In PWM mode 2 the output is high from the compare value on: with
    // that of the whole period it stays low.
    let compare = if on {
        period * WAVE_HALF / WAVE_PERIOD
    } else {
        period
    };
    timer.ccr(2).write(|w| w.set_ccr(compare as u16));
}

/// The pulse that has a register take what was shifted in.
async fn latch(pin: &mut Output<'static>) {
    pin.set_low();
    time::after(Duration::from_micros(200)).await;
    pin.set_high();
    time::after(Duration::from_micros(200)).await;
    pin.set_low();
}

impl Chip {
    pub fn new(pins: Pins) -> Self {
        let mut config = Config::default();
        config.baudrate = 2400;
        // The only error is a baud rate that cannot be made.
        let uart = UartRx::new_blocking(pins.usart, pins.rx, config).unwrap();
        // Only its set-up is used: dropping it would undo that.
        core::mem::forget(uart);
        // Below the keys and USB, above the console: a byte takes 4 ms.
        interrupt::USART2.set_priority(Priority::P10);
        interrupt::USART2.unpend();
        pac::USART2.cr1().modify(|w| w.set_rxneie(true));
        // SAFETY: the handler above is all that runs in it.
        unsafe { interrupt::USART2.enable() };

        // Channel 3 as a PWM whose complementary output alone is on,
        // low until the multimeter is entered. With CC3E off, CH3N is not
        // inverted: it is OC3REF itself. PWM mode 2, as in the stock
        // firmware; mode 1 would hold the pin high.
        let timer = pac::TIM1;
        wave(false);
        timer.ccmr_output(1).modify(|w| {
            w.set_ocm(0, pac::timer::vals::Ocm::PWM_MODE2);
            w.set_ocpe(0, true);
        });
        timer.ccer().modify(|w| w.set_ccne(2, true));
        timer.bdtr().modify(|w| w.set_moe(true));
        let mut pin = Flex::new(pins.wave);
        pin.set_as_af_unchecked(AfType::output(OutputType::PushPull, Speed::Medium));
        // Dropping it would make the pin an input.
        core::mem::forget(pin);

        Self {
            // All four low, as the stock firmware has them at start.
            data: Output::new(pins.data, Level::Low, Speed::Low),
            clock: Output::new(pins.clock, Level::Low, Speed::Low),
            latch_a: Output::new(pins.latch_a, Level::Low, Speed::Low),
            latch_b: Output::new(pins.latch_b, Level::Low, Speed::Low),
        }
    }

    /// Eight bits into both registers, the first bit sent the highest,
    /// with the times of the stock firmware (`0x0802a308`). Longer ones,
    /// when another task runs in between, do no harm.
    async fn shift(&mut self, value: u8) {
        for n in (0..8).rev() {
            self.data.set_level((value & 1 << n != 0).into());
            self.clock.set_low();
            time::after(Duration::from_micros(100)).await;
            self.clock.set_high();
            time::after(Duration::from_micros(100)).await;
        }
    }

    /// Register A: the function of the chip and its keys.
    pub async fn write_a(&mut self, value: u8) {
        self.shift(value).await;
        latch(&mut self.latch_a).await;
    }

    /// Register B: the input path.
    pub async fn write_b(&mut self, value: u8) {
        self.shift(value).await;
        latch(&mut self.latch_b).await;
    }

    /// Turns the wave on PB15 on or off.
    pub fn wave(&mut self, on: bool) {
        wave(on);
    }
}
