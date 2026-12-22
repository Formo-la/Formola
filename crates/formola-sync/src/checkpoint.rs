//! Owner cut protocol. A pending Commit, an accepted Commit, and a sealed archive
//! have independent durable boundaries. Only the exact stored bytes can cross them.
use super::{
    device::{Accepted, Member, Record, Trash, observe},
    mls::{Keys, Rotation},
    recovery::{Archive, Floor, Scope, Signer},
    stream::Profile,
    wire::{Access, Frame, Head, Kind},
    *,
};
use formola_core::State;
use formola_store::Workspace;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

// A 32 MiB cut spans at least 64 pages. An active transfer may start
// partway through a 60-call slot window and cross two minute boundaries.
// Retry only an explicitly throttled page, once, after the full delay.
// Surface long waits, repeat throttles and unknown outcomes to the host.
pub(crate) fn transfer_page<T>(
    waits: &mut u8,
    cancel: &dyn Fn() -> bool,
    mut send: impl FnMut() -> Result<T>,
) -> Result<T> {
    if cancel() {
        return Err(Error::Cancelled);
    }
    match send() {
        Err(Error::Throttled(seconds @ 1..=60)) if *waits < 2 => {
            *waits += 1;
            let start = Instant::now();
            let minimum = Duration::from_secs(seconds);
            let delay = minimum + Duration::from_millis(1 + u64::from(random::<1>()?[0]));
            loop {
                if cancel() {
                    return Err(Error::Cancelled);
                }
                let elapsed = start.elapsed();
                if elapsed >= minimum + Duration::from_secs(1) {
                    return Err(Error::Throttled(seconds));
                }
                let Some(left) = delay.checked_sub(elapsed) else {
                    return send();
                };
                std::thread::sleep(left.min(Duration::from_millis(100)));
            }
        }
        other => other,
    }
}

