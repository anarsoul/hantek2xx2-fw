//! The flash of the scope as the bootloader describes it, and what of it
//! may be written. See "The bootloader as a USB device" and "What a
//! firmware image may cover" in `docs/bootloader.md`.

use crate::Error;

/// The start of the flash.
pub const FLASH_START: u32 = 0x0800_0000;
/// The end of Hantek's bootloader and the start of the application.
/// Nothing below it is ever erased or written.
pub const APP_START: u32 = 0x0800_5000;
/// The end of the application: from here the stock firmware keeps its
/// data, which a firmware image does not reach.
pub const APP_END: u32 = 0x0804_b000;
/// The four pages where this firmware saves its settings and its zero
/// calibration (`src/flash.rs`), in an area the stock firmware leaves
/// blank. Erased, they give the defaults and the factory calibration.
pub const SETTINGS_START: u32 = 0x0805_e000;
pub const SETTINGS_END: u32 = 0x0806_0000;
/// The stock firmware's copy of a part of the calibration, one page
/// that is of the device. See `docs/calibration.md`.
pub const CALIBRATION_COPY: u32 = 0x0806_f000;
/// A page of the flash, the unit of an erase.
pub const PAGE: u32 = 0x800;

/// What the bootloader checks of the first word of an application before
/// it starts it: a stack pointer in the RAM. Step 6 of "What it does at
/// power-on" in `docs/bootloader.md`.
pub fn starts(first_word: u32) -> bool {
    first_word & 0x2ffe_0000 == 0x2000_0000
}

/// The flash, from the name of alternate setting 0 of the bootloader, in
/// DfuSe's notation: `@Internal Flash  /0x08000000/06*002Ka,250*002Kg`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The address of the first page.
    pub start: u32,
    /// The pages one after the other.
    pub pages: Vec<Page>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Page {
    pub address: u32,
    pub size: u32,
    pub readable: bool,
    pub erasable: bool,
    pub writable: bool,
}

impl Layout {
    /// Reads the name of the alternate setting.
    pub fn parse(name: &str) -> Result<Layout, Error> {
        let bad = || {
            Error::Device(format!(
                "The bootloader describes its flash as {name:?}, which this program cannot read."
            ))
        };
        // Hantek's bootloader counts the NUL at the end of the C string
        // into the descriptor: `...250*002Kg\0`.
        let text = name.trim_matches(|c: char| c == '\0' || c.is_whitespace());
        let mut parts = text.strip_prefix('@').ok_or_else(bad)?.split('/');
        let _name = parts.next().ok_or_else(bad)?;
        let start = parts.next().ok_or_else(bad)?.trim();
        let start = u32::from_str_radix(start.strip_prefix("0x").ok_or_else(bad)?, 16)
            .map_err(|_| bad())?;
        let sectors = parts.next().ok_or_else(bad)?;
        // A second block of addresses would follow as another pair.
        if parts.next().is_some_and(|rest| !rest.trim().is_empty()) {
            return Err(bad());
        }
        let mut pages = Vec::new();
        let mut address = start;
        for sector in sectors.split(',') {
            let (count, rest) = sector.trim().split_once('*').ok_or_else(bad)?;
            let count: u32 = count.trim().parse().map_err(|_| bad())?;
            let rest = rest.trim();
            // The size, its unit (B, K, M or a space for bytes), and the
            // kind: a letter of which bit 0 is read, 1 erase, 2 write.
            let kind = rest.chars().last().ok_or_else(bad)?;
            let rest = &rest[..rest.len() - kind.len_utf8()];
            let (digits, multiplier) = match rest.chars().last() {
                Some('K') => (&rest[..rest.len() - 1], 1024),
                Some('M') => (&rest[..rest.len() - 1], 1024 * 1024),
                Some('B') => (&rest[..rest.len() - 1], 1),
                _ => (rest, 1),
            };
            let size: u32 = digits.trim().parse().map_err(|_| bad())?;
            let size = size.checked_mul(multiplier).ok_or_else(bad)?;
            if !kind.is_ascii_lowercase() || kind > 'g' || size == 0 {
                return Err(bad());
            }
            let bits = kind as u8 - b'a' + 1;
            for _ in 0..count {
                pages.push(Page {
                    address,
                    size,
                    readable: bits & 1 != 0,
                    erasable: bits & 2 != 0,
                    writable: bits & 4 != 0,
                });
                address = address.checked_add(size).ok_or_else(bad)?;
            }
        }
        if pages.is_empty() {
            return Err(bad());
        }
        Ok(Layout { start, pages })
    }

    /// The address after the last page.
    pub fn end(&self) -> u32 {
        self.pages
            .last()
            .map_or(self.start, |page| page.address + page.size)
    }

