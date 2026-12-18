//! The buzzer: TIM8 channel 2 on PC7, at the 3.03 kHz of the stock
//! firmware. See "Beep" in `docs/keys.md`.

use core::sync::atomic::{AtomicBool, Ordering};

use embassy_stm32::Peri;
use embassy_stm32::gpio::{AfioRemapNotApplicable, OutputType};
use embassy_stm32::peripherals::{PC7, TIM8};
use embassy_stm32::time::Hertz;
use embassy_stm32::timer::low_level::CountingMode;
use embassy_stm32::timer::simple_pwm::{PwmPin, SimplePwm};
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::Duration;

use crate::time;

/// 72 MHz / 720 / 33, as the stock firmware has it.
const TONE: Hertz = Hertz(3030);
/// The stock firmware's beep is 40 to 60 ms, by its scan of the keys.
const BEEP: Duration = Duration::from_millis(40);

static BEEP_NOW: Signal<CriticalSectionRawMutex, ()> = Signal::new();
/// The setting `Sound`: off, `beep` does nothing.
static SOUND: AtomicBool = AtomicBool::new(true);

pub fn set_sound(on: bool) {
    SOUND.store(on, Ordering::Relaxed);
}

pub fn sound() -> bool {
    SOUND.load(Ordering::Relaxed)
}

/// Starts a short beep. One asked for while another sounds follows it.
///
/// The task that ends it runs in the main executor, with the screen and
/// the scope, and that on purpose: a beep that is longer than the others
/// tells that something kept the executor for too long.
pub fn beep() {
    if sound() {
        BEEP_NOW.signal(());
    }
}

#[embassy_executor::task]
pub async fn task(timer: Peri<'static, TIM8>, pin: Peri<'static, PC7>) {
    let mut pwm = SimplePwm::new(
        timer,
        None,
        // PC7 is where TIM8 has channel 2; it has no remap.
        Some(PwmPin::<_, _, AfioRemapNotApplicable>::new(
            pin,
            OutputType::PushPull,
        )),
        None,
        None,
        TONE,
        CountingMode::EdgeAlignedUp,
    );
    let mut channel = pwm.ch2();
    channel.set_duty_cycle_fraction(1, 2);

    loop {
        BEEP_NOW.wait().await;
        channel.enable();
        time::after(BEEP).await;
        // The output is low while the channel is off.
        channel.disable();
    }
}
