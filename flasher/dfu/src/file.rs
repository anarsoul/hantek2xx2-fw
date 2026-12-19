//! A firmware image: a `.dfu` file in ST's DfuSe format, or a plain
//! image for `0x08005000`. The format is in "The .dfu file" in
//! `docs/bootloader.md`; `tools/mkdfu.py` makes one.

use crate::Error;
use crate::layout::{APP_END, APP_START, PAGE, starts};

/// ST's vendor id, which the bootloader has.
pub const VENDOR: u16 = 0x0483;
/// The product id of the bootloader.
pub const PRODUCT: u16 = 0xdf11;

/// A piece of the image to be written at `address`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Element {
    pub address: u32,
    pub data: Vec<u8>,
}

impl Element {
    pub fn end(&self) -> u32 {
        self.address + self.data.len() as u32
    }
}

/// What is to be written, checked: see `Image::check`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub elements: Vec<Element>,
}

impl Image {
    /// A `.dfu` file, or a plain image for `0x08005000` if it does not
    /// start as a `.dfu` file does.
    pub fn parse(bytes: &[u8]) -> Result<Image, Error> {
        if bytes.starts_with(b"DfuSe") {
            Image::from_dfu(bytes)
        } else {
            Image::from_bin(bytes)
        }
    }

    /// A plain image, as `tools/elf2bin.sh` makes it, for `0x08005000`.
    pub fn from_bin(bytes: &[u8]) -> Result<Image, Error> {
        let image = Image {
            elements: vec![Element {
                address: APP_START,
                data: bytes.to_vec(),
            }],
        };
        image.check()?;
        Ok(image)
    }

    /// A `.dfu` file: one or more targets for alternate setting 0, the
    /// CRC of the suffix right.
    pub fn from_dfu(bytes: &[u8]) -> Result<Image, Error> {
        let bad = |what: &str| {
            Err(Error::File(format!(
                "This is not a valid .dfu file: {what}."
            )))
        };
        const PREFIX: usize = 11;
        const SUFFIX: usize = 16;
        if bytes.len() < PREFIX + SUFFIX {
            return bad("it is too short");
        }
        let (body, suffix) = bytes.split_at(bytes.len() - SUFFIX);
        let word = |b: &[u8], at: usize| u32::from_le_bytes(b[at..at + 4].try_into().unwrap());
        let half = |b: &[u8], at: usize| u16::from_le_bytes(b[at..at + 2].try_into().unwrap());

        if &suffix[8..11] != b"UFD" || suffix[11] as usize != SUFFIX {
            return bad("the suffix is missing");
        }
        if crc32(&bytes[..bytes.len() - 4]) != word(suffix, 12) {
            return bad("the CRC does not match, the file is damaged");
        }
        if half(suffix, 6) != 0x011a {
            return bad("it is not of ST's DfuSe format");
        }
        let vendor = half(suffix, 4);
        let product = half(suffix, 2);
        // Hantek's own files have product 0; 0xffff is "any".
        if !matches!(vendor, VENDOR | 0xffff) || !matches!(product, PRODUCT | 0 | 0xffff) {
            return Err(Error::File(format!(
                "The .dfu file is for USB device {vendor:04x}:{product:04x}, \
                 not for the bootloader of the scope, {VENDOR:04x}:{PRODUCT:04x}."
            )));
        }

        if body[5] != 1 {
            return bad("its version is not 1");
        }
        if word(body, 6) as usize != body.len() {
            return bad("the length in the prefix is wrong");
        }
        let targets = body[10];
        let mut at = PREFIX;
        let mut elements = Vec::new();
        for _ in 0..targets {
            const TARGET: usize = 274;
            if body.len() < at + TARGET || &body[at..at + 6] != b"Target" {
                return bad("a target is cut short");
            }
            let alt = body[at + 6];
            let size = word(body, at + 266) as usize;
            let count = word(body, at + 270);
            at += TARGET;
            if alt != 0 {
                return Err(Error::File(format!(
                    "The .dfu file has data for alternate setting {alt}: \
                     only 0, the internal flash, is real on the scope."
                )));
            }
            let end = at.checked_add(size).filter(|&end| end <= body.len());
            let Some(end) = end else {
                return bad("a target is cut short");
            };
            for _ in 0..count {
                if end < at + 8 {
                    return bad("an element is cut short");
                }
                let address = word(body, at);
                let length = word(body, at + 4) as usize;
                at += 8;
                if end < at + length {
                    return bad("an element is cut short");
                }
                elements.push(Element {
                    address,
                    data: body[at..at + length].to_vec(),
                });
                at += length;
            }
            if at != end {
                return bad("the length of a target is wrong");
            }
        }
        if at != body.len() {
            return bad("there is data after the last target");
        }
        let image = Image { elements };
        image.check()?;
        Ok(image)
    }

