//! The power key and turning off. See `docs/power.md`.
//!
//! The processor is never without power: "off" is its standby mode, which
//! lets go of PE1 and with it of the supply of everything else. The power
//! key on PA0, the wake-up pin, starts it again from reset.

use core::fmt::Write;
use core::panic::PanicInfo;

use cortex_m_rt::{ExceptionFrame, exception};
use embassy_stm32::Peri;
use embassy_stm32::gpio::{Input, Pull};
use embassy_stm32::pac;
use embassy_stm32::peripherals::PA0;
use embassy_time::{Duration, Instant, Ticker};

use crate::console::Emergency;
use crate::println;

/// How long the power key has to be held, as in the stock firmware.
const HOLD: Duration = Duration::from_millis(3000);
const POLL: Duration = Duration::from_millis(20);

/// Words of the interrupt registers of the NVIC that the 60 interrupts
/// of this processor take.
const IRQ_WORDS: usize = 2;

/// Turns the device off. Does not return: the next thing the processor
/// runs is the bootloader.
pub fn off() -> ! {
    cortex_m::interrupt::disable();

    // With this bit set standby keeps the core running and ends in a
    // reset. `main` leaves it clear; this is for a panic before that.
    pac::DBGMCU.cr().modify(|w| w.set_dbg_standby(false));

    // The stock firmware does this for two of the four kinds of processor;
    // it does no harm on the others. See `docs/clones.md`.
    pac::RCC.ahbenr().modify(|w| w.set_fsmcen(false));
    pac::RCC.apb1enr().modify(|w| w.set_pwren(true));
    // 20 ms, as the stock firmware waits. At least: the loop takes more
    // than a cycle a turn.
    cortex_m::asm::delay(72_000_000 / 50);

    pac::PWR.cr().modify(|w| w.set_cwuf(true));
    pac::PWR.csr().modify(|w| w.set_ewup(true));
    pac::PWR.cr().modify(|w| {
        w.set_cwuf(true);
        w.set_pdds(pac::pwr::vals::Pdds::STANDBY_MODE);
    });
    // SAFETY: interrupts are off and nothing runs after this.
    let mut core = unsafe { cortex_m::Peripherals::steal() };
    core.SYST.disable_interrupt();
    core.SCB.set_sleepdeep();
    loop {
        // A pending interrupt makes `wfi` return at once, masked or not,
        // and the processor never gets to standby. So none may be left
        // enabled or pending.
        // SAFETY: nothing uses an interrupt any more.
        unsafe {
            for n in 0..IRQ_WORDS {
                core.NVIC.icer[n].write(u32::MAX);
                core.NVIC.icpr[n].write(u32::MAX);
            }
        }
        cortex_m::peripheral::SCB::clear_pendst();
        cortex_m::peripheral::SCB::clear_pendsv();
        cortex_m::asm::wfi();
    }
}

/// Prints why the processor started: the flags of `RCC_CSR` and
/// `PWR_CSR`, as far as the bootloader left them. `standby` means the
/// device was off and the power key turned it on.
pub fn print_reset_cause() {
    let rcc = pac::RCC.csr().read();
    pac::RCC.apb1enr().modify(|w| w.set_pwren(true));
    let pwr = pac::PWR.csr().read();

    println!(
        "reset: RCC_CSR = {:#010x}, PWR_CSR = {:#06x}:{}{}{}{}{}{}{}{}",
        rcc.0,
        pwr.0,
        if rcc.pinrstf() { " pin" } else { "" },
        if rcc.porrstf() { " power-on" } else { "" },
        if rcc.sftrstf() { " software" } else { "" },
        if rcc.iwdgrstf() { " iwdg" } else { "" },
        if rcc.wwdgrstf() { " wwdg" } else { "" },
        if rcc.lpwrrstf() { " low-power" } else { "" },
        if pwr.sbf() { " standby" } else { "" },
        if pwr.wuf() { " wake-up" } else { "" },
    );

    pac::RCC.csr().modify(|w| w.set_rmvf(true));
    // The stock firmware turns the wake-up pin off at start too: PA0 is
    // read as an ordinary input while the device is on.
    pac::PWR.csr().modify(|w| w.set_ewup(false));
    pac::PWR.cr().modify(|w| {
        w.set_cwuf(true);
        w.set_csbf(true);
    });
}

/// Turns the device off when the power key is held.
#[embassy_executor::task]
pub async fn key_task(pin: Peri<'static, PA0>) {
    // High while pressed.
    let key = Input::new(pin, Pull::Down);
    let mut ticker = Ticker::every(POLL);
    let mut pressed_since: Option<Instant> = None;

    loop {
        ticker.next().await;
        if key.is_low() {
            pressed_since = None;
            continue;
        }
        let since = *pressed_since.get_or_insert_with(Instant::now);
        if since.elapsed() >= HOLD {
            println!("power off");
            off();
        }
    }
}

// A device that hangs with its supply on cannot be turned off by its key
// and empties its battery. So, as the stock firmware does on a fault: say
// what happened and turn off.

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    cortex_m::interrupt::disable();
    let _ = writeln!(Emergency, "\n{info}");
    off()
}

#[exception]
unsafe fn HardFault(frame: &ExceptionFrame) -> ! {
    let _ = writeln!(Emergency, "\nHardFault, pc = {:#010x}", frame.pc());
    off()
}
