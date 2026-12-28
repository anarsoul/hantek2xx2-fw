//! The form of what `storage` saves, without the flash and without the
//! firmware's own types: how the records are in a page, and which bytes
//! of the settings are which. See "This firmware" in `docs/storage.md`.
//!
//! Its tests run on the computer: `rustc --edition 2024 --test
//! src/record.rs -o /tmp/record && /tmp/record`.

pub const PAGE: usize = 0x800;
/// The first word of a page that is in use, then a word that counts the
/// pages of its pair as they are taken into use.
pub const SIGNATURE: u16 = 0x4853;
pub const HEADER: usize = 4;
/// The high byte of the first word of a record; the low one is the
/// version of what it holds. Then its length in bytes, the bytes, filled
/// up to a word, and the CRC of all that.
const RECORD: u16 = 0xa500;
/// The longest contents that are taken for a record. More than any build
/// writes: one that cannot read the longer record of a later build would
/// lose the settings when it is put back.
pub const LONGEST: usize = 256;

/// CRC-16 as of CCITT, a word at a time, low byte first.
fn crc(crc: u16, word: u16) -> u16 {
    word.to_le_bytes().iter().fold(crc, |crc, &byte| {
        (0..8).fold(crc ^ u16::from(byte) << 8, |crc, _| {
            if crc & 0x8000 != 0 {
                crc << 1 ^ 0x1021
            } else {
                crc << 1
            }
        })
    })
}

/// A record in a page: where its bytes are, how many, and its version.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Found {
    pub offset: usize,
    pub len: usize,
    pub version: u8,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Page {
    Blank,
    /// One of this firmware: its count, where the next record goes
    /// (`PAGE` if there is no more room, or something is wrong after the
    /// records), and the last good record.
    Ours {
        count: u16,
        free: usize,
        last: Option<Found>,
    },
    /// One of this firmware that a save cut short left without its
    /// signature: while it was erased, or while its signature was written.
    /// It is erased when a record goes there. See `pages`.
    Damaged,
    /// Something this firmware did not write: its pair is left alone.
    Foreign,
}

/// What is in a page, of which `read` gives the word at an even offset
/// below `PAGE`. A page of which only the first word is written, and is
/// not the signature, is `Damaged`: the first save to a pair that was cut
/// short while the signature was written leaves it so. Whether another
/// page without the signature is `Damaged` depends on the other page of
/// its pair: `pages`.
pub fn look(read: impl Fn(usize) -> u16) -> Page {
    let blank = |from: usize| (from..PAGE).step_by(2).all(|o| read(o) == 0xffff);
    if blank(0) {
        return Page::Blank;
    }
    if read(0) != SIGNATURE {
        return if blank(2) {
            Page::Damaged
        } else {
            Page::Foreign
        };
    }
    let count = read(2);
    let mut last = None;
    let mut offset = HEADER;
    let free = loop {
        if offset + 6 > PAGE {
            break PAGE;
        }
        let head = read(offset);
        if head == 0xffff {
            // What a write that was cut short left is not written over.
            break if blank(offset) { offset } else { PAGE };
        }
        let len = usize::from(read(offset + 2));
        let end = offset + 4 + len.next_multiple_of(2);
        if head & 0xff00 != RECORD || len > LONGEST || end + 2 > PAGE {
            break PAGE;
        }
        let sum = (offset..end)
            .step_by(2)
            .fold(0xffff, |sum, o| crc(sum, read(o)));
        if sum == read(end) {
            last = Some(Found {
                offset: offset + 4,
                len,
                version: head as u8,
            });
        }
        offset = end + 2;
    };
    Page::Ours { count, free, last }
}

/// The bytes a record of `len` bytes takes in a page.
pub const fn size(len: usize) -> usize {
    4 + len.next_multiple_of(2) + 2
}

/// The words of a record, in the order they are written.
pub fn words(version: u8, bytes: &[u8]) -> impl Iterator<Item = u16> {
    let contents = move || {
        [RECORD | u16::from(version), bytes.len() as u16]
            .into_iter()
            .chain(
                bytes
                    .chunks(2)
                    .map(|pair| u16::from_le_bytes([pair[0], pair.get(1).copied().unwrap_or(0)])),
            )
    };
    contents().chain(core::iter::once_with(move || contents().fold(0xffff, crc)))
}

/// The first word of a page that holds the table of an arbitrary wave,
/// one table to a page: then the number of its codes, the codes packed
/// to 12 bits, two in three bytes, the first in the low 12 bits, filled
/// up to a word with 0, and the CRC of all the words before it.
pub const TABLE_SIGNATURE: u16 = 0x5441;
/// The most codes a table has: `awg::POINTS`.
pub const TABLE_MOST: usize = 1024;
/// The least.
pub const TABLE_LEAST: usize = 2;
/// The greatest code, 12 bits.
const TABLE_CODE: u16 = 0xfff;

/// The words of the packed codes of a table of `points`.
const fn table_packed(points: usize) -> usize {
    (3 * points.div_ceil(2)).div_ceil(2)
}

// The longest table, its header and its CRC fit into a page.
const _: () = assert!(2 * (2 + table_packed(TABLE_MOST) + 1) <= PAGE);

/// The byte `k` of the codes packed, of `points` that `code` gives.
fn table_byte(code: &impl Fn(usize) -> u16, points: usize, k: usize) -> u8 {
    let pair = k / 3;
    let at = |n: usize| if n < points { code(n) & TABLE_CODE } else { 0 };
    let (a, b) = (at(2 * pair), at(2 * pair + 1));
    (match k % 3 {
        0 => a,
        1 => a >> 8 | (b & 0xf) << 4,
        _ => b >> 4,
    }) as u8
}

/// The words of a table of `points` codes, which `code` gives, in the
/// order they are written to its page from offset 0.
pub fn table_words(code: impl Fn(usize) -> u16 + Copy, points: usize) -> impl Iterator<Item = u16> {
    assert!((TABLE_LEAST..=TABLE_MOST).contains(&points));
    let contents = move || {
        [TABLE_SIGNATURE, points as u16]
            .into_iter()
            .chain((0..table_packed(points)).map(move |w| {
                u16::from_le_bytes([
                    table_byte(&code, points, 2 * w),
                    table_byte(&code, points, 2 * w + 1),
                ])
            }))
    };
    let sum = contents().fold(0xffff, crc);
    contents().chain(core::iter::once(sum))
}

