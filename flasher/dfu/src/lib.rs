//! Writes the firmware of the Hantek 2C42, 2C72, 2D42 and 2D72 through
//! Hantek's DFU bootloader, reads the whole flash into a backup and
//! writes a backup back. The bootloader itself, `0x08000000` to
//! `0x08005000`, is never erased or written: `Layout::writable` refuses
//! it, and `Dfu::erase` and `Dfu::write`, the only places that send an
//! erase or a write, ask it first. See `docs/bootloader.md`.

pub mod device;
pub mod file;
pub mod layout;

use std::fmt;

pub use device::{Description, Dfu, Found, list};
pub use file::{Element, Image};
pub use layout::{APP_END, APP_START, CALIBRATION_COPY, FLASH_START, Layout, PAGE};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    /// The system or the USB transfer failed.
    Usb(String),
    /// The device is not what was expected or reports an error.
    Device(String),
    /// A file cannot be used.
    File(String),
    /// Not done, as it would write where nothing may be written or give
    /// a device that does not start.
    Refused(String),
    /// What was read back is not what was written.
    Verify { address: u32 },
    /// Two reads of the same flash differ.
    Unstable { address: u32 },
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Usb(text) | Error::Device(text) | Error::File(text) | Error::Refused(text) => {
                f.write_str(text)
            }
            Error::Verify { address } => write!(
                f,
                "The flash at {address:#010x} is not what was written. \
                 Write it again before turning the device off."
            ),
            Error::Unstable { address } => write!(
                f,
                "Two reads of the flash differ at {address:#010x}. \
                 Try again, with another cable or USB port."
            ),
        }
    }
}

impl std::error::Error for Error {}

/// What an operation tells while it runs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Event {
    /// A new step, as "Reading the flash".
    Step(String),
    /// How far the step is, in bytes.
    Progress { done: u32, total: u32 },
    /// Something the user should know, which does not stop the work.
    Warning(String),
}

/// The flash as the bootloader gives it: `Dfu` on a device, a model of
/// it in the tests.
pub trait Flash {
    fn layout(&self) -> &Layout;
    /// The largest block that one write may take.
    fn block(&self) -> u32;
    /// Reads `length` bytes from `address`, telling the bytes read so far.
    fn read(
        &mut self,
        address: u32,
        length: u32,
        progress: &mut dyn FnMut(u32),
    ) -> Result<Vec<u8>, Error>;
    /// Erases the page at `address`.
    fn erase(&mut self, address: u32) -> Result<(), Error>;
    /// Writes at most `block()` bytes at `address`, into an erased page.
    fn write(&mut self, address: u32, data: &[u8]) -> Result<(), Error>;
    /// Leaves DFU mode: the device starts the firmware.
    fn leave(&mut self) -> Result<(), Error>;
}

fn read_reporting(
    flash: &mut dyn Flash,
    address: u32,
    length: u32,
    report: &mut dyn FnMut(Event),
) -> Result<Vec<u8>, Error> {
    report(Event::Progress {
        done: 0,
        total: length,
    });
    flash.read(address, length, &mut |done| {
        report(Event::Progress {
            done,
            total: length,
        })
    })
}

/// Reads the whole flash twice and gives it if both reads are the same.
pub fn backup(flash: &mut dyn Flash, report: &mut dyn FnMut(Event)) -> Result<Vec<u8>, Error> {
    let start = flash.layout().start;
    let size = flash.layout().size();
    report(Event::Step("Reading the flash".into()));
    let first = read_reporting(flash, start, size, report)?;
    report(Event::Step("Reading the flash again to compare".into()));
    let second = read_reporting(flash, start, size, report)?;
    if let Some(at) = first.iter().zip(&second).position(|(a, b)| a != b) {
        return Err(Error::Unstable {
            address: start + at as u32,
        });
    }
    Ok(first)
}

