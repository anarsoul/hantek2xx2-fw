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
use std::time::{Duration, Instant};

pub use device::{Description, Dfu, Found, list};
pub use file::{Element, Image};
pub use layout::{
    APP_END, APP_START, CALIBRATION_COPY, FLASH_START, Layout, PAGE, SETTINGS_END, SETTINGS_START,
};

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
    /// A part of the work ended, after `time`.
    Took { phase: Phase, time: Duration },
}

/// The parts of the work that are timed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    /// Reading the flash, for a backup or before a write.
    Read,
    /// Erasing and writing pages.
    Write,
    /// Reading back what was written.
    Verify,
}

/// The time each phase took in all, added up from `Event::Took`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Times {
    pub read: Duration,
    pub write: Duration,
    pub verify: Duration,
}

impl Times {
    /// Adds the time of `event` if it is an `Event::Took`.
    pub fn add(&mut self, event: &Event) {
        if let Event::Took { phase, time } = event {
            *match phase {
                Phase::Read => &mut self.read,
                Phase::Write => &mut self.write,
                Phase::Verify => &mut self.verify,
            } += *time;
        }
    }

    /// The times for the user, with `total` the time of the whole
    /// operation: "Time: reading 25.1 s, writing 3.2 s, checking 1.0 s;
    /// 29.5 s in all." Phases that did not run are left out.
    pub fn summary(&self, total: Duration) -> String {
        let parts: Vec<String> = [
            ("reading", self.read),
            ("writing", self.write),
            ("checking", self.verify),
        ]
        .iter()
        .filter(|(_, time)| !time.is_zero())
        .map(|(name, time)| format!("{name} {}", seconds(*time)))
        .collect();
        if parts.is_empty() {
            format!("Time: {}.", seconds(total))
        } else {
            format!("Time: {}; {} in all.", parts.join(", "), seconds(total))
        }
    }
}

/// "4.2 s", "1 min 5.3 s".
fn seconds(time: Duration) -> String {
    let tenths = (time.as_millis() + 50) / 100;
    let (minutes, tenths) = (tenths / 600, tenths % 600);
    let s = format!("{}.{} s", tenths / 10, tenths % 10);
    if minutes == 0 {
        s
    } else {
        format!("{minutes} min {s}")
    }
}

