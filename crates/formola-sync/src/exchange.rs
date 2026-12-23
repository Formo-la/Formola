//! Application-facing exchange. Keep ordinary traffic bounded and require
//! explicit checkpoint trust whenever crossing an epoch boundary.
use super::{
    checkpoint::{manifest_head, restore, transfer_page},
    device::{Accepted, Record},
    mls::Session,
    recovery::{Archive, Floor, Manifest, Scope},
    wire::{Access, Frame, Head, Kind},
    *,
};
use formola_core::{Context, State};
use formola_store::Workspace;
use serde_json::json;
use std::{
    path::Path,
    time::{Duration, Instant},
};

#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Only through the verified head observed during this run.
    Current {
        generation: u32,
        position: u32,
        owner_cut_requested: bool,
    },
    More,
    /// Use a separate foreground adoption after explicit trust in the Owner cut.
    Checkpoint {
        generation: u32,
    },
    /// Nothing more goes out until the owner's device has finished a change to
    /// the group, or has made room with a new encrypted copy.
    Held,
}
/// A verified generation and its actual recipients, bound to the local
/// revision whose unsent operations were replayed with their observations.
pub struct AdoptionReview {
    pub generation: u32,
    pub previous: u32,
    pub seconds: u64,
    pub handle: String,
    pub local_head: u64,
    pub unsent: u64,
    pub acknowledged: u64,
    pub members: Vec<Binding>,
}

