//! Per-installation continuity. Each durable update gets a fresh wrapping key.
//! Only the protector may hold those keys. A copied workspace cannot send.
use super::{
    checkpoint::Stage,
    mls::{Keys, Session},
    recovery::{Floor, Scope, Signer},
    stream::{Pending, Profile, Stamp},
    wire::{Access, Head},
    *,
};
use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use formola_core::{DomainEvent, State};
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
}
pub(crate) type Trash = std::collections::BTreeMap<String, u64>;
#[derive(Serialize, Deserialize)]
pub(crate) struct Record {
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
    #[serde(with = "state_bytes")]
    pub base: State,
    pub pending: Option<Pending>,
    pub stage: Option<Stage>,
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
mod state_bytes {
    use super::*;
    pub fn serialize<S: serde::Serializer>(
        v: &State,
        s: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        let bytes = Zeroizing::new(serde_json::to_vec(v).map_err(serde::ser::Error::custom)?);
        s.serialize_bytes(&bytes)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<State, D::Error> {
        let b: serde_bytes::ByteBuf = Deserialize::deserialize(d)?;
        let bytes = Zeroizing::new(b.into_vec());
        serde_json::from_slice(&bytes).map_err(serde::de::Error::custom)
    }
}
impl Record {
    pub fn observe_deletions(&mut self, now: u64) {
        if self.signer.is_none() {
            return;
        }
        let active = self
            .base
            .deleted_ops()
            .into_iter()
            .collect::<std::collections::BTreeSet<_>>();
        self.trash.retain(|op, _| active.contains(op));
        for op in active {
            self.trash.entry(op).or_insert(now);
        }
    }
    pub fn eligible(&self, now: u64) -> Vec<String> {
        self.trash
            .iter()
            .filter(|(_, start)| now.saturating_sub(**start) >= 30 * 86400)
            .map(|(op, _)| op.clone())
            .collect()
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
    pub fn owner(&self) -> Result<&Signer> {
        check(self.keys.fingerprint() == self.scope.owner)?;
        self.signer.as_ref().ok_or(Error::Authentication)
    }
    pub fn destination(&self, relay: &Relay) -> Result<()> {
        if self.unlinked {
            return Err(Error::Authentication);
        }
        if self.retired {
            return Err(Error::Revoked);
        }
        check(self.scope.origin == relay.origin() && self.scope.handle == self.access.handle)
    }
    pub fn active(&self, relay: &Relay) -> Result<()> {
        self.destination(relay)?;
        if self.stage.is_some() {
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
        let mut a = Self {
            version,
            digest: [0; 32],
            key: random()?,
            nonce: random()?,
        };
        // Old readers require a Record map and cannot silently write a new group.
        let mut data = Zeroizing::new(match record.profile {
            Profile::Legacy => encode(record)?,
            Profile::Packed => encode(&(2u8, record))?,
        });
        a.cipher()?
            .seal_in_place_append_tag(Nonce::assume_unique_for_key(a.nonce), a.aad(), &mut *data)
            .map_err(|_| Error::Crypto)?;
        a.digest = hash(&data);
        Ok((a, data))
    }
    fn matches(&self, version: u64, data: &[u8]) -> bool {
        self.version == version && self.digest == hash(data)
    }
    fn open(&self, version: u64, mut data: Vec<u8>) -> Result<Record> {
        if !self.matches(version, &data) {
            return Err(Error::Continuity);
        }
        let mut body = Zeroizing::new(std::mem::take(&mut data));
        let b = self
            .cipher()?
            .open_in_place(
                Nonce::assume_unique_for_key(self.nonce),
                self.aad(),
                &mut body,
            )
            .map_err(|_| Error::Continuity)?;
        if b.first() == Some(&0x82) {
            let (version, mut record): (u8, Record) = decode(b)?;
            if version != 2 {
                return Err(Error::Incompatible);
            }
            record.profile = Profile::Packed;
            Ok(record)
        } else {
            decode(b)
        }
    }
}

/// A single writer. Callers pass a protector which can survive independently of the database.
pub struct Device {
    protector: Box<dyn Protector>,
    version: u64,
    anchor_digest: Option<Hash>,
}
impl Device {
    pub(crate) fn new(protector: Box<dyn Protector>) -> Result<Self> {
        if protector.read()?.is_some() {
            return Err(Error::Continuity);
        }
        Ok(Self {
            protector,
            version: 0,
            anchor_digest: None,
        })
    }
    /// Resume only from an exact independently anchored ciphertext, including after a crash.
    pub fn resume(workspace: &Workspace, protector: Box<dyn Protector>) -> Result<Self> {
        let _lock = workspace.sync_lease()?;
        let mut d = Self {
            protector,
            version: 0,
            anchor_digest: None,
        };
        d.load(workspace)?;
        Ok(d)
    }
    pub fn into_protector(self) -> Box<dyn Protector> {
        self.protector
    }
    fn persist(&mut self, anchor: &Anchor) -> Result<Hash> {
        let bytes = Zeroizing::new(encode(anchor)?);
        self.protector.replace(&bytes)?;
        Ok(hash(&bytes))
    }
    pub(crate) fn load(&mut self, w: &Workspace) -> Result<Record> {
        let (version, data) = w.sync_record()?;
        let encoded = self.protector.read()?.ok_or(Error::Continuity)?;
        let anchor: Anchor = decode(&encoded)?;
        let r = anchor.open(version, data)?;
        if r.base.workspace() != w.workspace()
            || r.base.device() != w.device()
            || r.base.incarnation() != w.incarnation()
            || r.base.person() != w.person()
        {
            return Err(Error::Continuity);
        }
        self.version = version;
        self.anchor_digest = Some(hash(&encoded));
        Ok(r)
    }
    /// The next anchor becomes authoritative before the DB commit. A crash in the
    /// intervening window may require re-pairing. Never fall back to the older key.
    pub(crate) fn commit<F>(
        &mut self,
        w: &mut Workspace,
        r: &Record,
        acked: &[String],
        apply: F,
    ) -> Result<()>
    where
        F: FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    {
        self.write(w, r, |w, version, sealed| {
            w.sync_apply(version, sealed, acked, apply)
        })
    }
    fn write(
        &mut self,
        w: &mut Workspace,
        r: &Record,
        store: impl FnOnce(&mut Workspace, u64, &[u8]) -> std::result::Result<u64, formola_store::Error>,
    ) -> Result<()> {
        let old = self.protector.read()?;
        if old.as_ref().map(|bytes| hash(bytes)) != self.anchor_digest {
            return Err(Error::Continuity);
        }
        let (anchor, sealed) = Anchor::seal(r, self.version.checked_add(1).ok_or(Error::Limit)?)?;
        let digest = self.persist(&anchor)?;
        match store(w, self.version, &sealed) {
            Ok(n) if n == anchor.version => {
                self.version = n;
                self.anchor_digest = Some(digest);
                Ok(())
            }
            Err(e) if !e.unknown() => {
                if let Some(prior) = old {
                    // Only a definite transaction rejection can re-enable the original anchor.
                    let current = self.protector.read()?.ok_or(Error::Continuity)?;
                    if hash(&current) != digest {
                        return Err(Error::Continuity);
                    }
                    self.protector.replace(&prior)?;
                }
                Err(e.into())
            }
            _ => Err(Error::Continuity),
        }
    }
    pub(crate) fn install(&mut self, path: &std::path::Path, r: &Record) -> Result<Workspace> {
        if self.version != 0 || self.protector.read()?.is_some() {
            return Err(Error::Continuity);
        }
        let (a, sealed) = Anchor::seal(r, 1)?;
        let digest = self.persist(&a)?;
        let joined = Workspace::join(path, r.base.clone(), &sealed)?;
        self.version = 1;
        self.anchor_digest = Some(digest);
        Ok(joined)
    }
    pub(crate) fn flush(&mut self, w: &mut Workspace, r: &Record) -> Result<()> {
        self.write(w, r, Workspace::sync_cas)
    }
    pub(crate) fn reduce(
        &mut self,
        w: &mut Workspace,
        r: &Record,
        acked: &[String],
        events: &[DomainEvent],
        now: u64,
    ) -> Result<()> {
        self.write(w, r, |w, version, sealed| {
            w.sync_replay(version, sealed, acked, events, now)
        })
    }
    pub fn pause(&mut self, w: &mut Workspace, paused: bool) -> Result<()> {
        let _lock = w.sync_lease()?;
        let mut r = self.load(w)?;
        r.paused = paused;
        self.flush(w, &r)
    }
    /// No traffic. Requires current continuity, owner authority and a verified complete base.
    pub fn invite(&mut self, w: &Workspace, person: Option<&str>, name: &str) -> Result<Pairing> {
        let _lock = w.sync_lease()?;
        let r = self.load(w)?;
        r.owner()?;
        if r.stage.is_some()
            || r.unlinked
            || r.retired
            || r.paused
            || r.pending.is_some()
            || !w.sync_outbox()?.is_empty()
        {
            return Err(Error::Conflict);
        }
        if r.roster.len() >= 8 {
            return Err(Error::Limit);
        }
        let person = person.map_or_else(id, str::to_owned);
        if !formola_core::valid_id(&person) || name.is_empty() || name.chars().count() > 80 {
            return Err(Error::Invalid);
        }
        let me = r.member(r.scope.owner)?;
        Pairing::invite(pairing::Offer {
            profile: r.profile,
            scope: r.scope.clone(),
            at: r.at,
            slot: me.slot,
            alias: me.alias,
            person,
            name: name.into(),
        })
    }
}

/// Local facts only. A published generation and a queued operation count do
/// not establish current reachability or delivery to another device.
pub struct LocalStatus {
    pub handle: String,
    pub origin: String,
    pub owner: bool,
    pub members: Vec<Binding>,
    pub paused: bool,
    pub unlinked: bool,
    pub retired: bool,
    pub pending: u64,
    pub prepared_append: bool,
    pub checkpoint_pending: bool,
    pub published_generation: u32,
    pub published_seconds: Option<u64>,
    pub eligible_trash: usize,
}
pub struct Binding {
    pub device: String,
    pub person: String,
    pub owner: bool,
}
impl Device {
    pub fn status(&mut self, w: &Workspace, now: u64) -> Result<LocalStatus> {
        let _lock = w.sync_lease()?;
        let r = self.load(w)?;
        let members = r
            .active_roster()
            .iter()
            .map(|m| Binding {
                device: m.device.clone(),
                person: m.person.clone(),
                owner: m.pin == r.scope.owner,
            })
            .collect();
        Ok(LocalStatus {
            handle: hex::encode(r.scope.handle),
            origin: r.scope.origin.clone(),
            owner: r.signer.is_some(),
            members,
            paused: r.paused,
            unlinked: r.unlinked,
            retired: r.retired,
            pending: w.sync_pending()?,
            prepared_append: r.pending.is_some(),
            checkpoint_pending: r.stage.is_some(),
            published_generation: r.floor.r#gen,
            published_seconds: (r.floor.r#gen > 0).then_some(r.seconds),
            eligible_trash: r.eligible(now).len(),
        })
    }
}

impl Device {
    /// Local unlink only. The account host must invalidate its session separately.
    pub fn sign_out(&mut self, w: &mut Workspace, relay: &mut Relay) -> Result<()> {
        let _lock = w.sync_lease()?;
        let mut r = self.load(w)?;
        check(r.scope.origin == relay.origin())?;
        relay.set_session(None);
        r.unlinked = true;
        self.flush(w, &r)
    }
    /// Require proof of current access for this same handle and slot. Re-linking
    /// never imports credentials or changes membership.
    pub fn relink(&mut self, w: &mut Workspace, relay: &Relay) -> Result<()> {
        let _lock = w.sync_lease()?;
        let mut r = self.load(w)?;
        check(r.unlinked)?;
        r.unlinked = false;
        r.destination(relay)?;
        let reply = relay.send(
            &r.access,
            "head",
            serde_json::json!({"gen":r.at.r#gen}),
            &[],
            None,
        )?;
        if reply.at.r#gen < r.floor.r#gen
            || reply.at.r#gen == r.at.r#gen
                && (reply.at.head < r.at.head
                    || reply.at.head == r.at.head && reply.at.prev != r.at.prev)
        {
            return Err(Error::Continuity);
        }
        self.flush(w, &r)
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
        handle: &str,
        alias: &str,
        seconds: u64,
    ) -> Result<(Enrollment, RecoveryKit)> {
        self.0.handle = wire::unhex(handle)?;
        Enrollment::with_access(w, relay, self.0, Some(wire::unhex(alias)?), seconds)
    }
    pub fn join_hosted(
        mut self,
        code: &str,
        relay: &Relay,
        handle: &str,
        alias: &str,
    ) -> Result<Pairing> {
        self.0.handle = wire::unhex(handle)?;
        Pairing::with_access(code, relay, self.0, Some(wire::unhex(alias)?))
    }
}
