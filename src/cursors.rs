//! The cursors: two lines along the time and two along the voltage that
//! the keys move over the traces, and what is between them. Where they
//! are is kept in pixels of the screen, as the level of the trigger is:
//! a cursor stays where it is when the time base, V/div or a position
//! changes, and what it reads is another then. See "Cursors" in
//! `design/ui.md`.
//!
//! Without the hardware and without floats. Its tests run on the
//! computer: `rustc --edition 2024 --test src/cursors.rs -o /tmp/cursors
//! && /tmp/cursors`.

/// A cursor of the time is this many columns right of the middle of the
/// grid: the grid is 300 columns.
pub const X_MIN: i16 = -150;
pub const X_MAX: i16 = 149;
/// A cursor of the voltage is this many counts above the middle of the
/// grid, as the level of the trigger is: the grid is 200 rows.
pub const Y_MIN: i16 = -99;
pub const Y_MAX: i16 = 100;
/// Pixels of a division.
const DIVISION: i64 = 25;
/// Where `reset` puts them: two divisions either side of the middle.
const RESET: i16 = 50;

/// Which cursors are on the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    Off,
    Time,
    Voltage,
    Both,
}

impl Mode {
    pub const ALL: [Self; 4] = [Self::Off, Self::Time, Self::Voltage, Self::Both];

    pub fn index(self) -> u8 {
        Self::ALL.iter().position(|&m| m == self).unwrap_or(0) as u8
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Off => "Off",
            Self::Time => "Time",
            Self::Voltage => "Voltage",
            Self::Both => "Both",
        }
    }

    /// The one a key goes to from this one.
    pub fn next(self) -> Self {
        Self::ALL[(usize::from(self.index()) + 1) % Self::ALL.len()]
    }

    pub fn time(self) -> bool {
        matches!(self, Self::Time | Self::Both)
    }

    pub fn voltage(self) -> bool {
        matches!(self, Self::Voltage | Self::Both)
    }
}

/// Which of the two cursors the arrow keys move.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Moved {
    A,
    B,
    /// Both, as far apart as they are.
    Both,
}