/// Runs `work` and reports the time it took as `phase`.
fn timed<T>(
    phase: Phase,
    report: &mut dyn FnMut(Event),
    work: impl FnOnce(&mut dyn FnMut(Event)) -> Result<T, Error>,
) -> Result<T, Error> {
    let since = Instant::now();
    let result = work(report)?;
    report(Event::Took {
        phase,
        time: since.elapsed(),
    });
    Ok(result)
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
    timed(Phase::Read, report, |report| {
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

/// What a write did, in pages of 2 KB.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Written {
    /// The pages that were written, or only erased when they are to be
    /// blank.
    pub written: usize,
    /// The pages that already held what was to be written.
    pub unchanged: usize,
    /// The pages that differ from what was to be written, left as they
    /// are in the device.
    pub kept: usize,
}

impl Written {
    /// What was done, for the user.
    pub fn summary(&self) -> String {
        let text = match (self.written, self.unchanged) {
            (0, unchanged) => format!(
                "Nothing was written: {} already held it.",
                match unchanged {
                    1 => "the page".to_owned(),
                    n => format!("all {n} pages"),
                }
            ),
            (written, 0) => format!("{} written and checked.", pages(written)),
            (written, unchanged) => format!(
                "{} written and checked; {} already held it.",
                pages(written),
                count(unchanged, "page", "pages")
            ),
        };
        match self.kept {
            0 => text,
            1 => format!("{text} 1 page was left as it is in the device."),
            n => format!("{text} {n} pages were left as they are in the device."),
        }
    }
}

fn count(n: usize, one: &str, more: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {more}")
    }
}

/// "1 page was", "3 pages were".
fn pages(n: usize) -> String {
    count(n, "page was", "pages were")
}

impl std::ops::AddAssign for Written {
    fn add_assign(&mut self, other: Written) {
        self.written += other.written;
        self.unchanged += other.unchanged;
        self.kept += other.kept;
    }
}

fn blank(data: &[u8]) -> bool {
    data.iter().all(|&b| b == 0xff)
}

/// The pages of the region from `start`, whole pages, in which the flash
/// `now` is not `expected`.
pub fn changed_pages(start: u32, now: &[u8], expected: &[u8]) -> Vec<u32> {
    now.chunks(PAGE as usize)
        .zip(expected.chunks(PAGE as usize))
        .enumerate()
        .filter(|(_, (now, expected))| now != expected)
        .map(|(n, _)| start + n as u32 * PAGE)
        .collect()
}

/// Makes the region from `start`, which holds `now`, hold `expected`:
/// only the pages that differ, each erased unless it is blank already,
/// and only the blocks of it that are not blank written. The pages
/// written are read back. A write into a page that is not blank would
/// fail on the STM32F103, and the bootloader would not say so: a page is
/// erased unless all of it is blank.
fn update(
    flash: &mut dyn Flash,
    start: u32,
    now: &[u8],
    expected: &[u8],
    report: &mut dyn FnMut(Event),
) -> Result<Written, Error> {
    debug_assert!(start.is_multiple_of(PAGE) && expected.len().is_multiple_of(PAGE as usize));
    debug_assert_eq!(now.len(), expected.len());
    let changed = changed_pages(start, now, expected);
    let pages = expected.len() / PAGE as usize;
    let done = Written {
        written: changed.len(),
        unchanged: pages - changed.len(),
        kept: 0,
    };
    // Pages that are to be blank are only erased, as by `erase_settings`:
    // the steps say so.
    let erasing = blank(expected);
    if changed.is_empty() {
        let what = match pages {
            1 => "The page".to_owned(),
            n => format!("All {n} pages"),
        };
        report(Event::Step(match (pages, erasing) {
            (1, true) => format!("{what} is already blank"),
            (_, true) => format!("{what} are already blank"),
            (1, false) => format!("{what} already holds what is to be written"),
            (_, false) => format!("{what} already hold what is to be written"),
        }));
        return Ok(done);
    }
    report(Event::Step(if erasing {
        format!(
            "Erasing {} of {}, the others are blank already",
            changed.len(),
            count(pages, "page", "pages")
        )
    } else {
        format!(
            "Writing {} of {}, the others are the same",
            changed.len(),
            count(pages, "page", "pages")
        )
    }));
    let block = flash.block().min(PAGE) as usize;
    let total = changed.len() as u32 * PAGE;
    timed(Phase::Write, report, |report| {
        report(Event::Progress { done: 0, total });
        for (n, &address) in changed.iter().enumerate() {
            let at = (address - start) as usize;
            let page = &expected[at..at + PAGE as usize];
            if !blank(&now[at..at + PAGE as usize]) {
                flash.erase(address)?;
            }
            for (k, chunk) in page.chunks(block).enumerate() {
                if !blank(chunk) {
                    flash.write(address + (k * block) as u32, chunk)?;
                }
            }
            report(Event::Progress {
                done: (n as u32 + 1) * PAGE,
                total,
            });
        }
        Ok(())
    })?;
    report(Event::Step(
        if erasing {
            "Checking that the pages are blank"
        } else {
            "Checking what was written"
        }
        .into(),
    ));
    timed(Phase::Verify, report, |report| {
        report(Event::Progress { done: 0, total });
        for (n, &address) in changed.iter().enumerate() {
            let at = (address - start) as usize;
            let read = flash.read(address, PAGE, &mut |_| {})?;
            compare(address, &expected[at..at + PAGE as usize], &read)?;
            report(Event::Progress {
                done: (n as u32 + 1) * PAGE,
                total,
            });
        }
        Ok(())
    })?;
    Ok(done)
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

/// Writes a firmware image: what each element covers, to the end of its
/// last page, which is left blank after the data, as an erase would
/// leave it. Pages that already hold that are not written.
pub fn write_image(
    flash: &mut dyn Flash,
    image: &Image,
    report: &mut dyn FnMut(Event),
) -> Result<Written, Error> {
    image.check()?;
    let mut done = Written::default();
    for element in image.elements.iter().filter(|e| !e.data.is_empty()) {
        let mut expected = element.data.clone();
        expected.resize(expected.len().next_multiple_of(PAGE as usize), 0xff);
        flash
            .layout()
            .writable(element.address, expected.len() as u32)?;
        report(Event::Step("Reading the flash".into()));
        let now = read_reporting(flash, element.address, expected.len() as u32, report)?;
        done += update(flash, element.address, &now, &expected, report)?;
    }
    Ok(done)
}

/// Writes a backup of the whole flash back, from `0x08005000` to the
/// end: the bootloader is left as it is. Only the pages that differ are
/// written. The stock copy of the calibration at `0x0806f000` is of the
/// device, and a backup of another scope has another: it is written only
/// when `calibration` is true.
pub fn restore(
    flash: &mut dyn Flash,
    backup: &[u8],
    calibration: bool,
    report: &mut dyn FnMut(Event),
) -> Result<Written, Error> {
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
    let mut expected = backup.to_vec();
    let mut kept = 0;
    let copy = (CALIBRATION_COPY - layout.start) as usize
        ..(CALIBRATION_COPY - layout.start + PAGE) as usize;
    if now[copy.clone()] != backup[copy.clone()] {
        if calibration {
            if !blank(&now[copy.clone()]) {
                report(Event::Warning(format!(
                    "The copy of the calibration at {CALIBRATION_COPY:#010x} in the backup is \
                     not the one in the device. Is the backup of another scope? \
                     The one in the backup is written."
                )));
            }
        } else {
            report(Event::Warning(format!(
                "The copy of the calibration at {CALIBRATION_COPY:#010x} in the backup is not \
                 the one in the device. It is not written: the page stays as it is in the device."
            )));
            expected[copy.clone()].copy_from_slice(&now[copy]);
            kept = 1;
        }
    }
    let mut done = update(flash, APP_START, &now[boot..], &expected[boot..], report)?;
    done.unchanged -= kept;
    done.kept = kept;
    Ok(done)
}

/// Erases the pages where this firmware saves its settings and its zero
/// calibration, `0x0805e000..0x08060000`: it then starts with the
/// defaults and without a zero calibration. Pages that are blank already
/// are not erased; the others are read back.
pub fn erase_settings(
    flash: &mut dyn Flash,
    report: &mut dyn FnMut(Event),
) -> Result<Written, Error> {
    let length = SETTINGS_END - SETTINGS_START;
    flash.layout().writable(SETTINGS_START, length)?;
    report(Event::Step(
        "Reading the settings and the zero calibration of this firmware".into(),
    ));
    let now = read_reporting(flash, SETTINGS_START, length, report)?;
    update(
        flash,
        SETTINGS_START,
        &now,
        &vec![0xff; length as usize],
        report,
    )
}

/// What `erase_settings` did, for the user.
pub fn erased_summary(done: &Written) -> String {
    match done.written {
        0 => "The settings and the zero calibration of this firmware were blank already.".into(),
        n => format!(
            "The settings and the zero calibration of this firmware were erased \
             ({}). It starts with the default settings. Run its zero calibration again.",
            count(n, "page", "pages")
        ),
    }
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
        /// One byte wrong in a read: at that address, in the read of
        /// that number, counted from 0.
        flaky: Option<(u32, usize)>,
        reads: usize,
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
                reads: 0,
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
            if let Some((wrong, number)) = self.flaky
                && number == self.reads
                && (address..address + length).contains(&wrong)
            {
                data[(wrong - address) as usize] ^= 1;
            }
            self.reads += 1;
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
        model.flaky = Some((0x0800_1234, 2));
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
    fn summaries() {
        let text = |written, unchanged| {
            Written {
                written,
                unchanged,
                kept: 0,
            }
            .summary()
        };
        assert_eq!(
            text(1, 117),
            "1 page was written and checked; 117 pages already held it."
        );
        assert_eq!(
            text(3, 1),
            "3 pages were written and checked; 1 page already held it."
        );
        assert_eq!(text(2, 0), "2 pages were written and checked.");
        assert_eq!(
            text(0, 118),
            "Nothing was written: all 118 pages already held it."
        );
        assert_eq!(text(0, 1), "Nothing was written: the page already held it.");
    }

    #[test]
    fn same_again() {
        let mut model = Model::new();
        let image = Image::from_bin(&firmware(5000)).unwrap();
        let first = write_image(&mut model, &image, &mut |_| {}).unwrap();
        assert_eq!(
            first,
            Written {
                written: 3,
                unchanged: 0,
                kept: 0
            }
        );
        model.erased.clear();
        model.writes = 0;
        let again = write_image(&mut model, &image, &mut |_| {}).unwrap();
        assert_eq!(
            again,
            Written {
                written: 0,
                unchanged: 3,
                kept: 0
            }
        );
        assert!(model.erased.is_empty());
        assert_eq!(model.writes, 0);

        // One byte different: one page.
        let mut other = firmware(5000);
        other[3000] ^= 1;
        let image = Image::from_bin(&other).unwrap();
        let done = write_image(&mut model, &image, &mut |_| {}).unwrap();
        assert_eq!(
            done,
            Written {
                written: 1,
                unchanged: 2,
                kept: 0
            }
        );
        assert_eq!(model.erased, vec![APP_START + PAGE]);
        assert_eq!(model.writes, 2);
        assert_eq!(&model.memory[0x5000..0x5000 + 5000], &other[..]);
    }

    #[test]
    fn blank_not_erased() {
        let mut model = Model::new();
        model.memory[0x5000..0x5000 + 2 * 2048].fill(0xff);
        // The second page is blank but for a byte: erased.
        model.memory[0x5000 + 2048 + 7] = 0;
        let data = firmware(4096);
        let image = Image::from_bin(&data).unwrap();
        let done = write_image(&mut model, &image, &mut |_| {}).unwrap();
        assert_eq!(
            done,
            Written {
                written: 2,
                unchanged: 0,
                kept: 0
            }
        );
        assert_eq!(model.erased, vec![APP_START + PAGE]);
        assert_eq!(&model.memory[0x5000..0x5000 + 4096], &data[..]);
    }

    #[test]
    fn verify_fails() {
        let mut model = Model::new();
        // The read before the write, then the read after it.
        model.flaky = Some((APP_START + 100, 1));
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
        // Another firmware, a blank page and a changed byte in the copy
        // of the calibration; and another bootloader in the backup.
        backup_copy[0x5000..0x5000 + 4096].copy_from_slice(&firmware(4096));
        backup_copy[0x6000 + 2048..0x6000 + 4096].fill(0xff);
        backup_copy[0x6f000 + 9] ^= 0x40;
        backup_copy[0x100] ^= 1;
        let mut events = Vec::new();
        let done = restore(&mut model, &backup_copy, false, &mut |e| events.push(e)).unwrap();
        assert_eq!(
            done,
            Written {
                written: 3,
                unchanged: 242,
                kept: 1
            }
        );
        assert_eq!(model.erased, vec![APP_START, APP_START + PAGE, 0x0800_6800]);
        assert_eq!(
            model.memory[..0x5000],
            saved[..0x5000],
            "the bootloader is never written"
        );
        assert_eq!(
            model.memory[0x6f000..0x6f800],
            saved[0x6f000..0x6f800],
            "the calibration is not written unless asked for"
        );
        assert_eq!(model.memory[0x5000..0x6f000], backup_copy[0x5000..0x6f000]);
        assert_eq!(model.memory[0x6f800..], backup_copy[0x6f800..]);
        let warned = |events: &[Event], word: &str| {
            events
                .iter()
                .any(|e| matches!(e, Event::Warning(t) if t.contains(word)))
        };
        assert!(warned(&events, "bootloader"));
        assert!(warned(&events, "It is not written"));
        assert_eq!(
            done.summary(),
            "3 pages were written and checked; 242 pages already held it. \
             1 page was left as it is in the device."
        );

        // With the calibration: only its page.
        model.erased.clear();
        events.clear();
        let done = restore(&mut model, &backup_copy, true, &mut |e| events.push(e)).unwrap();
        assert_eq!(
            done,
            Written {
                written: 1,
                unchanged: 245,
                kept: 0
            }
        );
        assert_eq!(model.erased, vec![CALIBRATION_COPY]);
        assert_eq!(model.memory[0x5000..], backup_copy[0x5000..]);
        assert!(warned(&events, "another scope"));

        // Again, nothing to do.
        model.erased.clear();
        assert_eq!(
            restore(&mut model, &backup_copy, false, &mut |_| {}).unwrap(),
            Written {
                written: 0,
                unchanged: 246,
                kept: 0
            }
        );
        assert!(model.erased.is_empty());
    }

    #[test]
    fn settings_erased() {
        let mut model = Model::new();
        let before = model.memory.clone();
        let start = (SETTINGS_START - FLASH_START) as usize;
        let end = (SETTINGS_END - FLASH_START) as usize;
        // The second page is blank already: not erased.
        model.memory[start + 2048..start + 4096].fill(0xff);
        let mut events = Vec::new();
        let done = erase_settings(&mut model, &mut |e| events.push(e)).unwrap();
        let steps: Vec<_> = events
            .iter()
            .filter_map(|e| match e {
                Event::Step(step) => Some(step.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(
            steps[1..],
            [
                "Erasing 3 of 4 pages, the others are blank already",
                "Checking that the pages are blank"
            ]
        );
        assert_eq!(
            done,
            Written {
                written: 3,
                unchanged: 1,
                kept: 0
            }
        );
        assert_eq!(
            model.erased,
            vec![
                SETTINGS_START,
                SETTINGS_START + 2 * PAGE,
                SETTINGS_START + 3 * PAGE
            ]
        );
        assert_eq!(model.writes, 0);
        assert!(blank(&model.memory[start..end]));
        assert_eq!(model.memory[..start], before[..start]);
        assert_eq!(model.memory[end..], before[end..]);

        // Again, nothing to do.
        model.erased.clear();
        events.clear();
        assert_eq!(
            erase_settings(&mut model, &mut |e| events.push(e))
                .unwrap()
                .written,
            0
        );
        assert!(events.contains(&Event::Step("All 4 pages are already blank".into())));
        assert!(model.erased.is_empty());
    }

    #[test]
    fn restore_wrong_size() {
        let mut model = Model::new();
        assert!(matches!(
            restore(&mut model, &[0; 1024], true, &mut |_| {}),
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

    #[test]
    fn times() {
        let mut model = Model::new();
        let mut phases = Vec::new();
        let mut image = Image {
            elements: vec![Element {
                address: APP_START,
                data: model.memory[0x5000..0x5800].to_vec(),
            }],
        };
        image.elements[0].data[0x100] ^= 1;
        write_image(&mut model, &image, &mut |e| {
            if let Event::Took { phase, .. } = e {
                phases.push(phase);
            }
        })
        .unwrap();
        assert_eq!(phases, [Phase::Read, Phase::Write, Phase::Verify]);
        let mut times = Times::default();
        for (phase, ms) in [
            (Phase::Read, 900),
            (Phase::Read, 1200),
            (Phase::Write, 3250),
            (Phase::Verify, 40),
        ] {
            times.add(&Event::Took {
                phase,
                time: Duration::from_millis(ms),
            });
        }
        times.add(&Event::Step("Reading the flash".into()));
        assert_eq!(times.read, Duration::from_millis(2100));
        assert_eq!(
            times.summary(Duration::from_millis(65_340)),
            "Time: reading 2.1 s, writing 3.3 s, checking 0.0 s; 1 min 5.3 s in all."
        );
        assert_eq!(
            Times::default().summary(Duration::from_millis(420)),
            "Time: 0.4 s."
        );
    }
}