    /// The size of the whole flash, in bytes.
    pub fn size(&self) -> u32 {
        self.end() - self.start
    }

    /// Whether this is the flash of the scope as `docs/bootloader.md` has
    /// it: from `0x08000000`, in pages of 2 KB, at least up to the end of
    /// the application. A clone may have more of it.
    pub fn check(&self) -> Result<(), Error> {
        let refused = |what: &str| {
            Err(Error::Device(format!(
                "This does not look like the bootloader of a Hantek 2xx2: {what}."
            )))
        };
        if self.start != FLASH_START {
            return refused(&format!("its flash starts at {:#010x}", self.start));
        }
        if self.pages.iter().any(|page| page.size != PAGE) {
            return refused("its flash is not in pages of 2 KB");
        }
        if self.end() < APP_END {
            return refused(&format!("its flash ends at {:#010x}", self.end()));
        }
        Ok(())
    }

    /// Checks that `length` bytes from `address` may be erased and
    /// written. Nothing below `APP_START` may be, whatever the bootloader
    /// says: it would be the bootloader itself.
    pub fn writable(&self, address: u32, length: u32) -> Result<(), Error> {
        let end = address.checked_add(length);
        let refused = || {
            Err(Error::Refused(format!(
                "Refused to write {length} bytes at {address:#010x}: \
                 only {APP_START:#010x} to {:#010x} may be written.",
                self.end()
            )))
        };
        let Some(end) = end else { return refused() };
        if address < APP_START || end > self.end() || length == 0 {
            return refused();
        }
        let all = self
            .pages
            .iter()
            .filter(|page| page.address < end && page.address + page.size > address)
            .all(|page| page.erasable && page.writable);
        if !all {
            return refused();
        }
        Ok(())
    }

    /// Checks that `length` bytes from `address` may be read.
    pub fn readable(&self, address: u32, length: u32) -> Result<(), Error> {
        let inside = address >= self.start
            && address
                .checked_add(length)
                .is_some_and(|end| end <= self.end());
        if !inside {
            return Err(Error::Refused(format!(
                "Refused to read {length} bytes at {address:#010x}: \
                 the flash is {:#010x} to {:#010x}.",
                self.start,
                self.end()
            )));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HANTEK: &str = "@Internal Flash  /0x08000000/06*002Ka,250*002Kg";

    #[test]
    fn hantek() {
        let layout = Layout::parse(HANTEK).unwrap();
        assert_eq!(layout.start, FLASH_START);
        assert_eq!(layout.pages.len(), 256);
        assert_eq!(layout.size(), 512 * 1024);
        assert!(!layout.pages[5].erasable);
        assert!(layout.pages[6].erasable && layout.pages[6].writable);
        layout.check().unwrap();
    }

    #[test]
    fn never_the_bootloader() {
        let layout = Layout::parse(HANTEK).unwrap();
        // The bootloader calls only its first 12 KB read-only: the rest of
        // it up to 0x08005000 is still refused.
        assert!(layout.writable(0x0800_3000, PAGE).is_err());
        assert!(layout.writable(APP_START - PAGE, PAGE).is_err());
        assert!(layout.writable(APP_START - 4, 8).is_err());
        assert!(layout.writable(APP_START, PAGE).is_ok());
        assert!(layout.writable(layout.end() - PAGE, PAGE).is_ok());
        assert!(layout.writable(layout.end() - PAGE, PAGE + 1).is_err());
        assert!(layout.writable(u32::MAX - 1, 4).is_err());
        assert!(layout.writable(APP_START, 0).is_err());
    }

    #[test]
    fn as_the_device_gives_it() {
        // The string descriptor in the bootloader of the 2C72, 98 bytes.
        let layout = Layout::parse(&format!("{HANTEK}\0")).unwrap();
        assert_eq!(layout, Layout::parse(HANTEK).unwrap());
    }

    #[test]
    fn others() {
        assert!(
            Layout::parse("@SPI Flash : M25P64/0x00000000/128*64Kg")
                .unwrap()
                .check()
                .is_err()
        );
        let big = Layout::parse("@Internal Flash /0x08000000/512*002Kg").unwrap();
        big.check().unwrap();
        assert_eq!(big.size(), 1024 * 1024);
        assert!(Layout::parse("Internal Flash").is_err());
        assert!(Layout::parse("@Internal Flash /0x08000000/06*002Kz").is_err());
    }

    #[test]
    fn stack_pointer() {
        assert!(starts(0x2001_0000));
        assert!(starts(0x2000_c000));
        assert!(!starts(0xffff_ffff));
        assert!(!starts(0x0800_5000));
    }
}
