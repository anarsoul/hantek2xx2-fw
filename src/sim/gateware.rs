//! The configuration port of the FPGA as far as `gateware.rs` uses it,
//! for its tests and for the virtual device. Written from FPGA-TN-02155-5.1
//! and from the status that a 2C72 gave. What `gateware/third.v` does once
//! it is loaded is in `fpga.rs` here.

use crate::gateware::{
    BURST, DISABLE, ENABLE_SRAM, ERASE_SRAM, IDCODE, IDLE, Port, REFRESH, STATUS,
};

/// What register 05 of `gateware/third.v` reads, and of Hantek's design.
pub const OPEN_VERSION: [u8; 8] = [0x47, 0x57, 0x03, 0x01, 0, 0, 0xf3, 0];
pub const HANTEK_VERSION: [u8; 8] = [0x02, 0x00, 0x01, 0x09, 0x13, 0x31, 0x07, 0x00];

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
    /// Another design answers after it.
    OtherVersion,
    /// The version is zeros for the first 3 reads after each load, after the
    /// first load for good, or after every load.
    LateVersion,
    NoVersionOnce,
    NoVersion,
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
    /// How often the version was read since then.
    read: u32,
    /// How many bitstreams were taken.
    loads: u32,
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
            read: 0,
            loads: 0,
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

    fn send_with(&mut self, frame: &'static [u8; 4], data: impl Iterator<Item = u8>) -> bool {
        assert_eq!(frame, &BURST);
        let data: Vec<u8> = data.collect();
        assert!(data == include_bytes!("../../fpga/third.bit"));
        self.sent.push([&frame[..], &data].concat());
        if self.has(Fault::FailAfterLoad) {
            self.status |= 1 << 13;
        } else if self.sram == Sram::Erased && !self.has(Fault::NotDone) {
            self.sram = Sram::Loaded;
            (self.asked, self.read) = (0, 0);
            self.loads += 1;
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
        if self.loaded() {
            self.read += 1;
            let zeros = match self.fault {
                Some(Fault::NoVersion) => true,
                Some(Fault::NoVersionOnce) => self.loads == 1,
                Some(Fault::LateVersion) => self.read <= 3,
                _ => false,
            };
            if zeros {
                return [0; 8];
            }
        }
        match self.sram {
            Sram::Flash => HANTEK_VERSION,
            Sram::Erased => [0xff; 8],
            Sram::Loaded if self.has(Fault::OtherVersion) => [0x47, 0x57, 0x03, 0, 0, 0, 0xf3, 0],
            Sram::Loaded => OPEN_VERSION,
        }
    }

    async fn wait(&mut self, _ms: u32) {}
}