impl Moved {
    pub fn name(self) -> &'static str {
        match self {
            Self::A => "Move A",
            Self::B => "Move B",
            Self::Both => "Move A+B",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::A => Self::B,
            Self::B => Self::Both,
            Self::Both => Self::A,
        }
    }

    /// Whether cursor A and cursor B are moved.
    pub fn each(self) -> [bool; 2] {
        [self != Self::B, self != Self::A]
    }

    /// The one whose place is told: A if both are moved.
    pub fn first(self) -> usize {
        usize::from(self == Self::B)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Cursors {
    pub mode: Mode,
    pub moved: Moved,
    /// A and B of the time: columns right of the middle of the grid.
    pub x: [i16; 2],
    /// A and B of the voltage: counts above the middle of the grid.
    pub y: [i16; 2],
}

impl Cursors {
    pub const START: Self = Self {
        mode: Mode::Off,
        moved: Moved::A,
        x: [-RESET, RESET],
        y: [RESET, -RESET],
    };

    /// Whether the places are ones a cursor can have.
    pub fn valid(&self) -> bool {
        self.x.iter().all(|x| (X_MIN..=X_MAX).contains(x))
            && self.y.iter().all(|y| (Y_MIN..=Y_MAX).contains(y))
    }

    /// Puts the cursors back where they were at first.
    pub fn reset(&mut self) {
        self.x = Self::START.x;
        self.y = Self::START.y;
    }

    /// Moves the cursors of the voltage (`vertical`) or of the time by
    /// `by` pixels, up or to the right if that is more than 0: those
    /// that `moved` says. Two that are moved together stay as far apart
    /// as they are, so they stop when one is at the edge. Tells whether
    /// anything moved.
    pub fn step(&mut self, vertical: bool, by: i16) -> bool {
        let (places, min, max) = if vertical {
            (&mut self.y, Y_MIN, Y_MAX)
        } else {
            (&mut self.x, X_MIN, X_MAX)
        };
        let each = self.moved.each();
        // As far as all that are moved can go.
        let mut by = by;
        for (place, _) in places.iter().zip(each).filter(|&(_, moved)| moved) {
            by = by.clamp(min - *place, max - *place);
        }
        for (place, _) in places.iter_mut().zip(each).filter(|&(_, moved)| moved) {
            *place += by;
        }
        by != 0
    }
}

/// The time of a cursor after the trigger in ps: `x` and `position`,
/// where the trigger is, in columns right of the middle of the grid, and
/// the time base in ns/div.
pub fn time_ps(x: i16, position: i16, division_ns: u64) -> i64 {
    (i64::from(x) - i64::from(position)) * division_ns as i64 * 1000 / DIVISION
}

/// The column for a time in ps, the nearest one; `None` if it is not on
/// the screen.
pub fn time_x(ps: i64, position: i16, division_ns: u64) -> Option<i16> {
    // A time that is too long for the product is far off the screen.
    let columns = div_round(ps.checked_mul(DIVISION)?, division_ns as i64 * 1000);
    i16::try_from(columns + i64::from(position))
        .ok()
        .filter(|x| (X_MIN..=X_MAX).contains(x))
}

/// The voltage of a cursor in uV at the tip of the probe: `y` and
/// `position`, where 0 V of the channel is, in counts above the middle,
/// and V/div in mV.
pub fn voltage_uv(y: i16, position: i8, division_mv: i32) -> i64 {
    (i64::from(y) - i64::from(position)) * i64::from(division_mv) * 1000 / DIVISION
}

/// The count for a voltage in uV, the nearest one; `None` if it is not
/// on the screen.
pub fn voltage_y(uv: i64, position: i8, division_mv: i32) -> Option<i16> {
    let counts = div_round(uv.checked_mul(DIVISION)?, i64::from(division_mv) * 1000);
    i16::try_from(counts + i64::from(position))
        .ok()
        .filter(|y| (Y_MIN..=Y_MAX).contains(y))
}

/// The level of a cursor in the spectrum, in hundredths of a dBV: `y`
/// in counts above the middle, `position` of the channel, and `top`,
/// the level of the top of the grid with the channel at its place
/// (`fft::top_dbv`). A count is 0.4 dB: 10 dB/div.
pub fn level_cdb(y: i16, position: i8, top: i32) -> i32 {
    top - 40 * (Y_MAX as i32 + i32::from(position) - i32::from(y))
}

/// The count for a level in hundredths of a dBV, the nearest one; `None`
/// if it is not on the screen.
pub fn level_y(cdb: i64, position: i8, top: i32) -> Option<i16> {
    let below = div_round(i64::from(top) - cdb, 40);
    i16::try_from(i64::from(Y_MAX) + i64::from(position) - below)
        .ok()
        .filter(|y| (Y_MIN..=Y_MAX).contains(y))
}

/// `a / b`, rounded to the nearest; `b` is more than 0.
fn div_round(a: i64, b: i64) -> i64 {
    if a >= 0 {
        (a + b / 2) / b
    } else {
        -((-a + b / 2) / b)
    }
}

/// The frequency of a period in mHz; `None` for no time at all.
pub fn frequency_mhz(period_ps: i64) -> Option<u64> {
    let ps = period_ps.unsigned_abs();
    (ps > 0).then(|| (1_000_000_000_000_000 + ps / 2) / ps)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn modes_go_round() {
        let mut mode = Mode::Off;
        for expected in [Mode::Time, Mode::Voltage, Mode::Both, Mode::Off] {
            mode = mode.next();
            assert_eq!(mode, expected);
        }
        assert!(Mode::Both.time() && Mode::Both.voltage());
        assert!(!Mode::Time.voltage() && !Mode::Voltage.time());
        for (n, mode) in Mode::ALL.iter().enumerate() {
            assert_eq!(usize::from(mode.index()), n);
        }
    }

    #[test]
    fn one_cursor_moves_and_stops_at_the_edge() {
        let mut c = Cursors::START;
        assert!(c.step(false, 5));
        assert_eq!(c.x, [-45, 50]);
        c.moved = Moved::B;
        assert!(c.step(false, 500));
        assert_eq!(c.x, [-45, X_MAX]);
        assert!(!c.step(false, 1));
        assert!(c.step(true, -500));
        assert_eq!(c.y, [50, Y_MIN]);
        assert!(c.valid());
    }

    #[test]
    fn two_cursors_keep_their_distance() {
        let mut c = Cursors::START;
        c.moved = Moved::Both;
        assert!(c.step(false, 500));
        assert_eq!(c.x, [X_MAX - 100, X_MAX]);
        assert!(!c.step(false, 5));
        assert!(c.step(true, 500));
        assert_eq!(c.y, [Y_MAX, Y_MAX - 100]);
        c.reset();
        assert_eq!((c.x, c.y), (Cursors::START.x, Cursors::START.y));
        assert_eq!(c.moved, Moved::Both);
    }

    #[test]
    fn time_of_a_cursor() {
        // 1 ms/div: a column is 40 us. Two divisions right of the
        // trigger, which is in the middle.
        assert_eq!(time_ps(50, 0, 1_000_000), 2_000_000_000);
        // The trigger a division to the right: one division after it.
        assert_eq!(time_ps(50, 25, 1_000_000), 1_000_000_000);
        assert_eq!(time_ps(-50, 0, 1_000_000), -2_000_000_000);
        // 5 ns/div: a column is 200 ps.
        assert_eq!(time_ps(1, 0, 5), 200);
        // 500 s/div does not overflow.
        assert_eq!(time_ps(X_MIN, 225, 500_000_000_000), -7_500_000_000_000_000);
    }

    #[test]
    fn column_of_a_time() {
        for (x, position, division) in [(50, 0, 1_000_000), (-149, 25, 5), (149, -225, 500)] {
            let ps = time_ps(x, position, division);
            assert_eq!(time_x(ps, position, division), Some(x));
        }
        // The nearest column.
        assert_eq!(time_x(59_000_000, 0, 1_000_000), Some(1));
        assert_eq!(time_x(-61_000_000, 0, 1_000_000), Some(-2));
        // Off the screen.
        assert_eq!(time_x(7_000_000_000, 0, 1_000_000), None);
        assert_eq!(time_x(i64::MAX, 0, 5), None);
    }

    #[test]
    fn voltage_of_a_cursor() {
        // 500 mV/div: a count is 20 mV.
        assert_eq!(voltage_uv(50, 0, 500), 1_000_000);
        // 0 V of the channel a division below the middle.
        assert_eq!(voltage_uv(50, -25, 500), 1_500_000);
        assert_eq!(voltage_uv(-50, 0, 500), -1_000_000);
        // 10 V/div with a probe of 1000X.
        assert_eq!(voltage_uv(Y_MAX, 0, 10_000_000), 40_000_000_000);
        for (y, position, division) in [(50, 0, 500), (-99, 100, 10), (100, -100, 10_000_000)] {
            let uv = voltage_uv(y, position, division);
            assert_eq!(voltage_y(uv, position, division), Some(y));
        }
        assert_eq!(voltage_y(29_000, 0, 500), Some(1));
        assert_eq!(voltage_y(3_000_000, 0, 500), None);
    }

    #[test]
    fn frequency_of_a_period() {
        // 1 ms is 1 kHz.
        assert_eq!(frequency_mhz(1_000_000_000), Some(1_000_000));
        assert_eq!(frequency_mhz(-1_000_000_000), Some(1_000_000));
        assert_eq!(frequency_mhz(0), None);
    }

    #[test]
    fn levels() {
        // The top of the grid at 10 dBV, the channel at its place.
        assert_eq!(level_cdb(Y_MAX, 0, 1000), 1000);
        assert_eq!(level_cdb(Y_MAX - 25, 0, 1000), 0);
        assert_eq!(level_cdb(0, 0, 1000), -3000);
        // The spectrum moved up a division: the top is 10 dB lower.
        assert_eq!(level_cdb(Y_MAX, 25, 1000), 0);
        for position in [-20i8, 0, 35] {
            for y in Y_MIN..=Y_MAX {
                let cdb = level_cdb(y, position, -3000);
                assert_eq!(level_y(i64::from(cdb), position, -3000), Some(y));
                assert_eq!(level_y(i64::from(cdb) + 19, position, -3000), Some(y));
            }
        }
        assert_eq!(level_y(1100, 0, 1000), None);
        assert_eq!(level_y(-9000, 0, 1000), None);
    }
}
