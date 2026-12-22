//! Emptying Trash cannot be undone, so two clocks have to agree that its time
//! is over: the one in this computer and the one the server puts on its
//! answers. Either may be off by years. Alone it can only make Trash wait.
use super::device::Trash;

/// How long a deleted issue can be restored. DATA-07.
const GRACE: u64 = 30 * 86400;
/// A deletion no clock has dated yet. Never due, for older readers as well.
pub(crate) const UNDATED: u64 = u64::MAX;

#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub local: u64,
    pub server: Option<u64>,
}
impl Clock {
    /// What to call now where only one time fits. The server's is the same
    /// for every device that reads it.
    pub fn now(&self) -> u64 {
        self.server.unwrap_or(self.local)
    }
    /// Start the wait of every deletion that has no date, or one neither clock
    /// has reached. The later clock counts. Returns whether anything changed.
    pub fn settle(&self, trash: &mut Trash) -> bool {
        let Some(server) = self.server else {
            return false;
        };
        let latest = self.local.max(server);
        let mut changed = false;
        for start in trash.values_mut().filter(|start| **start > latest) {
            *start = latest;
            changed = true;
        }
        changed
    }
    pub fn over(&self, start: u64) -> bool {
        self.server.is_some_and(|server| {
            (server.min(self.local).checked_sub(start)).is_some_and(|waited| waited >= GRACE)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const DAY: u64 = 86400;
    const YEAR: u64 = 365 * DAY;
    /// Deleted at `then`, and looked at again `days` later by the real time.
    fn waited(then: Clock, later: impl Fn(u64) -> Clock) -> Option<u64> {
        let mut trash = Trash::from([("a".into(), UNDATED)]);
        then.settle(&mut trash);
        (0..3 * 365).find(|days| {
            let now = later(*days);
            now.settle(&mut trash);
            now.over(trash["a"])
        })
    }
    fn at(local: u64, server: u64) -> Clock {
        Clock {
            local,
            server: Some(server),
        }
    }
    #[test]
    fn no_single_wrong_clock_empties_trash_early() {
        let start = 10 * YEAR;
        let real = |days: u64| start + days * DAY;
        assert_eq!(waited(at(start, start), |d| at(real(d), real(d))), Some(30));
        for off in [40 * DAY, 2 * YEAR] {
            for (local, server) in [(true, false), (false, true)] {
                let shift = |t: u64, wrong: bool, ahead: bool| match (wrong, ahead) {
                    (false, _) => t,
                    (true, true) => t + off,
                    (true, false) => t - off,
                };
                for ahead in [true, false] {
                    let then = at(shift(start, local, ahead), shift(start, server, ahead));
                    // It was wrong when the issue was deleted and set right after.
                    assert_eq!(waited(then, |d| at(real(d + 1), real(d + 1))), {
                        // The later clock was right, so the first day counts too.
                        Some(if ahead { 30 } else { 29 })
                    });
                    // It jumped after the issue was deleted.
                    let jumped = waited(at(start, start), |d| {
                        at(shift(real(d), local, ahead), shift(real(d), server, ahead))
                    });
                    assert!(
                        jumped.is_none_or(|days| days >= 30),
                        "{off} {local} {ahead}"
                    );
                }
            }
        }
    }
    #[test]
    fn one_clock_alone_neither_dates_nor_empties_anything() {
        let mut trash = Trash::from([("a".into(), UNDATED), ("b".into(), 5)]);
        let alone = Clock {
            local: 9 * YEAR,
            server: None,
        };
        assert!(!alone.settle(&mut trash) && !alone.over(5));
        assert!(at(9 * YEAR, 8 * YEAR).settle(&mut trash));
        assert_eq!((trash["a"], trash["b"]), (9 * YEAR, 5));
        assert!(!at(9 * YEAR, 8 * YEAR).settle(&mut trash));
    }
}