    /// The rules of `tools/mkdfu.py` and more: each element between
    /// `0x08005000` and `0x0807a000`, starting on a page, no two of them
    /// on one page (the erase of the second would take the first), and
    /// one at `0x08005000` with a first word the bootloader starts.
    pub fn check(&self) -> Result<(), Error> {
        let refused = |text: String| Err(Error::Refused(text));
        if self.elements.is_empty() || self.elements.iter().all(|e| e.data.is_empty()) {
            return refused("The image is empty.".into());
        }
        let mut elements: Vec<&Element> = self
            .elements
            .iter()
            .filter(|e| !e.data.is_empty())
            .collect();
        elements.sort_by_key(|e| e.address);
        for element in &elements {
            let end = element.address as u64 + element.data.len() as u64;
            if element.address < APP_START {
                return refused(format!(
                    "The image has data at {:#010x}, inside the bootloader. \
                     A firmware starts at {APP_START:#010x}.",
                    element.address
                ));
            }
            if end > APP_END as u64 {
                return refused(format!(
                    "The image reaches past {APP_END:#010x}, into the pages \
                     where the firmware saves its data. To write a backup of \
                     the whole flash, restore it instead."
                ));
            }
            if !element.address.is_multiple_of(PAGE) {
                return refused(format!(
                    "The image has data at {:#010x}, which is not at the start of a page of 2 KB.",
                    element.address
                ));
            }
        }
        for pair in elements.windows(2) {
            let last_page = (pair[0].end() - 1) / PAGE;
            if pair[1].address / PAGE <= last_page {
                return refused(format!(
                    "Two pieces of the image share the page at {:#010x}.",
                    pair[1].address / PAGE * PAGE
                ));
            }
        }
        let first = elements[0];
        if first.address != APP_START {
            return refused(format!(
                "The image does not start at {APP_START:#010x}, where the bootloader looks for a firmware."
            ));
        }
        let word = first
            .data
            .get(..4)
            .map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        if !word.is_some_and(starts) {
            return refused(
                "The image does not start with a stack pointer: the bootloader would not start it."
                    .into(),
            );
        }
        Ok(())
    }

    /// The number of bytes in all elements.
    pub fn size(&self) -> usize {
        self.elements.iter().map(|e| e.data.len()).sum()
    }
}

