//! The four pages of the flash of the virtual device: in memory, and in a
//! file if there is one for them (`Files::flash`). Blank at first.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::sync::{LazyLock, Mutex};

use crate::record::PAGE;
use crate::sim::files;

pub const PAGES: usize = 4;
/// Where they are on the scope, for the messages.
const BASE: u32 = 0x0805_e000;

struct Memory {
    bytes: Vec<u8>,
    /// Where it is written to.
    file: Option<PathBuf>,
}

static MEMORY: LazyLock<Mutex<Memory>> = LazyLock::new(|| {
    let mut file = crate::sim::options().files.flash.clone();
    let mut bytes = blank();
    if let Some(path) = &file {
        match load(path) {
            Ok(saved) => bytes = saved,
            // It may be something else: it is left as it is.
            Err(e) => {
                eprintln!("{}: {e}. The settings will not be saved.", path.display());
                file = None;
            }
        }
    }
    Mutex::new(Memory { bytes, file })
});

fn blank() -> Vec<u8> {
    vec![0xff; PAGES * PAGE]
}

/// What is in a file. One that is not there yet, or is empty, is blank.
fn load(path: &Path) -> io::Result<Vec<u8>> {
    match fs::read(path) {
        Ok(bytes) if bytes.is_empty() => Ok(blank()),
        Ok(bytes) if bytes.len() == PAGES * PAGE => Ok(bytes),
        Ok(_) => Err(io::Error::new(
            ErrorKind::InvalidData,
            "not a file of this program",
        )),
        Err(e) if e.kind() == ErrorKind::NotFound => Ok(blank()),
        Err(e) => Err(e),
    }
}

fn index(page: usize, offset: usize) -> usize {
    assert!(page < PAGES && offset < PAGE && offset.is_multiple_of(2));
    page * PAGE + offset
}

pub fn address(page: usize, offset: usize) -> u32 {
    BASE + index(page, offset) as u32
}

pub const STOCK_SAMPLES: usize = 512;

/// The virtual device never ran the stock firmware: its first arbitrary
/// wave is made up, a ramp from the least to the greatest as the stock
/// firmware would have saved it, and the other three are blank, as on a
/// scope where it saved none.
pub fn stock_wave(slot: usize, i: usize) -> [u8; 2] {
    assert!(slot < 4 && i < STOCK_SAMPLES);
    if slot != 0 {
        return [0xff; 2];
    }
    let sample = -32767 + (i * 65534 / (STOCK_SAMPLES - 1)) as i32;
    crate::awg::table_bytes(sample as i16)
}

pub fn read(page: usize, offset: usize) -> u16 {
    let at = index(page, offset);
    let memory = &MEMORY.lock().unwrap().bytes;
    u16::from_le_bytes([memory[at], memory[at + 1]])
}

pub fn unlock() {}

/// The end of a save: the file is written.
pub fn lock() {
    let memory = MEMORY.lock().unwrap();
    if let Some(path) = &memory.file
        && let Err(e) = files::write(path, &memory.bytes)
    {
        eprintln!("{}: {e}", path.display());
    }
}

pub fn erase(page: usize) -> bool {
    let at = index(page, 0);
    MEMORY.lock().unwrap().bytes[at..at + PAGE].fill(0xff);
    true
}

/// As a flash does it, bits only go from 1 to 0.
pub fn program(page: usize, offset: usize, word: u16) -> bool {
    let at = index(page, offset);
    let mut memory = MEMORY.lock().unwrap();
    for (byte, new) in memory.bytes[at..].iter_mut().zip(word.to_le_bytes()) {
        *byte &= new;
    }
    drop(memory);
    read(page, offset) == word
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_that_are_read() {
        let folder = files::tests::folder("flash");
        let path = folder.join("a").join("flash.bin");
        assert_eq!(load(&path).unwrap(), blank());
        let mut bytes = blank();
        bytes[5] = 1;
        files::write(&path, &bytes).unwrap();
        assert_eq!(load(&path).unwrap(), bytes);
        fs::write(&path, "").unwrap();
        assert_eq!(load(&path).unwrap(), blank());
        // Of something else.
        fs::write(&path, "notes").unwrap();
        assert!(load(&path).is_err());
        assert!(load(&folder).is_err());
        fs::remove_dir_all(folder).unwrap();
    }
}
