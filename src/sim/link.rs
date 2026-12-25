//! The link of the virtual device to its FPGA, which is a model:
//! `fpga.rs` here.

use crate::sim::fpga::Fpga;
use crate::ufm;

pub struct Pins;

pub struct Link {
    fpga: Fpga,
    #[cfg(feature = "fpga-load")]
    port: crate::sim::gateware::Model,
}

impl Link {
    pub fn new(_: Pins) -> Self {
        Self {
            fpga: Fpga::new(),
            #[cfg(feature = "fpga-load")]
            port: crate::sim::gateware::Model::new(None),
        }
    }

    /// A gateware runs that is not in `fpga.rs`.
    #[cfg(feature = "fpga-load")]
    fn other(&self) -> bool {
        self.port.loaded() && !self.port.design.third
    }

    pub fn send(&mut self, frame: &[u8]) {
        #[cfg(feature = "fpga-load")]
        if self.other() {
            return self.port.design.write(frame);
        }
        self.fpga.write(frame);
    }

    pub fn send_pairs(&mut self, head: &[u8], pairs: impl Iterator<Item = [u8; 2]>) {
        let frame: Vec<u8> = head.iter().copied().chain(pairs.flatten()).collect();
        self.fpga.write(&frame);
    }

    pub fn exchange(&mut self, head: &[u8], value: &mut [u8]) {
        #[cfg(feature = "fpga-load")]
        if self.other() {
            return self.port.design.read(head, value);
        }
        self.fpga.read(head, value);
    }

    pub async fn read_ufm(&mut self, record: &mut [u8; ufm::SIZE]) -> Result<(), ufm::Error> {
        *record = ufm::record();
        Ok(())
    }

    /// The model has no configuration port: all zeros.
    #[cfg(feature = "fpga-readback")]
    pub async fn read_ids(&mut self, ids: &mut [u8; ufm::IDS]) -> Result<(), ufm::Error> {
        ids.fill(0);
        Ok(())
    }

    /// Nothing to read: 0 bytes.
    #[cfg(feature = "fpga-readback")]
    pub async fn read_config(
        &mut self,
        _chunk: usize,
        data: &mut [u8; ufm::CHUNK],
    ) -> Result<usize, ufm::Error> {
        data.fill(0);
        Ok(0)
    }

    #[cfg(feature = "fpga-load")]
    pub async fn gateware(&mut self, task: crate::gateware::Task) -> crate::gateware::Report {
        let report = crate::gateware::run(&mut self.port, task).await;
        self.fpga.configured(self.port.loaded() && !self.other());
        report
    }
}