/// The number of codes of the table in a page, of which `read` gives the
/// word at an even offset below `PAGE`; `None` if it holds none, or one
/// with a wrong CRC.
pub fn table_points(read: impl Fn(usize) -> u16) -> Option<usize> {
    if read(0) != TABLE_SIGNATURE {
        return None;
    }
    let points = usize::from(read(2));
    if !(TABLE_LEAST..=TABLE_MOST).contains(&points) {
        return None;
    }
    let end = 2 * (2 + table_packed(points));
    let sum = (0..end).step_by(2).fold(0xffff, |sum, o| crc(sum, read(o)));
    (sum == read(end)).then_some(points)
}

/// The code `n` of the table in a page that `table_points` found good.
pub fn table_code(read: impl Fn(usize) -> u16, n: usize) -> u16 {
    let byte = |k: usize| u16::from((read(4 + k / 2 * 2) >> (8 * (k % 2))) as u8);
    let at = 3 * (n / 2);
    if n.is_multiple_of(2) {
        byte(at) | (byte(at + 1) & 0xf) << 8
    } else {
        byte(at + 1) >> 4 | byte(at + 2) << 4
    }
}

/// The two pages of a pair, 0 and 1: in the flash for `storage`, in RAM
/// for the tests. `erase` and `program` say whether the flash took it.
pub trait Pair {
    fn read(&self, page: usize, offset: usize) -> u16;
    fn erase(&mut self, page: usize) -> bool;
    fn program(&mut self, page: usize, offset: usize, word: u16) -> bool;
}

/// The two pages of a pair, 0 and 1. A page without the signature
/// whose other page is one of this firmware is `Damaged`: a page is only
/// erased, or given its signature at the change of page, when the other
/// one is in use, and the stock firmware leaves these pages blank.
pub fn pages(pair: &impl Pair) -> [Page; 2] {
    let pages = [0, 1].map(|page| look(|offset| pair.read(page, offset)));
    let ours = |page: Page| matches!(page, Page::Ours { .. });
    [0, 1].map(|page| match pages[page] {
        Page::Foreign if ours(pages[1 - page]) => Page::Damaged,
        state => state,
    })
}

/// The two pages of a pair, the one taken into use last first.
pub fn order(pair: &impl Pair) -> [(usize, Page); 2] {
    let [first, second] = pages(pair);
    let pages = [(0, first), (1, second)];
    match (pages[0].1, pages[1].1) {
        (Page::Ours { count: a, .. }, Page::Ours { count: b, .. })
            if (b.wrapping_sub(a) as i16) > 0 =>
        {
            [pages[1], pages[0]]
        }
        (Page::Ours { .. }, _) => pages,
        (_, Page::Ours { .. }) => [pages[1], pages[0]],
        _ => pages,
    }
}

/// The last record that was saved in a pair, and its page: that of the
/// newer page, or of the older one if the newer has none that is good.
pub fn newest(pages: &[(usize, Page); 2]) -> Option<(usize, Found)> {
    pages.iter().find_map(|&(page, state)| match state {
        Page::Ours { last, .. } => last.map(|found| (page, found)),
        _ => None,
    })
}

/// Where the next record of a pair goes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Place {
    /// After the records of a page.
    After { page: usize, offset: usize },
    /// At the start of a page, which is erased first unless it is blank,
    /// and gets its signature and its count.
    Start {
        page: usize,
        erase: bool,
        count: u16,
    },
}

/// Where a record of `size` bytes goes, of `pages` as `order` gives
/// them: after the records of the newer page if there is room, or else
/// at the start of a page that is erased. That is never the page of the
/// record `newest` gives, which is the last one good until the new one
/// is written whole. The newer page itself is erased when it has no
/// good record and the older one has: a save cut short there leaves it
/// so, and its count is written, which makes it the newer.
pub fn place(pages: [(usize, Page); 2], size: usize) -> Place {
    let start = |page: usize, count: u16| {
        let state = if page == pages[0].0 {
            pages[0].1
        } else {
            pages[1].1
        };
        Place::Start {
            page,
            erase: state != Page::Blank,
            count,
        }
    };
    match pages[0].1 {
        Page::Ours { free, .. } if free + size <= PAGE => Place::After {
            page: pages[0].0,
            offset: free,
        },
        Page::Ours { count, .. } => {
            let keep = newest(&pages).map_or(pages[0].0, |(page, _)| page);
            start(1 - keep, count.wrapping_add(1))
        }
        // Neither is in use: a blank page if there is one, so that a
        // damaged one is not erased for nothing.
        _ if pages[0].1 != Page::Blank && pages[1].1 == Page::Blank => start(pages[1].0, 0),
        _ => start(pages[0].0, 0),
    }
}

/// Adds a record to a pair of which neither page is `Page::Foreign`; a
/// `Page::Damaged` one is erased when the record goes there.
/// False if the flash did not take a word, or a page did not get blank.
pub fn add(pair: &mut impl Pair, version: u8, bytes: &[u8]) -> bool {
    let (page, offset) = match place(order(pair), size(bytes.len())) {
        Place::After { page, offset } => (page, offset),
        Place::Start { page, erase, count } => {
            if erase && !pair.erase(page) {
                return false;
            }
            if !pair.program(page, 0, SIGNATURE) || !pair.program(page, 2, count) {
                return false;
            }
            (page, HEADER)
        }
    };
    words(version, bytes)
        .enumerate()
        .all(|(i, word)| pair.program(page, offset + 2 * i, word))
}

/// Something with a fixed number of bytes in a record.
pub trait Field: Sized {
    const LEN: usize;
    /// `to` has `LEN` bytes.
    fn put(&self, to: &mut [u8]);
    /// `from` has `LEN` bytes.
    fn get(from: &[u8]) -> Self;
}

macro_rules! numbers {
    ($($number:ty),*) => {$(
        impl Field for $number {
            const LEN: usize = size_of::<$number>();
            fn put(&self, to: &mut [u8]) {
                to.copy_from_slice(&self.to_le_bytes());
            }
            fn get(from: &[u8]) -> Self {
                let mut bytes = [0; size_of::<$number>()];
                bytes.copy_from_slice(from);
                Self::from_le_bytes(bytes)
            }
        }
    )*};
}
numbers!(u8, i8, u16, i16, u32);

