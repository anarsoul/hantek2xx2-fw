//! The four pages of the flash of the virtual device: in memory, blank at
//! start, or in the file of `--flash`.

use std::fs;
use std::sync::{LazyLock, Mutex};

use crate::record::PAGE;

pub const PAGES: usize = 4;
/// Where they are on the scope, for the messages.
const BASE: u32 = 0x0805_e000;

static MEMORY: LazyLock<Mutex<Vec<u8>>> = LazyLock::new(|| {
    let mut bytes = crate::sim::options()
        .flash
        .as_ref()
        .and_then(|path| fs::read(path).ok())
        .unwrap_or_default();
    bytes.resize(PAGES * PAGE, 0xff);
    Mutex::new(bytes)
});

fn index(page: usize, offset: usize) -> usize {
    assert!(page < PAGES && offset < PAGE && offset.is_multiple_of(2));
    page * PAGE + offset
}

pub fn address(page: usize, offset: usize) -> u32 {
    BASE + index(page, offset) as u32
}

pub fn read(page: usize, offset: usize) -> u16 {
    let at = index(page, offset);
    let memory = MEMORY.lock().unwrap();
    u16::from_le_bytes([memory[at], memory[at + 1]])
}

pub fn unlock() {}

/// The end of a save: the file is written.
pub fn lock() {
    if let Some(path) = &crate::sim::options().flash
        && let Err(e) = fs::write(path, &*MEMORY.lock().unwrap())
    {
        eprintln!("{}: {e}", path.display());
    }
}

pub fn erase(page: usize) -> bool {
    let at = index(page, 0);
    MEMORY.lock().unwrap()[at..at + PAGE].fill(0xff);
    true
}

/// As a flash does it, bits only go from 1 to 0.
pub fn program(page: usize, offset: usize, word: u16) -> bool {
    let at = index(page, offset);
    let mut memory = MEMORY.lock().unwrap();
    for (byte, new) in memory[at..].iter_mut().zip(word.to_le_bytes()) {
        *byte &= new;
    }
    drop(memory);
    read(page, offset) == word
}
