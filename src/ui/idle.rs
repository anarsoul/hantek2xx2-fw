//! How long no key was pressed, and what follows from it: `Backlight
//! timer` of the settings list dims the screen, as `BL Time` of the
//! stock firmware does.

use embassy_time::{Duration, Instant};

/// The times of `Backlight timer`.
pub const BACKLIGHT_TIMES: [(&str, Option<Duration>); 5] = [
    ("Off", None),
    ("30 s", Some(Duration::from_secs(30))),
    ("1 min", Some(Duration::from_secs(60))),
    ("2 min", Some(Duration::from_secs(120))),
    ("5 min", Some(Duration::from_secs(300))),
];

pub struct Idle {
    /// When a key was pressed last, or something else asked for the
    /// screen.
    since: Instant,
    /// The time began anew, and the limit was not read since.
    restarted: bool,
    /// The limit that counts from `since`.
    dims_after: Option<Duration>,
}

impl Idle {
    pub fn new(now: Instant) -> Self {
        Self {
            since: now,
            restarted: true,
            dims_after: None,
        }
    }

    /// The device is in use at `now`: the time begins anew.
    pub fn restart(&mut self, now: Instant) {
        self.since = now;
        self.restarted = true;
    }

    /// The limit as it is set now. A new one counts only once the time
    /// began anew: the remote control sets it before its `Event::Wake`
    /// is read, and it would be over at once after a long time without a
    /// key.
    pub fn set_limit(&mut self, dims_after: Option<Duration>) {
        if core::mem::take(&mut self.restarted) {
            self.dims_after = dims_after;
        }
    }

    /// When the screen is to be dimmed, if at all.
    pub fn dims_at(&self) -> Option<Instant> {
        self.dims_after.map(|limit| self.since + limit)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Instant = Instant::from_secs(1000);

    #[test]
    fn dims_after_the_last_key() {
        let mut idle = Idle::new(START);
        idle.set_limit(BACKLIGHT_TIMES[1].1);
        assert_eq!(idle.dims_at(), Some(START + Duration::from_secs(30)));
        idle.restart(START + Duration::from_secs(20));
        assert_eq!(idle.dims_at(), Some(START + Duration::from_secs(50)));
    }

    /// A limit that is set long after the last key waits for the restart
    /// that comes with it.
    #[test]
    fn new_limit_counts_from_a_restart() {
        let mut idle = Idle::new(START);
        idle.set_limit(None);
        assert_eq!(idle.dims_at(), None);
        let limit = BACKLIGHT_TIMES[1].1;
        idle.set_limit(limit);
        assert_eq!(idle.dims_at(), None);
        idle.restart(START + Duration::from_secs(600));
        idle.set_limit(limit);
        assert_eq!(idle.dims_at(), Some(START + Duration::from_secs(630)));
    }
}
