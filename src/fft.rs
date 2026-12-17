//! The spectrum of 1024 samples of one channel: a real FFT done as a
//! complex one of 512 points, radix 2, in place, in values of 24 bits
//! with a block exponent, and the level of each bin in hundredths of a
//! dB. Without floats.
//!
//! 24 bits and not 16: with 16, the rounding of the FFT itself makes a
//! floor of noise about 72 dB below a full-scale sine, which is where
//! that of an 8-bit ADC is (about 75 dB below in a bin); with 24 it is
//! about 90 dB below, where the twiddle factors of 15 bits leave it. And
//! 1024 values of 3 bytes are the 3072 that a capture of one channel
//! leaves free in the memory of the samples.
//!
//! The mean is taken off first, so that the DC does not spread into the
//! lowest bins through the window, and the samples are weighted by a
//! Hann window. A stage of the FFT halves its values only when they
//! would otherwise overflow, and the halvings are counted and added back
//! to the levels.
//!
//! The memory is bytes, not `i16`, so that a part of any buffer of bytes
//! will do without a cast: `fpga` gives it the half of its samples that
//! the other channel leaves free.
//!
//! Its tests run on the computer:
//! `rustc --edition 2024 --test src/fft.rs -o /tmp/fft && /tmp/fft`.

/// Samples of a spectrum.
pub const POINTS: usize = 1024;
/// Bins of a spectrum, from 0 Hz up to one below half the sample rate:
/// bin `k` is at `k` times the sample rate over `POINTS`.
pub const BINS: usize = POINTS / 2;
/// The memory that `spectrum` works in: a value of 24 bits a sample.
pub const BYTES: usize = 3 * POINTS;
/// The level of a bin with nothing in it.
pub const SILENT: i16 = i16::MIN;

/// The complex points of the FFT.
const HALF: usize = POINTS / 2;
/// `log2(HALF)`.
const HALF_BITS: u32 = 9;

/// `cos(2 pi k / 1024)` for `k` of 0 to 256, a quarter of a period, in
/// Q15: `round(32767 * cos(2 * pi * k / 1024))`.
#[rustfmt::skip]
const COS: [i16; POINTS / 4 + 1] = [
    32767, 32766, 32765, 32761, 32757, 32752, 32745, 32737, 32728, 32717, 32705, 32692,
    32678, 32663, 32646, 32628, 32609, 32589, 32567, 32545, 32521, 32495, 32469, 32441,
    32412, 32382, 32351, 32318, 32285, 32250, 32213, 32176, 32137, 32098, 32057, 32014,
    31971, 31926, 31880, 31833, 31785, 31736, 31685, 31633, 31580, 31526, 31470, 31414,
    31356, 31297, 31237, 31176, 31113, 31050, 30985, 30919, 30852, 30783, 30714, 30643,
    30571, 30498, 30424, 30349, 30273, 30195, 30117, 30037, 29956, 29874, 29791, 29706,
    29621, 29534, 29447, 29358, 29268, 29177, 29085, 28992, 28898, 28803, 28706, 28609,
    28510, 28411, 28310, 28208, 28105, 28001, 27896, 27790, 27683, 27575, 27466, 27356,
    27245, 27133, 27019, 26905, 26790, 26674, 26556, 26438, 26319, 26198, 26077, 25955,
    25832, 25708, 25582, 25456, 25329, 25201, 25072, 24942, 24811, 24680, 24547, 24413,
    24279, 24143, 24007, 23870, 23731, 23592, 23452, 23311, 23170, 23027, 22884, 22739,
    22594, 22448, 22301, 22154, 22005, 21856, 21705, 21554, 21403, 21250, 21096, 20942,
    20787, 20631, 20475, 20317, 20159, 20000, 19841, 19680, 19519, 19357, 19195, 19032,
    18868, 18703, 18537, 18371, 18204, 18037, 17869, 17700, 17530, 17360, 17189, 17018,
    16846, 16673, 16499, 16325, 16151, 15976, 15800, 15623, 15446, 15269, 15090, 14912,
    14732, 14553, 14372, 14191, 14010, 13828, 13645, 13462, 13279, 13094, 12910, 12725,
    12539, 12353, 12167, 11980, 11793, 11605, 11417, 11228, 11039, 10849, 10659, 10469,
    10278, 10087, 9896, 9704, 9512, 9319, 9126, 8933, 8739, 8545, 8351, 8157,
    7962, 7767, 7571, 7375, 7179, 6983, 6786, 6590, 6393, 6195, 5998, 5800,
    5602, 5404, 5205, 5007, 4808, 4609, 4410, 4210, 4011, 3811, 3612, 3412,
    3212, 3012, 2811, 2611, 2410, 2210, 2009, 1809, 1608, 1407, 1206, 1005,
    804, 603, 402, 201, 0,
];