enum ReadAccess<'a> {
    Device,
    OperatorTicket(&'a str),
    OwnerSession,
}
/// Generation and frames. Someone recovering knows only an old floor, so the
/// first recovery page may name the current generation and pin it from there.
fn download(
    relay: &Relay,
    access: &Access,
    mut g: u32,
    proof: ReadAccess<'_>,
    cancel: &dyn Fn() -> bool,
) -> Result<(u32, Vec<Frame>)> {
    let mut frames = vec![];
    let mut size = 0;
    let mut count = None;
    let mut seen = std::collections::BTreeSet::new();
    let (op, ticket) = match proof {
        ReadAccess::Device => ("checkpoint", None),
        ReadAccess::OperatorTicket(t) => ("recovery", Some(t)),
        ReadAccess::OwnerSession => ("recovery", None),
    };
    let mut waits = 0;
    loop {
        let reply = transfer_page(&mut waits, cancel, || {
            relay.send(
                access,
                op,
                json!({"gen":g,"index":frames.len()}),
                &[],
                ticket,
            )
        })
        .map_err(|e| match e {
            // The first page may name any later copy, so this server has only
            // an older one than the kit vouches for.
            Error::Conflict if op == "recovery" && frames.is_empty() => Error::Continuity,
            other => other,
        })?;
        let total = reply.total.ok_or(Error::Invalid)?;
        if op == "recovery" && frames.is_empty() {
            g = g.max(reply.at.r#gen);
        }
        check(
            reply.at.r#gen == g
                && reply.index == Some(frames.len())
                && !reply.frames.is_empty()
                && reply.frames.iter().all(|frame| seen.insert(frame.id))
                && count.is_none_or(|n| n == total),
        )?;
        count = Some(total);
        if total > 512 || frames.len() + reply.frames.len() > total {
            return Err(Error::Limit);
        }
        size += reply.frames.iter().map(|f| f.data.len()).sum::<usize>();
        if size > ARCHIVE {
            return Err(Error::Limit);
        }
        frames.extend(reply.frames);
        if frames.len() == total {
            if cancel() {
                return Err(Error::Cancelled);
            }
            return Ok((g, frames));
        }
    }
}
struct Verified {
    profile: stream::Profile,
    info: Archive,
    descriptor: Hash,
    cursor: Head,
    members: Vec<device::Member>,
    serial: u64,
    base: State,
}
fn verify(
    scope: &Scope,
    session: &mut Session,
    g: u32,
    frames: Vec<Frame>,
    device: &str,
    incarnation: &str,
) -> Result<Verified> {
    let (first, pieces) = frames.split_first().ok_or(Error::Invalid)?;
    check(first.kind == Some(Kind::Manifest))?;
    let mut cursor = manifest_head(g);
    let (sender, bytes) =
        session.open(&first.data, &cursor.aad(scope.handle, 2, first.id, 0, 1))?;
    check(sender == scope.owner)?;
    cursor.prev = hash(&first.data);
    let manifest: Manifest = decode(&bytes)?;
    let (info, descriptor, plain) = Archive::decrypt(scope, &manifest.key, pieces)?;
    drop(frames);
    check(info.r#gen == g && manifest.digest == descriptor)?;
    let (profile, members, serial, base) = restore(&plain, Some(device), incarnation)?;
    check(members[0].pin == scope.owner)?;
    session.verify_roster(
        profile,
        scope.owner,
        members.iter().map(|m| m.pin).collect(),
    )?;
    Ok(Verified {
        profile,
        info,
        descriptor,
        cursor,
        members,
        serial,
        base,
    })
}
impl Joiner {
    /// Download the approved Welcome and its matching archive. `Revoked` while
    /// the server does not know this device, `Waiting` until the owner has
    /// published them and `Missed` once another copy took their place. Safe to
    /// repeat.
    pub fn fetch(&mut self, relay: &Relay, cancel: &dyn Fn() -> bool) -> Result<()> {
        if !self.frames.is_empty() {
            return Ok(());
        }
        check(self.offer.scope.origin == relay.origin())?;
        if self.offer.profile == stream::Profile::Team16 {
            if cancel() {
                return Err(Error::Cancelled);
            }
            relay.require_team()?;
        }
        let g = self.offer.at.r#gen.checked_add(1).ok_or(Error::Limit)?;
        match download(relay, &self.access, g, ReadAccess::Device, cancel) {
            Ok((_, frames)) => {
                self.frames = frames;
                Ok(())
            }
            // The server says `paused` while this copy is on its way there, so
            // it holds a later one.
            Err(Error::Conflict) => Err(Error::Missed),
            Err(Error::Continuity) => Err(Error::Waiting),
            Err(other) => Err(other),
        }
    }
    /// Install only what this pairing approved. Show the verified identity
    /// to the custodian first, which binds one protected slot to it. A
    /// missed Welcome needs a fresh invitation.
    pub fn install(
        mut self,
        path: &Path,
        relay: &Relay,
        custodian: impl FnOnce(&State) -> Result<Box<dyn Protector>>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(Device, Workspace)> {
        self.fetch(relay, cancel)?;
        let scope = self.offer.scope;
        let g = self.offer.at.r#gen + 1;
        let mut frames = self.frames;
        let welcome = frames.pop().ok_or(Error::Invalid)?;
        check(welcome.kind == Some(Kind::Welcome))?;
        let (keys, mut session) =
            self.candidate
                .join(scope.handle, g, scope.owner, &welcome.data)?;
        let v = verify(&scope, &mut session, g, frames, &self.hello.device, &id())?;
        check(
            v.profile == self.offer.profile
                && v.base.workspace() == self.offer.workspace
                && v.info.prior == self.offer.at
                && v.members[0].slot == self.offer.slot
                && v.members[0].alias == self.offer.alias,
        )?;
        check(v.members.iter().any(|m| {
            m.device == self.hello.device
                && m.pin == keys.fingerprint()
                && m.slot == self.access.slot
                && m.alias == self.hello.alias
                && m.person == self.offer.person
                && m.digest == hash(&self.access.bearer)
                && m.label == self.hello.label
                && m.stamp.is_none()
        }))?;
        let mut r = Record {
            profile: v.profile,
            trash: Default::default(),
            scope,
            keys,
            access: self.access,
            signer: None,
            snapshot: session.save()?.into(),
            at: v.cursor,
            floor: Floor {
                r#gen: g,
                digest: v.descriptor,
            },
            base: Accepted::joined(&v.base)?,
            roster: v.members,
            serial: v.serial,
            seconds: v.info.seconds,
            pending: None,
            stage: None,
            owed: None,
            asked: false,
            stopped: false,
            lost: false,
            skipped: 0,
            skipped_handshakes: 0,
            paused: false,
            unlinked: false,
            retired: false,
        };
        if cancel() {
            return Err(Error::Cancelled);
        }
        let mut d = Device::new(custodian(&v.base)?)?;
        let w = d.install(path, &mut r, v.base)?;
        Ok((d, w))
    }
}

/// Isolated inspection of one signed checkpoint, possibly older than the latest
/// publication. Never includes the live tail or a usable sync identity.
pub struct Recovery {
    pub generation: u32,
    pub seconds: u64,
    pub gap: bool,
    state: State,
}
impl Recovery {
    pub fn name(&self) -> &str {
        self.state.name()
    }
    /// Keep it as a new local workspace. `named` learns its identity first.
    pub fn fork(self, path: &Path, named: impl FnOnce(&State) -> Result<()>) -> Result<Workspace> {
        Workspace::fork(path, &self.state, named)
    }
}
impl RecoveryKit {
    pub fn handle(&self) -> String {
        hex::encode(self.scope.handle)
    }
    /// Review an independent server's current copy directly, without exporting
    /// a portable archive. This does not fork the workspace or confer authority.
    pub fn retrieve_view(
        &self,
        relay: &Relay,
        ticket: &str,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Recovery> {
        let proof = ReadAccess::OperatorTicket(ticket);
        let (g, records) = self.read_archive(relay, self.floor.r#gen, proof, cancel)?;
        self.inspect_frames(records, Some(g))
    }
    /// The one server that can hold this kit's copy.
    pub fn relay(&self) -> Result<Relay> {
        Relay::at(&self.scope.origin)
    }
    /// Retrieve only the finalized signed descriptor and archive at a fixed generation.
    pub fn retrieve(
        &self,
        relay: &Relay,
        g: u32,
        ticket: &str,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        self.portable(relay, g, ReadAccess::OperatorTicket(ticket), cancel)
    }
    pub(crate) fn hosted_archive(
        &self,
        relay: &Relay,
        g: u32,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        self.portable(relay, g, ReadAccess::OwnerSession, cancel)
    }
    fn read_archive(
        &self,
        relay: &Relay,
        g: u32,
        proof: ReadAccess<'_>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<(u32, Vec<Frame>)> {
        check(relay.origin() == self.scope.origin && g >= self.floor.r#gen)?;
        download(relay, &Access::fresh(self.scope.handle)?, g, proof, cancel)
    }
    fn portable(
        &self,
        relay: &Relay,
        g: u32,
        proof: ReadAccess<'_>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        let (_, records) = self.read_archive(relay, g, proof, cancel)?;
        let archive = encode(&records)?;
        if archive.len() > ARCHIVE + FRAME {
            return Err(Error::Limit);
        }
        self.inspect_frames(records, Some(g))?;
        Ok(archive)
    }
    /// Use a protected portable encrypted copy. Inspect freshness before choosing to fork.
    pub fn inspect(&self, bytes: &[u8]) -> Result<Recovery> {
        if bytes.len() > ARCHIVE + FRAME {
            return Err(Error::Limit);
        }
        self.inspect_frames(decode(bytes)?, None)
    }
    fn inspect_frames(&self, frames: Vec<Frame>, expected: Option<u32>) -> Result<Recovery> {
        let (info, plain) = self.open(&frames)?;
        drop(frames);
        check(expected.is_none_or(|g| info.r#gen == g))?;
        let (_, members, _, state) = restore(&plain, None, &id())?;
        check(members[0].pin == self.scope.owner)?;
        Ok(Recovery {
            generation: info.r#gen,
            seconds: info.seconds,
            gap: info.r#gen > self.floor.r#gen.saturating_add(1),
            state,
        })
    }
}

impl Device {
    /// One ordinary pull-before-push run. Explicit pause override leaves the pause in place.
    pub fn sync(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        now: u64,
        once: bool,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Outcome> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        // Work held for a recipient review stops only sending. Reading goes on,
        // so an owner can still remove the device in question.
        match r.maintenance_ready(relay) {
            Err(Error::Paused) if once => {}
            other => other?,
        }
        let deadline = Instant::now() + Duration::from_secs(30);
        if cancel() {
            return Err(Error::Cancelled);
        }
        let mut calls = usize::from(relay.verify()?);
        let mut clock = relay.clock(now);
        let mut observed = None;
        let mut requested = false;
        let mut refused = None;
        loop {
            if cancel() {
                return Err(Error::Cancelled);
            }
            if calls >= 16 || Instant::now() >= deadline {
                return Ok(Outcome::More);
            }
            let g = r.at.r#gen;
            if observed.is_none() {
                let h = relay.send(&r.access, "head", json!({"gen":g}), &[], None)?;
                clock = relay.clock(now);
                calls += 1;
                if h.at.lacks(&r.at) {
                    return Err(Error::Continuity);
                }
                if h.pending.is_some() {
                    return Ok(Outcome::Held);
                }
                // Refused at a place where nobody wrote. Asking again changes nothing.
                if refused.take() == Some(h.at) {
                    return Err(Error::Conflict);
                }
                if h.at.r#gen > g {
                    return Ok(Outcome::Checkpoint {
                        generation: h.at.r#gen,
                    });
                }
                if clock.settle(&mut r.trash) {
                    self.flush(w, &mut r)?;
                }
                requested = h.cut_requested;
                observed = Some(h.at);
                continue;
            }
            let at = observed.ok_or(Error::Invalid)?;
            if r.at.head < at.head {
                self.pull(w, &mut r, relay, at, clock)?;
                calls += 1;
                continue;
            }
            let queue = w.sync_outbox()?;
            if queue.is_empty() {
                if r.pending.is_some() {
                    return Err(Error::Continuity);
                }
                return Ok(Outcome::Current {
                    generation: g,
                    position: r.at.head,
                    owner_cut_requested: requested || r.at.head >= 8192 || r.monthly(w, clock)?,
                });
            }
            if r.base.review {
                return Err(Error::Review);
            }
            if r.pending.as_ref().is_none_or(|p| p.frames.is_empty()) {
                r.reserve(&queue)?;
                self.flush(w, &mut r)?;
            }
            if cancel() {
                return Err(Error::Cancelled);
            }
            if Instant::now() >= deadline {
                return Ok(Outcome::More);
            }
            r.preview_ack(Some(w), &queue, clock)?;
            if cancel() {
                return Err(Error::Cancelled);
            }
            if Instant::now() >= deadline {
                return Ok(Outcome::More);
            }
            let frames = &r.pending.as_ref().ok_or(Error::Continuity)?.frames;
            let h = json!({"gen":g,"head":r.at.head,"prev":hex::encode(r.at.prev)});
            let reply = match relay.send(&r.access, "append", h, frames, None) {
                // Someone else wrote first. Read that, then send after it. The
                // preview above goes, the kept reservation stays.
                Err(Error::Conflict) => {
                    calls += 1;
                    refused = observed.take();
                    r = self.load(w)?;
                    continue;
                }
                // The owner is changing the group, or its room is used up.
                Err(Error::Waiting | Error::Limit) => return Ok(Outcome::Held),
                other => other?,
            };
            calls += 1;
            check(
                reply.at == stream::end(r.at, frames)?
                    && reply.headers == frames.iter().map(Frame::metadata).collect::<Vec<_>>(),
            )?;
            let acked = r.acknowledge(reply.at)?;
            self.reduce(w, &mut r, &acked, &[], now)?;
            requested |= reply.cut_requested;
            observed = Some(reply.at);
        }
    }
    /// Crossing an owner cut is a separate foreground operation. For unsent
    /// work require explicit review of the new recipients and preserved observations.
    pub fn adopt(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        g: u32,
        reviewed: bool,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        // A review before the download says nothing about later edits.
        let seen = w.sync_head()?;
        self.adopt_checked(w, relay, g, cancel, |review| {
            if reviewed && review.local_head == seen || review.unsent == 0 {
                Ok(())
            } else {
                Err(Error::Review)
            }
        })
    }

    /// Verify and replay locally, then ask for consent before changing either
    /// the protected slot or the database. The callback runs outside SQLite.
    pub fn adopt_checked(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        g: u32,
        cancel: &dyn Fn() -> bool,
        approve: impl FnOnce(&AdoptionReview) -> Result<()>,
    ) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.active(relay)?;
        let old = r.at.r#gen;
        if g <= old || g - old > r.profile.devices() as u32 || r.signer.is_some() {
            return Err(Error::Continuity);
        }
        let mut session = r.session()?;
        let mut expected = None;
        for epoch in old..g {
            if cancel() {
                return Err(Error::Cancelled);
            }
            let reply = relay.send(&r.access, "transitions", json!({"gen":epoch}), &[], None)?;
            let cut = reply.cut.ok_or(Error::Invalid)?;
            let [frame] = reply.frames.as_slice() else {
                return Err(Error::Invalid);
            };
            check(frame.id == cut && frame.kind.is_none() && reply.at.r#gen == epoch)?;
            if epoch == old && reply.at.lacks(&r.at) {
                return Err(Error::Continuity);
            }
            session.advance(
                &frame.data,
                &reply.at.aad(r.scope.handle, 3, cut, 0, 1),
                r.scope.owner,
            )?;
            expected = Some((reply.at, cut))
        }
        let (_, mut frames) = download(relay, &r.access, g, ReadAccess::Device, cancel)?;
        if frames.last().is_some_and(|f| f.kind == Some(Kind::Welcome)) {
            frames.pop();
        }
        let v = verify(
            &r.scope,
            &mut session,
            g,
            frames,
            w.device(),
            w.incarnation(),
        )?;
        check(
            expected == Some((v.info.prior, v.info.cut))
                && v.profile == r.profile
                && v.base.workspace() == w.workspace()
                && v.serial >= r.serial,
        )?;
        if g - old == 1 {
            check(v.info.previous == r.floor.digest)?
        }
        for next in &v.members {
            if let Some(old) = r.roster.iter().find(|m| m.pin == next.pin) {
                check(
                    next.device == old.device
                        && next.slot == old.slot
                        && next.person == old.person
                        && next.writer == old.writer
                        && next.alias == old.alias
                        && next.digest == old.digest,
                )?;
                // Something this device read or sent is missing in that copy.
                if !stream::monotone(&old.stamp, &next.stamp) {
                    return Err(Error::Continuity);
                }
            } else {
                check(next.writer >= r.serial)?;
            }
        }
        // Everything has arrived. Bind the review to what stands here now.
        // Later edits need a fresh one.
        let current = w.sync_head()?;
        let me = r.member(r.keys.fingerprint())?;
        let next = v
            .members
            .iter()
            .find(|m| m.pin == me.pin)
            .ok_or(Error::Revoked)?;
        // The roster pass checked every retained pin, including ours.
        // Only an advanced local stamp requires a reservation prefix read.
        let acked = if next.stamp != me.stamp {
            let p = r.pending.as_ref().ok_or(Error::Continuity)?;
            if next.stamp.as_ref() != Some(&p.stamp) {
                return Err(Error::Continuity);
            }
            p.verify(r.profile, &w.sync_outbox()?)?;
            p.ops.clone()
        } else {
            vec![]
        };
        let accepted = Accepted::joined(&v.base)?;
        let mut local = v.base;
        // Only a reservation is limited to one wire page. Local edits
        // beyond it retain their original acceptance order across the cut.
        // Some may be about an issue that this cut emptied from Trash.
        let mut unsent = vec![];
        let mut lost = vec![];
        w.sync_overlay(current, &acked, cancel, |event| {
            unsent.push(event.op().to_owned());
            if local.vanished(event) {
                lost.push(event.op().to_owned());
                return Ok(());
            }
            local.replay(
                &Context::local(&id(), v.info.seconds).authenticated(&me.person, &me.device),
                event,
            )
        })
        .map_err(|error| {
            if error.code() == "cancelled" {
                Error::Cancelled
            } else {
                error.into()
            }
        })?;
        let count = acked.len() as u64;
        if w.sync_head()? != current || w.sync_pending()? != unsent.len() as u64 + count {
            return Err(Error::Domain("stale"));
        }
        approve(&AdoptionReview {
            generation: g,
            previous: old,
            seconds: v.info.seconds,
            handle: hex::encode(r.scope.handle),
            local_head: current,
            unsent: (unsent.len() - lost.len()) as u64,
            acknowledged: count,
            members: r.bindings(&v.members),
        })?;
        if cancel() {
            return Err(Error::Cancelled);
        }
        if w.sync_head()? != current {
            return Err(Error::Domain("stale"));
        }
        // A reservation that came through is done. One that holds an edit
        // without a place can never be sent the way it was made.
        if !acked.is_empty() || r.pending.as_ref().is_some_and(|p| p.holds(&lost)) {
            r.pending = None
        }
        if let Some(p) = &mut r.pending {
            p.frames.clear()
        }
        r.floor = Floor {
            r#gen: g,
            digest: v.descriptor,
        };
        r.at = v.cursor;
        r.seconds = v.info.seconds;
        r.base = accepted;
        r.serial = v.serial;
        r.roster = v.members;
        r.snapshot = session.save()?.into();
        r.skipped = 0;
        r.skipped_handshakes = 0;
        self.commit_without(w, &mut r, (&acked, &lost), |s| {
            if s.head() != current {
                return Err(formola_core::Error::stale());
            }
            // What the person wrote there stays with them. An edit that goes
            // out may still lose a part, such as a sub-issue it restored.
            if !unsent.is_empty() {
                s.salvage(&local, &unsent)?;
            }
            s.adopt(local, &id())?;
            Ok(())
        })
    }
}
