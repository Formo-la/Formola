//! One enrolled workspace: ordinary runs, and the owner's changes to who is in
//! it. Each action leaves something a later run can finish.
use crate::{channel::Host, home::Request, link::Link, now, pair::ARRIVAL};
use formola_core::valid_id;
use formola_store::Workspace;
use formola_sync::{
    AdoptionReview, Binding, Change, ChannelProtector, Device, Enrollment, Error, LocalStatus,
    Outcome, RecoveryKit, Relay, Result, RosterChange, Setup,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

pub struct Group<'a> {
    pub host: &'a Host,
    pub w: Workspace,
    pub d: Device,
    /// When this run got a new device in that an earlier one couldn't.
    arrived: Option<Instant>,
}

/// What a run leaves for the app to do next.
pub enum Progress {
    Current {
        generation: u32,
        position: u32,
    },
    /// More known work than one run carries.
    More,
    /// Someone new would receive this device's unsent work.
    Review {
        generation: u32,
    },
    /// The group never started, or a change still needs its new recovery key.
    Unfinished,
    /// Only the owner's device can let more changes in.
    Held,
}
impl Progress {
    fn view(&self) -> Value {
        match self {
            Self::Current {
                generation,
                position,
            } => json!({"state":"current","generation":generation,"position":position}),
            Self::More => json!({"state":"more"}),
            Self::Review { generation } => json!({"state":"review","generation":generation}),
            Self::Unfinished => json!({"state":"unfinished"}),
            Self::Held => json!({"state":"held"}),
        }
    }
}

fn member(m: &Binding) -> Value {
    json!({"device":m.device,"person":m.person,"label":m.label,"owner":m.owner})
}
fn members(all: &[Binding]) -> Vec<Value> {
    all.iter().map(member).collect()
}
fn view(s: &LocalStatus, progress: Option<&Progress>) -> Value {
    json!({"handle":s.handle,"origin":s.origin,"account":s.account,"owner":s.owner,
        "offer":s.offer,"invitedDevice":s.invited_device,"privateInvitation":s.private_invitation,"members":members(&s.members),"deviceLimit":s.device_limit,"tailFrames":s.tail_frames,
        "paused":s.paused,"unlinked":s.unlinked,"retired":s.retired,"pending":s.pending,
        "recipientReviewHead":s.recipient_review_head,
        "preparedAppend":s.prepared_append,"checkpointPending":s.checkpoint_pending,
        "change":s.change.as_ref().map(|c| match c {
            RosterChange::Adds(m) => json!({"adds":member(m)}),
            RosterChange::Removes(out) => json!({"removes":members(out)}),
        }),
        "stopped":s.stopped,"rotationPending":s.rotation_pending,
        "keyLost":s.key_lost,"keyVersion":s.key_version,
        "publishedGeneration":s.published_generation,"publishedSeconds":s.published_seconds,
        "progress":progress.map(Progress::view)})
}

