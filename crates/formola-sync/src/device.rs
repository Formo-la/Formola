//! Per-installation continuity. Each durable update gets a fresh wrapping key.
//! Only the protector may hold those keys. A copied workspace cannot send.
use super::{
    checkpoint::{Moved, Owed, Stage},
    clock::Clock,
    mls::{Keys, Session},
    recovery::{Floor, Scope, Signer},
    stream::{Pending, Profile, Stamp},
    wire::{Access, Head},
    *,
};
use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use formola_core::{Context, DomainEvent, State};
mod accepted;
#[cfg(test)]
mod review;
pub(crate) use accepted::{Accepted, observe};
use formola_store::Workspace;
use zeroize::{ZeroizeOnDrop, Zeroizing};

#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Member {
    pub pin: Hash,
    pub device: String,
    pub person: String,
    pub writer: u64,
    pub slot: Id,
    pub alias: Id,
    pub digest: Hash,
    pub stamp: Option<Stamp>,
    /// Encrypted for the group with the rest of the roster.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}
pub(crate) type Trash = std::collections::BTreeMap<String, u64>;
#[derive(Serialize, Deserialize)]
pub(crate) struct Record {
    /// Only the owner can reshare the encrypted reply. Never part of a replica.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reply: Option<crate::request::Reply>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub outstanding: Option<crate::request::Outstanding>,
    #[serde(skip)]
    pub profile: Profile,
    pub trash: Trash,
    pub scope: Scope,
    pub access: Access,
    pub keys: Keys,
    pub signer: Option<Signer>,
    #[serde(with = "secret_bytes")]
    pub snapshot: Zeroizing<Vec<u8>>,
    pub at: Head,
    pub floor: Floor,
    pub roster: Vec<Member>,
    pub serial: u64,
    pub seconds: u64,
    #[serde(with = "accepted")]
    pub base: Accepted,
    pub pending: Option<Pending>,
    pub stage: Option<Stage>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owed: Option<Owed>,
    /// Its server was asked to admit this new group, so it may hold a part of
    /// it, whatever became of the answer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub asked: bool,
    /// The person took the change that waits here back. The server still has to
    /// say whether that came in time.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub stopped: bool,
    /// The person lost the only file of the key that the newest copy is for.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    pub skipped: usize,
    pub skipped_handshakes: usize,
    pub paused: bool,
    pub unlinked: bool,
    pub retired: bool,
}
mod secret_bytes {
    use super::*;
    pub fn serialize<S: serde::Serializer>(v: &[u8], s: S) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_bytes(v)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Zeroizing<Vec<u8>>, D::Error> {
        let b: serde_bytes::ByteBuf = Deserialize::deserialize(d)?;
        Ok(Zeroizing::new(b.into_vec()))
    }
}
impl Record {
    /// Deletions nobody can take back any more by now.
    pub fn eligible(&self, clock: Clock) -> impl Iterator<Item = &String> {
        self.trash
            .iter()
            .filter(move |(_, start)| clock.over(**start))
            .map(|(op, _)| op)
    }
    /// Whether this owner should make a new encrypted copy unasked, since a
    /// recovery finds only the last one and Trash is emptied with one. Each
    /// costs every other device a step, so once a month has to do for both.
    pub fn monthly(&self, w: &Workspace, clock: Clock) -> Result<bool> {
        let now = clock.local;
        // A copy from tomorrow was dated by a clock that has been set since.
        if now.saturating_sub(self.seconds) < 30 * 86400
            && self.seconds <= now.saturating_add(86400)
        {
            return Ok(false);
        }
        if self.at.head > 0 {
            return Ok(true);
        }
        let due = self.eligible(clock).cloned().collect::<Vec<_>>();
        Ok(!due.is_empty() && self.base.checkpoint_state(Some(w))?.expires(&due))
    }
    /// A change to the group that nothing else may overtake on this device.
    pub fn changing(&self) -> bool {
        self.stage.is_some() || self.owed.is_some()
    }
    fn change(&self) -> Option<RosterChange> {
        match (&self.stage, &self.owed) {
            (Some(stage), _) => stage.moved.as_ref().map(|m| match m {
                Moved::In(m) => RosterChange::Adds(self.binding(m)),
                Moved::Out(out) => RosterChange::Removes(self.bindings(out)),
            }),
            (None, Some(owed)) => {
                let out = (self.roster.iter())
                    .filter(|m| owed.removes(&m.device))
                    .map(|m| self.binding(m))
                    .collect::<Vec<_>>();
                (!out.is_empty()).then_some(RosterChange::Removes(out))
            }
            (None, None) => None,
        }
    }

