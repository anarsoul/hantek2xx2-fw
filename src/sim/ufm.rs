//! The calibration of the virtual device: a record that is made up, by
//! the layout of `docs/calibration.md`. The model of the inputs in
//! `signal.rs` is what this record describes, so that 0 V is at 0 V.

pub const SIZE: usize = 768;
/// As in `src/ufm.rs`, with the feature `fpga-readback`.
#[cfg(feature = "fpga-readback")]
pub const IDS: usize = 35;
#[cfg(feature = "fpga-readback")]
pub const CHUNK: usize = 1024;
#[cfg(feature = "fpga-readback")]
pub const CHUNKS: usize = 2175usize.div_ceil(CHUNK / 16);

/// What can go wrong on the scope. Not here.
#[derive(Clone, Copy, Debug)]
pub enum Error {}

const RESULT: usize = 0;
pub const PARAM: usize = 504;

/// How the inputs of the virtual device are, which `signal.rs` models:
/// those of the 2C72 whose self-calibration was read, see
/// `docs/calibration.md`. The offset DAC values that put 0 V at the
/// middle, by channel mode, channel and V/div, and those of four
/// divisions up. They differ from the nominal values of `fpga.rs`, as
/// those of a device do, so that the zero calibration has something to
/// find. The record has them as the stock self-calibration made them;
/// the firmware does not use them.
const BIAS_ZERO: [[[i32; 10]; 2]; 2] = [
    [
        [
            33407, 33983, 35711, 38655, 44543, 33399, 33967, 35135, 38655, 44543,
        ],
        [
            33375, 33919, 35583, 38527, 44351, 33359, 33919, 35039, 38527, 44287,
        ],
    ],
    [
        [
            33407, 33979, 35839, 38783, 44735, 33407, 33983, 35183, 38783, 44671,
        ],
        [
            33375, 33919, 35583, 38527, 44287, 33365, 33919, 35055, 38534, 44287,
        ],
    ],
];
const BIAS_UP: [[[i32; 10]; 2]; 2] = [
    [
        [
            33919, 35007, 38271, 43839, 54911, 33919, 35007, 37215, 43839, 54911,
        ],
        [
            33887, 34943, 38271, 43711, 54655, 33879, 34967, 37151, 43711, 54655,
        ],
    ],
    [
        [
            33934, 35038, 38399, 43967, 55167, 33935, 35039, 37263, 43967, 55167,
        ],
        [
            33887, 34975, 38271, 43775, 54783, 33887, 34975, 37167, 43754, 54783,
        ],
    ],
];
const GAIN: f32 = 1.05;
/// Where the samples are with coupling GND, from the middle, with both
/// channels on.
pub const GND: [i32; 2] = [-116, -111];
/// What they are higher with the channel on alone: about 1.5 counts on a
/// 2C72.
pub const GND_ALONE: i32 = 2;
/// What the offset DAC value that puts 0 V at the middle changes by on
/// external power, from that on the battery, by channel: on a scope it
/// is -21 to -27, see "On external power" in `docs/calibration.md`. Not
/// the firmware's default, so that a test sees whether it was measured.
/// The values of `offset` are those on external power, the default of
/// the virtual device.
pub const POWER_SHIFT: [i32; 2] = [-20, -26];
/// What moves 0 V at the fast clocks of the FPGA, by what is written with
/// `c8 07`: in steps of the offset DAC, as if they were added to it, and
/// in counts, at every V/div. Of the shift of CH1 with both channels on,
/// on a 2C72 (see "At the fast clocks" in `docs/calibration.md`), and
/// the same for both channels and both channel modes here. Nothing at
/// 10 MHz, where the zero calibration finds the middle.
pub fn fast_clock(clock: u8) -> (f64, f64) {
    match clock {
        3 => (-12.0, -1.5),
        4 => (-10.0, -1.0),
        6 => (-5.0, -0.6),
        12 => (-2.0, -0.2),
        _ => (0.0, 0.0),
    }
}
/// What the samples with coupling GND are higher at the fast clocks, in
/// counts: up to 1.8 on a 2C72, where the offset DAC, which they leave
/// out, moves 0 V the other way.
pub fn fast_clock_gnd(clock: u8) -> f64 {
    match clock {
        3 => 1.8,
        4 => 1.0,
        6 => 0.6,
        12 => 0.3,
        _ => 0.0,
    }
}
/// What the samples with coupling GND are higher with the interleaved
/// sampling, in counts: the mean of the two halves at that level, 3 to
/// 3.5 counts on a 2C72, where at the middle it is the same as without.
pub const GND_INTERLEAVED: f64 = 3.0;
/// The flag of the half of the ADC and what is added to its samples.
pub const INTERLEAVE: [(u8, i32); 2] = [(1, -6), (0, 6)];
/// `-70`, `-40`: the bandwidth, by which the model is known.
const SERIAL: &[u8] = b"VIRTUAL0001-70";

/// The offset DAC value that puts 0 V at the middle of a channel, and
/// what it changes by for four divisions. `mode` is 1 with both
/// channels on.
pub fn offset(mode: usize, ch: usize, scale: usize) -> (i32, i32) {
    let middle = BIAS_ZERO[mode][ch][scale];
    (middle, BIAS_UP[mode][ch][scale] - middle)
}

/// The record as the UFM gives it: with `--stock-flash` without the
/// flag of `CaliParam`, as on a device calibrated by an older stock
/// firmware, which has it in the flash of the processor
/// (`sim/flash.rs`).
pub fn record() -> [u8; SIZE] {
    let mut record = whole();
    if crate::sim::options().stock_flash {
        record[756] = 0;
    }
    record
}

/// The record with all that the factory wrote, which is how the inputs
/// of the virtual device are.
pub fn whole() -> [u8; SIZE] {
    let mut record = [0; SIZE];
    let mut put = |at: usize, bytes: &[u8]| record[at..at + bytes.len()].copy_from_slice(bytes);
    for n in 0..40 {
        let (middle, span) = offset(n / 20, n / 10 % 2, n % 10);
        put(RESULT + 4 * n, &middle.to_le_bytes());
        put(RESULT + 160 + 4 * n, &(middle + span).to_le_bytes());
        put(RESULT + 320 + 4 * n, &(middle - span).to_le_bytes());
        put(PARAM + 4 + 4 * n, &GAIN.to_le_bytes());
    }
    for ch in 0..2 {
        put(RESULT + 480 + 4 * ch, &GND[ch].to_le_bytes());
        let (half, add) = INTERLEAVE[ch];
        put(RESULT + 488 + ch, &[half]);
        put(RESULT + 492 + 4 * ch, &add.to_le_bytes());
    }
    put(RESULT + 500, &[1]);
    put(PARAM, &[1]);
    put(PARAM + 184, SERIAL);
    // `CaliParam` and `CaliResult` are there, the current factors not.
    put(756, &[1, 1, 0]);
    record
}
