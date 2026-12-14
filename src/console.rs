//! Debug output on USART1: PA9, 115200 8N1, where the stock firmware and
//! the bootloader print too. See `docs/power.md`.
//!
//! Writes block, with interrupts masked, for 87 us a character: fit for
//! messages at start and for errors, not for anything in a fast path.

use core::cell::RefCell;
use core::fmt::{self, Write};

use embassy_stm32::Peri;
use embassy_stm32::mode::Blocking;
use embassy_stm32::pac;
use embassy_stm32::peripherals::{PA9, USART1};
use embassy_stm32::usart::{Config, UartTx};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

static CONSOLE: Mutex<CriticalSectionRawMutex, RefCell<Option<Console>>> =
    Mutex::new(RefCell::new(None));

struct Console(UartTx<'static, Blocking>);

impl Write for Console {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for line in s.split_inclusive('\n') {
            let (text, newline) = match line.strip_suffix('\n') {
                Some(text) => (text, true),
                None => (line, false),
            };
            self.0
                .blocking_write(text.as_bytes())
                .map_err(|_| fmt::Error)?;
            if newline {
                self.0.blocking_write(b"\r\n").map_err(|_| fmt::Error)?;
            }
        }
        Ok(())
    }
}

/// Sets USART1 up. What is printed before this is lost.
pub fn init(usart: Peri<'static, USART1>, tx: Peri<'static, PA9>) {
    let mut config = Config::default();
    config.baudrate = 115200;
    // The only error is a baud rate that cannot be made.
    let uart = UartTx::new_blocking(usart, tx, config).unwrap();
    CONSOLE.lock(|c| *c.borrow_mut() = Some(Console(uart)));
}

#[doc(hidden)]
pub fn print(args: fmt::Arguments) {
    CONSOLE.lock(|c| {
        if let Some(console) = c.borrow_mut().as_mut() {
            let _ = console.write_fmt(args);
        }
    });
}

/// Writes to USART1 past the driver and its lock, for the panic and fault
/// handlers. Works on what the bootloader set up too, should the panic
/// come before [`init`].
pub struct Emergency;

impl Write for Emergency {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let usart = pac::USART1;
        for &b in s.as_bytes() {
            if b == b'\n' {
                while !usart.sr().read().txe() {}
                usart.dr().write(|w| w.set_dr(b'\r' as u16));
            }
            while !usart.sr().read().txe() {}
            usart.dr().write(|w| w.set_dr(b as u16));
        }
        while !usart.sr().read().tc() {}
        Ok(())
    }
}

#[macro_export]
macro_rules! print {
    ($($arg:tt)*) => {
        $crate::console::print(format_args!($($arg)*))
    };
}

#[macro_export]
macro_rules! println {
    () => {
        $crate::console::print(format_args!("\n"))
    };
    ($($arg:tt)*) => {
        $crate::console::print(format_args!("{}\n", format_args!($($arg)*)))
    };
}
