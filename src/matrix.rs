//! The pins of the key matrix, for `keys.rs`. See `docs/keys.md`.

use embassy_stm32::Peri;
use embassy_stm32::gpio::{AnyPin, Input, Level, OutputOpenDrain, Pull, Speed};
use embassy_time::Duration;

use crate::keys::{COLUMNS, ROWS};
use crate::time;

/// Between driving a row and reading the columns, and after letting it
/// go: the columns rise through a pull-up of some 40 kOhm only.
const SETTLE: Duration = Duration::from_micros(100);

pub struct Pins {
    /// PD13, PD12, PC3, PB14, PB13.
    pub rows: [Peri<'static, AnyPin>; ROWS],
    /// PB6, PB5, PC6, PB12.
    pub columns: [Peri<'static, AnyPin>; COLUMNS],
}

pub struct Matrix {
    rows: [OutputOpenDrain<'static>; ROWS],
    columns: [Input<'static>; COLUMNS],
}

impl Matrix {
    pub fn new(pins: Pins) -> Self {
        Self {
            rows: pins
                .rows
                .map(|pin| OutputOpenDrain::new(pin, Level::High, Speed::Low)),
            columns: pins.columns.map(|pin| Input::new(pin, Pull::Up)),
        }
    }

    /// One scan: a bit for every key that is down, bit row * 4 + column.
    pub async fn scan(&mut self) -> u32 {
        let mut keys = 0;
        for (r, row) in self.rows.iter_mut().enumerate() {
            row.set_low();
            time::after(SETTLE).await;
            for (c, column) in self.columns.iter().enumerate() {
                if column.is_low() {
                    keys |= 1 << (r * COLUMNS + c);
                }
            }
            row.set_high();
            time::after(SETTLE).await;
        }
        keys
    }
}