    pub fn bindings(&self, roster: &[Member]) -> Vec<Binding> {
        roster.iter().map(|m| self.binding(m)).collect()
    }
    fn binding(&self, m: &Member) -> Binding {
        Binding {
            device: m.device.clone(),
            person: m.person.clone(),
            label: m.label.clone(),
            owner: m.pin == self.scope.owner,
        }
    }

    pub fn member(&self, pin: Hash) -> Result<&Member> {
        self.roster
            .iter()
            .find(|m| m.pin == pin)
            .ok_or(Error::Revoked)
    }
    pub fn session(&self) -> Result<Session> {
        self.keys
            .load(self.scope.handle, self.at.r#gen, &self.snapshot)
    }
    /// Whether this owner may start a new group: this one never began, or it
    /// was retired. Anything else still has devices that depend on it, or a
    /// copy on a server that only these credentials can end.
    pub fn ended(&self) -> Result<()> {
        self.owner()?;
        if self.retired || self.floor.r#gen == 0 && !self.asked {
            Ok(())
        } else {
            Err(Error::Conflict)
        }
    }
    /// A hosted slot belongs to an account. An independent server has none.
    pub fn hosted(&self) -> bool {
        self.roster[0].slot != self.roster[0].alias
    }
    pub fn owner(&self) -> Result<&Signer> {
        self.signer
            .as_ref()
            .filter(|_| self.keys.fingerprint() == self.scope.owner)
            .ok_or(Error::Authentication)
    }
    pub fn destination(&self, relay: &Relay) -> Result<()> {
        if self.unlinked {
            return Err(Error::Authentication);
        }
        self.server(relay)
    }
    /// As [Self::destination], also while the person keeps this device apart.
    /// Only for what they ask of the server itself, such as to end the group.
    pub fn server(&self, relay: &Relay) -> Result<()> {
        if self.retired {
            return Err(Error::Revoked);
        }
        check(self.scope.origin == relay.origin() && self.scope.handle == self.access.handle)
    }
    pub fn active(&self, relay: &Relay) -> Result<()> {
        // The one-run override can bypass a pause, never recipient review.
        if self.base.review {
            self.destination(relay)?;
            return Err(Error::Review);
        }
        self.maintenance_ready(relay)
    }
    pub fn maintenance_ready(&self, relay: &Relay) -> Result<()> {
        self.destination(relay)?;
        if self.changing() {
            return Err(Error::Conflict);
        }
        if self.paused {
            return Err(Error::Paused);
        }
        Ok(())
    }
}

/// Store atomically outside SQLite, protected against both disclosure and rollback.
/// An error must block transmission. Keep a distinct isolated slot per installation
/// and device. Implementations must never log or back up these bytes.
pub trait Protector {
    fn read(&self) -> Result<Option<Zeroizing<Vec<u8>>>>;
    fn replace(&mut self, secret: &[u8]) -> Result<()>;
}

/// Volatile integration fixture. Losing this object requires fresh pairing or recovery.
#[derive(Default)]
pub struct MemoryProtector(Option<Zeroizing<Vec<u8>>>);
impl Protector for MemoryProtector {
    fn read(&self) -> Result<Option<Zeroizing<Vec<u8>>>> {
        Ok(self.0.clone())
    }
    fn replace(&mut self, secret: &[u8]) -> Result<()> {
        self.0 = Some(Zeroizing::new(secret.to_vec()));
        Ok(())
    }
}