/// The CRC of the suffix: that of zlib without the final inversion.
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for &byte in data {
        crc ^= byte as u32;
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xedb8_8320
            } else {
                crc >> 1
            };
        }
    }
    crc
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `tools/mkdfu.py` makes.
    fn pack(elements: &[(u32, &[u8])], alt: u8, vendor: u16, product: u16) -> Vec<u8> {
        let mut target_data = Vec::new();
        for (address, data) in elements {
            target_data.extend_from_slice(&address.to_le_bytes());
            target_data.extend_from_slice(&(data.len() as u32).to_le_bytes());
            target_data.extend_from_slice(data);
        }
        let mut target = b"Target".to_vec();
        target.push(alt);
        target.extend_from_slice(&1u32.to_le_bytes());
        let mut name = [0u8; 255];
        name[..5].copy_from_slice(b"ST...");
        target.extend_from_slice(&name);
        target.extend_from_slice(&(target_data.len() as u32).to_le_bytes());
        target.extend_from_slice(&(elements.len() as u32).to_le_bytes());
        target.extend_from_slice(&target_data);
        let mut file = b"DfuSe".to_vec();
        file.push(1);
        file.extend_from_slice(&((11 + target.len()) as u32).to_le_bytes());
        file.push(1);
        file.extend_from_slice(&target);
        file.extend_from_slice(&0u16.to_le_bytes());
        file.extend_from_slice(&product.to_le_bytes());
        file.extend_from_slice(&vendor.to_le_bytes());
        file.extend_from_slice(&0x011au16.to_le_bytes());
        file.extend_from_slice(b"UFD");
        file.push(16);
        let crc = crc32(&file);
        file.extend_from_slice(&crc.to_le_bytes());
        file
    }

    fn firmware(size: usize) -> Vec<u8> {
        let mut data = vec![0x55; size];
        data[..4].copy_from_slice(&0x2001_0000u32.to_le_bytes());
        data
    }

    #[test]
    fn crc_of_zlib() {
        // zlib.crc32(b"123456789") ^ 0xffffffff
        assert_eq!(crc32(b"123456789"), 0xcbf4_3926 ^ 0xffff_ffff);
    }

    #[test]
    fn ours_and_hantek() {
        let data = firmware(247_542);
        for product in [PRODUCT, 0] {
            let file = pack(&[(APP_START, &data)], 0, VENDOR, product);
            let image = Image::parse(&file).unwrap();
            assert_eq!(
                image.elements,
                vec![Element {
                    address: APP_START,
                    data: data.clone()
                }]
            );
        }
        assert!(Image::parse(&pack(&[(APP_START, &data)], 0, 0x1234, 0)).is_err());
    }

    #[test]
    fn damaged() {
        let mut file = pack(&[(APP_START, &firmware(4096))], 0, VENDOR, PRODUCT);
        file[300] ^= 1;
        assert!(Image::parse(&file).is_err());
        let file = pack(&[(APP_START, &firmware(4096))], 0, VENDOR, PRODUCT);
        assert!(Image::parse(&file[..file.len() - 1]).is_err());
        assert!(Image::parse(&pack(&[(APP_START, &firmware(4096))], 1, VENDOR, PRODUCT)).is_err());
    }

    #[test]
    fn addresses() {
        let data = firmware(4096);
        let one = |address| Image::parse(&pack(&[(address, &data)], 0, VENDOR, PRODUCT));
        assert!(one(APP_START).is_ok());
        assert!(one(0x0800_0000).is_err());
        assert!(one(APP_START - PAGE).is_err());
        assert!(one(APP_START + 4).is_err());
        assert!(one(APP_END - PAGE).is_err(), "nothing at 0x08005000");
        let last = firmware((APP_END - APP_START) as usize);
        assert!(Image::from_bin(&last).is_ok());
        assert!(Image::from_bin(&firmware((APP_END - APP_START) as usize + 1)).is_err());
        // A backup of the whole flash.
        assert!(Image::from_bin(&firmware(512 * 1024)).is_err());
        assert!(
            Image::from_bin(&vec![0xff; 4096]).is_err(),
            "no stack pointer"
        );
        assert!(Image::from_bin(&[]).is_err());
    }

    #[test]
    fn shared_page() {
        let data = firmware(PAGE as usize + 1);
        let more = [1u8; 16];
        let two = |address| {
            Image::parse(&pack(
                &[(APP_START, &data), (address, &more)],
                0,
                VENDOR,
                PRODUCT,
            ))
        };
        assert!(two(APP_START + PAGE).is_err());
        assert!(two(APP_START + 2 * PAGE).is_ok());
    }
}
