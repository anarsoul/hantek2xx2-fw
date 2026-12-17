//! The link of the virtual device to its FPGA, which is a model:
//! `fpga.rs` here.

use crate::sim::fpga::Fpga;
use crate::ufm;

pub struct Pins;

pub struct Link {
    fpga: Fpga,
}

impl Link {
    pub fn new(_: Pins) -> Self {
        Self { fpga: Fpga::new() }
    }

    pub fn send(&mut self, frame: &[u8]) {
        self.fpga.write(frame);
    }

    pub fn send_pairs(&mut self, head: &[u8], pairs: impl Iterator<Item = [u8; 2]>) {
        let frame: Vec<u8> = head.iter().copied().chain(pairs.flatten()).collect();
        self.fpga.write(&frame);
    }

    pub fn exchange(&mut self, head: &[u8], value: &mut [u8]) {
        self.fpga.read(head, value);
    }

    pub async fn read_ufm(&mut self, record: &mut [u8; ufm::SIZE]) -> Result<(), ufm::Error> {
        *record = ufm::record();
        Ok(())
    }
}