#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
struct Anchor {
    version: u64,
    digest: Hash,
    key: Hash,
    nonce: [u8; 12],
}
impl Anchor {
    fn cipher(&self) -> Result<LessSafeKey> {
        Ok(LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &self.key).map_err(|_| Error::Crypto)?,
        ))
    }
    fn aad(&self) -> Aad<[u8; 8]> {
        Aad::from(self.version.to_be_bytes())
    }
    fn seal(record: &Record, version: u64) -> Result<(Self, Zeroizing<Vec<u8>>)> {
        // Old readers require a Record map and cannot silently write a new group.
        let data = Zeroizing::new(match record.profile {
            Profile::Legacy => encode(record)?,
            Profile::Packed => encode(&(2u8, record))?,
            Profile::Team16 => encode(&(3u8, record))?,
        });
        Self::seal_bytes(data, version)
    }
    fn seal_bytes(
        mut data: Zeroizing<Vec<u8>>,
        version: u64,
    ) -> Result<(Self, Zeroizing<Vec<u8>>)> {
        let mut a = Self {
            version,
            digest: [0; 32],
            key: random()?,
            nonce: random()?,
        };
        a.cipher()?
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(a.nonce), a.aad(), &mut *data)
            .map_err(|_| Error::Crypto)?;
        a.digest = hash(&data);
        Ok((a, data))
    }
    fn matches(&self, version: u64, data: &[u8]) -> bool {
        self.version == version && self.digest == hash(data)
    }
    fn open_bytes(&self, version: u64, data: Vec<u8>) -> Result<Zeroizing<Vec<u8>>> {
        if !self.matches(version, &data) {
            return Err(Error::Continuity);
        }
        let mut body = Zeroizing::new(data);
        let len = self
            .cipher()?
            .open_in_place(
                Nonce::assume_unique_for_key(self.nonce),
                self.aad(),
                &mut body,
            )
            .map_err(|_| Error::Continuity)?
            .len();
        body.truncate(len);
        Ok(body)
    }
    fn open(&self, version: u64, data: Vec<u8>) -> Result<Record> {
        let body = self.open_bytes(version, data)?;
        let b = body.as_slice();
        if b.first() == Some(&0x82) {
            let (version, mut record): (u8, Record) = decode(b)?;
            record.profile = match version {
                2 => Profile::Packed,
                3 => Profile::Team16,
                _ => return Err(Error::Incompatible),
            };
            Ok(record)
        } else {
            decode(b)
        }
    }
}

#[cfg(test)]
thread_local! {
    /// Number of page reads, number of page writes, ciphertext bytes staged
    /// across control and pages. Excludes SQLite indexes and WAL framing.
    pub(crate) static IO: std::cell::Cell<(usize,usize,usize)> = const { std::cell::Cell::new((0,0,0)) };
}

