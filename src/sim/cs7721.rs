//! The multimeter chip of the virtual device: a model that shows one
//! fixed reading for each function, by `docs/dmm.md`. The function is
//! known by the bits of register A, and the presses of the `SELECT` key.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::dmm::{self, FRAME, Frame, SEGMENTS, SEGMENTS_L};

/// Between two frames: the chip sends three a second.
const PERIOD: Duration = Duration::from_millis(333);

const FUNCTION: u8 = 0x1e;
const SELECT: u8 = 0x40;

pub struct Pins;

#[derive(Clone, Copy, Default)]
struct State {
    /// The multimeter was entered, by the wave.
    on: bool,
    a: u8,
    /// How often `SELECT` was pressed since the function was set.
    selected: u8,
}

/// What the display shows: the four digits, `None` for `0L`, how many are
/// behind the point, and the symbols as byte of the frame and bit.
struct Display {
    digits: Option<u16>,
    decimals: usize,
    symbols: &'static [(usize, u8)],
}

// The symbols, see "Serial data" in `docs/dmm.md`.
const AC: (usize, u8) = (0, 3);
const DC: (usize, u8) = (0, 2);
const AUTO: (usize, u8) = (0, 1);
const NANO: (usize, u8) = (9, 2);
const DIODE: (usize, u8) = (9, 0);
const MILLI: (usize, u8) = (10, 3);
const BEEP: (usize, u8) = (10, 0);
const FARAD: (usize, u8) = (11, 3);
const OHM: (usize, u8) = (11, 2);
const KILO: (usize, u8) = (9, 1);
const AMPERE: (usize, u8) = (12, 3);
const VOLT: (usize, u8) = (12, 2);

impl State {
    /// As if 1.5 V, 1 kOhm and so on were at the sockets.
    fn display(&self) -> Display {
        let (digits, decimals, symbols): (_, _, &[_]) = match self.a & FUNCTION {
            0x14 => (Some(1500), 3, &[DC, AUTO, VOLT]),
            0x12 => (Some(2300), 1, &[AC, AUTO, VOLT]),
            0x16 => (Some(1234), 1, &[DC, AUTO, MILLI, VOLT]),
            0x1a => match self.selected % 3 {
                0 => (Some(1000), 3, &[AUTO, KILO, OHM]),
                1 => (Some(612), 3, &[DIODE, VOLT]),
                _ => (None, 1, &[BEEP, OHM]),
            },
            0x0e => (Some(1000), 1, &[AUTO, NANO, FARAD]),
            0x10 if self.selected.is_multiple_of(2) => (Some(250), 3, &[DC, AUTO, AMPERE]),
            0x10 => (Some(250), 3, &[AC, AUTO, AMPERE]),
            0x1c if self.selected.is_multiple_of(2) => (Some(1250), 2, &[DC, AUTO, MILLI, AMPERE]),
            0x1c => (Some(1250), 2, &[AC, AUTO, MILLI, AMPERE]),
            _ => (Some(0), 0, &[AUTO]),
        };
        Display {
            digits,
            decimals,
            symbols,
        }
    }
}

impl Display {
    /// The frame of the chip: the number of the byte in the high nibble,
    /// the segments in the low one.
    fn frame(&self) -> Frame {
        let mut frame = [0; FRAME];
        for n in 0..4 {
            let segments = match self.digits {
                Some(digits) => SEGMENTS[usize::from(digits) / [1000, 100, 10, 1][n] % 10],
                // " 0L ".
                None => [0, SEGMENTS[0], SEGMENTS_L, 0][n],
            };
            frame[1 + 2 * n] = segments & 0x07;
            frame[2 + 2 * n] = segments >> 4;
            if n != 0 && self.decimals == 4 - n {
                frame[1 + 2 * n] |= 0x08;
            }
        }
        for &(byte, bit) in self.symbols {
            frame[byte] |= 1 << bit;
        }
        // The output is on, and the symbol that is in every frame.
        frame[0] |= 1;
        frame[13] = 8;
        for (n, byte) in frame.iter_mut().enumerate() {
            *byte |= (n as u8 + 1) << 4;
        }
        frame
    }
}

pub struct Chip {
    state: Arc<Mutex<State>>,
}

impl Chip {
    pub fn new(_: Pins) -> Self {
        let state = Arc::new(Mutex::new(State::default()));
        let shared = state.clone();
        thread::spawn(move || {
            loop {
                thread::sleep(PERIOD);
                let state = *shared.lock().unwrap();
                if state.on {
                    for byte in state.display().frame() {
                        dmm::received(Some(byte));
                    }
                }
            }
        });
        Self { state }
    }

    pub async fn write_a(&mut self, value: u8) {
        let mut state = self.state.lock().unwrap();
        if (state.a ^ value) & FUNCTION != 0 {
            state.selected = 0;
        } else if state.a & SELECT != 0 && value & SELECT == 0 {
            state.selected += 1;
        }
        state.a = value;
    }

    /// The input path, which changes nothing here.
    pub async fn write_b(&mut self, _: u8) {}

    pub fn wave(&mut self, on: bool) {
        self.state.lock().unwrap().on = on;
    }
}
