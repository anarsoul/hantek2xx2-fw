//! The key matrix. See `docs/keys.md`.
//!
//! 5 rows by 4 columns. A row is driven low, and a column with a pull-up
//! reads low where a key of that row is down. Scanned every 20 ms, and a
//! key counts as down or up once three scans in a row agree, both as in
//! the stock firmware.
//!
//! Two things are not as there. The rows are open drain, so that two keys
//! of one column do not short a row that is low to one that is high. And
//! every key is followed by itself, where the stock firmware sees a key
//! only while it is the only one down.
//!
//! The task runs in the executor of `usb`, above the main one. In the
//! main one every wait of a scan took as long as a strip of the screen
//! or a read of a capture, three scans took longer than a short press,
//! and the press was not seen (seen on a device, with a redraw every
//! 33 ms).

use embassy_time::{Duration, Ticker};

use crate::buzzer;
use crate::matrix::{self, Matrix};
use crate::port;
use crate::println;
use crate::ui::{self, EVENTS, Event};

pub const ROWS: usize = 5;
pub const COLUMNS: usize = 4;

const SCAN: Duration = Duration::from_millis(20);
/// Names of the pins, for the messages.
const ROW_PINS: [&str; ROWS] = ["PD13", "PD12", "PC3", "PB14", "PB13"];
const COLUMN_PINS: [&str; COLUMNS] = ["PB6", "PB5", "PC6", "PB12"];

/// By the code of the stock firmware less one: row * 4 + column.
const NAMES: [&str; ROWS * COLUMNS] = [
    "F4", "F3", "F2", "F1", //
    "Menu", "AWG", "DMM", "Scope", //
    "Enter", "Up", "Left", "Multi", //
    "Auto", "Right", "Down", "Trig", //
    "Run/Stop", "Time", "Channel", "(none)",
];

/// The name of a key, by its number: row * 4 + column.
pub fn name(key: u8) -> &'static str {
    NAMES.get(key as usize).copied().unwrap_or("?")
}

/// The number of the key with this name, in any case: for the remote
/// control.
pub fn code(name: &str) -> Option<u8> {
    NAMES[..ROWS * COLUMNS - 1]
        .iter()
        .position(|key| key.eq_ignore_ascii_case(name))
        .map(|n| n as u8)
}

/// Scans the keys and prints every one that goes down or up.
#[embassy_executor::task]
pub async fn task(pins: matrix::Pins) {
    let mut matrix = Matrix::new(pins);

    let mut ticker = Ticker::every(SCAN);
    let mut last = [0u32; 3];
    let mut down = 0u32;

    loop {
        ticker.next().await;
        last = [last[1], last[2], matrix.scan().await];

        // Down where all three scans say so, up where none does, and as
        // it was where they differ.
        let all = last[0] & last[1] & last[2];
        let any = last[0] | last[1] | last[2];
        let now = (down | all) & any;

        let changed = now ^ down;
        down = now;
        for n in 0..ROWS * COLUMNS {
            if changed & 1 << n != 0 {
                println!(
                    "key {} {}: code {}, row {} ({}), column {} ({}); down = {:#07x}",
                    NAMES[n],
                    if now & 1 << n != 0 { "down" } else { "up" },
                    n + 1,
                    n / COLUMNS,
                    ROW_PINS[n / COLUMNS],
                    n % COLUMNS,
                    COLUMN_PINS[n % COLUMNS],
                    now,
                );
                // With the screen dimmed a key only brings the light
                // back, as in the stock firmware: no beep, which would
                // say that it did something. So too in the remote mode,
                // and with the message of the auto power off, which it
                // takes away.
                if now & 1 << n != 0 && ui::resting() {
                    EVENTS.send(Event::Wake).await;
                    continue;
                }
                // Not while the remote control has the screen and a
                // program has the port open: see `ui::set_remote`. With
                // nobody at the port a key ends that, and does nothing
                // else.
                // A key that goes up is told always: one that was held
                // when it began would go on repeating.
                if ui::remote() && now & 1 << n != 0 {
                    if !port::open() {
                        ui::end_remote();
                    }
                    continue;
                }
                // `ui` leaves the key out then: no beep, which would say
                // that it did something.
                if now & 1 << n != 0 && !ui::locked() {
                    buzzer::beep();
                }
                EVENTS
                    .send(Event::Key {
                        key: n as u8,
                        down: now & 1 << n != 0,
                    })
                    .await;
            }
        }
    }
}
