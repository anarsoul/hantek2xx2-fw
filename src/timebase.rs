//! The time bases: time per division, and the two clock dividers of the
//! FPGA that make the sample rate of each. See "Register 0f and `c8 07`,
//! the sample rate" in `docs/fpga.md`, whose index this is: 0 is 5 ns/div,
//! 33 is 500 s/div, in steps of 1, 2, 5.

use core::fmt;

/// Time bases of the stock firmware.
pub const COUNT: usize = 34;

/// 1 ms/div.
pub const START: u8 = 16;
/// From this on, 100 ms/div, the stock firmware does not wait for a
/// capture to be complete: it shows the samples as they come, in its
/// scan mode, or in its roll mode if that is chosen.
pub const SCAN_FROM: u8 = 22;
/// The slowest that can be set, 500 s/div.
pub const SLOWEST: u8 = COUNT as u8 - 1;
/// Below this, 1 us/div, one channel that is on alone is sampled by both
/// halves of the ADC in turn, at twice the rate.
pub const INTERLEAVED_BELOW: u8 = 7;
/// Below this, 500 ns/div, bit 1 of the acquisition mode register is
/// set.
pub const FAST_BELOW: u8 = 6;

const NAMES: [&str; COUNT] = [
    "5 ns", "10 ns", "20 ns", "50 ns", "100 ns", "200 ns", "500 ns", //
    "1 us", "2 us", "5 us", "10 us", "20 us", "50 us", "100 us", "200 us", "500 us", //
    "1 ms", "2 ms", "5 ms", "10 ms", "20 ms", "50 ms", "100 ms", "200 ms", "500 ms", //
    "1 s", "2 s", "5 s", "10 s", "20 s", "50 s", "100 s", "200 s", "500 s",
];

const fn index(index: u8) -> usize {
    if (index as usize) < COUNT {
        index as usize
    } else {
        COUNT - 1
    }
}

/// Time per division as text: "1 ms".
pub fn name(timebase: u8) -> &'static str {
    NAMES[index(timebase)]
}

/// Time per division in ns.
pub const fn per_division(timebase: u8) -> u64 {
    let step = index(timebase) + 2;
    [1, 2, 5][step % 3] * 10u64.pow(step as u32 / 3)
}

/// What is written with `c8 07`: the divider of the 500 MHz clock, less 1.
pub const fn clock(timebase: u8) -> u8 {
    match index(timebase) {
        0..6 => 3,
        6..10 => 4,
        _ => 49,
    }
}

/// What is written to register `0f`: the divider of the sample clock,
/// less 1. From 10 us/div on the clock is 10 MHz, and there are 100
/// samples to a division.
pub const fn divider(timebase: u8) -> u32 {
    match index(timebase) {
        0..8 => 0,
        8 => 1,
        9 => 4,
        _ => (per_division(timebase) / 10_000 - 1) as u32,
    }
}

/// Time from one sample of a channel to the next in ps with the two
/// dividers of the clock, `clock` and `divider`; half of it with the
/// interleaved sampling of one channel.
pub const fn period(clock: u8, divider: u32, interleaved: bool) -> u64 {
    let period = 2000 * (clock as u64 + 1) * (divider as u64 + 1);
    if interleaved { period / 2 } else { period }
}

/// A sample rate, in samples per 1000 s. Shown as "100 kS/s".
pub struct Rate(u64);

/// The sample rate of a channel whose samples are `period` ps apart.
pub const fn rate(period: u64) -> Rate {
    Rate(1_000_000_000_000_000 / period)
}

/// How many samples there are to a column of the screen, of which a
/// division has 25, as a fraction: 4 from 1 us/div on, down to 1/40 at
/// 5 ns/div. `sample` is the time from one sample to the next in ps,
/// which is not that of the time base while the sample rate is limited.
pub const fn samples_per_column(timebase: u8, sample: u64) -> (i32, i32) {
    let column = per_division(timebase) * 40;
    let (mut a, mut b) = (column, sample);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    ((column / a) as i32, (sample / a) as i32)
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (unit, name) = match self.0 {
            1_000_000_000.. => (1_000_000_000, "MS/s"),
            1_000_000.. => (1_000_000, "kS/s"),
            _ => (1000, "S/s"),
        };
        // To the nearest tenth: 500 MHz / 7 is 71.4 MS/s, twice that
        // 142.9 MS/s.
        let rounded = (self.0 * 10 + unit / 2) / unit;
        let (whole, tenths) = (rounded / 10, rounded % 10);
        if tenths == 0 {
            write!(f, "{} {}", whole, name)
        } else {
            write!(f, "{}.{} {}", whole, tenths, name)
        }
    }
}
