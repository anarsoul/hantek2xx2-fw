//! The configuration port of the FPGA, chip select PB4, and the one thing
//! this firmware does on it: reading the 768 bytes of the user flash
//! (UFM), where the calibration and the serial number are.
//!
//! **This port can erase the FPGA for good**, see "Not erasing the FPGA"
//! in `docs/fpga.md`. Hence the rules of this file:
//!
//! - Every byte that goes out with PB4 low is one of the constants below,
//!   or zero while the answer is clocked in. No function takes an opcode.
//! - Without the feature `fpga-readback` the constants are the frames of
//!   the stock read (`0x080157e8`) and nothing else. No erase, no
//!   program, no refresh: `0e`, `70`, `c9`, `5e`, `ce`, `79`, `b4`, `e4`
//!   and `f8` are not to appear here, ever, nor `46` outside `readback`.
//! - PB4 is owned by `Port` and by nobody else.
//!
//! With the feature `fpga-readback`, `readback` at the end adds reads,
//! all from FPGA-TN-02155-5.1, table 9.3: `e0`, `c0`, `19`, `e7`, `fb`,
//! `fa`, and the configuration flash with `46` (the page pointer to its
//! start) and `73`; see "Reading the configuration back" in
//! `docs/fpga.md`. Still no erase, program or refresh.
//!
//! `Wires` at the end lends the port to
//! `gateware.rs`, which has the frames for loading the SRAM as constants
//! of its own, an erase of the SRAM and a refresh among them.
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

    /// Enables the port in transparent mode, the FPGA going on working,
    /// and waits for it not to be busy.
    async fn enable(&mut self, spi: &mut Spi<'static, Blocking, Master>) -> Result<(), Error> {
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
        ready
    }

    /// Reads the UFM into `record`. The chip select of the registers, PA4,
    /// has to be high, and nothing else may use the SPI until this is
    /// done.
    pub async fn read(
        &mut self,
        spi: &mut Spi<'static, Blocking, Master>,
        record: &mut [u8; SIZE],
    ) -> Result<(), Error> {
        let ready = self.enable(spi).await;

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

/// Reading the IDs and the configuration flash back: the feature
/// `fpga-readback` only.
#[cfg(feature = "fpga-readback")]
mod readback {
    use super::*;

    /// Bytes of `Port::ids`: IDCODE (4), USERCODE (4), TraceID (8), the
    /// status before the enable (4) and after it (4), the feature row (8),
    /// FEABITS (2), the OTP fuses (1). Each as it came, high byte first.
    pub const IDS: usize = 35;
    /// Bytes of one piece of the configuration flash that `Port::config`
    /// reads: 64 pages.
    pub const CHUNK: usize = 1024;
    /// Pages of the configuration flash of the MachXO2-1200HC, IDCODE
    /// `012ba043` (FPGA-TN-02155, table 9.1).
    pub const CONFIG_PAGES: usize = 2175;
    /// Pieces of `CHUNK` bytes in `CONFIG_PAGES`, the last one shorter.
    pub const CHUNKS: usize = CONFIG_PAGES.div_ceil(CHUNK / PAGE);

    const IDCODE: [u8; 4] = [0xe0, 0x00, 0x00, 0x00];
    const USERCODE: [u8; 4] = [0xc0, 0x00, 0x00, 0x00];
    const TRACE_ID: [u8; 4] = [0x19, 0x00, 0x00, 0x00];
    const FEATURE: [u8; 4] = [0xe7, 0x00, 0x00, 0x00];
    const FEABITS: [u8; 4] = [0xfb, 0x00, 0x00, 0x00];
    const OTP: [u8; 4] = [0xfa, 0x00, 0x00, 0x00];
    /// LSC_INIT_ADDRESS: the page pointer to the start of the configuration
    /// flash.
    const CONFIG_ADDRESS: [u8; 4] = [0x46, 0x00, 0x00, 0x00];
    /// LSC_READ_INCR_NV with M = 1, as `READ` has it; the count of pages
    /// follows, high byte first, one more than wanted.
    const READ_CONFIG: [u8; 2] = [0x73, 0x10];

    const _: () = assert!(CONFIG_PAGES < 0x3fff);

    impl Port {
        /// A frame of one of the constants above, and the answer to it.
        /// Zero goes out while the answer comes in.
        fn query(
            &mut self,
            spi: &mut Spi<'static, Blocking, Master>,
            frame: &'static [u8; 4],
            answer: &mut [u8],
        ) {
            answer.fill(0);
            self.cs.set_low();
            let _ = spi.blocking_write(frame);
            let _ = spi.blocking_transfer_in_place(answer);
            self.cs.set_high();
        }

        /// The IDs, the status and the rows that say how the FPGA is
        /// protected, into `ids` as `IDS` describes. The first four before
        /// the enable, the rest after it; the status after the enable says
        /// in bit 11 whether the flash can be read.
        pub async fn ids(
            &mut self,
            spi: &mut Spi<'static, Blocking, Master>,
            ids: &mut [u8; IDS],
        ) -> Result<(), Error> {
            ids.fill(0);
            self.query(spi, &IDCODE, &mut ids[0..4]);
            self.query(spi, &USERCODE, &mut ids[4..8]);
            self.query(spi, &TRACE_ID, &mut ids[8..16]);
            self.query(spi, &STATUS, &mut ids[16..20]);

            let ready = self.enable(spi).await;
            if ready.is_ok() {
                self.query(spi, &STATUS, &mut ids[20..24]);
                self.query(spi, &FEATURE, &mut ids[24..32]);
                self.query(spi, &FEABITS, &mut ids[32..34]);
                self.query(spi, &OTP, &mut ids[34..35]);
            }
            self.frame(spi, &DISABLE);
            self.frame(spi, &IDLE);

            ready?;
            if ids.iter().all(|&b| b == 0xff) {
                Err(Error::NoAnswer)
            } else {
                Ok(())
            }
        }

        /// Piece `chunk` of the configuration flash, `CHUNK` bytes from page
        /// `chunk * 64`, into `data`; the number of bytes read, fewer in the
        /// last piece, 0 past the end. Every piece is read from page 0 on:
        /// the pages before it are clocked in and dropped, so that no
        /// command but `46` sets the address.
        pub async fn config(
            &mut self,
            spi: &mut Spi<'static, Blocking, Master>,
            chunk: usize,
            data: &mut [u8; CHUNK],
        ) -> Result<usize, Error> {
            data.fill(0);
            let per_chunk = CHUNK / PAGE;
            if chunk >= CHUNKS {
                return Ok(0);
            }
            let first = chunk * per_chunk;
            let pages = per_chunk.min(CONFIG_PAGES - first);
            // The first page comes twice.
            let count = (first + pages + 1) as u16;
            let [high, low] = count.to_be_bytes();

            let ready = self.enable(spi).await;
            if ready.is_ok() {
                self.frame(spi, &CONFIG_ADDRESS);
                let mut skip = [0u8; PAGE];
                self.cs.set_low();
                let _ = spi.blocking_write(&READ_CONFIG);
                let _ = spi.blocking_write(&[high, low]);
                for _ in 0..first + 1 {
                    skip.fill(0);
                    let _ = spi.blocking_transfer_in_place(&mut skip);
                }
                let _ = spi.blocking_transfer_in_place(&mut data[..pages * PAGE]);
                self.cs.set_high();
            }
            self.frame(spi, &DISABLE);
            self.frame(spi, &IDLE);

            ready?;
            Ok(pages * PAGE)
        }
    }
}

#[cfg(feature = "fpga-readback")]
pub use readback::{CHUNK, CHUNKS, IDS};

/// The wires for `gateware::load`. What goes
/// out are the constants of `gateware.rs`.
pub struct Wires<'a> {
    pub port: &'a mut Port,
    pub spi: &'a mut Spi<'static, Blocking, Master>,
    /// The chip select of the registers, PA4: high but in `version`.
    pub registers: &'a mut Output<'static>,
}

