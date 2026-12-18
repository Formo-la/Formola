//! Pure trigger coalescing for an external runner. The caller supplies monotonically
//! increasing milliseconds. No idle timer or implicit network activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Trigger {
    Commit,
    Focus,
    Reconnect,
    StartWithWork,
    SyncNow,
    Resume,
    Pause,
    SignOut,
    Relink,
}
#[derive(Default)]
pub struct Triggers {
    paused: bool,
    unlinked: bool,
    start: Option<u64>,
    due: Option<u64>,
    busy: bool,
    follow_up: bool,
    throttle: u64,
}
impl Triggers {
    pub fn signal(&mut self, event: Trigger, now: u64) {
        match event {
            Trigger::Pause => self.paused = true,
            Trigger::SignOut => self.unlinked = true,
            Trigger::Resume => self.paused = false,
            Trigger::Relink => self.unlinked = false,
            _ => {}
        }
        if self.paused || self.unlinked {
            self.due = None;
            self.start = None;
            self.follow_up = false;
            return;
        }
        if self.busy {
            self.follow_up = true;
            return;
        }
        if event == Trigger::Commit {
            let first = *self.start.get_or_insert(now);
            if self.due.is_none_or(|at| at > now) {
                self.due = Some(now.saturating_add(2000).min(first.saturating_add(10000)))
            }
        } else {
            self.due = Some(now)
        }
    }
    pub fn defer_until(&mut self, when: u64) {
        self.throttle = self.throttle.max(when)
    }
    pub fn due(&self) -> Option<u64> {
        self.due.map(|n| n.max(self.throttle))
    }
    pub fn begin(&mut self, now: u64) -> bool {
        if self.busy || self.due().is_none_or(|due| due > now) {
            return false;
        }
        self.start = None;
        self.due = None;
        self.busy = true;
        true
    }
    pub fn finish(&mut self, now: u64) {
        self.busy = false;
        if std::mem::take(&mut self.follow_up) {
            self.due = Some(now)
        }
    }
}
#[test]
fn debounce_and_no_idle_traffic() {
    let mut s = Triggers::default();
    assert!(!s.begin(0));
    for i in 0..15 {
        s.signal(Trigger::Commit, 700 * i)
    }
    assert_eq!(s.due(), Some(10000));
    assert!(!s.begin(9999));
    assert!(s.begin(10000));
    s.signal(Trigger::Focus, 11000);
    s.signal(Trigger::Reconnect, 12000);
    s.finish(12500);
    s.defer_until(13000);
    assert!(!s.begin(12999));
    assert!(s.begin(13000));
    s.finish(13001);
    assert_eq!(s.due(), None);
    s.signal(Trigger::SignOut, 0);
    s.signal(Trigger::SyncNow, 1);
    assert_eq!(s.due(), None);
    s.signal(Trigger::Relink, 2);
    s.signal(Trigger::Pause, 3);
    assert_eq!(s.due(), None);
}