/// `log2(1 + i / 16)` for `i` of 0 to 16, times 65536, rounded.
const LOG2: [u32; 17] = [
    0, 5732, 11136, 16248, 21098, 25711, 30109, 34312, 38336, 42196, 45904, 49472, 52911, 56229,
    59434, 62534, 65536,
];

/// `10 log10(2)` hundredths of a dB to a step of `log2` of a power,
/// over 65536 and times 2^32: `round(301.03 / 65536 * 2^32)`.
const CENTI_DB_PER_LOG2: i64 = 19_728_667;

/// The largest of a value of 24 bits.
const TOP: i32 = (1 << 23) - 1;
/// The largest value before a stage that cannot overflow without a
/// halving, and with one: a butterfly makes a part up to 1 + sqrt(2)
/// times as large.
const NO_HALVING: i32 = 3_474_675;
const ONE_HALVING: i32 = 6_949_350;

#[inline(always)]
fn get(buf: &[u8; BYTES], i: usize) -> i32 {
    let b = &buf[3 * i..][..3];
    i32::from_le_bytes([0, b[0], b[1], b[2]]) >> 8
}

/// Stores the low 24 bits of `v`: the callers keep it in range.
#[inline(always)]
fn set(buf: &mut [u8; BYTES], i: usize, v: i32) {
    let [a, b, c, _] = v.to_le_bytes();
    buf[3 * i..][..3].copy_from_slice(&[a, b, c]);
}

/// `cos(2 pi k / 1024)` in Q15, of any `k`.
#[inline(always)]
fn cos(k: usize) -> i32 {
    let k = k & (POINTS - 1);
    let r = k & (POINTS / 4 - 1);
    let q = POINTS / 4;
    i32::from(match k / q {
        0 => COS[r],
        1 => -COS[q - r],
        2 => -COS[r],
        _ => COS[q - r],
    })
}

/// `sin(2 pi k / 1024)` in Q15, of any `k`.
fn sin(k: usize) -> i32 {
    cos(k + 3 * POINTS / 4)
}

/// `log2(p)` times 65536, of a `p` that is not 0; within 0.0007 of
/// it, 0.002 dB.
fn log2(p: u64) -> i32 {
    let zeros = p.leading_zeros();
    let top = 63 - zeros as i32;
    // The bits below the top one, from the top.
    let rest = p << zeros << 1;
    let i = (rest >> 60) as usize;
    let fraction = ((rest >> 44) & 0xffff) as u32;
    let low = LOG2[i];
    let between = ((LOG2[i + 1] - low) * fraction) >> 16;
    (top << 16) + (low + between) as i32
}

/// The spectrum of `sample(0)` to `sample(POINTS - 1)`, in counts. After
/// it, `level(buf, k)` is that of bin `k`. `buf` is overwritten.
pub fn spectrum(buf: &mut [u8; BYTES], sample: impl Fn(usize) -> i32) {
    let sum: i32 = (0..POINTS).map(&sample).sum();
    // The samples less their mean, times 32768 (`POINTS` times 32), so
    // that a swing of 255 counts takes the range of 24 bits.
    // The real samples are the complex points of the FFT as they are:
    // the even ones the real parts, the odd ones the imaginary parts.
    for n in 0..POINTS {
        let v = (i64::from(sample(n) * POINTS as i32 - sum) << 5)
            .clamp(-i64::from(TOP), i64::from(TOP));
        let window = i64::from((32768 - cos(n)) >> 1);
        set(buf, n, ((v * window + (1 << 14)) >> 15) as i32);
    }
    let halvings = transform(buf);
    levels(buf, halvings);
}