impl<'a> Group<'a> {
    pub fn new(host: &'a Host, w: Workspace, d: Device) -> Self {
        Self {
            host,
            w,
            d,
            arrived: None,
        }
    }
    /// `Waiting` for a workspace whose first enrollment never got this far.
    pub fn open(host: &'a Host, w: Workspace, slot: ChannelProtector) -> Result<Self> {
        if w.sync_record()?.0 == 0 {
            return Err(Error::Waiting);
        }
        let d = Device::resume(&w, Box::new(slot))?;
        Ok(Self::new(host, w, d))
    }
    /// Prepare, have the kit saved, and only then keep the group. Nothing has
    /// been sent to an own server yet. Its operator admits the shown handle.
    /// `again` names a slot this workspace used before, for a group that ended
    /// or for one whose set-up stopped before anything was stored.
    pub fn enroll(
        host: &'a Host,
        link: &mut Link,
        mut w: Workspace,
        slot: ChannelProtector,
        (label, team, again): (&str, bool, bool),
    ) -> Result<Self> {
        let mut earlier = None;
        let mut fresh = None;
        if again && w.sync_record()?.0 != 0 {
            let mut d = Device::resume(&w, Box::new(slot))?;
            if d.ended(&w).is_err() {
                host.step(&json!({"step":"ending"}))?;
                let old = Link::kept(host, &w, &mut d)?;
                d.abandon(&mut w, old.relay()?)?;
                host.step(&json!({"step":"working"}))?;
            }
            earlier = Some(d);
        } else {
            fresh = Some(Box::new(slot));
        }
        let setup = Setup {
            label: Some(label),
            team,
            previous: earlier.as_mut(),
        };
        let (enrollment, kit) = match link {
            Link::Own(relay) => {
                relay.verify()?;
                Enrollment::prepare_with(&w, relay, now()?, setup)?
            }
            Link::Hosted(hosted) => hosted.reserve(&w, setup, &|| host.stopped())?,
        };
        let saved = host.save(&kit)?;
        let d = match (earlier, fresh) {
            (Some(mut d), _) => {
                enrollment.replace(&mut w, &saved, &mut d)?;
                d
            }
            (None, Some(slot)) if again => enrollment.confirm_again(&mut w, &saved, slot)?,
            (None, Some(slot)) => enrollment.confirm(&mut w, &saved, slot)?,
            (None, None) => return Err(Error::Invalid),
        };
        Ok(Self::new(host, w, d))
    }
    pub fn link(&mut self, req: &Request) -> Result<Link> {
        Link::of(self.host, req, &self.w, &mut self.d)
    }
    pub fn status(&mut self) -> Result<LocalStatus> {
        self.d.status(&self.w)
    }
    /// The effect already happened. A failed read here must not deny that.
    pub fn done(&mut self, sync: Option<(&Progress, &mut Link)>) -> Result<Value> {
        let read = |g: &mut Self| -> Result<Value> {
            let mut status = g.status()?;
            let progress = if let Some((progress, link)) = sync {
                // Ordinary sync may just have completed an interrupted admission.
                // Retry delivery once. Failed delivery stays visible and never
                // invalidates an independent receipt for the person's edits.
                if matches!(progress, Progress::Current { .. })
                    && !status.paused
                    && !status.checkpoint_pending
                    && status.offer.as_ref().is_some_and(|o| o.awaiting_delivery())
                {
                    let _ =
                        g.d.refresh_offer(&mut g.w, &mut link.mail(), &|| g.host.stopped());
                    status = g.status()?;
                }
                Some(progress)
            } else {
                None
            };
            let mut result = view(&status, progress);
            let state = g.w.state()?;
            let unsettled = state.unsettled();
            result["conflicts"] = json!({"total":unsettled.len(),"first":unsettled.iter()
                .take(20).map(|(issue, key)| json!({"issue":issue,"key":key})).collect::<Vec<_>>()});
            Ok(result)
        };
        read(self).map_err(|_| Error::Unknown)
    }

    /// First contact. The server admits this one device, then takes the
    /// encrypted copy. Safe to repeat until it has.
    pub fn activate(&mut self, link: &mut Link) -> Result<()> {
        self.host.step(&json!({"step":"sending"}))?;
        let host = self.host;
        // A server admits a new group once. All that is missing from an earlier
        // try may be its reply, so ask for admission only when it is needed.
        match link {
            Link::Own(relay) => match self.publish(relay, None, None) {
                Err(Error::Authentication) => {
                    let ticket = host.ticket()?;
                    self.publish(relay, Some(&ticket), None)
                }
                other => other,
            },
            Link::Hosted(hosted) => self.patiently(|g| {
                let stop = || host.stopped();
                let sent = (g.d).publish(&mut g.w, hosted.relay()?, now()?, None, None, &stop);
                if !matches!(sent, Err(Error::Authentication)) {
                    return sent.map(drop);
                }
                let pass = hosted.initialize(&g.w, &mut g.d, &stop)?;
                hosted.activate(&mut g.w, &mut g.d, pass, &stop).map(drop)
            }),
        }
    }