impl crate::gateware::Port for Wires<'_> {
    fn send(&mut self, frame: &'static [u8]) {
        self.port.frame(self.spi, frame);
    }

    fn send_with(&mut self, frame: &'static [u8; 4], mut data: impl Iterator<Item = u8>) -> bool {
        self.port.cs.set_low();
        let mut sent = self.spi.blocking_write(frame).is_ok();
        // The FPGA waits between two pieces: the clock is ours.
        let mut piece = [0u8; 32];
        loop {
            let mut count = 0;
            for (to, byte) in piece.iter_mut().zip(&mut data) {
                *to = byte;
                count += 1;
            }
            if count == 0 {
                break;
            }
            sent &= self.spi.blocking_write(&piece[..count]).is_ok();
        }
        self.port.cs.set_high();
        sent
    }

    fn ask(&mut self, frame: &'static [u8; 4]) -> u32 {
        let mut value = [0u8; 4];
        self.port.cs.set_low();
        let _ = self.spi.blocking_write(frame);
        let _ = self.spi.blocking_transfer_in_place(&mut value);
        self.port.cs.set_high();
        u32::from_be_bytes(value)
    }

    fn version(&mut self) -> [u8; 8] {
        let mut value = [0xff; 8];
        // Hantek's design does not hear one frame in two hundred.
        for _ in 0..4 {
            value.fill(0xff);
            self.registers.set_low();
            let _ = self.spi.blocking_write(&[0xa0u8, 0x05, 0xa0]);
            let _ = self.spi.blocking_transfer_in_place(&mut value);
            self.registers.set_high();
            if value != [0xff; 8] {
                break;
            }
        }
        value
    }

    async fn wait(&mut self, ms: u32) {
        time::after(Duration::from_millis(ms.into())).await;
    }
}