/// The FFT of the `HALF` complex points in `buf`, in place. Returns how
/// many times the values were halved.
fn transform(buf: &mut [u8; BYTES]) -> i32 {
    for m in 0..HALF {
        let r = (m as u32).reverse_bits() as usize >> (32 - HALF_BITS);
        if r > m {
            for part in 0..2 {
                let (a, b) = (get(buf, 2 * m + part), get(buf, 2 * r + part));
                set(buf, 2 * m + part, b);
                set(buf, 2 * r + part, a);
            }
        }
    }
    let mut halvings = 0;
    let mut len = 2;
    while len <= HALF {
        let peak = (0..POINTS).map(|i| get(buf, i).abs()).max().unwrap_or(0);
        let shift = if peak < NO_HALVING {
            0
        } else if peak < ONE_HALVING {
            1
        } else {
            2
        };
        halvings += shift;
        let round = (1 << shift) >> 1;
        let half = len / 2;
        // The twiddle factors of this stage are those of `len` points:
        // a step of `POINTS / len` in `cos`.
        let step = POINTS / len;
        for m in 0..half {
            let wr = i64::from(cos(m * step));
            let wi = -i64::from(sin(m * step));
            let mut a = m;
            while a < HALF {
                let b = a + half;
                let (br, bi) = (i64::from(get(buf, 2 * b)), i64::from(get(buf, 2 * b + 1)));
                let tr = ((br * wr - bi * wi + (1 << 14)) >> 15) as i32;
                let ti = ((br * wi + bi * wr + (1 << 14)) >> 15) as i32;
                let (ar, ai) = (get(buf, 2 * a), get(buf, 2 * a + 1));
                set(buf, 2 * a, (ar + tr + round) >> shift);
                set(buf, 2 * a + 1, (ai + ti + round) >> shift);
                set(buf, 2 * b, (ar - tr + round) >> shift);
                set(buf, 2 * b + 1, (ai - ti + round) >> shift);
                a += len;
            }
        }
        len *= 2;
    }
    halvings
}

/// The level of a power, in hundredths of a dB: `p` is four times the
/// square of the magnitude of a bin as `transform` left it, after
/// `halvings`.
fn centi_db(p: u64, halvings: i32) -> i16 {
    if p == 0 {
        return SILENT;
    }
    // A sine of an amplitude of A counts gives a magnitude of 2^23 A:
    // 2^15 for the scale of the samples, 1/2 for the window and N/2 for
    // the transform. So A^2 is p * 4^halvings / 2^48.
    let l = i64::from(log2(p)) + (i64::from(2 * halvings - 48) << 16);
    ((l * CENTI_DB_PER_LOG2 + (1 << 31)) >> 32) as i16
}

/// Splits the complex FFT of the `HALF` points into the spectrum of the
/// `POINTS` real samples and puts the level of bin `k` into the place of
/// value `k`.
fn levels(buf: &mut [u8; BYTES], halvings: i32) {
    // Of Z, the complex FFT, and X, that of the real samples:
    // X[k] = E[k] + W^k O[k], X[HALF - k] = conj(E[k] - W^k O[k]), with
    // E[k] = (Z[k] + conj(Z[HALF - k])) / 2,
    // O[k] = (Z[k] - conj(Z[HALF - k])) / 2i, and W = exp(-2 pi i / N).
    // Twice E and O are taken, so nothing is lost to the halves.
    for k in 0..=HALF / 2 {
        let j = (HALF - k) % HALF;
        let (zr, zi) = (get(buf, 2 * k), get(buf, 2 * k + 1));
        let (yr, yi) = (get(buf, 2 * j), get(buf, 2 * j + 1));
        let (er, ei) = (i64::from(zr + yr), i64::from(zi - yi));
        let (or, oi) = (i64::from(zi + yi), i64::from(yr - zr));
        // Up to 2^25 each, and their power below 2^52.
        let (wr, wi) = (i64::from(cos(k)), -i64::from(sin(k)));
        let tr = (or * wr - oi * wi + (1 << 14)) >> 15;
        let ti = (or * wi + oi * wr + (1 << 14)) >> 15;
        let power = |r: i64, i: i64| (r * r + i * i) as u64;
        set(
            buf,
            2 * k,
            i32::from(centi_db(power(er + tr, ei + ti), halvings)),
        );
        if j != k && j != 0 {
            set(
                buf,
                2 * j,
                i32::from(centi_db(power(er - tr, ei - ti), halvings)),
            );
        }
    }
    // Every level is at twice its bin: into place, from the bottom.
    for k in 1..BINS {
        let v = get(buf, 2 * k);
        set(buf, k, v);
    }
}

