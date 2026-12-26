//! Unpacks the gateware of the image on its way to the FPGA. `build.rs`
//! has this file too, and packs with `bitstream::pack`.
//!
//! A byte is itself, but for `00 n`, which is `n + 1` zeros. The frames in
//! a bitstream are compressed already, so there is little else to gain, and
//! this needs no memory for what came before.

pub struct Unpack<'a> {
    packed: core::slice::Iter<'a, u8>,
    /// Zeros that are still to come.
    zeros: u8,
}

pub fn unpack(packed: &[u8]) -> Unpack<'_> {
    Unpack {
        packed: packed.iter(),
        zeros: 0,
    }
}

impl Iterator for Unpack<'_> {
    type Item = u8;

    fn next(&mut self) -> Option<u8> {
        if self.zeros > 0 {
            self.zeros -= 1;
            return Some(0);
        }
        let byte = *self.packed.next()?;
        if byte == 0 {
            self.zeros = *self.packed.next()?;
        }
        Some(byte)
    }
}