/// Erases each page and writes its data, a page at most of it each,
/// leaving out blocks that are blank after the erase.
fn write_pages(
    flash: &mut dyn Flash,
    pages: &[(u32, &[u8])],
    report: &mut dyn FnMut(Event),
) -> Result<(), Error> {
    let total: u32 = pages.iter().map(|(_, data)| data.len() as u32).sum();
    let block = flash.block().min(PAGE) as usize;
    let mut done = 0;
    report(Event::Progress { done, total });
    for &(address, data) in pages {
        debug_assert!(address.is_multiple_of(PAGE) && data.len() as u32 <= PAGE);
        flash.erase(address)?;
        for (n, chunk) in data.chunks(block).enumerate() {
            if chunk.iter().any(|&b| b != 0xff) {
                // The flash is written in words: a block ends on one.
                let mut chunk = chunk.to_vec();
                chunk.resize(chunk.len().next_multiple_of(4), 0xff);
                flash.write(address + (n * block) as u32, &chunk)?;
            }
        }
        done += data.len() as u32;
        report(Event::Progress { done, total });
    }
    Ok(())
}

/// The first place where `read` is not `expected`, as an error.
fn compare(address: u32, expected: &[u8], read: &[u8]) -> Result<(), Error> {
    match expected.iter().zip(read).position(|(a, b)| a != b) {
        Some(at) => Err(Error::Verify {
            address: address + at as u32,
        }),
        None if expected.len() != read.len() => Err(Error::Verify {
            address: address + expected.len().min(read.len()) as u32,
        }),
        None => Ok(()),
    }
}

/// Writes a firmware image and reads it back.
pub fn write_image(
    flash: &mut dyn Flash,
    image: &Image,
    report: &mut dyn FnMut(Event),
) -> Result<(), Error> {
    image.check()?;
    for element in &image.elements {
        if !element.data.is_empty() {
            flash
                .layout()
                .writable(element.address, element.data.len() as u32)?;
        }
    }
    let pages: Vec<(u32, &[u8])> = image
        .elements
        .iter()
        .flat_map(|element| {
            element
                .data
                .chunks(PAGE as usize)
                .enumerate()
                .map(|(n, data)| (element.address + n as u32 * PAGE, data))
        })
        .collect();
    report(Event::Step("Writing the firmware".into()));
    write_pages(flash, &pages, report)?;
    report(Event::Step("Checking what was written".into()));
    for element in image.elements.iter().filter(|e| !e.data.is_empty()) {
        let read = read_reporting(flash, element.address, element.data.len() as u32, report)?;
        compare(element.address, &element.data, &read)?;
    }
    Ok(())
}

/// The pages from `0x08005000` on in which the flash `now` is not the
/// `backup`, both of the whole flash from `start`.
pub fn pages_to_restore(start: u32, now: &[u8], backup: &[u8]) -> Vec<u32> {
    let skip = (APP_START - start) as usize;
    now[skip..]
        .chunks(PAGE as usize)
        .zip(backup[skip..].chunks(PAGE as usize))
        .enumerate()
        .filter(|(_, (now, backup))| now != backup)
        .map(|(n, _)| APP_START + n as u32 * PAGE)
        .collect()
}

/// What a restore did.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Restored {
    /// The pages that were erased and written.
    pub pages: usize,
}

/// Writes a backup of the whole flash back, from `0x08005000` to the
/// end: the bootloader is left as it is. Only the pages that differ are
/// written; everything from `0x08005000` on is read back after.
pub fn restore(
    flash: &mut dyn Flash,
    backup: &[u8],
    report: &mut dyn FnMut(Event),
) -> Result<Restored, Error> {
    let layout = flash.layout().clone();
    if backup.len() as u64 != layout.size() as u64 {
        return Err(Error::File(format!(
            "The backup has {} bytes, and the flash of this device has {}: \
             it is not a backup of this device's flash.",
            backup.len(),
            layout.size()
        )));
    }
    let boot = (APP_START - layout.start) as usize;
    let word = u32::from_le_bytes(backup[boot..boot + 4].try_into().unwrap());
    if !layout::starts(word) {
        report(Event::Warning(format!(
            "The backup has no firmware at {APP_START:#010x}: the device will stay in DFU mode."
        )));
    }

    report(Event::Step("Reading the flash".into()));
    let now = read_reporting(flash, layout.start, layout.size(), report)?;
    if now[..boot] != backup[..boot] {
        report(Event::Warning(format!(
            "The bootloader in the backup is not the one in the device. \
             It is not written: only {APP_START:#010x} onward is."
        )));
    }
    let copy = (CALIBRATION_COPY - layout.start) as usize
        ..(CALIBRATION_COPY - layout.start + PAGE) as usize;
    if now[copy.clone()] != backup[copy.clone()] && now[copy].iter().any(|&b| b != 0xff) {
        report(Event::Warning(format!(
            "The copy of the calibration at {CALIBRATION_COPY:#010x} in the backup is not the \
             one in the device. Is the backup of another scope? The one in the backup is written."
        )));
    }
    let changed = pages_to_restore(layout.start, &now, backup);
    if changed.is_empty() {
        report(Event::Step(
            "The flash is already the same as the backup".into(),
        ));
        return Ok(Restored { pages: 0 });
    }
    let pages: Vec<(u32, &[u8])> = changed
        .iter()
        .map(|&address| {
            let at = (address - layout.start) as usize;
            (address, &backup[at..at + PAGE as usize])
        })
        .collect();
    report(Event::Step(format!(
        "Writing {} pages of the backup",
        pages.len()
    )));
    write_pages(flash, &pages, report)?;
    report(Event::Step("Checking what was written".into()));
    let read = read_reporting(flash, APP_START, layout.end() - APP_START, report)?;
    compare(APP_START, &backup[boot..], &read)?;
    Ok(Restored { pages: pages.len() })
}