#[derive(Serialize, Deserialize)]
enum Edit {
    None,
    Bind { slot: Id, name: String },
    Remove(String),
}
impl Edit {
    fn apply(
        &self,
        profile: Profile,
        roster: &[Member],
        s: &mut State,
    ) -> std::result::Result<(), formola_core::Error> {
        match self {
            Self::None => Ok(()),
            Self::Bind { slot, name } => {
                let m = roster
                    .iter()
                    .find(|m| m.slot == *slot)
                    .ok_or_else(formola_core::Error::stale)?;
                if profile == Profile::Team16 {
                    s.bind_team(&m.person, &m.device, name, m.writer)
                } else {
                    s.bind(&m.person, &m.device, name, m.writer)
                }
            }
            Self::Remove(device) => s.revoke(device),
        }
    }
}
#[derive(Serialize, Deserialize)]
struct Before {
    roster: Vec<Member>,
    serial: u64,
    recipient: String,
    version: u32,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Stage {
    eligible: Vec<String>,
    before: Option<Before>,
    prior: Head,
    cut: Id,
    seconds: u64,
    edit: Edit,
    commit: Option<Frame>,
    welcome: Option<Frame>,
    accepted: bool,
    pub rotated: bool,
    frames: Vec<Frame>,
    digest: Option<Hash>,
}
impl Stage {
    fn new(prior: Head, seconds: u64) -> Result<Self> {
        Ok(Self {
            eligible: vec![],
            before: None,
            prior,
            cut: random()?,
            seconds,
            edit: Edit::None,
            commit: None,
            welcome: None,
            accepted: prior.r#gen == 0,
            rotated: false,
            frames: vec![],
            digest: None,
        })
    }
}
pub(crate) fn manifest_head(g: u32) -> Head {
    Head {
        r#gen: g,
        head: 0,
        prev: [0; 32],
    }
}
fn snapshot(r: &Record, w: Option<&Workspace>) -> Result<Zeroizing<Vec<u8>>> {
    snapshot_state(r, &r.base.checkpoint_state(w)?)
}
fn snapshot_state(r: &Record, base: &State) -> Result<Zeroizing<Vec<u8>>> {
    let state = Zeroizing::new(serde_json::to_vec(&base.checkpoint()).map_err(|_| Error::Invalid)?);
    let json = serde_bytes::Bytes::new(&state);
    let data = Zeroizing::new(match r.profile {
        Profile::Legacy => encode(&(2u8, &r.roster, r.serial, json))?,
        Profile::Packed => encode(&(3u8, &r.roster, r.serial, json, &r.trash))?,
        Profile::Team16 => encode(&(4u8, &r.roster, r.serial, json, &r.trash))?,
    });
    fits(data.len())?;
    Ok(data)
}
fn fits(bytes: usize) -> Result<()> {
    if bytes + FRAME * 3 > ARCHIVE {
        return Err(Error::Large);
    }
    Ok(())
}
/// Ask before a server keeps a place for this workspace.
pub(crate) fn publishable(w: &Workspace) -> Result<()> {
    let state = serde_json::to_vec(&w.state()?.checkpoint()).map_err(|_| Error::Invalid)?;
    fits(Zeroizing::new(state).len())
}
#[cfg(test)]
thread_local! {
    pub(crate) static RESTORES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}
pub(crate) fn restore(
    bytes: &[u8],
    device: Option<&str>,
    incarnation: &str,
) -> Result<(Profile, Vec<Member>, u64, State)> {
    #[cfg(test)]
    RESTORES.set(RESTORES.get() + 1);
    let (profile, members, serial, json, trash) = match bytes {
        [0x84, 2, ..] => {
            let (_, roster, serial, json): (u8, Vec<Member>, u64, serde_bytes::ByteBuf) =
                decode(bytes)?;
            (Profile::Legacy, roster, serial, json, None)
        }
        [0x85, version @ (3 | 4), ..] => {
            let (_, roster, serial, json, trash): (
                u8,
                Vec<Member>,
                u64,
                serde_bytes::ByteBuf,
                Trash,
            ) = decode(bytes)?;
            (
                if *version == 4 {
                    Profile::Team16
                } else {
                    Profile::Packed
                },
                roster,
                serial,
                json,
                Some(trash),
            )
        }
        _ => return Err(Error::Incompatible),
    };
    let json = Zeroizing::new(json.into_vec());
    check((1..=profile.devices()).contains(&members.len()) && members[0].writer == 0)?;
    for (i, m) in members.iter().enumerate() {
        check(
            m.writer < serial
                && members[..i].iter().all(|o| {
                    o.slot != m.slot
                        && o.device != m.device
                        && o.pin != m.pin
                        && o.writer != m.writer
                        && o.digest != m.digest
                }),
        )?;
    }
    let s: Value = serde_json::from_slice(&json).map_err(|_| Error::Invalid)?;
    drop(json);
    // The domain and MLS roster must agree for every device, not only this reader.
    check(
        s["owner"] == members[0].device
            && s["bindings"]
                .as_object()
                .is_some_and(|b| b.len() == members.len())
            && members.iter().all(|m| {
                s["bindings"][&m.device] == json!([m.person, m.writer])
                    && m.stamp.as_ref().is_none_or(stream::Stamp::valid)
            })
            && s["ordinals"].as_object().is_some_and(|o| {
                o.keys()
                    .all(|k| k.parse::<u64>().is_ok_and(|id| id < serial))
            }),
    )?;
    let join = if profile == Profile::Team16 {
        State::join_team
    } else {
        State::join_owned
    };
    let state = join(s, device.unwrap_or(&members[0].device), incarnation)?;
    if let Some(ledger) = trash {
        check(ledger.keys().eq(state.deleted_ops().iter()))?;
    }
    Ok((profile, members, serial, state))
}
fn archive(r: &mut Record, data: Zeroizing<Vec<u8>>) -> Result<()> {
    let stage = r.stage.as_ref().ok_or(Error::Conflict)?;
    check(stage.accepted && stage.digest.is_none() && stage.frames.is_empty())?;
    let signer = r.owner()?;
    let mut session = r.session()?;
    session.verify_roster(
        r.profile,
        r.scope.owner,
        r.roster.iter().map(|m| m.pin).collect(),
    )?;
    let info = Archive::new(
        r.scope.clone(),
        stage.prior,
        r.floor.digest,
        stage.cut,
        stage.seconds,
        signer.version,
    )?;
    let (manifest, mut frames) = info.encrypt(signer, &data)?;
    drop(data);
    let id = random()?;
    let data = session.seal(&encode(&manifest)?, r.at.aad(r.scope.handle, 2, id, 0, 1))?;
    frames.insert(
        0,
        Frame {
            id,
            data,
            kind: Some(Kind::Manifest),
        },
    );
    if let Some(w) = &stage.welcome {
        frames.push(w.clone())
    }
    if frames.len() > 512 || frames.iter().map(|f| f.data.len()).sum::<usize>() > ARCHIVE {
        return Err(Error::Large);
    }
    r.snapshot = session.save()?.into();
    let stage = r.stage.as_mut().ok_or(Error::Conflict)?;
    stage.digest = Some(manifest.digest);
    stage.frames = frames;
    Ok(())
}

fn check_saved(r: &Record, kit: &RecoveryKit, w: Option<&Workspace>) -> Result<()> {
    let stage = r.stage.as_ref().ok_or(Error::Conflict)?;
    let n = stage.frames.len() - usize::from(stage.welcome.is_some());
    let (info, plain) = kit.open(&stage.frames[1..n])?;
    check(
        stage.cut == info.cut
            && r.scope == kit.scope
            && r.at.r#gen == info.r#gen
            && stage.digest == Some(kit.floor.digest)
            && kit.floor.r#gen == info.r#gen
            && *plain == *snapshot(r, w)?,
    )
}

/// What a new group starts with beyond its server.
#[derive(Default)]
pub struct Setup<'a> {
    /// How other devices name this one. Encrypted, never a server value.
    pub label: Option<&'a str>,
    /// Up to sixteen devices, on an independent server that offers it.
    pub team: bool,
    /// This owner's earlier group, after it was retired or never began.
    pub previous: Option<&'a mut Device>,
}
/// Initial no-traffic preparation. Keep this object local until the kit has been
/// independently saved. Never initialize from a local sample or an existing slot.
pub struct Enrollment {
    record: Record,
    again: bool,
}
impl Enrollment {
    pub fn prepare(
        w: &Workspace,
        relay: &Relay,
        alias: Option<Id>,
        seconds: u64,
    ) -> Result<(Self, RecoveryKit)> {
        let access = Access::fresh(random()?)?;
        Self::prepare_group(w, relay, access, alias, seconds, Setup::default())
    }
    /// A new group on an independent server. For the larger group check the
    /// server first, without disclosing any membership or allocating state.
    pub fn prepare_with(
        w: &Workspace,
        relay: &Relay,
        seconds: u64,
        setup: Setup<'_>,
    ) -> Result<(Self, RecoveryKit)> {
        let access = Access::fresh(random()?)?;
        Self::prepare_group(w, relay, access, None, seconds, setup)
    }
    pub(crate) fn prepare_group(
        w: &Workspace,
        relay: &Relay,
        access: Access,
        alias: Option<Id>,
        seconds: u64,
        setup: Setup<'_>,
    ) -> Result<(Self, RecoveryKit)> {
        let profile = if setup.team {
            relay.require_team()?;
            Profile::Team16
        } else {
            Profile::Packed
        };
        setup.label.map_or(Ok(()), readable)?;
        let _lock = crate::SyncLease::take(w)?;
        let mut base = w.state()?;
        let person = base.person().to_string();
        let device = base.device().to_string();
        let again = setup.previous.is_some();
        let serial = if let Some(old) = setup.previous {
            old.load(w)?.ended()?;
            base.regroup()?
        } else {
            if w.sync_record()?.0 != 0 {
                return Err(Error::Conflict);
            }
            base.bind(&person, &device, "Owner", 0)?;
            1
        };
        let keys = Keys::generate()?;
        let (signer, secret) = Signer::new()?;
        let scope = Scope {
            origin: relay.origin().into(),
            handle: access.handle,
            owner: keys.fingerprint(),
            verifier: signer.verifier()?,
        };
        let snapshot = keys.create(access.handle)?.save()?.into();
        let owner = Member {
            pin: scope.owner,
            device,
            person,
            writer: 0,
            slot: access.slot,
            alias: alias.unwrap_or(access.slot),
            digest: hash(&access.bearer),
            stamp: None,
            label: setup.label.map(str::to_owned),
        };
        let mut trash = Trash::new();
        observe(&mut trash, &base, seconds);
        let mut record = Record {
            profile,
            trash,
            scope,
            access,
            keys,
            signer: Some(signer),
            snapshot,
            at: manifest_head(1),
            floor: Floor {
                r#gen: 0,
                digest: [0; 32],
            },
            roster: vec![owner],
            serial,
            seconds,
            base: Accepted::default(),
            pending: None,
            stage: Some(Stage::new(manifest_head(0), seconds)?),
            skipped: 0,
            skipped_handshakes: 0,
            paused: false,
            unlinked: false,
            retired: false,
        };
        // Both representations start from this checked local snapshot.
        // Confirmation independently reopens the archive and reconstructs
        // the projection from accepted rows before installing either.
        let data = snapshot_state(&record, &base)?;
        record.base = Accepted::new(base)?;
        archive(&mut record, data)?;
        let digest = record
            .stage
            .as_ref()
            .and_then(|s| s.digest)
            .ok_or(Error::Invalid)?;
        let kit = RecoveryKit::new(record.scope.clone(), Floor { r#gen: 1, digest }, 1, secret);
        Ok((Self { record, again }, kit))
    }
    pub fn handle(&self) -> String {
        hex::encode(self.record.scope.handle)
    }
    /// Confirm by opening the exact prepared archive using bytes read back from protected media.
    pub fn confirm(
        self,
        w: &mut Workspace,
        saved: &[u8],
        protector: Box<dyn Protector>,
    ) -> Result<Device> {
        self.begin(w, saved, || Device::new(protector))
    }
    /// As [Self::confirm], in the slot an interrupted first attempt already
    /// used. Only for a workspace that never stored an enrollment.
    pub fn confirm_again(
        self,
        w: &mut Workspace,
        saved: &[u8],
        protector: Box<dyn Protector>,
    ) -> Result<Device> {
        self.begin(w, saved, || Device::unstored(protector))
    }
    fn begin(
        self,
        w: &mut Workspace,
        saved: &[u8],
        slot: impl FnOnce() -> Result<Device>,
    ) -> Result<Device> {
        let _lock = crate::SyncLease::take(w)?;
        check(!self.again)?;
        let mut r = self.record;
        let h = Self::saved(w, &r, saved)?;
        if w.sync_record()?.0 != 0 {
            return Err(Error::Conflict);
        }
        let mut d = slot()?;
        d.commit(w, &mut r, &[], |s| {
            if s.head() != h.head() {
                return Err(formola_core::Error::stale());
            }
            s.bind(h.person(), h.device(), "Owner", 0)
        })?;
        Ok(d)
    }
    /// As [Self::confirm], in the protected slot of the group that ended.
    /// Until this commits the earlier record stays exactly as it was.
    pub fn replace(self, w: &mut Workspace, saved: &[u8], device: &mut Device) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        check(self.again)?;
        let mut r = self.record;
        let head = Self::saved(w, &r, saved)?.head();
        device.load(w)?.ended()?;
        device.restart(w, &mut r, head)
    }
    // Saving a kit can take minutes. Reject a stale preview before touching
    // the protector. The transaction still fences edits after this preflight.
    fn saved(w: &Workspace, r: &Record, saved: &[u8]) -> Result<formola_core::Segment> {
        check_saved(r, &RecoveryKit::import(saved)?, None)?;
        let h = r.base.header()?;
        check(
            w.incarnation() == h.incarnation()
                && w.device() == h.device()
                && w.workspace() == h.workspace(),
        )?;
        if w.sync_head()? != h.head() {
            return Err(Error::Conflict);
        }
        Ok(h)
    }
}

pub enum Change {
    Refresh,
    Add(Box<Admission>),
    Remove(String),
}
impl From<Admission> for Change {
    fn from(v: Admission) -> Self {
        Self::Add(Box::new(v))
    }
}
fn proposal(
    r: &mut Record,
    w: Option<&Workspace>,
    action: Change,
    seconds: u64,
    rotate: bool,
    overlay: bool,
) -> Result<Option<RecoveryKit>> {
    let mut session = r.session()?;
    let mut stage = Stage::new(r.at, seconds)?;
    stage.before = Some(Before {
        roster: r.roster.clone(),
        serial: r.serial,
        recipient: r.owner()?.recipient.clone(),
        version: r.owner()?.version,
    });
    let intent = match &action {
        Change::Refresh => Rotation::Refresh,
        Change::Remove(device) => {
            let i = r
                .roster
                .iter()
                .position(|m| m.device == *device)
                .ok_or(Error::Invalid)?;
            check(i > 0)?;
            let old = r.roster.remove(i);
            stage.edit = Edit::Remove(device.clone());
            Rotation::Remove(old.pin)
        }
        Change::Add(pair) => {
            if pair.deadline <= Instant::now() {
                return Err(Error::Expired);
            }
            if r.roster.len() >= r.profile.devices() {
                return Err(Error::Limit);
            }
            let (offer, hello) = (&pair.offer, &pair.hello);
            check(
                offer.profile == r.profile
                    && offer.scope == r.scope
                    && offer.workspace == r.base.header()?.workspace()
                    && offer.at == r.at
                    && offer.slot == r.access.slot
                    && offer.alias == r.roster[0].alias
                    && hello.origin == r.scope.origin,
            )?;
            hello.label.as_deref().map_or(Ok(()), readable)?;
            let pin = mls::package_pin(&hello.package)?;
            let hosted = r.hosted();
            for m in &r.roster {
                check(
                    m.pin != pin
                        && m.device != hello.device
                        && m.slot != hello.slot
                        && m.digest != hello.digest,
                )?;
                if hosted && m.person == offer.person {
                    check(m.alias == hello.alias)?
                }
            }
            r.roster.push(Member {
                pin,
                device: hello.device.clone(),
                person: offer.person.clone(),
                writer: r.serial,
                slot: hello.slot,
                alias: hello.alias,
                digest: hello.digest,
                stamp: None,
                label: hello.label.clone(),
            });
            r.serial = r.serial.checked_add(1).ok_or(Error::Limit)?;
            stage.edit = Edit::Bind {
                slot: hello.slot,
                name: offer.name.clone(),
            };
            Rotation::Add(&hello.package)
        }
    };
    let mut preview = r.base.checkpoint_state(w)?;
    if !overlay {
        stage.eligible = r.eligible(seconds).cloned().collect();
    }
    preview.purge_checkpoint(&stage.eligible)?;
    stage.edit.apply(r.profile, &r.roster, &mut preview)?;
    snapshot_state(r, &preview)?;
    drop(preview);
    let (data, welcome) = session.propose(intent, r.at.aad(r.scope.handle, 3, stage.cut, 0, 1))?;
    if data.len() > FRAME || welcome.as_ref().is_some_and(|w| w.len() > FRAME) {
        return Err(Error::Limit);
    }
    stage.commit = Some(Frame {
        id: stage.cut,
        kind: None,
        data,
    });
    if let Some(data) = welcome {
        stage.welcome = Some(Frame {
            id: random()?,
            kind: Some(Kind::Welcome),
            data,
        })
    }
    r.snapshot = session.save()?.into();
    stage.rotated = rotate;
    r.stage = Some(stage);
    if rotate {
        let signer = r.signer.as_mut().ok_or(Error::Authentication)?;
        let secret = signer.rotate()?;
        Ok(Some(RecoveryKit::new(
            r.scope.clone(),
            r.floor.clone(),
            signer.version,
            secret,
        )))
    } else {
        Ok(None)
    }
}
fn cut_header(prior: Head, cut: &str) -> Value {
    json!({"gen":prior.r#gen,"head":prior.head,"prev":hex::encode(prior.prev),"cut":cut})
}
impl Device {
    pub fn head(&mut self, w: &Workspace) -> Result<(u32, u32)> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        Ok((r.floor.r#gen, r.at.head))
    }
    /// Check the supplied copy against this device's protected owner identity
    /// and signed floor. Only update the in-memory copy. This cannot establish
    /// remote availability or the presence of an independent backup.
    pub fn check_kit(&mut self, w: &Workspace, kit: &mut RecoveryKit) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        if r.floor.r#gen == 0 || r.stage.is_some() || r.retired {
            return Err(Error::Conflict);
        }
        let signer = r.owner()?;
        kit.matches(&r.scope, signer)?;
        kit.advance(&signer.receipt(&r.scope, &r.floor)?)
    }
    pub fn receipt(&mut self, w: &Workspace) -> Result<Vec<u8>> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        if r.floor.r#gen == 0 || r.stage.is_some() {
            return Err(Error::Conflict);
        }
        r.owner()?.receipt(&r.scope, &r.floor)
    }
    /// Stage exactly one owner-authorized change. If rotating, independently
    /// persist the returned provisional kit before calling publish.
    pub fn prepare(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        action: Change,
        seconds: u64,
        rotate: bool,
    ) -> Result<Option<RecoveryKit>> {
        self.prepare_checked(w, relay, action, seconds, rotate, |_| Ok(()))
    }
    /// For process hosts, save and verify the new provisional kit before
    /// committing its public recipient. Losing the worker during save must
    /// not strand a device with an unrecoverable pending rotation.
    pub fn prepare_checked(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        action: Change,
        seconds: u64,
        rotate: bool,
        save: impl FnOnce(&RecoveryKit) -> Result<()>,
    ) -> Result<Option<RecoveryKit>> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        // Allow owner maintenance, especially removal, while unsent
        // work is held. Maintenance never authorizes the local overlay.
        r.maintenance_ready(relay)?;
        r.owner()?;
        let overlay = w.sync_pending()? > 0 || r.pending.is_some();
        if overlay && matches!(action, Change::Add(_)) {
            return Err(Error::Conflict);
        }
        if r.at.r#gen == u32::MAX || r.skipped_handshakes >= 256 {
            return Err(Error::Limit);
        }
        let g = json!({"gen":r.at.r#gen});
        let mut head = relay.send(&r.access, "head", g.clone(), &[], None)?;
        if head.at != r.at || head.pending.is_some() {
            return Err(Error::Conflict);
        }
        for _ in 0..12 {
            if !head.cleanup {
                break;
            }
            head = relay.send(&r.access, "cleanup", g.clone(), &[], None)?;
        }
        if head.cleanup {
            return Err(Error::Limit);
        }
        let kit = proposal(&mut r, Some(w), action, seconds, rotate, overlay)?;
        if let Some(kit) = &kit {
            save(kit)?;
        }
        self.flush(w, &mut r)?;
        Ok(kit)
    }

    fn accept(&mut self, w: &mut Workspace, r: &mut Record, relay: &Relay) -> Result<()> {
        let stage = r.stage.as_ref().ok_or(Error::Invalid)?;
        let cut = hex::encode(stage.cut);
        let mut h = cut_header(stage.prior, &cut);
        let head = relay.send(&r.access, "head", json!({"gen":r.at.r#gen}), &[], None)?;
        if head.pending.is_none()
            && head.at.r#gen == stage.prior.r#gen
            && head.at.head > stage.prior.head
        {
            // Only an authenticated successor at this same predecessor can
            // rule out the prepared transition. Preserve the burned handshake.
            let page = relay.send(
                &r.access,
                "read",
                json!({"gen":r.at.r#gen,"head":r.at.head}),
                &[],
                None,
            )?;
            check(
                page.at == stream::end(r.at, &page.frames)?
                    && page.at.head <= head.at.head
                    && (page.at.head != head.at.head || page.at == head.at),
            )?;
            let stage = r.stage.take().ok_or(Error::Continuity)?;
            let before = stage.before.ok_or(Error::Continuity)?;
            r.roster = before.roster;
            r.serial = before.serial;
            let signer = r.signer.as_mut().ok_or(Error::Continuity)?;
            signer.recipient = before.recipient;
            signer.version = before.version;
            let mut session = r.session()?;
            session.abandon()?;
            r.snapshot = session.save()?.into();
            r.skipped_handshakes += 1;
            if r.skipped_handshakes > 256 {
                return Err(Error::Review);
            }
            let (acked, events) =
                r.receive(Some(w), &page.frames, &w.sync_outbox()?, stage.seconds)?;
            self.reduce(w, r, &acked, &events, stage.seconds)?;
            return Err(Error::Conflict);
        }
        if head.at != stage.prior {
            return Err(Error::Conflict);
        }
        // Validate both accepted trees before changing the remote group.
        // A checkpoint preview alone omits the private event journal.
        let mut base = r.base.state(Some(w))?;
        if let Some(id) = head.pending {
            check(id == cut)?
        } else {
            let pause = relay.send(&r.access, "pause", h.clone(), &[], None)?;
            check(pause.at == stage.prior)?;
        }
        h["roster"]=Value::Array(r.roster.iter().map(|m|json!({"slot":hex::encode(m.slot),"alias":hex::encode(m.alias),"digest":hex::encode(m.digest)})).collect());
        let commit = stage.commit.as_ref().ok_or(Error::Invalid)?;
        let response = relay.send(
            &r.access,
            "transition",
            h,
            std::slice::from_ref(commit),
            None,
        )?;
        check(response.pending == Some(cut) && response.at == stage.prior)?;
        let mut session = r.session()?;
        session.accept()?;
        session.verify_roster(
            r.profile,
            r.scope.owner,
            r.roster.iter().map(|m| m.pin).collect(),
        )?;
        r.snapshot = session.save()?.into();
        r.at = manifest_head(r.at.r#gen.checked_add(1).ok_or(Error::Limit)?);
        r.skipped = 0;
        r.skipped_handshakes = 0;
        if let Some(p) = &mut r.pending {
            p.frames.clear()
        }
        let stage = r.stage.as_mut().ok_or(Error::Invalid)?;
        stage.before = None;
        stage.accepted = true;
        stage.commit = None;
        let edit = std::mem::replace(&mut stage.edit, Edit::None);
        let seconds = stage.seconds;
        let mut eligible = std::mem::take(&mut stage.eligible);
        // A local restore can race an already prepared cut. Recheck the overlay
        // and fence a later write at the same transaction that installs the cut.
        let checked_head = if eligible.is_empty() {
            None
        } else {
            let head = w.sync_head()?;
            if w.sync_pending()? != 0 {
                eligible.clear();
                None
            } else {
                Some(head)
            }
        };
        base.purge_checkpoint(&eligible)?;
        edit.apply(r.profile, &r.roster, &mut base)?;
        base.validate()?;
        observe(&mut r.trash, &base, seconds);
        r.base.replace(base)?;
        let roster = r.roster.clone();
        let profile = r.profile;
        self.commit(w, r, &[], |s| {
            if checked_head.is_some_and(|head| head != s.head()) {
                return Err(formola_core::Error::stale());
            }
            s.purge_checkpoint(&eligible)?;
            edit.apply(profile, &roster, s)
        })
    }
    /// Progress or retry an activation or a later cut. On a rotation, read back
    /// the provisional kit. Return its new independently verifiable publication receipt.
    pub fn publish(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        ticket: Option<&str>,
        rotated: Option<&[u8]>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.destination(relay)?;
        r.owner()?;
        if r.paused {
            return Err(Error::Paused);
        }
        if cancel() {
            return Err(Error::Cancelled);
        }
        let stage = r.stage.as_ref().ok_or(Error::Conflict)?;
        let saved = if stage.rotated {
            let k = RecoveryKit::import(rotated.ok_or(Error::Review)?)?;
            k.matches(&r.scope, r.owner()?)?;
            Some(k)
        } else {
            None
        };
        if !stage.accepted {
            self.accept(w, &mut r, relay)?;
        }
        if r.stage.as_ref().is_none_or(|s| s.digest.is_none()) {
            let data = snapshot(&r, Some(w))?;
            archive(&mut r, data)?;
            self.flush(w, &mut r)?;
        }
        let stage = r.stage.as_ref().ok_or(Error::Invalid)?;
        let cut = hex::encode(stage.cut);
        let digest = stage.digest.ok_or(Error::Continuity)?;
        if let Some(mut k) = saved {
            k.floor = Floor {
                r#gen: r.at.r#gen,
                digest,
            };
            check_saved(&r, &k, Some(w))?;
        }
        let g = r.at.r#gen;
        let query = json!({"gen":g});
        let activation = if r.profile == Profile::Team16 {
            relay.require_team()?;
            "activate-team16"
        } else {
            "activate"
        };
        let current = relay.send(&r.access, "head", query.clone(), &[], None);
        let head = match current {
            Err(Error::Revoked | Error::Continuity) if g == 1 => relay.send(
                &r.access,
                activation,
                json!({"gen":g,"cut":cut}),
                &[],
                Some(ticket.ok_or(Error::Authentication)?),
            )?,
            other => other?,
        };
        if head.at.r#gen != g {
            check(head.pending == Some(cut.clone()) && head.at.r#gen == g - 1)?;
            let mut index = 0;
            let mut waits = 0;
            while index < stage.frames.len() {
                let mut end = index;
                let mut size = 0;
                for frame in stage.frames[index..].iter().take(64) {
                    size += frame.data.len();
                    if size > PAGE {
                        break;
                    }
                    end += 1;
                }
                if end == index {
                    return Err(Error::Limit);
                }
                let reply = transfer_page(&mut waits, cancel, || {
                    relay.send(
                        &r.access,
                        "stage",
                        json!({"gen":g,"cut":cut,"index":index}),
                        &stage.frames[index..end],
                        None,
                    )
                })?;
                check(reply.pending.as_deref() == Some(&cut))?;
                index = end;
            }
            if cancel() {
                return Err(Error::Cancelled);
            }
            let reply = relay.send(
                &r.access,
                "publish",
                json!({"gen":g,"cut":cut,"total":stage.frames.len()}),
                &[],
                None,
            )?;
            check(reply.at.r#gen == g && reply.published.as_deref() == Some(&cut))?;
        }
        let head = relay.send(&r.access, "head", query, &[], None)?;
        r.at.prev = hash(&stage.frames[0].data);
        check(
            head.at.r#gen == g
                && head.published.as_deref() == Some(&cut)
                && (head.at.head != 0 || head.at.prev == r.at.prev),
        )?;
        r.floor = Floor { r#gen: g, digest };
        r.seconds = stage.seconds;
        let expanded = stage.welcome.is_some();
        r.stage = None;
        if expanded {
            // An ordinary writer may have appended since the Add preview.
            // Persist a hold with publication, or prove the queue was empty
            // at the same local head when the final control commits. A stale
            // decision leaves the staged cut durable for exact publish retry.
            let head = w.sync_head()?;
            r.base.review = w.sync_pending()? != 0;
            self.flush_review(w, &mut r, head)?;
        } else {
            self.flush(w, &mut r)?;
        }
        r.owner()?.receipt(&r.scope, &r.floor)
    }
    pub fn retire(&mut self, w: &mut Workspace, relay: &Relay) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.destination(relay)?;
        r.owner()?;
        relay.send(&r.access, "retire", json!({"gen":r.at.r#gen}), &[], None)?;
        r.retired = true;
        self.flush(w, &mut r)
    }
}

impl Record {
    pub fn active_roster(&self) -> &[Member] {
        self.stage
            .as_ref()
            .and_then(|s| s.before.as_ref())
            .map_or(&self.roster, |b| &b.roster)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_copy_holds_the_archive_with_its_own_frames() {
        let most = ARCHIVE - FRAME * 3;
        assert_eq!(fits(most), Ok(()));
        assert_eq!(fits(most + 1), Err(Error::Large));
    }

    #[test]
    fn only_short_explicit_throttles_can_resume_a_checkpoint_page() {
        let mut waits = 0;
        for fault in [
            Error::Unknown,
            Error::Offline,
            Error::Throttled(0),
            Error::Throttled(61),
        ] {
            let mut calls = 0;
            assert_eq!(
                transfer_page(&mut waits, &|| false, || {
                    calls += 1;
                    Err::<(), _>(fault)
                }),
                Err(fault)
            );
            assert_eq!((waits, calls), (0, 1));
        }
        // Cancellation during a server-requested delay prevents redispatch.
        let sent = std::cell::Cell::new(false);
        assert_eq!(
            transfer_page(&mut waits, &|| sent.get(), || {
                assert!(!sent.replace(true));
                Err::<(), _>(Error::Throttled(60))
            }),
            Err(Error::Cancelled)
        );
        assert_eq!(waits, 1);
        waits = 2;
        assert_eq!(
            transfer_page(&mut waits, &|| false, || Err::<(), _>(Error::Throttled(1))),
            Err(Error::Throttled(1))
        );
    }

    #[test]
    #[ignore = "Uses a real one-second foreground retry delay"]
    fn wait_before_retrying_the_same_page_once() {
        let mut waits = 0;
        let mut calls = 0;
        let start = Instant::now();
        let reply = transfer_page(&mut waits, &|| false, || {
            calls += 1;
            if calls == 1 {
                Err(Error::Throttled(1))
            } else {
                Ok(7)
            }
        });
        assert_eq!((reply, waits, calls), (Ok(7), 1, 2));
        assert!(start.elapsed() >= Duration::from_millis(1001));
    }

    #[test]
    fn all_roster_bindings_and_recovery_ledger_are_checked() -> Result<()> {
        let dir = tempfile::tempdir().unwrap();
        let w = Workspace::create(&dir.path().join("scope.db"), "Synthetic")?;
        let relay = Relay::loopback(1234);
        let (enroll, kit) = Enrollment::prepare(&w, &relay, None, 10)?;
        let mut r = enroll.record;
        check_saved(&r, &kit, None)?;
        let mut guest = Member {
            pin: random()?,
            slot: random()?,
            alias: random()?,
            digest: random()?,
            person: id(),
            device: id(),
            writer: 1,
            stamp: None,
            label: Some("Second Mac".into()),
        };
        let mut base = r.base.state(None)?;
        base.bind(&guest.person, &guest.device, "Test", 1)?;
        r.base = Accepted::new(base)?;
        // Changing only the accepted rows must break independent readback.
        assert!(matches!(
            check_saved(&r, &kit, None),
            Err(Error::Authentication)
        ));
        r.roster.push(guest.clone());
        r.serial = 2;
        let new = snapshot(&r, None)?;
        let (format, _, _, _) = restore(&new, None, &id())?;
        assert!(format == Profile::Packed);
        assert!(decode::<(u8, Vec<Member>, u64, serde_bytes::ByteBuf)>(&new).is_err());
        assert!(decode::<Record>(&encode(&(2u8, &r))?).is_err());
        r.profile = Profile::Legacy;
        let old = snapshot(&r, None)?;
        assert!(restore(&old, None, &id())?.0.legacy());
        assert!(decode::<Record>(&encode(&r)?)?.profile.legacy());
        for profile in [Profile::Legacy, Profile::Packed, Profile::Team16] {
            r.profile = profile;
            r.roster[1].person = r.roster[0].person.clone();
            assert!(matches!(
                restore(&snapshot(&r, None)?, None, &id()),
                Err(Error::Authentication)
            ));
            r.roster[1] = guest.clone();
            r.roster.swap(0, 1);
            assert!(restore(&snapshot(&r, None)?, None, &id()).is_err());
            r.roster.swap(0, 1);
            r.roster.pop();
            assert!(restore(&snapshot(&r, None)?, None, &id()).is_err());
            r.roster.push(guest.clone());
        }
        r.trash.insert(id(), 10);
        assert!(matches!(
            restore(&snapshot(&r, None)?, None, &id()),
            Err(Error::Authentication)
        ));
        guest.writer = 2;
        r.roster[1] = guest;
        r.trash.clear();
        r.serial = 3;
        assert!(matches!(
            restore(&snapshot(&r, None)?, None, &id()),
            Err(Error::Authentication)
        ));
        Ok(())
    }
}
