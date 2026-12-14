//! The time bases: time per division, and the two clock dividers of the
//! FPGA that make the sample rate of each. See "Register 0f and `c8 07`,
//! the sample rate" in `docs/fpga.md`, whose index this is: 0 is 5 ns/div,
//! 33 is 500 s/div, in steps of 1, 2, 5.

use core::fmt;

/// Time bases of the stock firmware.
pub const COUNT: usize = 34;

/// 1 ms/div.
pub const START: u8 = 16;
/// The fastest and the slowest that can be set so far, 1 us/div and
/// 50 ms/div: those with 100 samples to a division whatever channels are
/// on, and with a capture that is read when it is complete. Faster ones
/// have fewer samples than the screen has columns and sample one channel
/// with both halves of the ADC; slower ones are the scan mode of the
/// stock firmware.
pub const FASTEST: u8 = 7;
pub const SLOWEST: u8 = 21;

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

/// Time from one sample of a channel to the next in ns, without the
/// interleaved sampling of one channel, which halves it.
pub const fn sample_period(timebase: u8) -> u64 {
    2 * (clock(timebase) as u64 + 1) * (divider(timebase) as u64 + 1)
}

/// A sample rate, in samples per 1000 s. Shown as "100 kS/s".
pub struct Rate(u64);

/// The sample rate of a time base, of each channel.
pub const fn rate(timebase: u8) -> Rate {
    Rate(1_000_000_000_000 / sample_period(timebase))
}

impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (unit, name) = match self.0 {
            1_000_000_000.. => (1_000_000_000, "MS/s"),
            1_000_000.. => (1_000_000, "kS/s"),
            _ => (1000, "S/s"),
        };
        let whole = self.0 / unit;
        let tenths = self.0 % unit * 10 / unit;
        if tenths == 0 {
            write!(f, "{} {}", whole, name)
        } else {
            write!(f, "{}.{} {}", whole, tenths, name)
        }
    }
}