/// The level of bin `k` after `spectrum`: 20 log10 of the amplitude, in
/// counts, of the sine at its frequency that would give its magnitude,
/// in hundredths of a dB (0 is one count, 4000 a hundred), or `SILENT`.
pub fn level(buf: &[u8; BYTES], k: usize) -> i16 {
    get(buf, k) as i16
}

/// 20 log10 of `n`, in hundredths of a dB; `n` is not 0.
pub fn amplitude_db(n: u64) -> i32 {
    ((i64::from(log2(n)) * 2 * CENTI_DB_PER_LOG2 + (1 << 31)) >> 32) as i32
}

/// What is added to the level of a bin to have it in dBV, the RMS of
/// the sine: a count is a 25th of `division_mv`, and the RMS of a sine
/// is its amplitude over the square root of 2. In hundredths of a dB.
pub fn dbv_offset(division_mv: i32) -> i32 {
    // 20 log10(25 * 1000) and 20 log10(sqrt(2)).
    amplitude_db(division_mv.max(1) as u64) - 8796 - 301
}

/// The level at the top of the grid, in hundredths of a dBV, with the
/// spectrum at its place: that of a sine of four divisions, 100 counts,
/// up to the next whole 10 dB.
pub fn top_dbv(division_mv: i32) -> i32 {
    let full = amplitude_db(100) + dbv_offset(division_mv);
    -(-full).div_euclid(1000) * 1000
}

/// The frequency of a division of the spectrum, in mHz: the largest
/// of 1, 2 and 5 times a power of ten at which the 12 divisions of the
/// screen go no higher than half the sample rate `rate`, in mHz too.
pub fn division_mhz(rate: u64) -> u64 {
    let most = rate / 24;
    let mut best = 1;
    let mut decade = 1u64;
    loop {
        for m in [1, 2, 5] {
            if m * decade > most {
                return best;
            }
            best = m * decade;
        }
        decade *= 10;
    }
}

/// Columns of the spectrum on the screen: 12 divisions of 25.
pub const COLUMNS: u32 = 300;

/// The frequencies along the screen. On the linear scale column 0 is
/// 0 Hz and every column is a 25th of `division_mhz`. On the
/// logarithmic one column 0 is bin 1 and column `COLUMNS` is bin 512,
/// half the sample rate: 2^9 in 300 columns, so that column `c` is bin
/// 2^(3c/100), 2.7 decades.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Axis {
    /// The sample rate, in mHz.
    rate: u64,
    /// A division, in mHz.
    division: u64,
    /// Bins to a column on the linear scale, in 1/65536.
    per_column: u32,
    log: bool,
}

/// 2^(k/100) for k from 0 to 99, in 1/65536: a hundredth of the
/// exponent, of which a column of the logarithmic scale is three. Made
/// when building, by `exp2_table`.
static EXP2: [u32; 100] = exp2_table();

/// 2^(k/100) in 1/2^30 by squaring 2^(1/100), then in 1/65536,
/// rounded: within one of it.
const fn exp2_table() -> [u32; 100] {
    // 2^(1/100) in 1/2^30.
    const BASE: u64 = 1_081_210_289;
    let mut table = [0; 100];
    let mut k = 0;
    while k < 100 {
        // Below 2^31 all along: the products fit.
        let (mut value, mut power, mut rest) = (1u64 << 30, BASE, k);
        while rest > 0 {
            if rest & 1 != 0 {
                value = (value * power + (1 << 29)) >> 30;
            }
            power = (power * power + (1 << 29)) >> 30;
            rest >>= 1;
        }
        table[k] = ((value + (1 << 13)) >> 14) as u32;
        k += 1;
    }
    table
}