    /// One bounded run. Pull, reconcile, send, and do what the group asks of
    /// this device in between. Only a new recipient needs a person.
    pub fn sync(&mut self, relay: &Relay, once: bool) -> Result<Progress> {
        let facts = self.status()?;
        if facts.checkpoint_pending && facts.paused && !once {
            return Err(Error::Paused);
        }
        let before = self.heeded(relay)?;
        if before.checkpoint_pending {
            if before.published_generation == 0 {
                return Ok(Progress::Unfinished);
            }
            // A run nobody watches never asks for a file. It still tells when
            // the server lost what that file is for.
            if before.rotation_pending {
                self.d.compare(&self.w, relay)?;
                return Ok(Progress::Unfinished);
            }
            match self.finish(relay) {
                // The group moved first, or the invitation ended. The change is
                // withdrawn, and everything is as it was before it.
                Err(Error::Conflict | Error::Expired) if !self.status()?.checkpoint_pending => {}
                other => other?,
            }
        }
        let mut upkeep = true;
        loop {
            let host = self.host;
            let stop = || host.stopped();
            let outcome = match self.d.sync(&mut self.w, relay, now()?, once, &stop) {
                // Everything was read. Only this device's own work waits.
                Err(Error::Review) => {
                    let generation = self.status()?.published_generation;
                    return Ok(Progress::Review { generation });
                }
                other => other?,
            };
            match outcome {
                Outcome::More => return Ok(Progress::More),
                Outcome::Checkpoint { generation } if upkeep => {
                    let known = devices(&before.members);
                    let reviewed = self.adopt(relay, generation, |view| {
                        let same = devices(&view.members).is_subset(&known);
                        if view.unsent == 0 || same {
                            Ok(())
                        } else {
                            Err(Error::Review)
                        }
                    });
                    match reviewed {
                        Err(Error::Review) => return Ok(Progress::Review { generation }),
                        // The owner began the next change before this one was read.
                        Err(Error::Waiting) => return Ok(Progress::Held),
                        // Someone wrote here at that very moment.
                        Err(Error::Domain("stale")) => return Ok(Progress::More),
                        other => other?,
                    }
                }
                // A new copy also makes room for work the full one refused.
                Outcome::Held
                | Outcome::Current {
                    owner_cut_requested: true,
                    ..
                } if upkeep && before.owner && !before.paused => {
                    match self.cut(relay, Change::Refresh, false) {
                        // Another device wrote first. Read that, then stop.
                        Err(Error::Conflict) => {}
                        other => other?,
                    }
                }
                Outcome::Checkpoint { .. } => return Ok(Progress::More),
                Outcome::Held => return Ok(Progress::Held),
                Outcome::Current {
                    generation,
                    position,
                    ..
                } => {
                    return Ok(Progress::Current {
                        generation,
                        position,
                    });
                }
            }
            upkeep = false;
        }
    }
    /// Read everything known, however many runs and pauses that takes.
    fn catch_up(&mut self, relay: &Relay) -> Result<Progress> {
        for _ in 0..64 {
            match self.sync(relay, false) {
                Ok(Progress::More) => self.host.step(&json!({"step":"syncing"}))?,
                Err(Error::Throttled(n)) if (1..=60).contains(&n) => {
                    self.host
                        .wait(Duration::from_secs(n), &json!({"step":"syncing"}))?;
                }
                other => return other,
            }
        }
        Err(Error::Limit)
    }
    /// Everything sent and received, for an invitation that starts from there.
    pub fn settle(&mut self, relay: &Relay) -> Result<()> {
        match self.catch_up(relay)? {
            Progress::Current { .. } => Ok(()),
            Progress::Review { .. } => Err(Error::Review),
            _ => Err(Error::Conflict),
        }
    }

    /// Follow the owner into the next generation.
    fn adopt(
        &mut self,
        relay: &Relay,
        generation: u32,
        approve: impl FnOnce(&AdoptionReview) -> Result<()>,
    ) -> Result<()> {
        let host = self.host;
        let stop = || host.stopped();
        self.d
            .adopt_checked(&mut self.w, relay, generation, &stop, approve)
    }
    /// The same, with the person looking at who receives their unsent work.
    pub fn adopt_reviewed(&mut self, relay: &Relay, generation: u32) -> Result<()> {
        let host = self.host;
        self.adopt(relay, generation, |v| {
            host.confirm(
                &json!({"review":"recipients","generation":v.generation,"previous":v.previous,
                    "seconds":v.seconds,"handle":v.handle,"localHead":v.local_head,
                    "unsent":v.unsent,"acknowledged":v.acknowledged,"members":members(&v.members)}),
                None,
            )
        })
    }

