//! Owner cut protocol. A pending Commit, an accepted Commit, and a sealed archive
//! have independent durable boundaries. Only the exact stored bytes can cross them.
use super::{
    clock::Clock,
    device::{Accepted, Member, Record, Trash, observe},
    mls::{Keys, Rotation},
    recovery::{Archive, Floor, Scope, Signer},
    stream::Profile,
    wire::{Access, Frame, Head, Kind, Reply},
    *,
};
use formola_core::State;
use formola_store::Workspace;
use serde_json::{Value, json};
use std::time::{Duration, Instant};
use zeroize::Zeroizing;

/// In place of a cut, `pause` with this gives up the one before for good.
const NO_CUT: &str = "00000000000000000000000000000000";
/// How long a new device waits for its owner to let it in, in seconds.
const PATIENCE: u64 = 600;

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
    Remove(Vec<String>),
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
            Self::Remove(devices) => devices.iter().try_for_each(|device| s.revoke(device)),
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
/// Who a cut brings in or takes out. Named until the cut is published, since
/// nobody else follows it before then.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) enum Moved {
    In(Box<Member>),
    Out(Vec<Member>),
}
/// A decision of the owner that outlives the cut made for it. Other edits can
/// take the place that cut was made for. Then it is made again behind them.
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Owed {
    remove: Vec<String>,
    /// Recipient and version of the recovery key the person has saved.
    key: Option<(String, u32)>,
}
impl Owed {
    pub fn removes(&self, device: &str) -> bool {
        self.remove.iter().any(|out| out == device)
    }
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Stage {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    reply: Option<crate::request::Reply>,
    eligible: Vec<String>,
    before: Option<Before>,
    prior: Head,
    cut: Id,
    seconds: u64,
    edit: Edit,
    commit: Option<Frame>,
    welcome: Option<Frame>,
    accepted: bool,
    /// Recipient and version of the key that a new one takes the place of. It
    /// opens the copy on the server until this one is published.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    replaced: Option<(String, u32)>,
    pub rotated: bool,
    pub moved: Option<Moved>,
    frames: Vec<Frame>,
    digest: Option<Hash>,
}
impl Stage {
    fn new(prior: Head, seconds: u64) -> Result<Self> {
        Ok(Self {
            reply: None,
            eligible: vec![],
            before: None,
            prior,
            cut: random()?,
            seconds,
            edit: Edit::None,
            commit: None,
            welcome: None,
            accepted: prior.r#gen == 0,
            replaced: None,
            rotated: false,
            moved: None,
            frames: vec![],
            digest: None,
        })
    }
    /// A new device was approved for one exact place, and nobody waits for a
    /// plain new copy. Neither is owed without the place it was made for.
    fn owed(&self, signer: &Signer) -> Option<Owed> {
        let remove = match &self.edit {
            Edit::Remove(devices) => devices.clone(),
            _ => vec![],
        };
        let key = (self.rotated).then(|| (signer.recipient.clone(), signer.version));
        (!remove.is_empty() || key.is_some()).then_some(Owed { remove, key })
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
        // No traffic from here, but the server may have said its time before.
        let mut trash = Trash::new();
        observe(&mut trash, &base);
        relay.clock(seconds).settle(&mut trash);
        let mut record = Record {
            outstanding: None,
            reply: None,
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

#[derive(Clone)]
pub enum Change {
    Refresh,
    Add(Box<Admission>),
    /// Everyone who goes at once, such as all devices of one person. A new
    /// recovery key in the same cut is one none of them ever had a copy for.
    Remove(Vec<String>),
}
impl From<Admission> for Change {
    fn from(v: Admission) -> Self {
        Self::Add(Box::new(v))
    }
}
/// Stage one change at this record's position, in memory only. With an unsent
/// `overlay` nothing leaves Trash, since that work may be about it.
pub(crate) fn propose(
    r: &mut Record,
    w: Option<&Workspace>,
    action: Change,
    clock: Clock,
    overlay: bool,
) -> Result<()> {
    let mut session = r.session()?;
    let mut stage = Stage::new(r.at, clock.local)?;
    stage.before = Some(Before {
        roster: r.roster.clone(),
        serial: r.serial,
        recipient: r.owner()?.recipient.clone(),
        version: r.owner()?.version,
    });
    let intent = match &action {
        Change::Refresh => Rotation::Refresh,
        Change::Remove(devices) => {
            let (out, stay) = std::mem::take(&mut r.roster)
                .into_iter()
                .partition::<Vec<_>, _>(|m| devices.contains(&m.device));
            r.roster = stay;
            let here = !out.is_empty() && out.len() == devices.len();
            if !here || out.iter().any(|m| m.pin == r.scope.owner) {
                return Err(Error::Invalid);
            }
            stage.edit = Edit::Remove(devices.clone());
            let pins = out.iter().map(|m| m.pin).collect();
            stage.moved = Some(Moved::Out(out));
            Rotation::Remove(pins)
        }
        Change::Add(pair) => {
            if pair.deadline <= Instant::now() {
                return Err(Error::Expired);
            }
            if r.roster.len() >= r.profile.devices() {
                return Err(Error::Limit);
            }
            let (offer, hello) = (&pair.offer, &pair.hello);
            if let Some((ticket, reference)) = pair.reply.as_ref().and_then(|reply| reply.route) {
                r.outstanding
                    .as_ref()
                    .ok_or(Error::Conflict)?
                    .authorizes(ticket, reference)?;
            }
            stage.reply = pair.reply.clone();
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
            let new = Member {
                pin,
                device: hello.device.clone(),
                person: offer.person.clone(),
                writer: r.serial,
                slot: hello.slot,
                alias: hello.alias,
                digest: hello.digest,
                stamp: None,
                label: hello.label.clone(),
            };
            stage.moved = Some(Moved::In(Box::new(new.clone())));
            r.roster.push(new);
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
        stage.eligible = r.eligible(clock).cloned().collect();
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
    r.stage = Some(stage);
    Ok(())
}
/// Where the server stands, once the copy before the present one is gone there.
/// Until then it takes no change. A backup may hold that one again.
fn ready(r: &Record, relay: &Relay) -> Result<Reply> {
    let at = json!({"gen":r.at.r#gen});
    let mut head = relay.send(&r.access, "head", at.clone(), &[], None)?;
    for _ in 0..12 {
        if !head.cleanup || head.at.r#gen != r.at.r#gen {
            return Ok(head);
        }
        head = relay.send(&r.access, "cleanup", at.clone(), &[], None)?;
    }
    if head.cleanup {
        return Err(Error::Limit);
    }
    Ok(head)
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
        let signer = r.owner()?;
        if r.floor.r#gen == 0 || r.retired {
            return Err(Error::Conflict);
        }
        // The next key opens nothing yet. Until then the one before does.
        if (r.awaited()).is_some_and(|key| kit.matches(&r.scope, key).is_ok()) {
            return Err(Error::Waiting);
        }
        kit.matches(&r.scope, r.in_force()?)?;
        if r.changing() {
            return Err(Error::Conflict);
        }
        kit.advance(&signer.receipt(&r.scope, &r.floor)?)
    }
    pub fn receipt(&mut self, w: &Workspace) -> Result<Vec<u8>> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        if r.floor.r#gen == 0 || r.changing() {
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
        let mut kit = None;
        self.prepare_checked(
            w,
            relay,
            action,
            seconds,
            rotate.then_some(&mut |new| {
                kit = Some(new);
                Ok(())
            }),
            &|| false,
        )?;
        Ok(kit)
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
        rotate: Option<&mut dyn FnMut(RecoveryKit) -> Result<()>>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        // Allow owner maintenance, especially removal, while unsent
        // work is held. Maintenance never authorizes the local overlay.
        r.maintenance_ready(relay)?;
        r.owner()?;
        let overlay = w.sync_pending()? > 0 || r.pending.is_some();
        if matches!(action, Change::Add(_)) {
            check(rotate.is_none())?;
            if overlay {
                return Err(Error::Conflict);
            }
        }
        if r.at.r#gen == u32::MAX || r.skipped_handshakes >= 256 {
            return Err(Error::Limit);
        }
        let head = ready(&r, relay)?;
        if head.at != r.at || head.pending.is_some() {
            return Err(Error::Conflict);
        }
        let clock = relay.clock(seconds);
        clock.settle(&mut r.trash);
        propose(&mut r, Some(w), action, clock, overlay)?;
        if let Some(save) = rotate {
            save(r.rotate()?)?;
        }
        // From here on this device owes exactly this change. Find out first
        // whether the server takes one now, while giving up is still free.
        let at = r.at;
        match self.place(w, &mut r, relay, seconds, Some(at), cancel) {
            // Only an answer can say no. Without one the change stays, since a
            // person may have saved a key or compared words for it. Publishing
            // asks again.
            Err(Error::Offline | Error::Unknown | Error::Throttled(1..=60)) if r.changing() => {
                self.flush(w, &mut r)
            }
            other => other,
        }
    }
    /// One page of what other devices wrote, verified against the position the
    /// server named, reduced and stored.
    pub(crate) fn pull(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        relay: &Relay,
        to: Head,
        clock: Clock,
    ) -> Result<()> {
        let from = json!({"gen":r.at.r#gen,"head":r.at.head});
        let page = relay.send(&r.access, "read", from, &[], None)?;
        match page.after {
            Some(after) if after == r.at.prev => {}
            // Something else stands there where this device already read. Its
            // frames couldn't be opened either, but that would sound like an
            // attack.
            Some(_) => return Err(Error::Continuity),
            // A server from before it said so has lost nothing.
            None => return Err(Error::Incompatible),
        }
        check(
            page.at == stream::end(r.at, &page.frames)?
                && page.at.head <= to.head
                && (page.at.head != to.head || page.at == to),
        )?;
        let (acked, events) = r.receive(Some(w), &page.frames, &w.sync_outbox()?, clock)?;
        self.reduce(w, r, &acked, &events, clock.local)
    }
    /// Put the staged cut at the end of what the server holds, where nobody
    /// else writes until it is in, and store it. If other edits got there
    /// first, only a verified page of them shows that this cut can no longer
    /// commit. Then what the owner still owes is staged again behind them, and
    /// anything else is taken back. `known` is the position of a cut that is
    /// not stored yet.
    fn place(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        relay: &Relay,
        seconds: u64,
        mut known: Option<Head>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        let mut stored = known.is_none();
        let mut refused = None;
        for _ in 0..3 {
            let to = if let Some(at) = known.take() {
                at
            } else {
                if cancel() {
                    return Err(Error::Cancelled);
                }
                let head = ready(r, relay)?;
                if let Some(cut) = head.pending {
                    let own = r.stage.as_ref().is_some_and(|stage| {
                        stage.prior == head.at && hex::encode(stage.cut) == cut
                    });
                    // The server took it, and only its answer got lost. Any
                    // other cut is one that this device finished or gave up.
                    return if own { Ok(()) } else { Err(Error::Continuity) };
                }
                head.at
            };
            if to.r#gen != r.at.r#gen || to.lacks(&r.at) {
                return Err(Error::Continuity);
            }
            check(r.changing())?;
            if let Some(stage) = &r.stage {
                // The new device has given up by now. Nobody would open the copy.
                if matches!(stage.moved, Some(Moved::In(_)))
                    && seconds.saturating_sub(stage.seconds) >= PATIENCE
                {
                    if to == r.at {
                        match stage.void(r, relay) {
                            Err(Error::Conflict) => continue,
                            other => other?,
                        }
                    }
                    r.withdraw()?;
                    self.flush(w, r)?;
                    return Err(Error::Expired);
                }
                if to.head > r.at.head || refused == Some(to) {
                    r.owed = stage.owed(r.owner()?);
                    r.withdraw()?;
                }
            }
            while r.at.head < to.head {
                if cancel() {
                    return Err(Error::Cancelled);
                }
                self.pull(w, r, relay, to, relay.clock(seconds))?;
                if r.owed.is_none() {
                    return Err(Error::Conflict);
                }
            }
            if r.stage.is_none() {
                self.restage(w, r, relay.clock(seconds))?;
                stored = false;
            }
            match r.stage.as_ref().ok_or(Error::Invalid)?.pause(r, relay) {
                Err(Error::Conflict) => refused = Some(to),
                other => {
                    other?;
                    return if stored { Ok(()) } else { self.flush(w, r) };
                }
            }
        }
        Err(Error::Conflict)
    }
    /// Make the cut for what is owed again, where this record stands now.
    fn restage(&mut self, w: &mut Workspace, r: &mut Record, clock: Clock) -> Result<()> {
        let Some(owed) = r.owed.take() else {
            self.flush(w, r)?;
            return Err(Error::Conflict);
        };
        let overlay = w.sync_pending()? > 0 || r.pending.is_some();
        let change = if owed.remove.is_empty() {
            Change::Refresh
        } else {
            Change::Remove(owed.remove)
        };
        let (roster, serial) = (r.roster.clone(), r.serial);
        if let Err(e) = propose(r, Some(w), change, clock, overlay) {
            // All of this is local. Trying again would end the same way, and
            // must not keep this device from everything else.
            if e != Error::Storage {
                (r.roster, r.serial) = (roster, serial);
                self.flush(w, r)?;
            }
            return Err(e);
        }
        if let Some((recipient, version)) = owed.key {
            let signer = r.signer.as_mut().ok_or(Error::Authentication)?;
            (signer.recipient, signer.version) = (recipient, version);
            r.stage.as_mut().ok_or(Error::Invalid)?.rotated = true;
        }
        Ok(())
    }
    /// Take back a change the server has not accepted, because the person
    /// stopped it. False once it has. Then it can only be completed. Without an
    /// answer nobody knows, so the record keeps that they stopped it. Ask again
    /// before anything goes on with that change.
    pub fn withdraw(&mut self, w: &mut Workspace, relay: &Relay) -> Result<bool> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.destination(relay)?;
        r.owner()?;
        let Some(stage) = &r.stage else {
            if r.owed.take().is_some() {
                self.flush(w, &mut r)?;
            }
            return Ok(true);
        };
        if stage.accepted {
            return Ok(false);
        }
        let prior = stage.prior;
        if !r.stopped {
            r.stopped = true;
            self.flush(w, &mut r)?;
        }
        for _ in 0..3 {
            let head = ready(&r, relay)?;
            // An older backup can hold a change of that time.
            if head.at.r#gen != prior.r#gen || head.at.lacks(&prior) {
                return Err(Error::Continuity);
            }
            if head.pending.is_some() {
                r.stopped = false;
                self.flush(w, &mut r)?;
                return Ok(false);
            }
            if head.at == prior {
                match r.stage.as_ref().ok_or(Error::Invalid)?.void(&r, relay) {
                    Err(Error::Conflict) => continue,
                    other => other?,
                }
            }
            r.withdraw()?;
            self.flush(w, &mut r)?;
            return Ok(true);
        }
        Err(Error::Conflict)
    }

    fn accept(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        relay: &Relay,
        seconds: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        self.place(w, r, relay, seconds, None, cancel)?;
        // Validate both accepted trees before changing the remote group.
        // A checkpoint preview alone omits the private event journal.
        let mut base = r.base.state(Some(w))?;
        let stage = r.stage.as_ref().ok_or(Error::Invalid)?;
        let cut = hex::encode(stage.cut);
        let mut h = cut_header(stage.prior, &cut);
        h["roster"]=Value::Array(r.roster.iter().map(|m|json!({"slot":hex::encode(m.slot),"alias":hex::encode(m.alias),"digest":hex::encode(m.digest)})).collect());
        let commit = stage.commit.as_ref().ok_or(Error::Invalid)?;
        let sent = std::slice::from_ref(commit);
        let response = match relay.send(&r.access, "transition", h, sent, None) {
            // The invitation behind this device is over and never comes back,
            // so no copy of this request can be accepted any more.
            Err(Error::Expired) => {
                r.withdraw()?;
                self.flush(w, r)?;
                return Err(Error::Expired);
            }
            other => other?,
        };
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
        let before = stage.before.take();
        if stage.rotated {
            stage.replaced = before.map(|b| (b.recipient, b.version));
        }
        stage.accepted = true;
        stage.commit = None;
        let edit = std::mem::replace(&mut stage.edit, Edit::None);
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
        observe(&mut r.trash, &base);
        // Every other device starts from the copy, which has no log. What it
        // sends later has to be judged here the way it judged it itself.
        base.forget_events();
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
    /// The person lost the file of a new recovery key before it came into use.
    /// Nothing waits for it any more. A copy not made yet is one for the key
    /// before. The server may have begun to take one for the lost key, and then
    /// takes no other in its place, so another key has to follow that one.
    pub fn forget_key(&mut self, w: &mut Workspace) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.owner()?;
        if let Some(owed) = &mut r.owed {
            owed.key = None;
        }
        r.owed = r.owed.take().filter(|owed| !owed.remove.is_empty());
        if let (Some(stage), Some(signer)) = (&mut r.stage, &mut r.signer)
            && std::mem::take(&mut stage.rotated)
        {
            if let Some(before) = &stage.before {
                signer.recipient.clone_from(&before.recipient);
                signer.version = before.version;
            } else {
                r.lost = true;
            }
        }
        self.flush(w, &mut r)
    }
    /// Progress or retry an activation or a later cut. On a rotation, read back
    /// the provisional kit. Return its new independently verifiable publication receipt.
    pub fn publish(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        seconds: u64,
        ticket: Option<&str>,
        rotated: Option<&[u8]>,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        r.destination(relay)?;
        r.owner()?;
        self.complete(w, r, relay, seconds, (ticket, rotated), cancel)
    }
    fn complete(
        &mut self,
        w: &mut Workspace,
        mut r: Record,
        relay: &Relay,
        seconds: u64,
        (ticket, rotated): (Option<&str>, Option<&[u8]>),
        cancel: &dyn Fn() -> bool,
    ) -> Result<Vec<u8>> {
        if cancel() {
            return Err(Error::Cancelled);
        }
        if !r.changing() {
            return Err(Error::Conflict);
        }
        let saved = if let Some(key) = r.awaited() {
            let k = RecoveryKit::import(rotated.ok_or(Error::Review)?)?;
            k.matches(&r.scope, key)?;
            Some(k)
        } else {
            None
        };
        let rotated = saved.is_some();
        if r.stage.as_ref().is_none_or(|s| !s.accepted) {
            self.accept(w, &mut r, relay, seconds, cancel)?;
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
            Err(Error::Revoked | Error::Continuity) if g == 1 => {
                let ticket = ticket.ok_or(Error::Authentication)?;
                if !r.asked {
                    r.asked = true;
                    self.flush(w, &mut r)?;
                }
                let first = json!({"gen":g,"cut":cut});
                relay.send(&r.access, activation, first, &[], Some(ticket))?
            }
            other => other?,
        };
        if r.lost(&head) {
            return Err(Error::Continuity);
        }
        let stage = r.stage.as_ref().ok_or(Error::Invalid)?;
        if head.at.r#gen != g {
            check(head.at.r#gen < g)?;
            // An earlier upload may have ended halfway.
            let mut index = head.index.unwrap_or(0).min(stage.frames.len());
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
        r.lost &= !rotated;
        r.seconds = stage.seconds;
        let expanded = stage.welcome.is_some();
        if stage.reply.as_ref().and_then(|v| v.route).is_none() {
            r.outstanding = None;
        }
        r.reply = stage.reply.clone();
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
    /// Read what others wrote while a change to the group waits here, for an
    /// owner about to end the group. Until then their work is on the server
    /// alone. Sends nothing, and leaves that change as it is. True while there
    /// may be more. What was written after a copy for a new recovery key stays
    /// unread, since reading it needs the file of that key. A disconnected
    /// device can do this too and stays disconnected.
    pub fn gather(
        &mut self,
        w: &mut Workspace,
        relay: &Relay,
        seconds: u64,
        cancel: &dyn Fn() -> bool,
    ) -> Result<bool> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.server(relay)?;
        r.owner()?;
        let head = relay.send(&r.access, "head", json!({"gen":r.at.r#gen}), &[], None)?;
        if let Some(stage) = r.stage.as_ref().filter(|stage| stage.accepted) {
            // Nobody writes until it is published, and then they do so behind
            // it. Only the answer to that may be missing here.
            if stage.rotated || head.published != Some(hex::encode(stage.cut)) {
                return Ok(false);
            }
            self.complete(w, r, relay, seconds, (None, None), cancel)?;
            return Ok(true);
        }
        if head.pending.is_some() || head.at == r.at {
            return Ok(false);
        }
        if head.at.r#gen != r.at.r#gen || r.lost(&head) {
            return Err(Error::Continuity);
        }
        if let Some(stage) = &r.stage {
            let owed = stage.owed(r.owner()?).filter(|_| !r.stopped);
            r.owed = owed;
            r.withdraw()?;
        }
        while r.at.head < head.at.head {
            if cancel() {
                return Err(Error::Cancelled);
            }
            self.pull(w, &mut r, relay, head.at, relay.clock(seconds))?;
        }
        Ok(true)
    }
    /// Only ask whether the server still has all that this device read or sent
    /// there. For a change that waits for a person to bring a file: with a
    /// server that lost something, no file can finish it.
    pub fn compare(&mut self, w: &Workspace, relay: &Relay) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        r.destination(relay)?;
        r.compare(relay)
    }
    /// Whether a file holds the new recovery key that a change here waits for.
    pub fn awaits(&mut self, w: &Workspace, saved: &[u8]) -> Result<bool> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        let key = r.awaited().ok_or(Error::Conflict)?;
        Ok(RecoveryKit::import(saved).is_ok_and(|kit| kit.matches(&r.scope, key).is_ok()))
    }
    /// Make way for a new set-up in place of one that never finished here. Its
    /// server may hold the group all the same. Then end it there first, since
    /// a new set-up replaces the only credentials that can.
    pub fn abandon(&mut self, w: &mut Workspace, relay: &Relay) -> Result<()> {
        {
            let _lock = crate::SyncLease::take(w)?;
            let r = self.load(w)?;
            match r.ended() {
                Err(Error::Conflict) if r.floor.r#gen == 0 => {}
                other => return other,
            }
        }
        self.retire(w, relay)
    }
    /// End the group on its server, for every device. A change to it that was
    /// still to come is over as well. So is being disconnected from it.
    pub fn retire(&mut self, w: &mut Workspace, relay: &Relay) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.server(relay)?;
        r.owner()?;
        let known = r.at.r#gen;
        let send = |op, g: u32| relay.send(&r.access, op, json!({"gen":g}), &[], None);
        let ended = match send("retire", known) {
            // A server brought back from a backup may be generations behind.
            // Nobody may go on there with devices that are out by now.
            Err(Error::Conflict) => {
                // It said no, so a missing answer leaves nothing in doubt.
                let head = send("head", known).map_err(|e| match e {
                    Error::Unknown => Error::Offline,
                    other => other,
                })?;
                if head.at.r#gen >= known {
                    return Err(Error::Conflict);
                }
                // The first copy, still on its way there, ends as well.
                send("retire", head.at.r#gen.max(1))
            }
            other => other,
        };
        match ended {
            Ok(_) => {}
            // Nobody can remove the owner's device. A server that no longer
            // knows it has ended or lost the group already. One that does know
            // it refused for some other reason, so the group goes on.
            Err(Error::Revoked) => match send("head", known) {
                Err(Error::Revoked | Error::Continuity) => {}
                Ok(_) | Err(Error::Unknown) => return Err(Error::Offline),
                Err(other) => return Err(other),
            },
            Err(other) => return Err(other),
        }
        if let Some(stage) = r.stage.take()
            && !stage.accepted
            && let Some(before) = stage.before
        {
            r.roster = before.roster;
        }
        r.owed = None;
        r.stopped = false;
        r.unlinked = false;
        r.retired = true;
        self.flush(w, &mut r)
    }
}

impl Stage {
    /// Nobody else writes until this cut is in, or for two minutes at most.
    fn pause(&self, r: &Record, relay: &Relay) -> Result<()> {
        let header = cut_header(self.prior, &hex::encode(self.cut));
        let reply = relay.send(&r.access, "pause", header, &[], None)?;
        check(reply.at == self.prior)
    }
    /// Everybody writes again, and this cut never commits. A copy of the
    /// request for it that is still on its way comes too late, just as it does
    /// once others have written.
    fn void(&self, r: &Record, relay: &Relay) -> Result<()> {
        let nothing = cut_header(self.prior, NO_CUT);
        let reply = relay.send(&r.access, "pause", nothing, &[], None)?;
        check(reply.at == self.prior)
    }
}
impl Record {
    /// Whether a server with this answer lost something that this device read or
    /// sent there. One that took a cut stands before it until it has the copy,
    /// and holds on to exactly that cut.
    fn lost(&self, head: &Reply) -> bool {
        let Some(stage) = self.stage.as_ref().filter(|stage| stage.accepted) else {
            return head.at.lacks(&self.at);
        };
        let (there, here) = (head.at.r#gen, self.at.r#gen);
        there < here && (there + 1 != here || head.pending != Some(hex::encode(stage.cut)))
    }
    /// Ask where the server stands. Anything it lost is a reason to stop.
    pub(crate) fn compare(&self, relay: &Relay) -> Result<()> {
        let at = json!({"gen":self.at.r#gen});
        if self.lost(&relay.send(&self.access, "head", at, &[], None)?) {
            return Err(Error::Continuity);
        }
        Ok(())
    }
    /// A new recovery key for the staged cut. The old one stays in force until
    /// that cut is published.
    pub(crate) fn rotate(&mut self) -> Result<RecoveryKit> {
        let signer = self.signer.as_mut().ok_or(Error::Authentication)?;
        let secret = signer.rotate()?;
        self.stage.as_mut().ok_or(Error::Invalid)?.rotated = true;
        Ok(RecoveryKit::new(
            self.scope.clone(),
            self.floor.clone(),
            signer.version,
            secret,
        ))
    }
    /// The saved recovery key that still waits for the copy made for it.
    pub fn awaited(&self) -> Option<(&str, u32)> {
        if let Some(stage) = &self.stage {
            let signer = self.signer.as_ref().filter(|_| stage.rotated)?;
            return Some((&signer.recipient, signer.version));
        }
        let (recipient, version) = self.owed.as_ref()?.key.as_ref()?;
        Some((recipient, *version))
    }
    /// The recovery key that opens the copy on the server.
    pub fn in_force(&self) -> Result<(&str, u32)> {
        let signer = self.owner()?;
        let stage = self.stage.as_ref();
        Ok(
            if let Some(before) = stage.and_then(|s| s.before.as_ref()) {
                (&before.recipient, before.version)
            } else if let Some((recipient, version)) = stage.and_then(|s| s.replaced.as_ref()) {
                (recipient, *version)
            } else {
                (&signer.recipient, signer.version)
            },
        )
    }
    /// Take back a cut that can no longer commit. The handshake position it
    /// used stays used.
    fn withdraw(&mut self) -> Result<()> {
        let stage = self.stage.take().ok_or(Error::Continuity)?;
        let before = stage.before.ok_or(Error::Continuity)?;
        self.roster = before.roster;
        self.serial = before.serial;
        let signer = self.signer.as_mut().ok_or(Error::Continuity)?;
        signer.recipient = before.recipient;
        signer.version = before.version;
        self.stopped = false;
        let mut session = self.session()?;
        session.abandon()?;
        self.snapshot = session.save()?.into();
        self.skipped_handshakes += 1;
        if self.skipped_handshakes > 256 {
            return Err(Error::Review);
        }
        Ok(())
    }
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
            Err(Error::Unverified)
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
                Err(Error::Unverified)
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
            Err(Error::Unverified)
        ));
        guest.writer = 2;
        r.roster[1] = guest;
        r.trash.clear();
        r.serial = 3;
        assert!(matches!(
            restore(&snapshot(&r, None)?, None, &id()),
            Err(Error::Unverified)
        ));
        Ok(())
    }
}
