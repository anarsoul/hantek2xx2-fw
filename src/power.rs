//! The power key and turning off. See `docs/power.md`.
//!
//! The processor is never without power: "off" is its standby mode, which
//! lets go of PE1 and with it of the supply of everything else. The power
//! key on PA0, the wake-up pin, starts it again from reset.

use core::fmt::Write;
use core::panic::PanicInfo;
use core::sync::atomic::{AtomicBool, Ordering};

use cortex_m_rt::{ExceptionFrame, exception};
use embassy_executor::{InterruptExecutor, Spawner};
use embassy_stm32::Peri;
use embassy_stm32::gpio::{Input, Pull};
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::pac;
use embassy_stm32::peripherals::PA0;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;
use embassy_sync::signal::Signal;
use embassy_time::{Duration, Instant, Ticker};

use crate::buzzer;
use crate::console;
use crate::console::Emergency;
use crate::println;
use crate::storage;
use crate::time;

/// A press of the power key, as in the stock firmware: down for this
/// long.
const PRESS: Duration = Duration::from_millis(100);
/// Held for this long the key turns the device off even if the main
/// executor does not answer. As in the stock firmware too.
const HOLD: Duration = Duration::from_millis(3000);
/// Polls in a row that have to find the key up after power-on before
/// it counts.
const RELEASED: u32 = 3;
/// Between the key going up and power off: for the key to stop
/// bouncing and for the beep to end.
const SETTLE: Duration = Duration::from_millis(60);
const POLL: Duration = Duration::from_millis(20);

/// Words of the interrupt registers of the NVIC that the 60 interrupts
/// of this processor take.
const IRQ_WORDS: usize = 2;

/// Turns the device off. Does not return: the next thing the processor
/// runs is the bootloader.
pub fn off() -> ! {
    cortex_m::interrupt::disable();
    console::flush();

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

/// Set when the power key was pressed, or no key for the time of `Auto
/// power off`: the device is to turn off in good order.
static OFF_ASKED: Signal<CriticalSectionRawMutex, ()> = Signal::new();

/// Whether the power key is down, as `key_task` saw it last.
static KEY_DOWN: AtomicBool = AtomicBool::new(false);

/// Runs `key_task` from an interrupt, so that it goes on while a task of
/// the main executor hangs. USART3 is not connected to anything on the
/// board; only its interrupt is used.
static KEY_EXECUTOR: InterruptExecutor = InterruptExecutor::new();

#[interrupt]
unsafe fn USART3() {
    // SAFETY: this is the interrupt the executor was started with.
    unsafe { KEY_EXECUTOR.on_interrupt() }
}

/// Turns the device off as a press of the power key does.
pub fn request_off() {
    OFF_ASKED.signal(());
}

/// Starts the watch of the power key and the task that turns the device
/// off when it is pressed.
pub fn start(spawner: Spawner, pin: Peri<'static, PA0>) {
    interrupt::USART3.set_priority(Priority::P6);
    let key_spawner = KEY_EXECUTOR.start(interrupt::USART3);
    key_spawner.spawn(key_task(pin).unwrap());
    spawner.spawn(off_task().unwrap());
}

/// Watches the power key, as the tick interrupt of the stock firmware
/// does: a press asks the main executor to turn the device off, and a
/// hold of 3 s turns it off from here, whatever the rest is doing.
#[embassy_executor::task]
async fn key_task(pin: Peri<'static, PA0>) {
    // High while pressed.
    let key = Input::new(pin, Pull::Down);
    let mut ticker = Ticker::every(POLL);

    // The press that turned the device on does not count: the key has to
    // be let go first, and seen up a few times in a row, since it may
    // bounce while it is down. The stock firmware asks for three too.
    let mut up = 0;
    while up < RELEASED {
        ticker.next().await;
        up = if key.is_low() { up + 1 } else { 0 };
    }

    let mut pressed_since: Option<Instant> = None;
    let mut asked = false;
    loop {
        ticker.next().await;
        KEY_DOWN.store(key.is_high(), Ordering::Relaxed);
        if key.is_low() {
            pressed_since = None;
            asked = false;
            continue;
        }
        let held = pressed_since.get_or_insert_with(Instant::now).elapsed();
        if held >= PRESS && !asked {
            asked = true;
            println!("power key");
            request_off();
        }
        if held >= HOLD {
            println!("power key held, power off");
            off();
        }
    }
}

/// Turns the device off in good order when `OFF_ASKED` says so:
/// saves the settings first. A hold of 3 s with a main executor that
/// hangs turns it off without.
#[embassy_executor::task]
async fn off_task() {
    OFF_ASKED.wait().await;
    println!("power off");
    buzzer::beep();
    storage::save_settings();
    // Not before the key is let go: a rising edge on it is what wakes the
    // processor from standby, and a key that bounces on its way up would
    // turn the device on again. A key that stays down ends in the forced
    // power off of `key_task`.
    while KEY_DOWN.load(Ordering::Relaxed) {
        time::after(POLL).await;
    }
    time::after(SETTLE).await;
    off();
}

// A device that hangs with its supply on cannot be turned off by its key
// and empties its battery. So, as the stock firmware does on a fault: say
// what happened and turn off.

#[panic_handler]
fn panic(info: &PanicInfo) -> ! {
    cortex_m::interrupt::disable();
    console::flush();
    let _ = writeln!(Emergency, "\n{info}");
    off()
}

#[exception]
unsafe fn HardFault(frame: &ExceptionFrame) -> ! {
    console::flush();
    let _ = writeln!(Emergency, "\nHardFault, pc = {:#010x}", frame.pc());
    off()
}