    /// Publish what is staged. The stage is durable and names its own result,
    /// so asking again after a lost reply repeats nothing.
    fn publish(
        &mut self,
        relay: &Relay,
        ticket: Option<&str>,
        rotated: Option<&[u8]>,
    ) -> Result<()> {
        let host = self.host;
        self.patiently(|g| {
            let stop = || host.stopped();
            let mut send = || (g.d).publish(&mut g.w, relay, now()?, ticket, rotated, &stop);
            match send() {
                // Someone wrote here at that very moment. The rest is stored.
                Err(Error::Domain("stale")) => send(),
                other => other,
            }
            .map(drop)
        })
    }
    /// Try something repeatable again after a short failure, twice at most.
    pub fn patiently(&mut self, mut send: impl FnMut(&mut Self) -> Result<()>) -> Result<()> {
        let mut tries = 0;
        loop {
            let wait = match send(self) {
                Err(Error::Offline | Error::Unknown) if tries < 2 => 2,
                Err(Error::Throttled(n)) if tries < 2 && (1..=60).contains(&n) => n,
                other => return other,
            };
            tries += 1;
            self.host.rest(Duration::from_secs(wait))?;
        }
    }
    /// Change the group and give every member a new copy. A new recovery key is
    /// saved by the person before anything depends on it. Only what fails
    /// before that is asked for again, so nobody saves two.
    pub fn cut(&mut self, relay: &Relay, change: Change, rotate: bool) -> Result<()> {
        let host = self.host;
        if let Some(left) = self.arrived.and_then(|t| ARRIVAL.checked_sub(t.elapsed())) {
            host.rest(left)?;
        }
        let mut saved = None;
        self.patiently(|g| {
            let mut save = |kit: RecoveryKit| {
                saved = Some(host.save(&kit)?);
                Ok(())
            };
            let save = rotate.then_some(&mut save as &mut dyn FnMut(_) -> _);
            let stop = || host.stopped();
            (g.d).prepare_checked(&mut g.w, relay, change.clone(), now()?, save, &stop)
        })?;
        self.publish(relay, None, saved.as_ref().map(|b| b.as_slice()))
    }
    /// Also when the file of a key that isn't in use yet got lost. Whatever came
    /// with that key goes on without it.
    pub fn rotate(&mut self, relay: &Relay) -> Result<()> {
        if self.status()?.rotation_pending {
            self.d.forget_key(&mut self.w)?;
        }
        self.settle(relay)?;
        let done = self.cut(relay, Change::Refresh, true);
        self.unless_stopped(relay, done)
    }
    /// A person can stop their own change to the group while the server has not
    /// taken it. Afterwards the next run completes it. The status says which,
    /// and also when the server has not told yet. An app that went away takes
    /// nothing back, since it keeps the anchor.
    pub fn unless_stopped(&mut self, relay: &Relay, done: Result<()>) -> Result<()> {
        if done.is_err() && self.host.stopped() {
            let _ = self.d.withdraw(&mut self.w, relay);
        }
        done
    }
    /// What there is to do, once the server has said whether a person's Stop
    /// came in time. A change that it already had goes on like any other.
    fn heeded(&mut self, relay: &Relay) -> Result<LocalStatus> {
        let status = self.status()?;
        if !status.stopped {
            return Ok(status);
        }
        self.patiently(|g| g.d.withdraw(&mut g.w, relay).map(drop))?;
        self.status()
    }
    /// Complete a cut an earlier run could not. A new recovery key has to be
    /// read back from where the person saved it.
    pub fn finish(&mut self, relay: &Relay) -> Result<()> {
        let status = self.heeded(relay)?;
        if !status.checkpoint_pending || status.published_generation == 0 {
            return Ok(());
        }
        self.host.step(&json!({"step":"finishing"}))?;
        let saved = if status.rotation_pending {
            // With a server that lost something no file helps, so ask it first.
            self.patiently(|g| g.d.compare(&g.w, relay))?;
            Some(self.awaited_kit()?)
        } else {
            None
        };
        let named = status.change.is_some() || status.rotation_pending;
        match self.publish(relay, None, saved.as_ref().map(|b| b.as_slice())) {
            // Nobody waits for a plain new copy. The next run makes one if it
            // is still due.
            Err(Error::Conflict) if !named && !self.status()?.checkpoint_pending => Ok(()),
            Ok(()) if matches!(status.change, Some(RosterChange::Adds(_))) => {
                self.arrived = Some(Instant::now());
                Ok(())
            }
            other => other,
        }
    }
    /// The file of the new key that a change waits for. Someone who picks the
    /// file of an earlier one gets to choose again, and hears why.
    fn awaited_kit(&mut self) -> Result<Zeroizing<Vec<u8>>> {
        let mut again = false;
        loop {
            let saved = self.host.kit(again)?;
            if self.d.awaits(&self.w, &saved)? {
                return Ok(saved);
            }
            again = true;
        }
    }
    /// Everyone named goes at once, so that no device of a removed person ever
    /// gets a copy made after that person was meant to be out.
    pub fn remove(&mut self, relay: &Relay, devices: &[String], rotate: bool) -> Result<()> {
        if devices.is_empty() || !devices.iter().all(|device| valid_id(device)) {
            return Err(Error::Invalid);
        }
        // Held work stays held. It must not keep a recipient in the group.
        if matches!(self.catch_up(relay)?, Progress::Unfinished) {
            return Err(Error::Conflict);
        }
        // An earlier run may have removed some without being able to say so.
        let mut out = self.status()?.members;
        out.retain(|m| devices.contains(&m.device));
        let change = match out.is_empty() {
            true if !rotate => return Ok(()),
            true => Change::Refresh,
            false => Change::Remove(out.into_iter().map(|m| m.device).collect()),
        };
        let done = self.cut(relay, change, rotate);
        self.unless_stopped(relay, done)
    }
    /// Turn sync off for everyone. What others wrote is on the server alone
    /// until it was read, so read it first, also while sync is paused. A change
    /// to the group is over only once that has worked. A disconnected device
    /// only reads and stays disconnected if this fails, since its person said
    /// that what they write stays here.
    pub fn retire(&mut self, relay: &Relay) -> Result<()> {
        // Sync that cannot go on, such as with a server that lost the group,
        // must not be impossible to turn off. Only wait for what may pass.
        let passing = |e: &Error| {
            use Error::{Cancelled, Offline, Throttled, Unknown};
            matches!(e, Cancelled | Offline | Unknown | Throttled(_))
        };
        let host = self.host;
        let apart = self.status()?.unlinked;
        for _ in 0..64 {
            host.step(&json!({"step":"syncing"}))?;
            let stop = || host.stopped();
            let sent = if apart {
                Err(Error::Conflict)
            } else {
                self.d.sync(&mut self.w, relay, now()?, true, &stop)
            };
            let more = match sent {
                Err(Error::Conflict) if apart || self.status()?.checkpoint_pending => {
                    self.d.gather(&mut self.w, relay, now()?, &stop)
                }
                other => other.map(|outcome| outcome == Outcome::More),
            };
            match more {
                Ok(true) => {}
                Err(Error::Throttled(n)) if (1..=60).contains(&n) => {
                    host.wait(Duration::from_secs(n), &json!({"step":"syncing"}))?;
                }
                // Nobody asked for the end yet, so nothing is in doubt.
                Err(Error::Unknown) => return Err(Error::Offline),
                Err(e) if passing(&e) => return Err(e),
                // Read as far as it goes.
                _ => break,
            }
        }
        // Asking twice does no harm, and only an answer tells how it went.
        let mut asked = false;
        let done = self.patiently(|g| {
            let done = g.d.retire(&mut g.w, relay);
            asked |= done == Err(Error::Unknown);
            done
        });
        match done {
            Err(Error::Offline | Error::Cancelled) if asked => Err(Error::Unknown),
            other => other,
        }
    }

    /// Compare a saved key with this owner without contacting anyone.
    pub fn check_kit(&mut self) -> Result<Value> {
        let mut kit = RecoveryKit::import(&self.host.kit(false)?)?;
        let floor = kit.floor();
        self.d.check_kit(&self.w, &mut kit)?;
        let facts = self.status()?;
        if facts.published_generation != kit.floor() || facts.checkpoint_pending || facts.retired {
            return Err(Error::Conflict);
        }
        let mut result = view(&facts, None);
        result["verifiedKitFloor"] = json!(floor);
        Ok(result)
    }
    pub fn update_kit(&mut self) -> Result<()> {
        let mut kit = RecoveryKit::import(&self.host.kit(false)?)?;
        self.d.check_kit(&self.w, &mut kit)?;
        self.host.save(&kit).map(drop)
    }
}
fn devices(all: &[Binding]) -> BTreeSet<&str> {
    all.iter().map(|m| m.device.as_str()).collect()
}