/// A single writer. Callers pass a protector which can survive independently of the database.
pub struct Device {
    protector: Box<dyn Protector>,
    version: u64,
}
impl Device {
    pub(crate) fn new(protector: Box<dyn Protector>) -> Result<Self> {
        if protector.read()?.is_some() {
            return Err(Error::Continuity);
        }
        Ok(Self {
            protector,
            version: 0,
        })
    }
    /// As [Self::new], after a first enrollment stopped between its anchor and
    /// the database. That record never existed and was never sent, so nothing
    /// is lost with it. Any later anchor means the database itself went back.
    pub(crate) fn unstored(protector: Box<dyn Protector>) -> Result<Self> {
        if let Some(bytes) = protector.read()?
            && decode::<Anchor>(&bytes)?.version != 1
        {
            return Err(Error::Continuity);
        }
        Ok(Self {
            protector,
            version: 0,
        })
    }
    /// Resume only from an exact independently anchored ciphertext, including after a crash.
    pub fn resume(workspace: &Workspace, protector: Box<dyn Protector>) -> Result<Self> {
        let _lock = crate::SyncLease::take(workspace)?;
        let mut d = Self {
            protector,
            version: 0,
        };
        d.load(workspace)?;
        Ok(d)
    }
    pub fn into_protector(self) -> Box<dyn Protector> {
        self.protector
    }
    fn persist(&mut self, anchor: &Anchor) -> Result<()> {
        let b = Zeroizing::new(encode(anchor)?);
        self.protector.replace(&b)
    }
    pub(crate) fn load(&mut self, w: &Workspace) -> Result<Record> {
        let (version, data) = w.sync_record()?;
        let anchor: Anchor = decode(&self.protector.read()?.ok_or(Error::Continuity)?)?;
        let r = anchor.open(version, data)?;
        let h = r.base.header()?;
        if h.workspace() != w.workspace()
            || h.device() != w.device()
            || h.incarnation() != w.incarnation()
            || h.person() != w.person()
        {
            return Err(Error::Continuity);
        }
        self.version = version;
        Ok(r)
    }
    /// Explicit complete check of both accepted trees and domain invariants.
    /// Ordinary replay authenticates only the pages it actually observes.
    pub fn verify_accepted(&mut self, w: &Workspace) -> Result<()> {
        let _lease = crate::SyncLease::take(w)?;
        self.load(w)?.base.state(Some(w))?;
        Ok(())
    }
    /// The next anchor becomes authoritative before the DB commit. A crash in the
    /// intervening window may require re-pairing. Never fall back to the older key.
    pub(crate) fn commit<F>(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        acked: &[String],
        apply: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    {
        self.write(w, r, |w, version, sealed, pages| {
            w.sync_apply_pages(version, sealed, acked, pages, apply)
        })
    }
    /// As [Self::commit], when a cut has no place left for some of the work
    /// that was never sent.
    pub(crate) fn commit_without<F>(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        settled: (&[String], &[String]),
        apply: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    {
        self.write(w, r, |w, version, sealed, pages| {
            w.sync_adopt_pages(version, sealed, settled, pages, apply)
        })
    }
    fn write(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        store: impl FnOnce(
            &mut Workspace,
            u64,
            &[u8],
            &formola_store::SyncPages,
        ) -> std::result::Result<u64, formola_store::Error>,
    ) -> Result<()> {
        let old = self.protector.read()?;
        let pages = r.base.stage(Some(w))?;
        let (anchor, sealed) = Anchor::seal(r, self.version.checked_add(1).ok_or(Error::Limit)?)?;
        #[cfg(test)]
        {
            let (reads, writes, bytes) = IO.get();
            IO.set((
                reads,
                writes + pages.inserted.len(),
                bytes + sealed.len() + pages.inserted.iter().map(|(_, b)| b.len()).sum::<usize>(),
            ));
        }
        self.persist(&anchor)?;
        match store(w, self.version, &sealed, &pages) {
            Ok(n) if n == anchor.version => {
                self.version = n;
                Ok(())
            }
            Err(e) if !e.unknown() => {
                if let Some(prior) = old {
                    // Only a definite transaction rejection can re-enable the original anchor.
                    self.protector.replace(&prior)?;
                }
                Err(e.into())
            }
            _ => Err(Error::Continuity),
        }
    }
    /// Continue this installation's protected record with a new group. The
    /// new base already holds every local edit.
    pub(crate) fn restart(&mut self, w: &mut Workspace, r: &mut Record, head: u64) -> Result<()> {
        self.write(w, r, |w, version, sealed, pages| {
            w.sync_restart_pages(version, sealed, pages, |s| {
                if s.head() != head {
                    return Err(formola_core::Error::stale());
                }
                s.regroup().map(drop)
            })
        })
    }
    pub(crate) fn install(
        &mut self,
        path: &std::path::Path,
        r: &mut Record,
        base: State,
    ) -> Result<Workspace> {
        let pages = r.base.stage(None)?;
        let (a, sealed) = Anchor::seal(r, 1)?;
        self.persist(&a)?;
        let joined = Workspace::join_pages(path, base, &sealed, &pages)?;
        self.version = 1;
        Ok(joined)
    }
    pub(crate) fn flush(&mut self, w: &mut Workspace, r: &mut Record) -> Result<()> {
        self.write(w, r, |w, version, sealed, pages| {
            w.sync_ack_pages(version, sealed, &[], pages)
        })
    }
    pub(crate) fn flush_review(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        head: u64,
    ) -> Result<()> {
        self.write(w, r, |w, version, sealed, pages| {
            w.sync_review_cas(version, sealed, pages, head)
        })
    }
    pub(crate) fn reduce(
        &mut self,
        w: &mut Workspace,
        r: &mut Record,
        acked: &[String],
        events: &[DomainEvent],
        now: u64,
    ) -> Result<()> {
        if events.is_empty() {
            return self.write(w, r, |w, version, sealed, pages| {
                w.sync_ack_pages(version, sealed, acked, pages)
            });
        }
        let contexts = events
            .iter()
            .map(|event| Context::local(&id(), now).authenticated(event.actor(), event.device()))
            .collect::<Vec<_>>();
        self.write(w, r, |w, version, sealed, pages| {
            w.sync_replay_pages(version, sealed, acked, pages, &contexts, events)
        })
    }
    pub fn pause(&mut self, w: &mut Workspace, paused: bool) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.paused = paused;
        self.flush(w, &mut r)
    }
    /// No traffic. Requires current continuity, owner authority and a verified complete base.
    pub fn invite(&mut self, w: &Workspace, person: Option<&str>, name: &str) -> Result<Pairing> {
        Pairing::invite(self.offer(w, person, name)?)
    }
    pub(crate) fn offer(
        &mut self,
        w: &Workspace,
        person: Option<&str>,
        name: &str,
    ) -> Result<pairing::Offer> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.settled(w)?;
        let person = person.map_or_else(id, str::to_owned);
        readable(name)?;
        if !formola_core::valid_id(&person) {
            return Err(Error::Invalid);
        }
        r.base.state(Some(w))?;
        let me = r.member(r.scope.owner)?;
        Ok(pairing::Offer {
            profile: r.profile,
            scope: r.scope.clone(),
            workspace: w.workspace().into(),
            at: r.at,
            slot: me.slot,
            alias: me.alias,
            person,
            name: name.into(),
        })
    }
    /// Move an unsent offer to this device's current position. Both people
    /// confirm an exact position, so do this once the other device arrives,
    /// after a sync. A change after that needs a new invitation.
    pub fn refresh(&mut self, w: &Workspace, invitation: &mut Pairing) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.settled(w)?;
        invitation.move_to(&r.scope, r.at)
    }
    fn settled(&mut self, w: &Workspace) -> Result<Record> {
        let r = self.load(w)?;
        r.owner()?;
        if r.changing()
            || r.unlinked
            || r.retired
            || r.paused
            || r.pending.is_some()
            || !w.sync_outbox()?.is_empty()
        {
            return Err(Error::Conflict);
        }
        if r.roster.len() >= r.profile.devices() {
            return Err(Error::Limit);
        }
        Ok(r)
    }
}