/// Leaves DFU mode if there is a firmware the bootloader starts, as it
/// would start it at power-on.
pub fn start_firmware(flash: &mut dyn Flash, report: &mut dyn FnMut(Event)) -> Result<(), Error> {
    report(Event::Step("Starting the firmware".into()));
    let first = flash.read(APP_START, 4, &mut |_| {})?;
    let word = u32::from_le_bytes(first[..4].try_into().unwrap());
    if !layout::starts(word) {
        return Err(Error::Refused(format!(
            "There is no firmware at {APP_START:#010x}: the bootloader would not start it. \
             The device stays in DFU mode."
        )));
    }
    flash.leave()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The flash of a 2C72 as the bootloader shows it: a page is erased
    /// to 0xff and a write only clears bits of an erased word, as on the
    /// STM32F103. Anything below 0x08005000 touched is a failed test.
    struct Model {
        layout: Layout,
        memory: Vec<u8>,
        erased: Vec<u32>,
        writes: usize,
        left: bool,
        /// A read that gives one byte wrong, for the backup.
        flaky: Option<u32>,
    }

    impl Model {
        fn new() -> Model {
            let layout = Layout::parse("@Internal Flash  /0x08000000/06*002Ka,250*002Kg").unwrap();
            let size = layout.size() as usize;
            let mut memory: Vec<u8> = (0..size).map(|n| (n * 7 % 251) as u8).collect();
            memory[0x5000..0x5004].copy_from_slice(&0x2001_0000u32.to_le_bytes());
            Model {
                layout,
                memory,
                erased: Vec::new(),
                writes: 0,
                left: false,
                flaky: None,
            }
        }
    }

    impl Flash for Model {
        fn layout(&self) -> &Layout {
            &self.layout
        }
        fn block(&self) -> u32 {
            1024
        }
        fn read(
            &mut self,
            address: u32,
            length: u32,
            progress: &mut dyn FnMut(u32),
        ) -> Result<Vec<u8>, Error> {
            self.layout.readable(address, length)?;
            let at = (address - self.layout.start) as usize;
            let mut data = self.memory[at..at + length as usize].to_vec();
            if let Some(wrong) = self.flaky.take() {
                data[(wrong - address) as usize] ^= 1;
            }
            progress(length);
            Ok(data)
        }
        fn erase(&mut self, address: u32) -> Result<(), Error> {
            assert!(address >= APP_START && address.is_multiple_of(PAGE));
            let at = (address - self.layout.start) as usize;
            self.memory[at..at + PAGE as usize].fill(0xff);
            self.erased.push(address);
            Ok(())
        }
        fn write(&mut self, address: u32, data: &[u8]) -> Result<(), Error> {
            assert!(address >= APP_START);
            assert!(data.len() <= 1024 && data.len().is_multiple_of(4));
            let at = (address - self.layout.start) as usize;
            let target = &mut self.memory[at..at + data.len()];
            assert!(
                target.iter().all(|&b| b == 0xff),
                "a write into a page not erased"
            );
            target.copy_from_slice(data);
            self.writes += 1;
            Ok(())
        }
        fn leave(&mut self) -> Result<(), Error> {
            self.left = true;
            Ok(())
        }
    }

    fn firmware(size: usize) -> Vec<u8> {
        let mut data: Vec<u8> = (0..size).map(|n| (n % 13) as u8).collect();
        data[..4].copy_from_slice(&0x2000_c000u32.to_le_bytes());
        data
    }

    #[test]
    fn backup_twice() {
        let mut model = Model::new();
        let copy = backup(&mut model, &mut |_| {}).unwrap();
        assert_eq!(copy, model.memory);
        model.flaky = Some(0x0800_1234);
        assert_eq!(
            backup(&mut model, &mut |_| {}),
            Err(Error::Unstable {
                address: 0x0800_1234
            })
        );
    }

    #[test]
    fn write_and_check() {
        let mut model = Model::new();
        let before = model.memory.clone();
        let data = firmware(5000);
        let image = Image::from_bin(&data).unwrap();
        write_image(&mut model, &image, &mut |_| {}).unwrap();
        assert_eq!(&model.memory[0x5000..0x5000 + 5000], &data[..]);
        // The rest of the last page is blank; everything else as it was.
        assert!(
            model.memory[0x5000 + 5000..0x5000 + 3 * 2048]
                .iter()
                .all(|&b| b == 0xff)
        );
        assert_eq!(model.memory[..0x5000], before[..0x5000]);
        assert_eq!(
            model.memory[0x5000 + 3 * 2048..],
            before[0x5000 + 3 * 2048..]
        );
        assert_eq!(
            model.erased,
            vec![APP_START, APP_START + PAGE, APP_START + 2 * PAGE]
        );
        start_firmware(&mut model, &mut |_| {}).unwrap();
        assert!(model.left);
    }

    #[test]
    fn verify_fails() {
        let mut model = Model::new();
        model.flaky = Some(APP_START + 100);
        let image = Image::from_bin(&firmware(4096)).unwrap();
        // The write is right: the read after it is not.
        assert_eq!(
            write_image(&mut model, &image, &mut |_| {}),
            Err(Error::Verify {
                address: APP_START + 100
            })
        );
    }

    #[test]
    fn restore_pages() {
        let mut model = Model::new();
        let saved = model.memory.clone();
        let mut backup_copy = saved.clone();
        // Another firmware, a blank page and a changed byte in the data of
        // the stock firmware; and another bootloader in the backup.
        backup_copy[0x5000..0x5000 + 4096].copy_from_slice(&firmware(4096));
        backup_copy[0x6000 + 2048..0x6000 + 4096].fill(0xff);
        backup_copy[0x6f000 + 9] ^= 0x40;
        backup_copy[0x100] ^= 1;
        let mut events = Vec::new();
        let done = restore(&mut model, &backup_copy, &mut |e| events.push(e)).unwrap();
        assert_eq!(done, Restored { pages: 4 });
        assert_eq!(
            model.erased,
            vec![APP_START, APP_START + PAGE, 0x0800_6800, 0x0806_f000]
        );
        assert_eq!(
            model.memory[..0x5000],
            saved[..0x5000],
            "the bootloader is never written"
        );
        assert_eq!(model.memory[0x5000..], backup_copy[0x5000..]);
        let warned = |word: &str| {
            events
                .iter()
                .any(|e| matches!(e, Event::Warning(t) if t.contains(word)))
        };
        assert!(warned("bootloader"));
        assert!(warned("calibration"));

        // Again, nothing to do.
        model.erased.clear();
        assert_eq!(
            restore(&mut model, &backup_copy, &mut |_| {}).unwrap(),
            Restored { pages: 0 }
        );
        assert!(model.erased.is_empty());
    }

    #[test]
    fn restore_wrong_size() {
        let mut model = Model::new();
        assert!(matches!(
            restore(&mut model, &[0; 1024], &mut |_| {}),
            Err(Error::File(_))
        ));
    }

    #[test]
    fn no_firmware_no_leave() {
        let mut model = Model::new();
        model.memory[0x5000..0x5800].fill(0xff);
        assert!(matches!(
            start_firmware(&mut model, &mut |_| {}),
            Err(Error::Refused(_))
        ));
        assert!(!model.left);
    }
}
