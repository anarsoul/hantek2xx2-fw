//! How long no key was pressed, and what follows from it: `Backlight
//! timer` of the settings list dims the screen, as `BL Time` of the
//! stock firmware does, and `Auto power off` turns the device off, as
//! `ShutDown` there.

use embassy_time::{Duration, Instant};

/// The times of `Backlight timer`.
pub const BACKLIGHT_TIMES: [(&str, Option<Duration>); 5] = [
    ("Off", None),
    ("30 s", Some(Duration::from_secs(30))),
    ("1 min", Some(Duration::from_secs(60))),
    ("2 min", Some(Duration::from_secs(120))),
    ("5 min", Some(Duration::from_secs(300))),
];

/// The times of `Auto power off`, those of the stock firmware.
pub const POWER_OFF_TIMES: [(&str, Option<Duration>); 5] = [
    ("Off", None),
    ("5 min", Some(Duration::from_secs(300))),
    ("10 min", Some(Duration::from_secs(600))),
    ("20 min", Some(Duration::from_secs(1200))),
    ("30 min", Some(Duration::from_secs(1800))),
];

/// How long before the power off the screen tells of it.
pub const NOTICE: Duration = Duration::from_secs(10);

pub struct Idle {
    /// When a key was pressed last, or something else asked for the
    /// screen.
    since: Instant,
    /// Since when the device runs on its battery; `None` on external
    /// power, and before the supply is known.
    battery: Option<Instant>,
    /// The times began anew, and the limits were not read since.
    restarted: bool,
    /// The limits that count from `since`: to the dimming and to the
    /// power off.
    dims_after: Option<Duration>,
    off_after: Option<Duration>,
}

impl Idle {
    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            battery: None,
            restarted: true,
            dims_after: None,
            off_after: None,
        }
    }

    /// The device is in use at `now`: the times begin anew.
    pub fn restart(&mut self, now: Instant) {
        self.since = now;
        self.restarted = true;
    }

    /// The limits as they are set now. New ones count only once the
    /// times began anew: the remote control sets them before its
    /// `Event::Wake` is read, and they would be over at once after a long
    /// time without a key.
    pub fn set_limits(&mut self, dims_after: Option<Duration>, off_after: Option<Duration>) {
        if core::mem::take(&mut self.restarted) {
            self.dims_after = dims_after;
            self.off_after = off_after;
        }
    }

    /// The supply at `now`. The time to the power off begins when the
    /// cable is taken out.
    pub fn supply(&mut self, external: bool, now: Instant) {
        self.battery = (!external).then(|| self.battery.unwrap_or(now));
    }

    /// When the screen is to be dimmed, if at all.
    pub fn dims_at(&self) -> Option<Instant> {
        self.dims_after.map(|limit| self.since + limit)
    }

    /// When the device is to be turned off, if at all: not on external
    /// power.
    pub fn off_at(&self) -> Option<Instant> {
        Some(self.since.max(self.battery?) + self.off_after?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Instant = Instant::from_secs(1000);

    fn after(seconds: u64) -> Instant {
        START + Duration::from_secs(seconds)
    }

    #[test]
    fn dims_after_the_last_key() {
        let mut idle = Idle::new(START);
        idle.set_limits(BACKLIGHT_TIMES[1].1, None);
        assert_eq!(idle.dims_at(), Some(after(30)));
        idle.restart(after(20));
        assert_eq!(idle.dims_at(), Some(after(50)));
    }

    #[test]
    fn off_on_battery_only() {
        let mut idle = Idle::new(START);
        idle.set_limits(None, POWER_OFF_TIMES[1].1);
        // The supply is not known yet.
        assert_eq!(idle.off_at(), None);
        idle.supply(true, after(1));
        assert_eq!(idle.off_at(), None);
        // The cable is taken out long after the last key.
        idle.supply(false, after(2000));
        assert_eq!(idle.off_at(), Some(after(2300)));
        // Another reading of the battery does not put it off, a key does.
        idle.supply(false, after(2100));
        assert_eq!(idle.off_at(), Some(after(2300)));
        idle.restart(after(2200));
        assert_eq!(idle.off_at(), Some(after(2500)));
        idle.supply(true, after(2201));
        assert_eq!(idle.off_at(), None);
    }

    /// Limits that are set long after the last key wait for the restart
    /// that comes with them.
    #[test]
    fn new_limits_count_from_a_restart() {
        let mut idle = Idle::new(START);
        idle.supply(false, START);
        idle.set_limits(None, None);
        let limits = (BACKLIGHT_TIMES[1].1, POWER_OFF_TIMES[1].1);
        idle.set_limits(limits.0, limits.1);
        assert_eq!((idle.dims_at(), idle.off_at()), (None, None));
        idle.restart(after(600));
        idle.set_limits(limits.0, limits.1);
        assert_eq!(idle.dims_at(), Some(after(630)));
        assert_eq!(idle.off_at(), Some(after(900)));
    }

    /// The notice is not longer than any time there is.
    #[test]
    fn notice_fits() {
        assert!(POWER_OFF_TIMES.iter().flat_map(|t| t.1).all(|t| t > NOTICE));
    }
}