/// Local facts only. A published generation and a queued operation count do
/// not establish current reachability or delivery to another device.
pub struct LocalStatus {
    pub offer: Option<OfferStatus>,
    pub private_invitation: Option<String>,
    pub invited_device: Option<String>,
    pub handle: String,
    pub origin: String,
    /// The account it was set up with. None where an operator admitted it.
    pub account: Option<String>,
    pub owner: bool,
    pub members: Vec<Binding>,
    pub device_limit: usize,
    /// Locally accepted frames beyond the checkpoint. Excludes any remote
    /// suffix not yet observed. Absent during a cut.
    pub tail_frames: Option<u32>,
    pub paused: bool,
    pub unlinked: bool,
    pub retired: bool,
    pub pending: u64,
    pub prepared_append: bool,
    pub checkpoint_pending: bool,
    /// Whom that checkpoint brings in or takes out. Until it is published, a
    /// device on its way out can still read what is written.
    pub change: Option<RosterChange>,
    /// The person took that change back, and no answer has come yet to whether
    /// the server had it by then. The next run asks before anything else.
    pub stopped: bool,
    /// That checkpoint carries a new recovery key the person has saved.
    pub rotation_pending: bool,
    /// Counts the recovery keys that came into use. The owner alone knows it.
    pub key_version: Option<u32>,
    /// Nobody can open the newest checkpoint from outside. A new key is due.
    pub key_lost: bool,
    pub published_generation: u32,
    /// Some only if the owner must review unsent work against these
    /// recipients before dispatch. Use with the published generation.
    pub recipient_review_head: Option<u64>,
    pub published_seconds: Option<u64>,
}
pub enum RosterChange {
    Adds(Binding),
    Removes(Vec<Binding>),
}
pub struct Binding {
    pub device: String,
    pub person: String,
    pub label: Option<String>,
    pub owner: bool,
}
impl Device {
    /// Explicit owner approval after reviewing the current workspace,
    /// published recipients and ordered unsent edits. Any newer local edit
    /// or publication invalidates that review. Never transmit from here.
    pub fn confirm_recipients(
        &mut self,
        w: &mut Workspace,
        expected_generation: u32,
        expected_head: u64,
    ) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.owner()?;
        if !r.base.review
            || r.unlinked
            || r.retired
            || r.changing()
            || r.floor.r#gen != expected_generation
            || r.at.r#gen != expected_generation
        {
            return Err(Error::Conflict);
        }
        r.base.review = false;
        self.flush_review(w, &mut r, expected_head)
    }

    pub fn status(&mut self, w: &Workspace) -> Result<LocalStatus> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        let recipient_review_head = if r.base.review && !r.changing() && !r.unlinked && !r.retired {
            Some(w.sync_head()?)
        } else {
            None
        };
        let reply = r.reply.as_ref().filter(|v| {
            v.route.is_none()
                && v.current()
                && !r.changing()
                && !r.retired
                && !r.unlinked
                && r.roster.iter().any(|m| m.device == v.device)
        });
        Ok(LocalStatus {
            offer: crate::request::Outstanding::status(&r)?,
            private_invitation: reply.map(|v| v.link.clone()),
            invited_device: reply.map(|v| v.device.clone()),
            handle: hex::encode(r.scope.handle),
            origin: r.scope.origin.clone(),
            account: r.access.account.map(hex::encode),
            owner: r.signer.is_some(),
            members: r.bindings(r.active_roster()),
            device_limit: r.profile.devices(),
            tail_frames: (r.stage.is_none() && r.floor.r#gen == r.at.r#gen).then_some(r.at.head),
            paused: r.paused,
            unlinked: r.unlinked,
            retired: r.retired,
            pending: w.sync_pending()?,
            prepared_append: r.pending.is_some(),
            checkpoint_pending: r.changing(),
            change: r.change(),
            stopped: r.stopped,
            rotation_pending: r.awaited().is_some(),
            key_version: r.in_force().ok().map(|(_, version)| version),
            key_lost: r.lost,
            published_generation: r.floor.r#gen,
            recipient_review_head,
            published_seconds: (r.floor.r#gen > 0).then_some(r.seconds),
        })
    }
}

