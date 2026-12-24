//! The wires to the FPGA: SPI1, the chip select of its registers, PA4,
//! and the configuration port, which is in `ufm::Port`. What goes over
//! them is in `fpga.rs`. One call here is one frame, from the chip
//! select going low to its going high.
//!
//! On the computer `src/sim/link.rs` takes the place of this file, with
//! a model of the FPGA.

use embassy_stm32::Peri;
use embassy_stm32::gpio::Output;
use embassy_stm32::mode::Blocking;
use embassy_stm32::peripherals::{PA5, PA6, PA7, SPI1};
use embassy_stm32::spi::mode::Master;
use embassy_stm32::spi::{Config, Spi};
use embassy_stm32::time::Hertz;

use crate::ufm;

pub struct Pins {
    pub spi: Peri<'static, SPI1>,
    pub sck: Peri<'static, PA5>,
    pub miso: Peri<'static, PA6>,
    pub mosi: Peri<'static, PA7>,
    /// Chip select of the registers, low active. Comes high from `main`.
    pub cs: Output<'static>,
    /// The configuration port, with its chip select PB4.
    pub config: ufm::Port,
}

pub struct Link {
    spi: Spi<'static, Blocking, Master>,
    cs: Output<'static>,
    /// Held for good: dropping it would turn PB4 into an input.
    config: ufm::Port,
}

impl Link {
    pub fn new(pins: Pins) -> Self {
        // As the stock firmware: mode 0, MSB first, PCLK2/4.
        let mut config = Config::default();
        config.frequency = Hertz::mhz(18);
        Self {
            spi: Spi::new_blocking(pins.spi, pins.sck, pins.mosi, pins.miso, config),
            cs: pins.cs,
            config: pins.config,
        }
    }

    /// A frame that only writes.
    pub fn send(&mut self, frame: &[u8]) {
        self.cs.set_low();
        // Cannot fail in a way that matters: the only error is an overrun,
        // and every byte is read before the next is sent.
        let _ = self.spi.blocking_write(frame);
        self.cs.set_high();
    }

    /// A frame that only writes: the head, then the pairs of bytes.
    pub fn send_pairs(&mut self, head: &[u8], pairs: impl Iterator<Item = [u8; 2]>) {
        self.cs.set_low();
        let _ = self.spi.blocking_write(head);
        for pair in pairs {
            let _ = self.spi.blocking_write(&pair);
        }
        self.cs.set_high();
    }

    /// A frame that reads: the head goes out, then `value`, and what
    /// comes meanwhile takes its place.
    pub fn exchange(&mut self, head: &[u8], value: &mut [u8]) {
        self.cs.set_low();
        let _ = self.spi.blocking_write(head);
        let _ = self.spi.blocking_transfer_in_place(value);
        self.cs.set_high();
    }

    /// Reads the UFM through the configuration port. The chip select of
    /// the registers is high between two frames.
    pub async fn read_ufm(&mut self, record: &mut [u8; ufm::SIZE]) -> Result<(), ufm::Error> {
        self.cs.set_high();
        self.config.read(&mut self.spi, record).await
    }

    /// The IDs and the status of the configuration port, see `ufm::IDS`.
    #[cfg(feature = "fpga-readback")]
    pub async fn read_ids(&mut self, ids: &mut [u8; ufm::IDS]) -> Result<(), ufm::Error> {
        self.cs.set_high();
        self.config.ids(&mut self.spi, ids).await
    }

    /// Piece `chunk` of the configuration flash, see `ufm::Port::config`.
    #[cfg(feature = "fpga-readback")]
    pub async fn read_config(
        &mut self,
        chunk: usize,
        data: &mut [u8; ufm::CHUNK],
    ) -> Result<usize, ufm::Error> {
        self.cs.set_high();
        self.config.config(&mut self.spi, chunk, data).await
    }

    /// Loads the gateware into the SRAM of the FPGA, or the design in its
    /// flash again.
    #[cfg(feature = "fpga-load")]
    pub async fn gateware(&mut self, task: crate::gateware::Task) -> crate::gateware::Report {
        self.cs.set_high();
        let mut wires = ufm::Wires {
            port: &mut self.config,
            spi: &mut self.spi,
            registers: &mut self.cs,
        };
        crate::gateware::run(&mut wires, task).await
    }
}
