//! Debug output on USART1: PA9, 115200 8N1, where the stock firmware and
//! the bootloader print too. See `docs/power.md`. A copy goes to the USB
//! serial port while a program has that open, see `usb.rs`.
//!
//! What is printed goes into a buffer, and the interrupt of USART1 sends
//! it, 87 us a character. Interrupts are masked for the copy into the
//! buffer and no longer: USB cannot wait for a line to go out (seen on a
//! device, see `usb.rs`). When the buffer is full the caller waits and
//! sends characters itself, so nothing is lost, and printing works from
//! any context, an interrupt handler included.

use core::cell::RefCell;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, Ordering};

use embassy_stm32::Peri;
use embassy_stm32::interrupt;
use embassy_stm32::interrupt::{InterruptExt, Priority};
use embassy_stm32::pac;
use embassy_stm32::peripherals::{PA9, USART1};
use embassy_stm32::usart::{Config, UartTx};
use embassy_sync::blocking_mutex::Mutex;
use embassy_sync::blocking_mutex::raw::CriticalSectionRawMutex;

/// Bytes waiting to be sent.
const BUFFER: usize = 2048;
/// The longest piece printed at once; what is beyond is cut off.
const PIECE: usize = 256;
/// Turns of the loops in `flush` before it gives up: about 250 ms at
/// least, a turn being a microsecond and more, where a full buffer takes
/// 180 ms. A USART that never gets ready, which was not seen, would hold
/// up the power off with it.
const FLUSH_TURNS: u32 = 250_000;

struct Ring {
    bytes: [u8; BUFFER],
    /// Where the next byte to send is, and how many there are.
    first: usize,
    len: usize,
}

impl Ring {
    fn push(&mut self, bytes: &[u8]) -> bool {
        if bytes.len() > BUFFER - self.len {
            return false;
        }
        for &b in bytes {
            self.bytes[(self.first + self.len) % BUFFER] = b;
            self.len += 1;
        }
        true
    }

    fn pop(&mut self) -> Option<u8> {
        if self.len == 0 {
            return None;
        }
        let b = self.bytes[self.first];
        self.first = (self.first + 1) % BUFFER;
        self.len -= 1;
        Some(b)
    }
}

static RING: Mutex<CriticalSectionRawMutex, RefCell<Ring>> = Mutex::new(RefCell::new(Ring {
    bytes: [0; BUFFER],
    first: 0,
    len: 0,
}));
static READY: AtomicBool = AtomicBool::new(false);

/// Sets USART1 up. What is printed before this is lost.
pub fn init(usart: Peri<'static, USART1>, tx: Peri<'static, PA9>) {
    let mut config = Config::default();
    config.baudrate = 115200;
    // The only error is a baud rate that cannot be made.
    let uart = UartTx::new_blocking(usart, tx, config).unwrap();
    // Only its set-up is used: dropping it would undo that.
    core::mem::forget(uart);

    // Below everything that has to be in time.
    interrupt::USART1.set_priority(Priority::P14);
    interrupt::USART1.unpend();
    // SAFETY: the handler below is all that runs in it.
    unsafe { interrupt::USART1.enable() };
    READY.store(true, Ordering::Relaxed);
}

/// Sends one byte of the buffer if the transmitter is free, and turns its
/// interrupt off when the buffer is empty.
fn send_one() {
    RING.lock(|ring| {
        let usart = pac::USART1;
        if !usart.sr().read().txe() {
            return;
        }
        // Taken already only when a fault came in the middle of this.
        let Ok(mut ring) = ring.try_borrow_mut() else {
            return;
        };
        match ring.pop() {
            Some(b) => usart.dr().write(|w| w.set_dr(u16::from(b))),
            None => usart.cr1().modify(|w| w.set_txeie(false)),
        }
    });
}

/// Sends what is in the buffer and waits until it is out: for before
/// the device turns off, and for the fault handlers, whose own message
/// is to come after what was printed before. Works with interrupts off.
/// Gives up after `FLUSH_TURNS`, with what is left not sent.
pub fn flush() {
    if !READY.load(Ordering::Relaxed) {
        return;
    }
    let mut left = FLUSH_TURNS;
    while left != 0 && RING.lock(|ring| ring.try_borrow().is_ok_and(|r| r.len != 0)) {
        send_one();
        cortex_m::asm::delay(72);
        left -= 1;
    }
    while left != 0 && !pac::USART1.sr().read().tc() {
        cortex_m::asm::delay(72);
        left -= 1;
    }
}

#[interrupt]
fn USART1() {
    send_one();
}

/// Puts bytes into the buffer, all or none at a time, so that a piece is
/// not mixed with one from another context.
fn queue(bytes: &[u8]) {
    crate::usb::log(bytes);
    while !RING.lock(|ring| {
        let pushed = ring.borrow_mut().push(bytes);
        if pushed {
            pac::USART1.cr1().modify(|w| w.set_txeie(true));
        }
        pushed
    }) {
        // Full: make room, whatever the interrupt is doing or kept from.
        send_one();
    }
}

/// A piece of output, put together before it goes into the buffer.
struct Piece {
    bytes: [u8; PIECE],
    len: usize,
}

impl Write for Piece {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        for b in s.bytes() {
            // Room for the end of the line is kept, so that a line that
            // is cut off still ends.
            let room = PIECE - self.len;
            if b == b'\n' && room >= 2 {
                self.bytes[self.len] = b'\r';
                self.bytes[self.len + 1] = b'\n';
                self.len += 2;
            } else if b != b'\n' && room > 2 {
                self.bytes[self.len] = b;
                self.len += 1;
            }
        }
        Ok(())
    }
}

#[doc(hidden)]
pub fn print(args: fmt::Arguments) {
    if !READY.load(Ordering::Relaxed) {
        return;
    }
    let mut piece = Piece {
        bytes: [0; PIECE],
        len: 0,
    };
    let _ = piece.write_fmt(args);
    queue(&piece.bytes[..piece.len]);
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