impl Device {
    /// The one relay this record was enrolled with. Never an address from a
    /// setting, a command or the server itself.
    pub fn relay(&mut self, w: &Workspace) -> Result<Relay> {
        let _lock = crate::SyncLease::take(w)?;
        Relay::at(&self.load(w)?.scope.origin)
    }
    /// The account whose session this device needs. No other one is ever shown
    /// to the service for this workspace.
    pub fn account(&mut self, w: &Workspace) -> Result<Option<String>> {
        let _lock = crate::SyncLease::take(w)?;
        Ok(self.load(w)?.access.account.map(hex::encode))
    }
    /// Whether this owner may start a new group in place of this one.
    pub fn ended(&mut self, w: &Workspace) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        self.load(w)?.ended()
    }
    /// Local unlink only. The account host must invalidate its session separately.
    pub fn sign_out(&mut self, w: &mut Workspace, relay: &mut Relay) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        check(r.scope.origin == relay.origin())?;
        relay.set_session(None);
        r.unlinked = true;
        self.flush(w, &mut r)
    }
    /// Require proof of current access for this same handle and slot. Re-linking
    /// never imports credentials or changes membership.
    pub fn relink(&mut self, w: &mut Workspace, relay: &Relay) -> Result<()> {
        let _lock = crate::SyncLease::take(w)?;
        let mut r = self.load(w)?;
        check(r.unlinked)?;
        r.unlinked = false;
        r.destination(relay)?;
        r.compare(relay)?;
        self.flush(w, &mut r)
    }
}

/// Reserve or pair one hosted slot before its directory alias and handle are
/// known. Only slot and SHA-256 of the decoded bearer leave this object.
pub struct DeviceRegistration(Access);
impl DeviceRegistration {
    pub fn fresh() -> Result<Self> {
        Ok(Self(Access::fresh([0; 32])?))
    }
    pub fn slot(&self) -> String {
        hex::encode(self.0.slot)
    }
    pub fn digest(&self) -> String {
        hex::encode(hash(&self.0.bearer))
    }
    /// Consume the successful reservation without substituting a new slot.
    pub fn prepare_hosted(
        mut self,
        w: &Workspace,
        relay: &Relay,
        account: &str,
        (handle, alias): (&str, &str),
        seconds: u64,
        setup: Setup<'_>,
    ) -> Result<(Enrollment, RecoveryKit)> {
        self.0.account = Some(wire::unhex(account)?);
        self.0.handle = wire::unhex(handle)?;
        Enrollment::prepare_group(
            w,
            relay,
            self.0,
            Some(wire::unhex(alias)?),
            seconds,
            Setup {
                team: false,
                ..setup
            },
        )
    }
    pub fn join_hosted(
        mut self,
        code: &str,
        relay: &Relay,
        account: &str,
        (handle, alias): (&str, &str),
    ) -> Result<Pairing> {
        self.0.account = Some(wire::unhex(account)?);
        self.0.handle = wire::unhex(handle)?;
        Pairing::with_access(code, relay, self.0, Some(wire::unhex(alias)?))
    }
}
