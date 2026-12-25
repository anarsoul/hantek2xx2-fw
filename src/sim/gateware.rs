//! The configuration port of the FPGA as far as `gateware.rs` uses it,
//! for its tests and for `DIAG:FPGA:LOAD` of the virtual device. Written
//! from FPGA-TN-02155-5.1 and from the status that a 2C72 gave.
//! `Design` is the gateware that was loaded, by what `xo2/` of
//! hantek2xx2-gw shows of it; `gateware/third.v` takes captures as Hantek's
//! design does, so it is `fpga.rs` here that has it.

use crate::gateware::{
    BITSTREAM, BURST, DISABLE, ENABLE_SRAM, ERASE_SRAM, IDCODE, IDLE, Port, REFRESH, STATUS,
};

/// What register 05 of `gateware/third.v` reads.
pub const THIRD_VERSION: [u8; 8] = [0x47, 0x57, 0x03, 0x01, 0, 0, 0xf3, 0];

/// The registers of `gateware/first.v` or `gateware/second.v`.
pub struct Design {
    second: bool,
    pub third: bool,
    /// Registers `00` to `1f` as they were written.
    registers: [u8; 32],
    ring: [u8; 6144],
    /// The status was not asked for since the start: it is still on its way.
    taking: bool,
}

impl Design {
    pub fn new() -> Self {
        Self {
            // Any other file answers as the first.
            second: BITSTREAM == include_bytes!("../../fpga/second.bit"),
            third: BITSTREAM == include_bytes!("../../fpga/third.bit"),
            registers: [0; 32],
            ring: [0; 6144],
            taking: false,
        }
    }

    pub fn version(&self) -> [u8; 8] {
        if self.second {
            [0x47, 0x57, 0x02, 0x01, 0, 0, 0xf2, 0]
        } else if self.third {
            THIRD_VERSION
        } else {
            [0x47, 0x57, 0x01, 0, 0, 0, 0xf1, 0]
        }
    }

    pub fn write(&mut self, frame: &[u8]) {
        let [0xa8, register, value @ ..] = frame else {
            return;
        };
        let from = usize::from(*register);
        if let Some(to) = self.registers.get_mut(from..from + value.len()) {
            to.copy_from_slice(value);
        }
        if from == 0x17 {
            self.taking = true;
            // At GND the offset does nothing. At 500 mV/div the code goes
            // up by one for 5 steps of it, from the middle at 33400, as the
            // calibration of a 2C72 has it. A step of noise; the
            // edge of the clock makes no difference.
            let offset = u16::from_le_bytes([self.registers[0x0a], self.registers[0x0b]]);
            let code = if self.registers[0x16] & 4 != 0 {
                (128 + (i32::from(offset) - 33_400) / 5).clamp(0, 255)
            } else {
                15
            };
            let pattern = self.registers[0x16] & 2 != 0;
            for (a, byte) in self.ring.iter_mut().enumerate() {
                *byte = if pattern {
                    (a ^ a >> 8) as u8
                } else {
                    (code as usize + (a / 7) % 2).min(255) as u8
                };
            }
        }
    }

    pub fn read(&mut self, head: &[u8], value: &mut [u8]) {
        let status = if self.taking { 0x0c } else { 0x32 };
        for (n, byte) in value.iter_mut().enumerate() {
            *byte = match *head {
                [0xa0, 0x05, ..] => self.version().get(n).copied().unwrap_or(0),
                [0xa0, 0x00, ..] if self.second => status,
                [0xa4, 0x01, low, high, ..] if self.second => {
                    self.ring[(usize::from(u16::from_le_bytes([low, high])) + n) % 6144]
                }
                _ => 0,
            };
        }
        if let [0xa0, 0x00, ..] = *head {
            self.taking = false;
        }
    }
}

