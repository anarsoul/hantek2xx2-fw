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
const PARAM: usize = 504;

/// Offset DAC values by scale: the middle, and what they change by for
/// four divisions. Those of a 2C72, as `fpga.rs` has them.
const MIDDLE: [i32; 10] = [
    33407, 33983, 35711, 38655, 44543, 33399, 33967, 35135, 38655, 44543,
];
const SPAN: [i32; 10] = [512, 1024, 2560, 5184, 10368, 512, 1024, 2560, 5184, 10368];
const GAIN: f32 = 1.05;
/// Where the samples are with coupling GND.
const GND: [i32; 2] = [-116, -111];
/// The flag of the half of the ADC and what is added to its samples.
const INTERLEAVE: [(u8, i32); 2] = [(1, -6), (0, 6)];
/// `-70`, `-40`: the bandwidth, by which the model is known.
const SERIAL: &[u8] = b"VIRTUAL0001-70";

pub fn record() -> [u8; SIZE] {
    let mut record = [0; SIZE];
    let mut put = |at: usize, bytes: &[u8]| record[at..at + bytes.len()].copy_from_slice(bytes);
    for n in 0..40 {
        let (middle, span) = (MIDDLE[n % 10], SPAN[n % 10]);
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
