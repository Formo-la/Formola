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
        // A fresh pause or unlink cancels even an approved one-shot.
        // Passive triggers while paused must neither clear it nor queue more.
        if self.paused && !self.unlinked && event != Trigger::Pause {
            return;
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
    /// Explicit approval to run once while paused. Dispatch with
    /// Device::sync(once=true). Keep the pause, backoff and authority checks.
    pub fn sync_once(&mut self, now: u64) -> bool {
        if !self.paused || self.unlinked || self.busy || self.due.is_some() {
            return false;
        }
        self.due = Some(now);
        true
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
// The Mac keeps the same rule beside its own clock, held to the same cases.
#[test]
fn shared_cases() {
    let cases: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/sync/triggers.json")).unwrap();
    for case in cases["cases"].as_array().unwrap() {
        let mut s = Triggers::default();
        for step in case["steps"].as_array().unwrap() {
            let now = step["at"].as_u64().unwrap();
            if let Some(event) = step["signal"].as_str() {
                let event = match event {
                    "commit" => Trigger::Commit,
                    "focus" => Trigger::Focus,
                    "reconnect" => Trigger::Reconnect,
                    "startWithWork" => Trigger::StartWithWork,
                    "syncNow" => Trigger::SyncNow,
                    "resume" => Trigger::Resume,
                    "pause" => Trigger::Pause,
                    "signOut" => Trigger::SignOut,
                    "relink" => Trigger::Relink,
                    _ => panic!("{step}"),
                };
                s.signal(event, now);
            } else if let Some(expected) = step["begin"].as_bool() {
                assert_eq!(s.begin(now), expected, "{step}");
            } else if let Some(expected) = step["once"].as_bool() {
                assert_eq!(s.sync_once(now), expected, "{step}");
            } else if let Some(until) = step["defer"].as_u64() {
                s.defer_until(until);
            } else {
                assert_eq!(step["finish"], true, "{step}");
                s.finish(now);
            }
            if let Some(due) = step.get("due") {
                assert_eq!(s.due(), due.as_u64(), "{step}");
            }
        }
    }
}