/// What the FPGA does wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(test), expect(dead_code, reason = "for the tests"))]
pub enum Fault {
    OtherChip,
    NoAnswer,
    NotRefreshed,
    /// The enable is taken for that of the flash.
    Flash,
    Transparent,
    NotEnabled,
    BusyAfterEnable,
    NotErased,
    FailAfterErase,
    NotDone,
    FailAfterLoad,
    /// The status is 0 for a few times after the bitstream, or for good.
    SilentAtFirst,
    SilentAfterLoad,
}

/// What is in the SRAM.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Sram {
    /// The design of the flash.
    Flash,
    Erased,
    Loaded,
}

pub struct Model {
    fault: Option<Fault>,
    sram: Sram,
    /// The bits of the status but for DONE.
    status: u32,
    /// How often the status is asked for since the bitstream.
    asked: u32,
    pub design: Design,
    /// The frames that were sent, but for those that ask.
    pub sent: Vec<Vec<u8>>,
}

impl Model {
    pub fn new(fault: Option<Fault>) -> Self {
        Self {
            fault,
            sram: Sram::Flash,
            // After the UFM was read: transparent, for the flash.
            status: 0x0008_0009,
            asked: 0,
            design: Design::new(),
            sent: Vec::new(),
        }
    }

    /// The gateware runs, and not the design of the flash.
    pub fn loaded(&self) -> bool {
        self.sram == Sram::Loaded
    }

    fn has(&self, fault: Fault) -> bool {
        self.fault == Some(fault)
    }
}

impl Port for Model {
    fn send(&mut self, frame: &'static [u8]) {
        self.sent.push(frame.to_vec());
        if frame == REFRESH {
            (self.sram, self.status) = (Sram::Flash, 0x0008_0000);
        } else if frame == ENABLE_SRAM {
            self.status = match self.fault {
                Some(Fault::Flash) => 0x0008_0c08,
                Some(Fault::Transparent) => 0x0008_0e01,
                Some(Fault::NotEnabled) => 0x0008_0000,
                Some(Fault::BusyAfterEnable) => 0x0008_1e00,
                _ => 0x0008_0e00,
            };
        } else if frame == ERASE_SRAM {
            if !self.has(Fault::NotErased) {
                self.sram = Sram::Erased;
            }
            if self.has(Fault::FailAfterErase) {
                self.status |= 1 << 13;
            }
        } else if frame == DISABLE {
            self.status &= !0x0e00;
        } else {
            assert_eq!(frame, IDLE, "a frame that the model does not know");
        }
    }

    fn send_with(&mut self, frame: &'static [u8; 4], data: &'static [u8]) -> bool {
        assert_eq!((frame, data), (&BURST, BITSTREAM));
        self.sent.push([frame, data].concat());
        if self.has(Fault::FailAfterLoad) {
            self.status |= 1 << 13;
        } else if self.sram == Sram::Erased && !self.has(Fault::NotDone) {
            self.sram = Sram::Loaded;
            self.design = Design::new();
        }
        true
    }

    fn ask(&mut self, frame: &'static [u8; 4]) -> u32 {
        if self.has(Fault::NoAnswer) {
            return u32::MAX;
        }
        if *frame == IDCODE {
            return if self.has(Fault::OtherChip) {
                0x012b_b043
            } else {
                0x012b_a043
            };
        }
        assert_eq!(*frame, STATUS, "a question that the model does not know");
        if self.loaded() {
            self.asked += 1;
            if self.has(Fault::SilentAfterLoad) || self.has(Fault::SilentAtFirst) && self.asked < 4
            {
                return 0;
            }
        }
        let done = self.sram != Sram::Erased && !self.has(Fault::NotRefreshed);
        self.status | u32::from(done) << 8
    }

    fn version(&mut self) -> [u8; 8] {
        match self.sram {
            Sram::Flash => [0x02, 0x00, 0x01, 0x09, 0x13, 0x31, 0x07, 0x00],
            Sram::Erased => [0xff; 8],
            Sram::Loaded => self.design.version(),
        }
    }

    async fn wait(&mut self, _ms: u32) {}
}
