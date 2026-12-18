//! The configuration port of the FPGA, chip select PB4, and the one thing
//! this firmware does on it: reading the 768 bytes of the user flash
//! (UFM), where the calibration and the serial number are.
//!
//! **This port can erase the FPGA for good**, see "Not erasing the FPGA"
//! in `docs/fpga.md`. Hence the rules of this file:
//!
//! - Every byte that goes out with PB4 low is one of the constants below,
//!   or zero while the answer is clocked in. No function takes an opcode.
//! - The constants are the frames of the stock read (`0x080157e8`) and
//!   nothing else. No erase, no program, no refresh: `0e`, `70`, `c9`,
//!   `5e`, `ce`, `79` and `46` are not to appear here, ever.
//! - PB4 is owned by `Port` and by nobody else.
//!
//! The frames are the MachXO2's: enable in transparent mode (the FPGA
//! goes on working), read status, set the address to the start of the
//! UFM, read pages, disable, no-op.

use embassy_stm32::gpio::Output;
use embassy_stm32::mode::Blocking;
use embassy_stm32::spi::Spi;
use embassy_stm32::spi::mode::Master;
use embassy_time::Duration;

use crate::time;

/// Bytes read: 48 pages of 16. The record in them is 760 long, see
/// `docs/calibration.md`.
pub const SIZE: usize = 768;
const PAGE: usize = 16;

/// The frames, each with its own chip select. See "Reading the UFM" in
/// `docs/calibration.md` for the sequence.
const ENABLE: [u8; 4] = [0x74, 0x08, 0x00, 0x00];
const STATUS: [u8; 4] = [0x3c, 0x00, 0x00, 0x00];
const ADDRESS: [u8; 4] = [0x47, 0x00, 0x00, 0x00];
/// Read 49 pages: the first that comes is a dummy, then the 48.
const READ: [u8; 4] = [0xca, 0x10, 0x00, 0x31];
const DISABLE: [u8; 3] = [0x26, 0x00, 0x00];
const IDLE: [u8; 8] = [0xff; 8];

const _: () = assert!(READ[3] as usize == SIZE / PAGE + 1);

/// Bit of the status: busy.
const BUSY: u32 = 1 << 12;

/// How often the status is asked for after the enable, 1 ms apart. The
/// stock firmware asks for ever, and prints a line in between.
const POLLS: u32 = 100;

#[derive(Clone, Copy, Debug)]
pub enum Error {
    /// Every byte read was `0xff`: nothing drives the data line.
    NoAnswer,
    /// The FPGA said busy all the time.
    Busy,
    /// Every byte of the UFM is zero, which is how it reads when erased.
    Blank,
}

/// The chip select of the configuration port.
pub struct Port {
    cs: Output<'static>,
}

impl Port {
    /// `cs` is PB4, and has to be high already.
    pub fn new(cs: Output<'static>) -> Self {
        Self { cs }
    }

    /// One frame that only writes one of the constants.
    fn frame(&mut self, spi: &mut Spi<'static, Blocking, Master>, frame: &'static [u8]) {
        self.cs.set_low();
        let _ = spi.blocking_write(frame);
        self.cs.set_high();
    }

    /// The status of the MachXO2, 32 bits, high byte first.
    fn status(&mut self, spi: &mut Spi<'static, Blocking, Master>) -> u32 {
        let mut value = [0u8; 4];
        self.cs.set_low();
        let _ = spi.blocking_write(&STATUS);
        let _ = spi.blocking_transfer_in_place(&mut value);
        self.cs.set_high();
        u32::from_be_bytes(value)
    }

    /// Reads the UFM into `record`. The chip select of the registers, PA4,
    /// has to be high, and nothing else may use the SPI until this is
    /// done.
    pub async fn read(
        &mut self,
        spi: &mut Spi<'static, Blocking, Master>,
        record: &mut [u8; SIZE],
    ) -> Result<(), Error> {
        self.frame(spi, &ENABLE);

        let mut ready = Err(Error::Busy);
        for _ in 0..POLLS {
            let status = self.status(spi);
            if status == u32::MAX {
                ready = Err(Error::NoAnswer);
            } else if status & BUSY == 0 {
                ready = Ok(());
                break;
            } else {
                ready = Err(Error::Busy);
            }
            self.frame(spi, &IDLE);
            time::after(Duration::from_millis(1)).await;
        }

        if ready.is_ok() {
            self.frame(spi, &ADDRESS);
            // Zero goes out while the answer comes in, as in the stock
            // firmware.
            let mut dummy = [0u8; PAGE];
            record.fill(0);
            self.cs.set_low();
            let _ = spi.blocking_write(&READ);
            let _ = spi.blocking_transfer_in_place(&mut dummy);
            let _ = spi.blocking_transfer_in_place(record);
            self.cs.set_high();
        }

        // Whatever happened, the FPGA is told that this is over.
        self.frame(spi, &DISABLE);
        self.frame(spi, &IDLE);

        ready?;
        if record.iter().all(|&b| b == 0xff) {
            Err(Error::NoAnswer)
        } else if record.iter().all(|&b| b == 0) {
            Err(Error::Blank)
        } else {
            Ok(())
        }
    }
}