/// The lines of the logarithmic frequency scale: those of the decades,
/// with their frequency, and those of 2 to 9 times a decade.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LogGrid {
    /// The columns of the decades, up to three; `u16::MAX` for none.
    pub decades: [u16; 4],
    /// The frequency of the first decade, in mHz.
    pub first: u64,
    /// A bit for each column with a line of 2 to 9 times a decade.
    marks: [u32; 10],
}

impl LogGrid {
    /// Whether a column has a line of 2 to 9 times a decade.
    pub fn mark(&self, column: usize) -> bool {
        self.marks
            .get(column / 32)
            .is_some_and(|bits| bits & (1 << (column % 32)) != 0)
    }

    /// Whether a column has the line of a decade.
    pub fn decade(&self, column: usize) -> bool {
        self.decades.contains(&(column as u16))
    }
}

impl Axis {
    /// For a sample rate in mHz, samples per 1000 s, on the linear scale
    /// or on the logarithmic one. One division of 64 bits, which the
    /// Cortex-M3 does in software.
    pub fn new(rate: u64, log: bool) -> Self {
        let rate = rate.max(1);
        let division = division_mhz(rate);
        Self {
            rate,
            division,
            per_column: (((division * POINTS as u64) << 16) / (25 * rate)) as u32,
            log,
        }
    }

    /// A division, in mHz, on the linear scale.
    pub fn division_mhz(&self) -> u64 {
        self.division
    }

    /// The left edge of a column in bins, in 1/65536: 0.68 to 1.71 bins
    /// a column on the linear scale, as the steps of `division_mhz` are;
    /// 2^(3 `column` / 100) on the logarithmic one.
    pub fn place(&self, column: u32) -> u32 {
        if self.log {
            let exponent = 3 * column.min(COLUMNS);
            EXP2[(exponent % 100) as usize] << (exponent / 100)
        } else {
            column * self.per_column
        }
    }

    /// The frequency of the left edge of a column, in mHz.
    pub fn mhz(&self, column: u32) -> u64 {
        if self.log {
            let product = u128::from(self.rate) * u128::from(self.place(column));
            (product / ((POINTS as u128) << 16)) as u64
        } else {
            u64::from(column) * self.division / 25
        }
    }

    /// The column that a frequency in mHz is in; `None` left of the
    /// first or past the last.
    pub fn column(&self, mhz: u64) -> Option<u32> {
        let column = if self.log {
            if mhz < self.mhz(0) {
                return None;
            }
            // The last column that begins at or below it.
            let (mut low, mut high) = (0, COLUMNS + 1);
            while high - low > 1 {
                let middle = (low + high) / 2;
                if self.mhz(middle) <= mhz {
                    low = middle;
                } else {
                    high = middle;
                }
            }
            u64::from(low)
        } else {
            mhz.checked_mul(25)? / self.division
        };
        u32::try_from(column).ok().filter(|&c| c < COLUMNS)
    }

    /// The nearest column to a frequency in mHz on the logarithmic
    /// scale, by `log2`: 100/3 columns to an octave from bin 1. May be
    /// off the screen.
    fn log_column(&self, mhz: u64) -> i32 {
        // log2 of the frequency in bins, in 1/65536.
        let octaves = log2(mhz.max(1) << 10) - log2(self.rate);
        (octaves * 100 + 3 * 32768).div_euclid(3 * 65536)
    }

    /// The lines of the logarithmic scale; `None` on the linear one.
    pub fn grid(&self) -> Option<LogGrid> {
        if !self.log {
            return None;
        }
        let mut grid = LogGrid {
            decades: [u16::MAX; 4],
            first: 0,
            marks: [0; 10],
        };
        let (low, high) = (self.mhz(0), self.mhz(COLUMNS));
        let mut decade = 1u64;
        while decade * 10 <= low {
            decade *= 10;
        }
        let mut n = 0;
        while decade <= high {
            for m in 1..10 {
                let mhz = m * decade;
                if mhz < low || mhz > high {
                    continue;
                }
                let Ok(column) = usize::try_from(self.log_column(mhz)) else {
                    continue;
                };
                if column >= COLUMNS as usize {
                    continue;
                }
                if m > 1 {
                    grid.marks[column / 32] |= 1 << (column % 32);
                } else if n < grid.decades.len() {
                    if n == 0 {
                        grid.first = mhz;
                    }
                    grid.decades[n] = column as u16;
                    n += 1;
                }
            }
            decade *= 10;
        }
        Some(grid)
    }