impl<T: Field, const N: usize> Field for [T; N] {
    const LEN: usize = N * T::LEN;
    fn put(&self, to: &mut [u8]) {
        for (value, to) in self.iter().zip(to.chunks_mut(T::LEN)) {
            value.put(to);
        }
    }
    fn get(from: &[u8]) -> Self {
        core::array::from_fn(|i| T::get(&from[i * T::LEN..][..T::LEN]))
    }
}

/// A struct whose fields are in a record one after the other, as they
/// are listed, without gaps.
macro_rules! layout {
    ($(#[$about:meta])* $name:ident { $($(#[$note:meta])* $field:ident: $kind:ty,)* }) => {
        $(#[$about])*
        #[derive(Clone, Copy, PartialEq, Eq, Debug)]
        pub struct $name {
            $($(#[$note])* pub $field: $kind,)*
        }

        impl Field for $name {
            const LEN: usize = 0 $(+ <$kind>::LEN)*;
            fn put(&self, to: &mut [u8]) {
                let mut rest = to;
                $(
                    let (bytes, after) = rest.split_at_mut(<$kind>::LEN);
                    self.$field.put(bytes);
                    rest = after;
                )*
                let _ = rest;
            }
            fn get(from: &[u8]) -> Self {
                let mut rest = from;
                $(
                    let (bytes, after) = rest.split_at(<$kind>::LEN);
                    let $field = <$kind>::get(bytes);
                    rest = after;
                )*
                let _ = rest;
                Self { $($field),* }
            }
        }

        impl $name {
            #[allow(dead_code)]
            pub fn bytes(&self) -> [u8; Self::LEN] {
                let mut bytes = [0; Self::LEN];
                self.put(&mut bytes);
                bytes
            }

            /// The fields that are in `from` whole, and those of
            /// `others` for the rest. What `from` has after the last
            /// field is ignored.
            #[allow(dead_code)]
            pub fn read(from: &[u8], others: &Self) -> Self {
                let mut rest = Some(from);
                $(
                    let $field = match rest.and_then(|r| r.split_at_checked(<$kind>::LEN)) {
                        Some((bytes, after)) => {
                            rest = Some(after);
                            <$kind>::get(bytes)
                        }
                        None => {
                            rest = None;
                            others.$field
                        }
                    };
                )*
                let _ = rest;
                Self { $($field),* }
            }
        }
    };
}

layout! {
    /// What is saved of a channel. It is in the middle of `Settings`:
    /// nothing can be added here, see there.
    Input {
        on: u8,
        /// 0 DC, 1 AC, 2 GND.
        coupling: u8,
        scale: u8,
        position: i8,
        probe: u8,
        limit: u8,
    }
}

layout! {
    /// The record of the settings, as it is in the flash. Every build
    /// has to read the record of every other one, older or newer, so:
    ///
    /// - A field is added at the end of this list, and nowhere else.
    /// - No field is removed, moved, given another size or another
    ///   meaning. One that is not used any more stays, as reserved
    ///   bytes; one whose meaning would change stays too, not read, and
    ///   a new one at the end takes its place.
    /// - A new field is not a new `storage::SETTINGS_VERSION`. That is
    ///   for a break of these rules, which should not happen.
    /// - A record that is shorter than this, of an older build, gives
    ///   the fields that it has; the others get their defaults
    ///   (`Saved::START` in `storage`). Of a longer one, of a newer
    ///   build, the fields that are known here are read.
    /// - A field may get a new value, as another function of the
    ///   multimeter. A build that does not know it takes the default of
    ///   that field, and so it does with any value that cannot be set.
    /// - What is written is always all of it.
    Settings {
        channels: [Input; 2],
        timebase: u8,
        /// 0 Y-T, 1 roll, 2 X-Y, 3 the spectrum.
        mode: u8,
        source: u8,
        /// 0 rising, 1 falling, 2 either.
        slope: u8,
        /// 0 auto, 1 normal.
        sweep: u8,
        level: i8,
        position: i16,
        /// 1 to 10.
        backlight: u8,
        sound: u8,
        measure: u8,
        channel: u8,
        persistence: u8,
        meter: u8,
        function: u8,
        rate_limit: u8,
        cursor_mode: u8,
        cursor_x: [i16; 2],
        cursor_y: [i8; 2],
        awg: u8,
        output: u8,
        wave: u8,
        frequency: u32,
        amplitude: u16,
        offset: i16,
        duty: u8,
        symmetry: u8,
        trapezoid: [u8; 3],
        /// The frequency scale of the spectrum: 0 linear, 1
        /// logarithmic.
        frequency_scale: u8,
        /// The window of the spectrum: 0 rectangular, 1 Hann, 2 flat
        /// top.
        fft_window: u8,
        /// How many spectra are averaged: 1 (none), 4, 16 or 64; 0 is max
        /// hold.
        fft_average: u8,
        /// 1 when one channel alone is sampled by both halves of the ADC
        /// in turn below 1 us/div, 0 when by one half.
        interleave: u8,
        /// The level of the top of the grid of the spectrum, in
        /// hundredths of a dBV.
        fft_reference: i16,
        /// dB/div of the spectrum: 10, 5 or 2.
        fft_scale: u8,
        /// 1 when the open gateware is loaded at start, 0 when Hantek's
        /// design stays.
        gateware: u8,
        /// Which of `ui::BACKLIGHT_TIMES`, 0 for off.
        backlight_timer: u8,
        /// Which of `ui::POWER_OFF_TIMES`, 0 for off.
        auto_off: u8,
    }
}

/// How long the record of version 8 was when the rules above were made:
/// it never gets shorter.
const _: () = assert!(Settings::LEN >= 51 && Settings::LEN <= LONGEST);

/// The V/div there are, and the sample rates with the interleaved
/// sampling: 250, 200, 142.9 and 76.9 MS/s, as `fpga::RateLimit` counts
/// them.
pub const SCALES: usize = 10;
pub const RATES: usize = 4;

/// In place of a difference of the interleaved sampling that was not
/// measured.
pub const NOT_MEASURED: i16 = i16::MIN;
/// In place of a span or a GND level that was not measured.
pub const NOT_MEASURED_8: i8 = i8::MIN;

layout! {
    /// What the zero calibration found of the two halves of the ADC, of
    /// a channel at one sample rate, in tenths of a count: what brings
    /// their samples to the middle.
    Halves {
        /// What is added to the samples at the odd addresses less what
        /// is added to the ones at the even addresses. It is nearly the
        /// same at every V/div.
        difference: i16,
        /// The mean of the two, by V/div.
        mean: [i8; SCALES],
    }
}

impl Halves {
    /// What is added to the even and to the odd samples at a V/div, in
    /// tenths of a count.
    pub fn pair(&self, scale: usize) -> [i16; 2] {
        let even = i16::from(self.mean[scale]) - self.difference / 2;
        [even, even + self.difference]
    }

    /// The same in whole counts: the difference of the two first, which
    /// is the teeth on the trace, then the pair with it whose mean is the
    /// nearest, which is where 0 V is.
    pub fn counts(&self, scale: usize) -> [i32; 2] {
        let nearest = |tenths: i32, unit: i32| (tenths + unit / 2).div_euclid(unit);
        let difference = nearest(i32::from(self.difference), 10);
        let even = nearest(2 * i32::from(self.mean[scale]) - 10 * difference, 20);
        [even, even + difference]
    }
}

/// The clocks of the FPGA that are faster than the 10 MHz at which the
/// zero calibration finds the middle: `c8 07` 3, 4, 6 and 12, 125, 100,
/// 71.4 and 38.5 MHz, those of `fpga::RateLimit::ALL` in its order.
pub const CLOCKS: usize = 4;

layout! {
    /// What the zero calibration found of a channel at one of the fast
    /// clocks of the FPGA, without the interleaved sampling: what is
    /// added there to the offset DAC value of the middle, in steps of the
    /// offset DAC and in tenths of a count, which is another number of
    /// steps at every V/div. See "At the fast clocks" in
    /// `docs/calibration.md`.
    Shift {
        /// `NOT_MEASURED_8` if it was not measured.
        steps: i8,
        tenths: i8,
    }
}

impl Shift {
    pub const NOT_MEASURED: Self = Self {
        steps: NOT_MEASURED_8,
        tenths: 0,
    };

    pub fn measured(&self) -> bool {
        self.steps != NOT_MEASURED_8
    }

    /// What is added to the offset DAC value of the middle at a V/div
    /// whose span, the steps of 100 counts, is `span`.
    pub fn at(&self, span: i32) -> i32 {
        i32::from(self.steps) + nearest(i64::from(self.tenths) * i64::from(span), 1000) as i32
    }

    /// The shift that brings the means of a channel at a fast clock to
    /// the middle, by least squares over the V/div: `points` are the mean
    /// at a V/div, in tenths of a count from the middle, where it is at
    /// 10 MHz, and the span there. A mean moves by 1000 / span tenths for
    /// a step and by one for a tenth. `None` with fewer than two spans,
    /// or if the shift is out of what is saved.
    pub fn fit(points: impl Iterator<Item = (i32, i32)>) -> Option<Self> {
        // The tenths of a count of a step, times 1024.
        let (mut n, mut su, mut suu, mut sm, mut sum) = (0i64, 0i64, 0i64, 0i64, 0i64);
        for (mean, span) in points.filter(|&(_, span)| span > 0) {
            let (m, u) = (i64::from(mean), 1000 * 1024 / i64::from(span));
            n += 1;
            su += u;
            suu += u * u;
            sm += m;
            sum += u * m;
        }
        let spread = n * suu - su * su;
        if n < 2 || spread <= 0 {
            return None;
        }
        // The mean is -steps * u / 1024 - tenths.
        let slope = 1024 * (n * sum - su * sm);
        let steps = -nearest(slope, spread);
        let tenths = -nearest(1024 * sm * spread - slope * su, 1024 * n * spread);
        match (i8::try_from(steps), i8::try_from(tenths)) {
            (Ok(steps), Ok(tenths)) if steps != NOT_MEASURED_8 => Some(Self { steps, tenths }),
            _ => None,
        }
    }
}

/// `a / b` to the nearest whole number, for a positive `b`.
fn nearest(a: i64, b: i64) -> i64 {
    (2 * a + a.signum() * b) / (2 * b)
}

/// The sample rates with the interleaved sampling whose halves are
/// saved: 200, 142.9 and 76.9 MS/s, the last three of `RATES`. The first,
/// 250 MS/s, is not measured and gets what the second has.
pub const SAVED_RATES: usize = RATES - 1;

layout! {
    /// The record of the zero calibration, version 4: all that this
    /// firmware needs of the offsets of the inputs, measured by itself,
    /// without the self-calibration of the stock firmware. The rules
    /// are those of `Settings`. Versions 1 and 2 held what was added to
    /// the offset DAC values of that self-calibration, version 3 the same
    /// as this in another order and without `gnd_clock`; none is read.
    Zero {
        /// The offset DAC value that puts 0 V at the middle, by channel
        /// mode, channel and V/div. 0 if it was not measured.
        middle: [[[u16; SCALES]; 2]; 2],
        /// What that value changes by when the trace goes four divisions
        /// up, as a part of the nominal one of `fpga` (`OFFSET_SPAN`):
        /// the nominal times (256 + this) / 256. `NOT_MEASURED_8` if it
        /// was not measured.
        span: [[[i8; SCALES]; 2]; 2],
        /// Where the samples are with coupling GND, in counts from the
        /// middle, by channel mode and channel: with a channel on alone
        /// they are higher, 1.5 counts for CH1, 0.4 for CH2 on a 2C72.
        /// `NOT_MEASURED_8` if it was not measured.
        gnd: [[i8; 2]; 2],
        /// By channel and sample rate of `SAVED_RATES`. The difference is
        /// `NOT_MEASURED` if it was not measured.
        halves: [[Halves; SAVED_RATES]; 2],
        /// The supply that `middle` is for: `POWER_BATTERY` or
        /// `POWER_EXTERNAL`; another value is not known.
        power: u8,
        /// By channel, what the offset DAC value of the middle changes by
        /// on external power, from that on the battery, at every V/div.
        /// `NOT_MEASURED_8` if it was not measured.
        shift: [i8; 2],
        /// By channel mode, channel and fast clock.
        clock: [[[Shift; CLOCKS]; 2]; 2],
        /// What the samples with coupling GND are higher at a fast clock
        /// than at 10 MHz, in tenths of a count, by channel mode, channel
        /// and fast clock. `NOT_MEASURED_8` if it was not measured.
        gnd_clock: [[[i8; CLOCKS]; 2]; 2],
        /// What the samples with coupling GND of a channel alone are
        /// higher with the interleaved sampling, as the FPGA gives them,
        /// than without it at the same clock (`gnd_clock`), in tenths of
        /// a count, by channel and sample rate of `SAVED_RATES`: 3 to 3.5
        /// counts on a 2C72, where at the middle the mean of the halves is
        /// the same as without. 250 MS/s gets that of 200 MS/s.
        /// `NOT_MEASURED_8` if it was not measured.
        gnd_interleave: [[i8; SAVED_RATES]; 2],
    }
}

/// Values of `Zero::power`.
pub const POWER_BATTERY: u8 = 0;
pub const POWER_EXTERNAL: u8 = 1;
pub const POWER_UNKNOWN: u8 = 0xff;

const _: () = assert!(Zero::LEN == 253 && Zero::LEN <= LONGEST);

#[cfg(test)]
mod tests {
    use super::*;

    /// A table written to a page in RAM and read back: every length,
    /// odd and even, and the greatest code.
    #[test]
    fn tables() {
        for points in [2, 3, 4, 5, 511, 512, 1023, 1024] {
            let code = |n: usize| ((n * 2654435761) % 4096) as u16;
            let mut page = [0xffffu16; PAGE / 2];
            for (w, word) in table_words(code, points).enumerate() {
                page[w] = word;
            }
            let read = |o: usize| page[o / 2];
            assert_eq!(table_points(read), Some(points), "{points}");
            for n in 0..points {
                assert_eq!(table_code(read, n), code(n), "{points}, {n}");
            }
            // A changed bit is found.
            page[3] ^= 0x100;
            assert_eq!(table_points(|o: usize| page[o / 2]), None);
        }
        let mut page = [0xffffu16; PAGE / 2];
        for (w, word) in table_words(|_| 4095, TABLE_MOST).enumerate() {
            page[w] = word;
        }
        assert_eq!(table_code(|o| page[o / 2], 1023), 4095);
        // 1024 codes take 1536 bytes, and the header and the CRC 6 more.
        assert_eq!(table_words(|_| 0, TABLE_MOST).count(), 771);
        // Blank, and a page of the settings.
        assert_eq!(table_points(|_| 0xffff), None);
        assert_eq!(table_points(|o| if o == 0 { SIGNATURE } else { 0 }), None);
        // A number of codes that cannot be.
        assert_eq!(
            table_points(|o| [TABLE_SIGNATURE, 1025][(o / 2).min(1)]),
            None
        );
    }

    const INPUT: Input = Input {
        on: 1,
        coupling: 2,
        scale: 3,
        position: -4,
        probe: 5,
        limit: 6,
    };
    const SOME: Settings = Settings {
        channels: [INPUT, Input { on: 7, ..INPUT }],
        timebase: 8,
        mode: 9,
        source: 10,
        slope: 11,
        sweep: 12,
        level: -13,
        position: -1400,
        backlight: 15,
        sound: 16,
        measure: 17,
        channel: 18,
        persistence: 19,
        meter: 20,
        function: 21,
        rate_limit: 22,
        cursor_mode: 23,
        cursor_x: [-2400, 2500],
        cursor_y: [-26, 27],
        awg: 28,
        output: 29,
        wave: 30,
        frequency: 0x0102_0304,
        amplitude: 0x0506,
        offset: -3000,
        duty: 31,
        symmetry: 32,
        trapezoid: [33, 34, 35],
        frequency_scale: 36,
        fft_window: 37,
        fft_average: 38,
        interleave: 39,
        fft_reference: -4000,
        fft_scale: 41,
        gateware: 42,
        backlight_timer: 43,
        auto_off: 44,
    };
    /// No field as in `SOME`.
    const OTHERS: Settings = Settings {
        channels: [Input {
            on: 100,
            coupling: 100,
            scale: 100,
            position: 100,
            probe: 100,
            limit: 100,
        }; 2],
        timebase: 100,
        mode: 100,
        source: 100,
        slope: 100,
        sweep: 100,
        level: 100,
        position: 100,
        backlight: 100,
        sound: 100,
        measure: 100,
        channel: 100,
        persistence: 100,
        meter: 100,
        function: 100,
        rate_limit: 100,
        cursor_mode: 100,
        cursor_x: [100; 2],
        cursor_y: [100; 2],
        awg: 100,
        output: 100,
        wave: 100,
        frequency: 100,
        amplitude: 100,
        offset: 100,
        duty: 100,
        symmetry: 100,
        trapezoid: [100; 3],
        frequency_scale: 100,
        fft_window: 100,
        fft_average: 100,
        interleave: 100,
        fft_reference: 100,
        fft_scale: 100,
        gateware: 100,
        backlight_timer: 100,
        auto_off: 100,
    };

    /// A page in RAM that is written as the flash is.
    struct Flash {
        words: Vec<u16>,
        at: usize,
    }

    impl Flash {
        fn new() -> Self {
            let mut words = vec![0xffff; PAGE / 2];
            words[0] = SIGNATURE;
            words[1] = 7;
            Self { words, at: HEADER }
        }

        fn add(&mut self, version: u8, bytes: &[u8]) {
            let start = self.at;
            for word in words(version, bytes) {
                self.words[self.at / 2] = word;
                self.at += 2;
            }
            assert_eq!(self.at - start, size(bytes.len()));
        }

        fn look(&self) -> Page {
            look(|offset| self.words[offset / 2])
        }

        fn last(&self) -> Option<(u8, Vec<u8>)> {
            let Page::Ours { last, .. } = self.look() else {
                panic!("not ours");
            };
            last.map(|found| {
                let bytes = self.words[found.offset / 2..]
                    .iter()
                    .flat_map(|word| word.to_le_bytes())
                    .take(found.len)
                    .collect();
                (found.version, bytes)
            })
        }

        fn free(&self) -> usize {
            match self.look() {
                Page::Ours { free, .. } => free,
                _ => panic!("not ours"),
            }
        }
    }

    /// The bytes as the firmware of before this file wrote them.
    #[test]
    fn version_8_is_the_same() {
        assert_eq!(
            SOME.bytes()[..51],
            [
                1, 2, 3, 252, 5, 6, 7, 2, 3, 252, 5, 6, // the channels
                8, 9, 10, 11, 12, 243, 0x88, 0xfa, 15, 16, 17, 18, 19, 20, 21, 22, //
                23, 0xa0, 0xf6, 0xc4, 0x09, 230, 27, // the cursors
                28, 29, 30, 4, 3, 2, 1, 6, 5, 0x48, 0xf4, 31, 32, 33, 34, 35,
            ]
        );
    }

    #[test]
    fn round_trip() {
        let mut flash = Flash::new();
        flash.add(8, &OTHERS.bytes());
        flash.add(8, &SOME.bytes());
        let (version, bytes) = flash.last().unwrap();
        assert_eq!(version, 8);
        assert_eq!(Settings::read(&bytes, &OTHERS), SOME);
        assert_eq!(flash.free(), flash.at);
    }

    const HALVES: Halves = Halves {
        difference: 82,
        mean: [-3, -10, -18, -20, -22, 3, -10, -16, -20, -22],
    };

    /// The two values of a V/div, and what is added in whole counts.
    #[test]
    fn halves() {
        assert_eq!(HALVES.pair(5), [-38, 44]);
        assert_eq!(HALVES.counts(5), [-4, 4]);
        assert_eq!(HALVES.counts(9), [-6, 2]);
        for (scale, &mean) in HALVES.mean.iter().enumerate() {
            let [even, odd] = HALVES.counts(scale);
            assert!((10 * (odd - even) - 82).abs() <= 5);
            assert!((5 * (odd + even) - i32::from(mean)).abs() <= 5);
        }
    }

    /// The record of the zero calibration as it is in the flash.
    #[test]
    fn zero_calibration() {
        let zero = Zero {
            middle: [
                [[33407; SCALES], [44543; SCALES]],
                [[1; SCALES], [65535; SCALES]],
            ],
            span: [
                [[-3; SCALES], [127; SCALES]],
                [[0; SCALES], [NOT_MEASURED_8; SCALES]],
            ],
            gnd: [[-115, -112], [-116, NOT_MEASURED_8]],
            halves: [[HALVES; SAVED_RATES]; 2],
            power: POWER_EXTERNAL,
            shift: [-23, NOT_MEASURED_8],
            clock: [[[Shift {
                steps: -10,
                tenths: 11,
            }; CLOCKS]; 2]; 2],
            gnd_clock: [[[8, 18, NOT_MEASURED_8, -3]; 2]; 2],
            gnd_interleave: [[35, 31, NOT_MEASURED_8], [-2, 0, 1]],
        };
        let others = Zero {
            middle: [[[0; SCALES]; 2]; 2],
            span: [[[NOT_MEASURED_8; SCALES]; 2]; 2],
            gnd: [[NOT_MEASURED_8; 2]; 2],
            halves: [[Halves {
                difference: NOT_MEASURED,
                mean: [0; SCALES],
            }; SAVED_RATES]; 2],
            power: POWER_UNKNOWN,
            shift: [NOT_MEASURED_8; 2],
            clock: [[[Shift::NOT_MEASURED; CLOCKS]; 2]; 2],
            gnd_clock: [[[NOT_MEASURED_8; CLOCKS]; 2]; 2],
            gnd_interleave: [[NOT_MEASURED_8; SAVED_RATES]; 2],
        };
        let bytes = zero.bytes();
        assert_eq!(bytes.len(), 253);
        assert_eq!(bytes[247..], [35, 31, 0x80, 0xfe, 0, 1]);
        assert_eq!(bytes[..2], [0x7f, 0x82]);
        assert_eq!(bytes[80..82], [0xfd, 0xfd]);
        // The GND levels, then the difference of the first halves.
        assert_eq!(bytes[120..126], [0x8d, 0x90, 0x8c, 0x80, 82, 0]);
        assert_eq!(bytes[196..201], [1, 0xe9, 0x80, 0xf6, 11]);
        assert_eq!(bytes[231..235], [8, 18, 0x80, 0xfd]);
        assert_eq!(Zero::read(&bytes, &others), zero);
        let short = Zero::read(&bytes[..124], &others);
        assert_eq!(
            (short.middle, short.span, short.gnd),
            (zero.middle, zero.span, zero.gnd)
        );
        assert_eq!(short.halves, others.halves);
        assert_eq!(short.gnd_clock, others.gnd_clock);
        assert_eq!(short.gnd_interleave, others.gnd_interleave);
    }

    /// The shift at the fast clocks from the means by V/div, with the
    /// spans of a 2C72.
    #[test]
    fn shift_fit() {
        const SPANS: [i32; SCALES] = [508, 1020, 2540, 5082, 10165, 507, 1019, 2031, 5082, 10165];
        let shift = Shift {
            steps: -10,
            tenths: 11,
        };
        // What the trace moves by without it, in tenths of a count.
        let mean =
            |span: i32| -(i32::from(shift.steps) * 1000 + i32::from(shift.tenths) * span) / span;
        let points = || SPANS.iter().map(|&span| (mean(span), span));
        assert_eq!(Shift::fit(points()), Some(shift));
        // Each mean brought to within a step of the middle.
        for span in SPANS {
            let moved = shift.at(span) * 1000 / span;
            assert!((mean(span) + moved).abs() <= 1000 / span + 1, "{span}");
        }
        assert_eq!(shift.at(10165), -10 + 112);
        assert_eq!(shift.at(508), -10 + 6);
        // A few tenths of noise.
        let noisy = SPANS
            .iter()
            .enumerate()
            .map(|(i, &span)| (mean(span) + [3, -3][i % 2], span));
        let found = Shift::fit(noisy).unwrap();
        assert!(
            (found.steps + 10).abs() <= 1 && (found.tenths - 11).abs() <= 2,
            "{found:?}"
        );
        // Not from one V/div, nor out of the range.
        assert_eq!(Shift::fit([(-31, 508)].into_iter()), None);
        assert_eq!(Shift::fit([(-31, 508), (-31, 508)].into_iter()), None);
        assert_eq!(Shift::fit([(-3000, 508), (0, 10165)].into_iter()), None);
        assert!(!Shift::NOT_MEASURED.measured());
    }

    /// Whatever the length, a field is either the one that was saved or
    /// the default, and those that are there are the first ones.
    #[test]
    fn shorter_gets_defaults() {
        let bytes = SOME.bytes();
        for len in 0..=bytes.len() {
            let read = Settings::read(&bytes[..len], &OTHERS).bytes();
            let same = read.iter().zip(&bytes).take_while(|(a, b)| a == b).count();
            // The longest field, the two channels, is 12 bytes.
            assert!(same <= len && len - same < 12, "{same} of {len}");
            assert_eq!(read[same..], OTHERS.bytes()[same..]);
        }
        // Up to the limit of the sample rate, then a half of the cursors.
        let read = Settings::read(&bytes[..30], &OTHERS);
        assert_eq!(read.rate_limit, SOME.rate_limit);
        assert_eq!(read.cursor_mode, SOME.cursor_mode);
        assert_eq!(read.cursor_x, OTHERS.cursor_x);
        assert_eq!(read.cursor_y, OTHERS.cursor_y);
        assert_eq!(read.trapezoid, OTHERS.trapezoid);
    }

    #[test]
    fn longer_is_read() {
        let mut bytes = SOME.bytes().to_vec();
        bytes.resize(LONGEST, 0xaa);
        let mut flash = Flash::new();
        flash.add(8, &bytes);
        let (_, bytes) = flash.last().unwrap();
        assert_eq!(bytes.len(), LONGEST);
        assert_eq!(Settings::read(&bytes, &OTHERS), SOME);
    }

    #[test]
    fn odd_length() {
        let mut flash = Flash::new();
        flash.add(8, &[1, 2, 3]);
        assert_eq!(flash.last(), Some((8, vec![1, 2, 3])));
        assert_eq!(flash.free(), HEADER + 10);
    }

    #[test]
    fn length_past_the_page() {
        let mut flash = Flash::new();
        flash.add(8, &SOME.bytes());
        // So that records of less than `LONGEST` are near the end.
        while flash.at + size(200) <= PAGE {
            flash.add(8, &SOME.bytes());
        }
        let good = flash.last();
        let start = flash.at;
        flash.words[start / 2] = RECORD | 9;
        flash.words[start / 2 + 1] = (PAGE - start) as u16;
        assert!(PAGE - start <= LONGEST);
        assert_eq!(flash.last(), good);
        // Nothing is written after it.
        assert_eq!(flash.free(), PAGE);
        // And one that is longer than any.
        for len in [LONGEST as u16 + 1, 0xfffe, 0xffff] {
            let mut flash = Flash::new();
            flash.words[HEADER / 2] = RECORD | 8;
            flash.words[HEADER / 2 + 1] = len;
            assert_eq!(flash.last(), None);
            assert_eq!(flash.free(), PAGE);
        }
    }

    #[test]
    fn bad_sum_and_cut_short() {
        let mut flash = Flash::new();
        flash.add(8, &SOME.bytes());
        let start = flash.at;
        flash.add(8, &OTHERS.bytes());
        flash.words[start / 2 + 3] ^= 1;
        assert_eq!(flash.last(), Some((8, SOME.bytes().to_vec())));
        assert_eq!(flash.free(), flash.at);
        // The head alone was written: the length reads `0xffff`.
        let mut flash = Flash::new();
        flash.add(8, &SOME.bytes());
        flash.words[flash.at / 2] = RECORD | 8;
        assert_eq!(flash.last(), Some((8, SOME.bytes().to_vec())));
        assert_eq!(flash.free(), PAGE);
    }

    #[test]
    fn full_to_the_last_word() {
        let mut flash = Flash::new();
        while flash.at < PAGE {
            let left = PAGE - flash.at;
            flash.add(8, &vec![1; (left - 6).min(100)]);
            if PAGE - flash.at < 6 {
                break;
            }
        }
        assert!(flash.last().is_some());
        assert_eq!(flash.free(), PAGE);
    }

    #[test]
    fn blank_and_foreign() {
        assert_eq!(look(|_| 0xffff), Page::Blank);
        assert_eq!(look(|_| 0), Page::Foreign);
        // A signature written in part, and nothing after it.
        assert_eq!(
            look(|o| if o == 0 { 0x4053 } else { 0xffff }),
            Page::Damaged
        );
        assert_eq!(look(|o| if o == 0 { 0 } else { 0xffff }), Page::Damaged);
        // Another word than the first one is written.
        assert_eq!(
            look(|o| if o == 0 || o == 2 { 0 } else { 0xffff }),
            Page::Foreign
        );
        assert_eq!(
            look(|o| if o == PAGE - 2 { 0 } else { 0xffff }),
            Page::Foreign
        );
        assert_eq!(
            look(|o| if o == 0 {
                0xffff
            } else if o == 100 {
                0
            } else {
                0xffff
            }),
            Page::Foreign
        );
    }

    /// A pair of pages in RAM whose flash takes `budget` erases and
    /// words, and then no more: a save cut short, by the power or by the
    /// flash. With `garbage` the word that is not taken reads 0, as one
    /// that was programmed in part may.
    #[derive(Clone)]
    struct Model {
        pages: [Vec<u16>; 2],
        budget: usize,
        garbage: bool,
    }

    impl Pair for Model {
        fn read(&self, page: usize, offset: usize) -> u16 {
            self.pages[page][offset / 2]
        }

        fn erase(&mut self, page: usize) -> bool {
            if self.budget == 0 {
                // An erase cut short: some of the bits are set.
                if self.garbage {
                    self.pages[page].iter_mut().for_each(|word| *word |= 0x5555);
                }
                return false;
            }
            self.budget -= 1;
            self.pages[page].fill(0xffff);
            true
        }

        fn program(&mut self, page: usize, offset: usize, word: u16) -> bool {
            let at = &mut self.pages[page][offset / 2];
            assert_eq!(*at, 0xffff, "page {page} offset {offset} written twice");
            if self.budget == 0 {
                if self.garbage {
                    *at = 0;
                }
                return false;
            }
            self.budget -= 1;
            *at = word;
            true
        }
    }

    impl Model {
        fn new(garbage: bool) -> Self {
            Self {
                pages: [vec![0xffff; PAGE / 2], vec![0xffff; PAGE / 2]],
                budget: usize::MAX,
                garbage,
            }
        }

        /// What `storage` reads at start.
        fn last(&self) -> Option<Vec<u8>> {
            newest(&order(self)).map(|(page, found)| {
                (0..found.len)
                    .map(|i| self.pages[page][(found.offset + i) / 2].to_le_bytes()[i % 2])
                    .collect()
            })
        }

        /// As `storage` saves: nothing if a page is foreign.
        fn save(&mut self, budget: usize, bytes: &[u8]) -> Option<bool> {
            if order(self).iter().any(|(_, page)| *page == Page::Foreign) {
                return None;
            }
            self.budget = budget;
            let done = add(self, 8, bytes);
            self.budget = usize::MAX;
            Some(done)
        }
    }

    fn contents(n: usize, len: usize) -> Vec<u8> {
        (0..len).map(|i| (n * 7 + i) as u8).collect()
    }

    /// As the review of 2026-12-18 found it: the first record of the
    /// second page is cut short after its head, and the next save after
    /// its erase. The record of the first page is to stay.
    #[test]
    fn cut_short_twice_after_a_full_page() {
        let mut model = Model::new(false);
        for n in 0..7 {
            assert_eq!(model.save(usize::MAX, &contents(n, 256)), Some(true));
        }
        // The signature, the count and the head of the record.
        assert_eq!(model.save(3, &contents(7, 256)), Some(false));
        assert!(matches!(
            order(&model)[0],
            (
                1,
                Page::Ours {
                    count: 1,
                    free: PAGE,
                    last: None
                }
            )
        ));
        assert_eq!(model.last(), Some(contents(6, 256)));
        assert_eq!(model.save(1, &contents(8, 256)), Some(false));
        assert_eq!(model.last(), Some(contents(6, 256)));
        assert_eq!(model.save(usize::MAX, &contents(9, 256)), Some(true));
        assert_eq!(model.last(), Some(contents(9, 256)));
        assert_eq!(order(&model)[0].0, 1);
    }

    /// Two saves in a row cut short at every kind of word (the erase, the
    /// signature, the count, the head, the length, the bytes, the CRC),
    /// before a page is changed, at the change and when a page is erased
    /// for the second time: the last record saved whole is read after
    /// each, and a third save that is not cut short is. Not at every word,
    /// which takes minutes without optimization.
    #[test]
    fn cut_short_twice_anywhere() {
        // Nine to a page.
        let len = 200;
        let most = 3 + size(len) / 2;
        let cuts: Vec<usize> = (0..=6).chain([most / 2]).chain(most - 3..=most).collect();
        for garbage in [false, true] {
            for saved in [1, 8, 9, 18] {
                let mut start = Model::new(garbage);
                for n in 0..saved {
                    assert_eq!(start.save(usize::MAX, &contents(n, len)), Some(true));
                }
                for &first in &cuts {
                    for &second in &cuts {
                        let mut model = start.clone();
                        let mut good = saved - 1;
                        for (n, budget) in [(saved, first), (saved + 1, second)] {
                            if model.save(budget, &contents(n, len)) == Some(true) {
                                good = n;
                            }
                            assert_eq!(
                                model.last(),
                                Some(contents(good, len)),
                                "garbage {garbage}, {saved} saved, cut at {first} and {second}"
                            );
                        }
                        assert_eq!(
                            model.save(usize::MAX, &contents(saved + 2, len)),
                            Some(true),
                            "garbage {garbage}, {saved} saved, cut at {first} and {second}"
                        );
                        assert_eq!(model.last(), Some(contents(saved + 2, len)));
                    }
                }
            }
        }
    }

    /// A page without the signature is damaged when the other page of its
    /// pair is in use, and foreign when it is not.
    #[test]
    fn damaged_or_foreign() {
        let mut model = Model::new(false);
        model.pages[1][5] = 0;
        assert_eq!(pages(&model), [Page::Blank, Page::Foreign]);
        assert_eq!(model.save(usize::MAX, &contents(0, 10)), None);
        // Damaged alone, which does not make the pair any less foreign.
        model.pages[0][0] = 0x1234;
        assert_eq!(pages(&model), [Page::Damaged, Page::Foreign]);
        assert_eq!(model.save(usize::MAX, &contents(0, 10)), None);
        model.pages[0][7] = 0;
        assert_eq!(pages(&model), [Page::Foreign, Page::Foreign]);
        model.pages[0].fill(0xffff);
        model.pages[0][0] = SIGNATURE;
        model.pages[0][1] = 3;
        assert!(matches!(
            pages(&model),
            [Page::Ours { count: 3, .. }, Page::Damaged]
        ));
        // A record goes after the others, and the damaged page is erased
        // only when the page is full.
        for n in 0..12 {
            assert_eq!(model.save(usize::MAX, &contents(n, 200)), Some(true));
            assert_eq!(model.last(), Some(contents(n, 200)));
        }
        assert!(matches!(order(&model)[0], (1, Page::Ours { count: 4, .. })));
        assert!(matches!(order(&model)[1], (0, Page::Ours { count: 3, .. })));
    }

    /// The first save to a pair, cut short while the signature is
    /// written: the blank page is taken, and the damaged one later.
    #[test]
    fn first_signature_cut_short() {
        let mut model = Model::new(true);
        assert_eq!(model.save(0, &contents(0, 200)), Some(false));
        assert_eq!(pages(&model), [Page::Damaged, Page::Blank]);
        assert_eq!(model.last(), None);
        let mut used = Vec::new();
        for n in 1..20 {
            assert_eq!(model.save(usize::MAX, &contents(n, 200)), Some(true));
            assert_eq!(model.last(), Some(contents(n, 200)));
            used.push(order(&model)[0].0);
        }
        assert_eq!(used[..9], [1; 9]);
        assert_eq!(used[9..], [0, 0, 0, 0, 0, 0, 0, 0, 0, 1]);
        assert!(matches!(order(&model)[0].1, Page::Ours { count: 2, .. }));
    }

    /// Without a cut: records go to the newer page until it is full, and
    /// then to the other one, which is erased, as before.
    #[test]
    fn pages_in_turn() {
        let mut model = Model::new(false);
        let mut pages = Vec::new();
        for n in 0..40 {
            assert_eq!(model.save(usize::MAX, &contents(n, 200)), Some(true));
            assert_eq!(model.last(), Some(contents(n, 200)));
            pages.push(order(&model)[0].0);
        }
        let changes: Vec<_> = (1..pages.len())
            .filter(|&i| pages[i] != pages[i - 1])
            .collect();
        assert_eq!(changes, [9, 18, 27, 36]);
        assert!(matches!(order(&model)[0].1, Page::Ours { count: 4, .. }));
    }
}
