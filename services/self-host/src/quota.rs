use super::{Fault, Result};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
#[derive(Serialize, Deserialize, Default)]
pub struct Quota {
    day: u64,
    minute: u64,
    calls: u16,
    control: u16,
    slots: BTreeMap<String, u16>,
    // Each pool charges estimated requests, reads and writes.
    daily: [[u32; 3]; 3],
}
impl Quota {
    /// The native SQLite adapter returns a trusted DELETE row count.
    /// Keep the request, read allowance and state write fully charged.
    pub fn settle_cleanup(&mut self, deleted: u32) -> Result<()> {
        let unused = 128u32.checked_sub(deleted).ok_or(Fault::Storage)?;
        self.daily[0][2] = self.daily[0][2].checked_sub(unused).ok_or(Fault::Storage)?;
        Ok(())
    }

    pub fn admit(&mut self, slot: &str, op: &str, n: u32, now: u64) -> Result<()> {
        if now / 86400 != self.day {
            *self = Self {
                day: now / 86400,
                ..Self::default()
            }
        }
        if now / 60 != self.minute {
            self.minute = now / 60;
            self.slots.clear();
            self.calls = 0;
            self.control = 0;
        }
        let (pool, reads, writes) = match op {
            "activate" | "pause" | "resume" | "publish" | "retire" => (2, 2, 1),
            "transition" => (2, 2, 3),
            // Publication routes also run in this object's transaction. Include
            // scanned operation/permit windows, index writes and actual deletions.
            "policy" => (2, 40, 3 + n),
            "permit" | "withdraw" => (2, 175, 5 + n),
            "consume" | "consume-withdraw" => (2, 8, 3),
            "stage" => (1, 2, n + 1),
            "checkpoint" | "recovery" => (1, 131, 1),
            "cleanup" => (0, 130, 129),
            "append" => (0, n + 3, n + 3),
            #[cfg(all(not(target_arch = "wasm32"), feature = "server"))]
            "enroll" => (0, 2, n + 1),
            _ => (0, 4, 1),
        };
        if matches!(
            op,
            "activate" | "pause" | "resume" | "transition" | "publish" | "retire" | "policy"
        ) && self.control < 12
        {
            self.control += 1
        } else {
            let used = self.slots.entry(slot.to_owned()).or_default();
            if *used >= 60 || self.calls >= 240 {
                return Err(Fault::Rate(60 - now % 60));
            }
            *used += 1;
            self.calls += 1;
        }
        let mut limits = [[1000, 90000, 1300], [250, 40000, 1400], [140, 9500, 400]][pool];
        // Keep room for withdrawal, then owner cuts, then retirement.
        limits = match op {
            "permit" | "consume" => [110, 7000, 300],
            "withdraw" | "consume-withdraw" | "policy" => [130, 9000, 360],
            "retire" => [150, 10000, 500],
            _ => limits,
        };
        let over = Fault::Rate(86400 - now % 86400);
        if op == "pause"
            && (self.daily[1]
                .iter()
                .zip([196, 15000, 1260])
                .zip([250, 40000, 1400])
                .any(|((&v, cost), limit)| v + cost > limit)
                || self.daily[2]
                    .iter()
                    .zip([5, 30, 12])
                    .zip(limits)
                    .any(|((&v, cost), limit)| v + cost > limit))
        {
            return Err(over);
        }
        for ((used, cost), limit) in self.daily[pool]
            .iter_mut()
            .zip([1, reads, writes])
            .zip(limits)
        {
            if *used + cost > limit {
                return Err(over);
            }
            *used += cost;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn publishing_cannot_starve_withdrawal_or_owner_controls() {
        let mut q = Quota::default();
        for t in 0..40 {
            q.admit("s", "permit", 0, t).unwrap();
        }
        assert_eq!(q.admit("s", "permit", 0, 40), Err(Fault::Rate(86360)));
        q.admit("s", "withdraw", 0, 41).unwrap();
        q.admit("s", "consume-withdraw", 0, 42).unwrap();
        q.admit("owner", "pause", 0, 43).unwrap();
        q.admit("owner", "retire", 0, 44).unwrap();
        q.admit("s", "permit", 0, 86400).unwrap();
    }
    #[test]
    fn cleanup_charges_actual_native_writes_after_full_reservation() {
        let mut q = Quota::default();
        for i in 1..=16 {
            q.admit("s", "cleanup", 0, i).unwrap();
            q.settle_cleanup(6).unwrap();
        }
        assert_eq!(q.daily[0], [16, 16 * 130, 16 * 7]);
        q.admit("s", "cleanup", 0, 17).unwrap();
        assert!(q.settle_cleanup(129).is_err());
        assert_eq!(q.daily[0][2], 16 * 7 + 129);
        q.settle_cleanup(128).unwrap();
        assert_eq!(q.daily[0][2], 16 * 7 + 129);
    }
    #[test]
    fn reserve_survives_burst() {
        let mut q = Quota::default();
        for _ in 0..60 {
            q.admit("s", "head", 0, 1).unwrap()
        }
        assert_eq!(q.admit("s", "head", 0, 2), Err(Fault::Rate(58)));
        q.admit("s", "retire", 0, 2).unwrap();
        for t in 1..=128 {
            if q.admit("s", "cleanup", 0, t * 60).is_err() {
                break;
            }
        }
        assert!(q.admit("s", "cleanup", 0, 8000).is_err());
        q.admit("s", "cleanup", 0, 86400).unwrap();
    }
}