    /// The frequency of a place in bins, in thousandths of a bin as
    /// `peak` gives it, in mHz.
    pub fn bin_mhz(&self, milli: u32) -> u64 {
        u64::from(milli) * self.rate / (1000 * POINTS as u64)
    }
}

/// The highest bin from 1 to `end`, less one, after `spectrum`, and
/// where the peak is by a parabola through it and the bins either
/// side: the bin in thousandths, within 0.03 of a bin, and the level,
/// within 0.35 dB of that of a sine. `None` if all are `SILENT`.
pub fn peak(buf: &[u8; BYTES], end: usize) -> Option<(u32, i32)> {
    let end = end.min(BINS);
    let k = (1..end).max_by_key(|&k| level(buf, k))?;
    let b = i32::from(level(buf, k));
    if b == i32::from(SILENT) {
        return None;
    }
    let around = |k: usize| {
        let v = i32::from(level(buf, k));
        (v != i32::from(SILENT)).then_some(v)
    };
    let (Some(a), Some(c)) = (around(k - 1), around(k + 1).filter(|_| k + 1 < BINS)) else {
        return Some((k as u32 * 1000, b));
    };
    let curve = a - 2 * b + c;
    if curve >= 0 {
        return Some((k as u32 * 1000, b));
    }
    // The top of the parabola: (a - c) / 2 curve bins from `k`, and
    // (a - c)^2 / 8 curve above `b`.
    let shift = 500 * (a - c) / curve;
    let top = b - (a - c) * (a - c) / (8 * curve);
    Some(((k as i32 * 1000 + shift) as u32, top))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn cos_table() {
        for k in 0..2 * POINTS {
            let want = 32767.0 * (2.0 * PI * k as f64 / POINTS as f64).cos();
            assert!((f64::from(cos(k)) - want).abs() <= 0.5, "cos {k}");
            let want = 32767.0 * (2.0 * PI * k as f64 / POINTS as f64).sin();
            assert!((f64::from(sin(k)) - want).abs() <= 0.5, "sin {k}");
        }
    }

    #[test]
    fn log2_close() {
        let mut p = 1u64;
        while p < 1 << 62 {
            for q in [p, p + p / 3, p + p / 2 + 7, 2 * p - 1] {
                let want = (q as f64).log2() * 65536.0;
                assert!((f64::from(log2(q)) - want).abs() < 48.0, "log2 {q}");
            }
            p *= 2;
        }
    }

    /// The levels of `x` by a plain DFT in f64, with the same window and
    /// scale.
    fn reference(x: &[f64]) -> Vec<f64> {
        let mean = x.iter().sum::<f64>() / POINTS as f64;
        let w: Vec<f64> = (0..POINTS)
            .map(|n| (x[n] - mean) * 0.5 * (1.0 - (2.0 * PI * n as f64 / POINTS as f64).cos()))
            .collect();
        (0..BINS)
            .map(|k| {
                let (mut re, mut im) = (0.0, 0.0);
                for (n, v) in w.iter().enumerate() {
                    let a = 2.0 * PI * (k * n) as f64 / POINTS as f64;
                    re += v * a.cos();
                    im -= v * a.sin();
                }
                // A sine of amplitude A: N A / 4 through the window.
                let amplitude = (re * re + im * im).sqrt() * 4.0 / POINTS as f64;
                2000.0 * amplitude.log10()
            })
            .collect()
    }

    fn run(x: &[f64]) -> Vec<i16> {
        let mut buf = [0u8; BYTES];
        spectrum(&mut buf, |n| x[n].round() as i32);
        (0..BINS).map(|k| level(&buf, k)).collect()
    }

    fn sine(bin: f64, amplitude: f64, middle: f64) -> Vec<f64> {
        (0..POINTS)
            .map(|n| middle + amplitude * (2.0 * PI * bin * n as f64 / POINTS as f64).sin())
            .collect()
    }

    /// Bins within `floor` hundredths of a dB of the peak are within
    /// `within` of the DFT.
    fn like_reference(x: &[f64], floor: f64, within: f64) {
        let got = run(x);
        let want = reference(&x.iter().map(|v| v.round()).collect::<Vec<_>>());
        let peak = want.iter().cloned().fold(f64::MIN, f64::max);
        for k in 1..BINS {
            if want[k] > peak - floor {
                let d = f64::from(got[k]) - want[k];
                assert!(d.abs() <= within, "bin {k}: {} for {:.1}", got[k], want[k]);
            }
        }
    }

    #[test]
    fn sine_on_a_bin() {
        // 100 counts: 40 dB, and the bins either side 6.02 dB less.
        let got = run(&sine(100.0, 100.0, 128.0));
        assert!((i32::from(got[100]) - 4000).abs() <= 3, "{}", got[100]);
        for k in [99, 101] {
            assert!(
                (i32::from(got[k]) - (4000 - 602)).abs() <= 5,
                "{k}: {}",
                got[k]
            );
        }
        let others = got
            .iter()
            .enumerate()
            .filter(|&(k, _)| !(99..=101).contains(&k));
        for (k, &v) in others {
            assert!(v < 4000 - 4500, "bin {k}: {v}");
        }
    }

    #[test]
    fn full_scale_sine() {
        // From 0 to 255: no overflow, 42.1 dB.
        let got = run(&sine(37.0, 127.5, 127.5));
        let want = 2000.0 * 127.5f64.log10();
        assert!((f64::from(got[37]) - want).abs() <= 5.0, "{}", got[37]);
    }

    #[test]
    fn small_sine() {
        like_reference(&sine(201.3, 3.0, 100.0), 6000.0, 15.0);
    }

    #[test]
    fn large_sine_between_bins() {
        // The floor of the FFT's own rounding: within 0.3 dB down to
        // 70 dB below a full-scale sine.
        like_reference(&sine(37.3, 127.0, 128.0), 7000.0, 30.0);
    }

    #[test]
    fn square_wave() {
        // The test signal: 0 to 2 V, 80 counts, ten periods and a bit.
        let x: Vec<f64> = (0..POINTS)
            .map(|n| {
                if (n * 1013 / 1000 / 50) % 2 == 0 {
                    160.0
                } else {
                    80.0
                }
            })
            .collect();
        like_reference(&x, 7000.0, 5.0);
    }

    #[test]
    fn full_scale_square_wave() {
        let x: Vec<f64> = (0..POINTS)
            .map(|n| if n % 64 < 32 { 255.0 } else { 0.0 })
            .collect();
        like_reference(&x, 7000.0, 5.0);
    }

    #[test]
    fn noise() {
        // An LCG: no structure, the floor of the samples' own rounding.
        let mut s = 12345u32;
        let x: Vec<f64> = (0..POINTS)
            .map(|_| {
                s = s.wrapping_mul(1664525).wrapping_add(1013904223);
                f64::from(s >> 24)
            })
            .collect();
        like_reference(&x, 3000.0, 5.0);
    }

    #[test]
    fn scales() {
        assert_eq!(amplitude_db(1), 0);
        assert_eq!(amplitude_db(10), 2000);
        assert_eq!(amplitude_db(100), 4000);
        // 1 V/div: a sine of 100 counts is 4 V, 2.83 V RMS, 9.03 dBV.
        assert_eq!(4000 + dbv_offset(1000), 903);
        assert_eq!(top_dbv(1000), 1000);
        // 10 mV/div: 40 mV, -30.97 dBV.
        assert_eq!(top_dbv(10), -3000);
        // 2 V/div: 15.05 dBV.
        assert_eq!(top_dbv(2000), 2000);
        // 102.4 kS/s at 1 ms/div: at most 4.27 kHz.
        assert_eq!(division_mhz(102_400_000), 2_000_000);
        // 250 MS/s: at most 10.4 MHz.
        assert_eq!(division_mhz(250_000_000_000), 10_000_000_000);
        assert_eq!(division_mhz(240_000_000_000), 10_000_000_000);
        assert_eq!(division_mhz(239_999_999_999), 5_000_000_000);
        assert_eq!(division_mhz(0), 1);
    }

    #[test]
    fn axis() {
        // 100 kS/s: 2 kHz/div, 80 Hz a column, 97.66 Hz a bin.
        let axis = Axis::new(100_000_000, false);
        assert_eq!(axis.division_mhz(), 2_000_000);
        assert_eq!(axis.mhz(25), 2_000_000);
        assert_eq!(axis.column(1_000_000), Some(12));
        assert_eq!(axis.column(1_039_999), Some(12));
        assert_eq!(axis.column(1_040_000), Some(13));
        assert_eq!(axis.column(24_000_000), None);
        assert_eq!(axis.column(u64::MAX), None);
        // 80 / 97.66 of a bin.
        assert_eq!(axis.place(1), (80 * 1024 * 65536u64 / 100_000) as u32);
        assert_eq!(axis.bin_mhz(10_240), 1_000_000);
        // 250 MS/s: 10 MHz/div, and 120 MHz at the right edge.
        let axis = Axis::new(250_000_000_000, false);
        assert_eq!(axis.mhz(COLUMNS), 120_000_000_000);
        assert!(axis.place(COLUMNS) >> 16 <= BINS as u32);
    }

    #[test]
    fn log_axis() {
        assert_eq!(EXP2[0], 65536);
        for (k, &v) in EXP2.iter().enumerate() {
            let exact = 65536.0 * 2f64.powf(k as f64 / 100.0);
            assert!((f64::from(v) - exact).abs() <= 1.0, "{k}");
        }
        // 100 kS/s: from bin 1, 97.66 Hz, to 50 kHz, 2^(3/100) a column.
        let axis = Axis::new(100_000_000, true);
        assert_eq!(axis.place(0), 1 << 16);
        assert_eq!(axis.place(100), 8 << 16);
        assert_eq!(axis.place(COLUMNS), 512 << 16);
        assert_eq!(axis.mhz(0), 97_656);
        assert_eq!(axis.mhz(100), 781_250);
        assert_eq!(axis.mhz(COLUMNS), 50_000_000);
        for column in 0..COLUMNS {
            let exact = 97_656.25 * 2f64.powf(3.0 * f64::from(column) / 100.0);
            let mhz = axis.mhz(column) as f64;
            assert!((mhz - exact).abs() <= exact * 2e-5, "{column}");
            assert_eq!(axis.column(axis.mhz(column)), Some(column));
            assert_eq!(axis.column(axis.mhz(column + 1) - 1), Some(column));
        }
        assert_eq!(axis.column(97_000), None);
        assert_eq!(axis.column(50_000_000), None);
        // The decades: 100 Hz, 1 kHz and 10 kHz, 100/3 log2(f / bin 1).
        let grid = axis.grid().unwrap();
        assert_eq!(grid.first, 100_000);
        assert_eq!(grid.decades, [1, 112, 223, u16::MAX]);
        // 200 Hz, 500 Hz, 2 kHz, 50 kHz no: past the last column.
        for column in [34, 79, 145] {
            assert!(grid.mark(column), "{column}");
        }
        assert!(!grid.mark(80) && !grid.mark(299));
        assert!(Axis::new(100_000_000, false).grid().is_none());
        // 200 MS/s: from 195 kHz to 100 MHz.
        let axis = Axis::new(200_000_000_000, true);
        let grid = axis.grid().unwrap();
        assert_eq!(grid.first, 1_000_000_000);
        assert_eq!(grid.decades[..2], [79, 189]);
    }

    #[test]
    fn peak_between_bins() {
        for bin in [100.0, 100.25, 100.5, 57.8] {
            let mut buf = [0u8; BYTES];
            let x = sine(bin, 100.0, 128.0);
            spectrum(&mut buf, |n| x[n].round() as i32);
            let (at, top) = peak(&buf, BINS).unwrap();
            assert!((f64::from(at) - bin * 1000.0).abs() < 30.0, "{bin}: {at}");
            // Within 0.35 dB of the 40 dB of the sine: half way between
            // two bins the parabola is 0.32 dB high.
            assert!((top - 4000).abs() <= 35, "{bin}: {top}");
        }
    }

    #[test]
    fn flat() {
        let got = run(&[77.0; POINTS]);
        assert!(got.iter().all(|&v| v == SILENT));
        let mut buf = [0u8; BYTES];
        spectrum(&mut buf, |_| 77);
        assert_eq!(peak(&buf, BINS), None);
    }
}
