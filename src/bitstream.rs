//! Checks the bitstream of a gateware before it is put into the image, for
//! the feature `fpga-load`: `build.rs` has this file too, and builds
//! nothing with a bitstream that is refused here.
//!
//! What the FPGA is sent after the command `7a` it takes for commands, so
//! every command in the stream has to be one of those that ecppack writes
//! for the SRAM of a MachXO2-1200. No erase, nothing for the flash.

/// The start of the configuration, after the comments of the file.
const PREAMBLE: [u8; 4] = [0xff, 0xff, 0xbd, 0xb3];
/// The MachXO2-1200HC.
const IDCODE: [u8; 4] = [0x01, 0x2b, 0xa0, 0x43];
const FRAMES: usize = 333;
/// Bytes of a frame before it is compressed: 1080 bits, filled up to 64.
const FRAME: usize = 136;

struct Stream<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Stream<'a> {
    fn take(&mut self, count: usize) -> Result<&'a [u8], String> {
        let end = self.at + count;
        let bytes = self
            .data
            .get(self.at..end)
            .ok_or("the bitstream ends in the middle of a command")?;
        self.at = end;
        Ok(bytes)
    }

    /// Goes over a compressed frame. A byte is `0` for zero, `10` and 4
    /// bits for one of the dictionary, or `11` and the byte itself; a
    /// frame begins at a whole byte.
    fn frame(&mut self) -> Result<(), String> {
        let (mut bits, mut have) = (0u32, 0);
        let mut take = |count: u32| -> Result<u32, String> {
            while have < count {
                bits = bits << 8 | u32::from(self.take(1)?[0]);
                have += 8;
            }
            have -= count;
            Ok(bits >> have & ((1 << count) - 1))
        };
        for _ in 0..FRAME {
            if take(1)? == 1 {
                let count = if take(1)? == 1 { 8 } else { 4 };
                take(count)?;
            }
        }
        Ok(())
    }
}

/// Whether what is before the preamble is `ff 00`, texts that end with a 0,
/// and `ff`.
fn head(head: &[u8]) -> Result<(), String> {
    let text = head
        .strip_prefix(&[0xff, 0x00])
        .ok_or("the head does not begin with ff 00")?;
    let text = text.strip_suffix(&[0xff]).unwrap_or(text);
    if text.iter().all(|b| *b == 0 || (0x20..0x7f).contains(b)) {
        Ok(())
    } else {
        Err("the head is not text".to_string())
    }
}

/// Whether all of the file is known and for this FPGA.
pub fn check(file: &[u8]) -> Result<(), String> {
    let start = file
        .windows(PREAMBLE.len())
        .position(|bytes| bytes == PREAMBLE)
        .ok_or("no preamble ff ff bd b3: not a bitstream of a MachXO2")?;
    head(&file[..start])?;
    let data = &file[start..];
    let mut stream = Stream {
        data,
        at: PREAMBLE.len(),
    };
    let (mut id, mut dictionary, mut frames, mut done) = (false, false, false, false);
    while stream.at < data.len() {
        let at = start + stream.at;
        let opcode = stream.take(1)?[0];
        if opcode == 0xff {
            continue;
        }
        if done {
            return Err(format!("command {opcode:02x} at {at:#x}, after the end"));
        }
        let operand = stream.take(3)?;
        // The checksum after a command that asks for one.
        let checksum = if operand[0] & 0x80 != 0 { 2 } else { 0 };
        match opcode {
            // The checksum begins anew; the address goes to the first frame.
            0x3b | 0x46 => {}
            0xe2 => {
                let code = stream.take(4)?;
                if code != IDCODE {
                    return Err(format!(
                        "it is for the IDCODE {code:02x?} and not for the FPGA of the scope, {IDCODE:02x?}"
                    ));
                }
                id = true;
            }
            // Control register 0.
            0x22 => drop(stream.take(4)?),
            // The dictionary of the compression.
            0x02 => {
                stream.take(8 + checksum)?;
                dictionary = true;
            }
            // The frames, compressed, with one checksum after the last.
            0xb8 => {
                if !id || !dictionary || frames {
                    return Err(format!("frames out of place at {at:#x}"));
                }
                let count = usize::from(operand[1]) << 8 | usize::from(operand[2]);
                if operand[0] != 0xe0 || count != FRAMES {
                    return Err(format!(
                        "frames as {operand:02x?} at {at:#x} and not e0 and {FRAMES} of them"
                    ));
                }
                for _ in 0..FRAMES {
                    stream.frame()?;
                }
                stream.take(checksum)?;
                frames = true;
            }
            // USERCODE.
            0xc2 => drop(stream.take(4 + checksum)?),
            // The end.
            0x5e => {
                stream.take(checksum)?;
                done = true;
            }
            _ => return Err(format!("command {opcode:02x} at {at:#x} is not allowed")),
        }
    }
    if !frames || !done {
        return Err("the bitstream is not whole".to_string());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `gateware/first.v` of hantek2xx2-gw.
    const FIRST: &[u8] = include_bytes!("../fpga/first.bit");

    /// The place of a command after the frames, from the end of the file.
    fn from_end(count: usize) -> usize {
        FIRST.len() - count
    }

    /// The head is text, and nothing else goes to the FPGA before the
    /// preamble.
    #[test]
    fn heads() {
        for good in [&b"\xff\x00Part: X\0\xff"[..], b"\xff\x00"] {
            assert!(head(good).is_ok(), "{good:?}");
        }
        for bad in [
            &b""[..],
            b"Part",
            b"\xff\x00\x0e\x04\0\0\xff",
            b"\xff\x00a\xffb\xff",
        ] {
            assert!(head(bad).is_err(), "{bad:?}");
        }
        let start = FIRST.windows(4).position(|b| b == PREAMBLE).unwrap();
        assert!(check(&FIRST[start..]).is_err());
    }

    #[test]
    fn whole() {
        assert_eq!(check(FIRST), Ok(()));
    }

    #[test]
    fn refused() {
        let id = FIRST.windows(4).position(|b| b == IDCODE).unwrap();
        let mut other = FIRST.to_vec();
        other[id + 3] = 0x42;
        assert!(check(&other).unwrap_err().contains("IDCODE"));

        // The end, `5e`, made an erase and other commands for the flash.
        assert_eq!(FIRST[from_end(8)], 0x5e);
        for opcode in [0x0e, 0x70, 0xc9, 0xce, 0xe4, 0xf8, 0xb4, 0x47, 0x79, 0xc6] {
            let mut other = FIRST.to_vec();
            other[from_end(8)] = opcode;
            assert!(check(&other).unwrap_err().contains("not allowed"));
            let mut other = FIRST.to_vec();
            other.extend([opcode, 1, 0, 0]);
            assert!(check(&other).unwrap_err().contains("after the end"));
        }
    }

    /// No part of it passes, but for the filler at its end.
    #[test]
    fn cut() {
        for end in 0..from_end(4) {
            assert!(check(&FIRST[..end]).is_err(), "{end} bytes");
        }
    }
}
