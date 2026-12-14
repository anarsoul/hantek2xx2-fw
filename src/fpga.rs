//! The link to the FPGA: SPI1 and the chip select of its registers, PA4.
//! See "The link" in `docs/fpga.md`.
//!
//! Reads only so far: no register is written, so the FPGA stays as it
//! came up.
//!
//! The other chip select, PB4, is the configuration port, which can erase
//! the FPGA. It is not known here: `main` holds it high. See "Not erasing
//! the FPGA" in `docs/fpga.md`.

use embassy_stm32::Peri;
use embassy_stm32::gpio::Output;
use embassy_stm32::mode::Blocking;
use embassy_stm32::peripherals::{PA5, PA6, PA7, SPI1};
use embassy_stm32::spi::mode::Master;
use embassy_stm32::spi::{Config, Spi};
use embassy_stm32::time::Hertz;
use embassy_time::{Duration, Ticker};

use crate::println;
use crate::ui::{EVENTS, Event};

/// First byte of the frame that reads a register.
const READ: u8 = 0xa0;

/// Registers read, see "Registers read" in `docs/fpga.md`.
const REG_STATUS: u8 = 0x00;
const REG_VERSION: u8 = 0x05;

/// How often a read that was not answered is tried, in all.
const ATTEMPTS: u32 = 3;

/// The longest register, the version.
const LONGEST: usize = 8;

pub struct Pins {
    pub spi: Peri<'static, SPI1>,
    pub sck: Peri<'static, PA5>,
    pub miso: Peri<'static, PA6>,
    pub mosi: Peri<'static, PA7>,
    /// Chip select of the registers, low active. Comes high from `main`.
    pub cs: Output<'static>,
}

/// What became of the reads so far. See "One transfer in two hundred is
/// not answered" in `docs/quirks.md`.
#[derive(Clone, Copy, Default)]
pub struct Counters {
    /// Transfers, every attempt counted.
    pub transfers: u32,
    /// Transfers in which every byte read was `0xff`.
    pub unanswered: u32,
    /// Reads given up after `ATTEMPTS` transfers.
    pub failed: u32,
}

struct Fpga {
    spi: Spi<'static, Blocking, Master>,
    cs: Output<'static>,
    counters: Counters,
}

impl Fpga {
    fn new(pins: Pins) -> Self {
        // As the stock firmware: mode 0, MSB first, PCLK2/4.
        let mut config = Config::default();
        config.frequency = Hertz::mhz(18);
        let spi = Spi::new_blocking(pins.spi, pins.sck, pins.mosi, pins.miso, config);
        Self {
            spi,
            cs: pins.cs,
            counters: Counters::default(),
        }
    }

    /// One read of a register, as it comes.
    fn read_once(&mut self, reg: u8, value: &mut [u8]) {
        // The third byte is ignored by the FPGA; the stock firmware sends
        // the first again. The value is clocked out with `ff`.
        let mut frame = [0xff; 3 + LONGEST];
        frame[..3].copy_from_slice(&[READ, reg, READ]);
        let frame = &mut frame[..3 + value.len()];
        self.cs.set_low();
        // Cannot fail in a way that matters: the only error is an overrun,
        // and every byte is read before the next is sent.
        let _ = self.spi.blocking_transfer_in_place(frame);
        self.cs.set_high();
        value.copy_from_slice(&frame[3..]);
        self.counters.transfers += 1;
    }

    /// Reads a register, again if every byte is `0xff`: that is the FPGA
    /// not answering. False if it never answered; `value` is all `0xff`
    /// then.
    fn read(&mut self, reg: u8, value: &mut [u8]) -> bool {
        for _ in 0..ATTEMPTS {
            self.read_once(reg, value);
            if value.iter().any(|&b| b != 0xff) {
                return true;
            }
            self.counters.unanswered += 1;
        }
        self.counters.failed += 1;
        false
    }

    fn status(&mut self) -> Option<u8> {
        let mut value = [0];
        self.read(REG_STATUS, &mut value).then_some(value[0])
    }

    fn version(&mut self) -> Option<[u8; 8]> {
        let mut value = [0; 8];
        self.read(REG_VERSION, &mut value).then_some(value)
    }
}

/// Reads the version once and the status ten times a second, and tells
/// the console and the screen.
#[embassy_executor::task]
pub async fn task(pins: Pins) {
    let mut fpga = Fpga::new(pins);

    let version = fpga.version();
    match version {
        Some(v) => println!("FPGA version: {:02x?}", v),
        None => println!("FPGA version: no answer"),
    }
    EVENTS.send(Event::FpgaVersion(version)).await;

    let mut ticker = Ticker::every(Duration::from_millis(100));
    // Not a status the FPGA gives: bits 2 to 4 are a state below 6.
    let mut last = Some(0xfe);
    let mut polls = 0u32;
    loop {
        let status = fpga.status();
        if status != last {
            last = status;
            match status {
                Some(s) => println!("FPGA status: {:02x}", s),
                None => println!("FPGA status: no answer"),
            }
        }
        polls += 1;
        if polls.is_multiple_of(10) {
            let c = fpga.counters;
            if polls.is_multiple_of(600) {
                println!(
                    "FPGA: {} transfers, {} unanswered, {} reads failed",
                    c.transfers, c.unanswered, c.failed
                );
            }
            EVENTS
                .send(Event::FpgaStatus {
                    status,
                    counters: c,
                })
                .await;
        }
        ticker.next().await;
    }
}
