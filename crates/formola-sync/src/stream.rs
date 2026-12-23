//! One durable pending append. Reassemble grouped events before the reducer sees a command.
use crate::{
    clock::Clock,
    device::Record,
    mls::Session,
    wire::{Frame, Head},
    *,
};
use formola_core::DomainEvent;
#[cfg(test)]
use formola_core::{Context, State};
use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub(crate) struct Stamp {
    id: Id,
    first: u64,
    last: u64,
    digest: Hash,
}
impl Stamp {
    pub fn valid(&self) -> bool {
        self.first > 0
            && self.last >= self.first
            && self.last - self.first < 64
            && self.id[6] >> 4 == 4
            && self.id[8] >> 6 == 2
    }
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Pending {
    pub stamp: Stamp,
    pub ops: Vec<String>,
    pub frames: Vec<Frame>,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Payload {
    stamp: Stamp,
    #[serde(with = "serde_bytes")]
    event: Vec<u8>,
}

use serde_bytes::{ByteArray, ByteBuf};
type UuidBytes = ByteArray<16>;
type Part = (usize, usize, Value);

// The legacy profile stays pinned for existing installations. Only new
// groups negotiate packed changes, at invitation and checkpoint time.
#[derive(Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Profile {
    #[default]
    Legacy,
    Packed,
    Team16,
}

impl Profile {
    pub fn devices(self) -> usize {
        match self {
            Self::Team16 => formola_core::TEAM_DEVICES,
            Self::Legacy | Self::Packed => 8,
        }
    }
    fn part_limit(self) -> usize {
        match self {
            Self::Legacy => 120 * 1024,
            Self::Packed | Self::Team16 => 124 * 1024,
        }
    }
    pub fn legacy(&self) -> bool {
        *self == Self::Legacy
    }
}

const IDS: [&str; 4] = ["workspace", "device", "actor", "op"];
fn take_id(value: &mut Value, field: &str) -> Result<UuidBytes> {
    let text = value
        .as_object_mut()
        .and_then(|v| v.remove(field))
        .ok_or(Error::Invalid)?;
    let s = text
        .as_str()
        .filter(|s| formola_core::valid_id(s))
        .ok_or(Error::Invalid)?;
    Ok(uuid::Uuid::parse_str(s)
        .map_err(|_| Error::Invalid)?
        .into_bytes()
        .into())
}

fn split(profile: Profile, event: &DomainEvent) -> Result<Vec<Vec<u8>>> {
    let mut value = serde_json::to_value(event).map_err(|_| Error::Invalid)?;
    let Some(Value::Array(changes)) = value.as_object_mut().and_then(|v| v.remove("changes"))
    else {
        return Err(Error::Invalid);
    };
    let count = changes.len();
    if !(1..=64).contains(&count) {
        return Err(Error::Limit);
    }
    let mut ids = vec![];
    if !profile.legacy() {
        for field in IDS {
            ids.push(take_id(&mut value, field)?);
        }
    }
    let mut events = Vec::with_capacity(count);
    for (i, mut part) in changes.into_iter().enumerate() {
        let b = if profile.legacy() {
            value["changes"] = Value::Array(vec![part]);
            serde_json::to_vec(&(i, count, &value)).map_err(|_| Error::Invalid)?
        } else {
            let entity = take_id(&mut part, "id")?;
            encode(&(i, count, &ids, entity, &value, part))?
        };
        if b.len() > profile.part_limit() {
            return Err(Error::Limit);
        }
        events.push(b);
    }
    Ok(events)
}

fn parse(profile: Profile, bytes: &[u8]) -> Result<Part> {
    if profile.legacy() {
        return serde_json::from_slice(bytes).map_err(|_| Error::Invalid);
    }
    let (index, count, ids, entity, mut event, mut change): (
        usize,
        usize,
        [UuidBytes; 4],
        UuidBytes,
        Value,
        Value,
    ) = decode(bytes)?;
    check(event.is_object() && change.is_object())?;
    for (key, id) in IDS.into_iter().zip(ids) {
        event[key] = Value::String(uuid::Uuid::from_bytes(*id).to_string());
    }
    change["id"] = Value::String(uuid::Uuid::from_bytes(*entity).to_string());
    event["changes"] = Value::Array(vec![change]);
    Ok((index, count, event))
}

fn take_change(event: &mut Value) -> Result<Value> {
    let Some(Value::Array(mut changes)) = event.as_object_mut().and_then(|v| v.remove("changes"))
    else {
        return Err(Error::Invalid);
    };
    check(changes.len() == 1)?;
    changes.pop().ok_or(Error::Invalid)
}

fn combine(profile: Profile, parts: &[Vec<u8>]) -> Result<Vec<DomainEvent>> {
    let mut events = vec![];
    let mut start = 0;
    let mut seen = BTreeSet::new();
    while start < parts.len() {
        let (index, n, mut event) = parse(profile, &parts[start])?;
        check(index == 0 && (1..=parts.len() - start).contains(&n))?;
        let mut all = Vec::with_capacity(n);
        all.push(take_change(&mut event)?);
        for i in 1..n {
            let (j, count, mut v) = parse(profile, &parts[start + i])?;
            all.push(take_change(&mut v)?);
            check(i == j && n == count && event == v)?;
        }
        event["changes"] = Value::Array(all);
        let op: DomainEvent = serde_json::from_value(event).map_err(|_| Error::Invalid)?;
        // Require exact canonical re-encoding, including map multiplicity, UUID
        // representation, all entity ordinals and the complete DomainEvent schema.
        check(seen.insert(op.op().to_owned()) && split(profile, &op)? == parts[start..start + n])?;
        events.push(op);
        start += n;
    }
    Ok(events)
}
fn digest_parts(parts: &[Vec<u8>]) -> Hash {
    let mut input = aws_lc_rs::digest::Context::new(&SHA256);
    for part in parts {
        input.update(&(part.len() as u32).to_be_bytes());
        input.update(part);
    }
    let mut result = [0; 32];
    result.copy_from_slice(input.finish().as_ref());
    result
}
fn last(stamp: &Option<Stamp>) -> u64 {
    stamp.as_ref().map_or(0, |s| s.last)
}
fn next(stamp: &Option<Stamp>, parts: Vec<Vec<u8>>, id: Id) -> Result<(Stamp, Vec<Vec<u8>>)> {
    if parts.is_empty() || parts.len() > 64 || id[6] >> 4 != 4 || id[8] >> 6 != 2 {
        return Err(Error::Invalid);
    }
    check(stamp.as_ref().is_none_or(|old| old.id != id))?;
    let first = last(stamp).checked_add(1).ok_or(Error::Limit)?;
    let last = first
        .checked_add(parts.len() as u64 - 1)
        .ok_or(Error::Limit)?;
    let digest = digest_parts(&parts);
    Ok((
        Stamp {
            id,
            first,
            last,
            digest,
        },
        parts,
    ))
}
pub(crate) fn end(mut at: Head, frames: &[Frame]) -> Result<Head> {
    for frame in frames {
        at.advance(frame)?
    }
    Ok(at)
}
// Leave ample space for the stamp, CBOR lengths and MLS framing. Count
// ciphertexts (ratchet steps), independently of logical entity sequences.
fn batches(profile: Profile, mut parts: &[Vec<u8>]) -> Vec<&[Vec<u8>]> {
    let limit = if profile.legacy() { 1 } else { 32 };
    let mut batches = vec![];
    while !parts.is_empty() {
        let mut n = 1;
        let mut size = parts[0].len();
        while n < parts.len().min(limit) && size + parts[n].len() <= profile.part_limit() {
            size += parts[n].len();
            n += 1;
        }
        let (batch, rest) = parts.split_at(n);
        batches.push(batch);
        parts = rest;
    }
    batches
}
fn payload(profile: Profile, stamp: &Stamp, parts: &[Vec<u8>]) -> Result<Vec<u8>> {
    if profile.legacy() {
        let [event] = parts else {
            return Err(Error::Invalid);
        };
        return encode(&Payload {
            stamp: stamp.clone(),
            event: event.clone(),
        });
    }
    let parts: Vec<_> = parts.iter().map(|e| serde_bytes::Bytes::new(e)).collect();
    encode(&(
        2u8,
        ByteArray::new(stamp.id),
        stamp.first,
        stamp.last,
        ByteArray::new(stamp.digest),
        parts,
    ))
}
fn unpack(profile: Profile, data: &[u8]) -> Result<(Stamp, Vec<Vec<u8>>)> {
    if profile.legacy() {
        let old: Payload = decode(data)?;
        return Ok((old.stamp, vec![old.event]));
    }
    let (v, id, first, last, digest, events): (
        u8,
        UuidBytes,
        u64,
        u64,
        ByteArray<32>,
        Vec<ByteBuf>,
    ) = decode(data)?;
    if v != 2 {
        return Err(Error::Incompatible);
    }
    if !(1..=32).contains(&events.len()) {
        return Err(Error::Limit);
    }
    let stamp = Stamp {
        id: *id,
        first,
        last,
        digest: *digest,
    };
    let parts: Vec<_> = events.into_iter().map(ByteBuf::into_vec).collect();
    check(payload(profile, &stamp, &parts)? == data)?;
    Ok((stamp, parts))
}
fn seal(
    session: &mut Session,
    handle: Hash,
    mut at: Head,
    profile: Profile,
    stamp: &Stamp,
    batches: &[&[Vec<u8>]],
) -> Result<Vec<Frame>> {
    let mut frames = vec![];
    let mut size = 0;
    let count = batches.len() as u16;
    for (i, parts) in batches.iter().enumerate() {
        let id = random()?;
        let data = session.seal(
            &payload(profile, stamp, parts)?,
            at.aad(handle, 1, id, i as u16, count),
        )?;
        size += data.len();
        if size > PAGE {
            return Err(Error::Limit);
        }
        let frame = Frame {
            id,
            kind: None,
            data,
        };
        at.advance(&frame)?;
        frames.push(frame)
    }
    Ok(frames)
}
impl Pending {
    pub(crate) fn holds(&self, ops: &[String]) -> bool {
        self.ops.iter().any(|op| ops.contains(op))
    }
    pub(crate) fn verify(&self, profile: Profile, queue: &[DomainEvent]) -> Result<()> {
        let events = queue.get(..self.ops.len()).ok_or(Error::Continuity)?;
        let mut parts = vec![];
        for (op, e) in self.ops.iter().zip(events) {
            check(op == e.op())?;
            parts.extend(split(profile, e)?);
        }
        check(digest_parts(&parts) == self.stamp.digest)
    }
}
impl Record {
    /// Caller persists the new ratchet and exact pending ciphertext before any transmission.
    pub fn reserve(&mut self, queue: &[DomainEvent]) -> Result<()> {
        let mut parts = vec![];
        let mut ops = vec![];
        let mut bytes = 0;
        let retry = self.pending.as_ref();
        for event in queue
            .iter()
            .take(retry.map_or(64, |pending| pending.ops.len()))
        {
            let group = split(self.profile, event)?;
            let extra = group.iter().map(|p| p.len() + 4096).sum::<usize>();
            if bytes + extra > PAGE || parts.len() + group.len() > 64 {
                break;
            }
            bytes += extra;
            ops.push(event.op().into());
            parts.extend(group);
        }
        if ops.is_empty() {
            return Err(Error::Limit);
        }
        let (stamp, parts) = next(
            &self.member(self.keys.fingerprint())?.stamp,
            parts,
            retry.map_or_else(|| uuid::Uuid::new_v4().into_bytes(), |p| p.stamp.id),
        )?;
        if let Some(old) = retry {
            check(old.stamp == stamp && old.ops == ops)?;
            if !old.frames.is_empty() {
                return Ok(());
            }
        }
        let batches = batches(self.profile, &parts);
        if self.skipped + batches.len() > 256 {
            return Err(Error::Limit);
        }
        let mut session = self.session()?;
        let frames = seal(
            &mut session,
            self.scope.handle,
            self.at,
            self.profile,
            &stamp,
            &batches,
        )?;
        self.snapshot = session.save()?.into();
        self.pending = Some(Pending { stamp, ops, frames });
        Ok(())
    }
    /// Authenticate the entire affected closure before transmission.
    /// Only mutate the transient record. Drop it on any error and never
    /// persist this preview without an exact receipt or self echo.
    pub(crate) fn preview_ack(
        &mut self,
        w: Option<&formola_store::Workspace>,
        queue: &[DomainEvent],
        clock: Clock,
    ) -> Result<()> {
        let p = self.pending.as_ref().ok_or(Error::Continuity)?;
        let events = queue.get(..p.ops.len()).ok_or(Error::Continuity)?;
        p.verify(self.profile, queue)?;
        let me = self.keys.fingerprint();
        let member = self
            .roster
            .iter_mut()
            .find(|m| m.pin == me)
            .ok_or(Error::Unverified)?;
        self.base.apply(
            w,
            &member.person,
            &member.device,
            events,
            clock.local,
            self.signer.as_ref().map(|_| &mut self.trash),
        )?;
        clock.settle(&mut self.trash);
        Ok(())
    }

    /// The complete receipt or an exact own echo matched the preview.
    pub(crate) fn acknowledge(&mut self, new: Head) -> Result<Vec<String>> {
        let p = self.pending.take().ok_or(Error::Continuity)?;
        let me = self.keys.fingerprint();
        let member = self
            .roster
            .iter_mut()
            .find(|m| m.pin == me)
            .ok_or(Error::Unverified)?;
        member.stamp = Some(p.stamp);
        self.at = new;
        Ok(p.ops)
    }
    /// Verify a complete atomic page before applying anything. Discard this transient
    /// record on any failure. A self echo is byte comparison, never self-decryption.
    pub fn receive(
        &mut self,
        w: Option<&formola_store::Workspace>,
        frames: &[Frame],
        queue: &[DomainEvent],
        clock: Clock,
    ) -> Result<(Vec<String>, Vec<DomainEvent>)> {
        if frames.is_empty() || frames.len() > 64 || frames.iter().any(|f| f.kind.is_some()) {
            return Err(Error::Invalid);
        }
        if self.pending.as_ref().is_some_and(|p| p.frames == frames) {
            let new = end(self.at, frames)?;
            self.preview_ack(w, queue, clock)?;
            return Ok((self.acknowledge(new)?, vec![]));
        }
        let mut session = self.session()?;
        let mut at = self.at;
        let mut received = None;
        let mut parts = vec![];
        for (i, f) in frames.iter().enumerate() {
            let aad = at.aad(self.scope.handle, 1, f.id, i as u16, frames.len() as u16);
            let (sender, data) = session.open(&f.data, &aad)?;
            check(sender != self.keys.fingerprint())?;
            let (stamp, mut batch) = unpack(self.profile, &data)?;
            if parts.len() + batch.len() > 64 {
                return Err(Error::Limit);
            }
            if let Some((pin, s)) = &received {
                check(&sender == pin && s == &stamp)?
            } else {
                received = Some((sender, stamp));
            }
            parts.append(&mut batch);
            at.advance(f)?;
        }
        let (sender, stamp) = received.ok_or(Error::Invalid)?;
        let member = self
            .roster
            .iter_mut()
            .find(|m| m.pin == sender)
            .ok_or(Error::Unverified)?;
        let (expected, parts) = next(&member.stamp, parts, stamp.id)?;
        check(stamp == expected)?;
        let events = combine(self.profile, &parts)?;
        self.base.apply(
            w,
            &member.person,
            &member.device,
            &events,
            clock.local,
            self.signer.as_ref().map(|_| &mut self.trash),
        )?;
        clock.settle(&mut self.trash);
        member.stamp = Some(stamp);
        self.snapshot = session.save()?.into();
        self.at = at;
        if let Some(p) = &mut self.pending {
            // Every competing page consumes the predecessor, proving this particular reservation absent.
            check(
                !p.frames
                    .iter()
                    .any(|f| frames.iter().any(|other| f.id == other.id)),
            )?;
            self.skipped += p.frames.len();
            if self.skipped > 256 {
                return Err(Error::Review);
            }
            p.frames.clear();
        }
        Ok((vec![], events))
    }
}

pub fn monotone(before: &Option<Stamp>, after: &Option<Stamp>) -> bool {
    match (before, after) {
        (None, _) => true,
        (Some(_), None) => false,
        (Some(a), Some(b)) => a == b || b.first > a.last && b.last >= b.first,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        device::Member,
        mls::{Candidate, Keys, Rotation},
        recovery::{Floor, Scope},
        wire::Access,
    };
    use serde_json::json;
    #[test]
    fn independent_change_encodings_and_negative_controls() -> Result<()> {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/sync/change.json")).unwrap();
        let bytes = |key: &str| hex::decode(fixture[key].as_str().unwrap()).unwrap();
        let e: DomainEvent = serde_json::from_value(fixture["event"].clone()).unwrap();
        let compact = split(Profile::Packed, &e)?;
        let legacy = split(Profile::Legacy, &e)?;
        assert_eq!(legacy, [bytes("legacyHex")]);
        assert_eq!(compact, [bytes("partHex")]);
        assert!(combine(Profile::Legacy, &compact).is_err());
        assert!(combine(Profile::Packed, &legacy).is_err());
        assert!(combine(Profile::Legacy, &legacy)? == [e.clone()]);
        assert!(combine(Profile::Packed, &compact)? == [e]);
        let (stamp, compact) = next(
            &None,
            compact,
            uuid::Uuid::parse_str(fixture["batch"].as_str().unwrap())
                .unwrap()
                .into_bytes(),
        )?;
        assert_eq!(stamp.digest.as_slice(), bytes("sha256"));
        assert!(next(&Some(stamp.clone()), compact.clone(), stamp.id).is_err());
        let packed = payload(Profile::Packed, &stamp, &compact)?;
        assert_eq!(packed, bytes("payloadHex"));
        assert!(unpack(Profile::Packed, &packed)? == (stamp.clone(), compact.clone()));
        assert!(unpack(Profile::Legacy, &packed).is_err());
        assert!(unpack(Profile::Packed, &payload(Profile::Legacy, &stamp, &legacy)?).is_err());
        let mut skew = packed.clone();
        skew[1] = 3;
        assert!(matches!(
            unpack(Profile::Packed, &skew),
            Err(Error::Incompatible)
        ));
        let many = vec![compact[0].clone(); 33];
        assert_eq!(
            batches(Profile::Packed, &many)
                .iter()
                .map(|s| s.len())
                .collect::<Vec<_>>(),
            [32, 1]
        );
        assert!(matches!(
            unpack(Profile::Packed, &payload(Profile::Packed, &stamp, &many)?),
            Err(Error::Limit)
        ));
        for n in 0..packed.len() {
            assert!(unpack(Profile::Packed, &packed[..n]).is_err());
        }
        // A noncanonical encoding of integer zero is still a distinct event byte sequence.
        let mut bad = compact[0].clone();
        bad.insert(1, 24);
        assert!(combine(Profile::Packed, &[bad]).is_err());
        let mut bad = compact[0].clone();
        bad.push(0);
        assert!(combine(Profile::Packed, &[bad]).is_err());
        assert!(decode::<Value>(&[0x81; 128]).is_err());
        Ok(())
    }

    #[test]
    fn encrypted_delta_budget_includes_existing_body() -> Result<()> {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/sync/change.json")).unwrap();
        let handle = random()?;
        let mut sender = Keys::generate()?.create(handle)?;
        let mut at = Head {
            r#gen: 1,
            head: 0,
            prev: random()?,
        };
        let mut previous = None;
        let mut bytes = 0;
        for page in [64, 36] {
            let mut parts = vec![];
            for _ in 0..page {
                let mut event = fixture["event"].clone();
                event["op"] = id().into();
                event["changes"][0]["id"] = id().into();
                event["changes"][0]["values"]["body"] = "x".repeat(640).into();
                parts.extend(split(
                    Profile::Packed,
                    &serde_json::from_value(event).unwrap(),
                )?);
            }
            let (stamp, parts) = next(&previous, parts, uuid::Uuid::new_v4().into_bytes())?;
            let frames = seal(
                &mut sender,
                handle,
                at,
                Profile::Packed,
                &stamp,
                &batches(Profile::Packed, &parts),
            )?;
            at = end(at, &frames)?;
            bytes += frames.iter().map(|f| f.data.len()).sum::<usize>();
            previous = Some(stamp);
        }
        assert_eq!(last(&previous), 100);
        assert_eq!(at.head, 4);
        assert!(bytes <= 96 * 1024, "{bytes} encrypted bytes");
        Ok(())
    }

    #[test]
    fn grouped_delete_is_one_64_frame_transition() -> Result<()> {
        grouped_delete(Profile::Legacy, 64)?;
        grouped_delete(Profile::Packed, 2)
    }
    fn grouped_delete(profile: Profile, frame_count: usize) -> Result<()> {
        let workspace = id();
        let parent = id();
        let author = id();
        let device = id();
        let peer = id();
        let guest = id();
        let incarnation = id();
        let mut state = State::new(&workspace, "Checks", &author, &device, &incarnation)?;
        state.bind(&author, &device, "Owner", 0)?;
        state.bind(&guest, &peer, "Member", 1)?;
        let ctx = || Context::local(&id(), 42);
        for i in 0..64 {
            let fields = if i == 0 {
                json!({"title":"Parent"})
            } else {
                json!({"title":"Child","parent":parent,"rank":i.to_string()})
            };
            state.apply(&ctx(),"issue.create",&json!({"incarnation":incarnation,"op":id(),"issue":if i==0{parent.clone()}else{id()},"fields":fields}))?;
        }
        let base = State::join(&state.checkpoint(), &peer, &id())?;
        let preview = state.query(
            &ctx(),
            "issue.deletePreview",
            &json!({"issue":parent,"action":"delete"}),
        )?;
        let expected = state.query(&ctx(), "issue.get", &json!({"issue":parent}))?;
        let op = id();
        state.apply(&ctx(),"issue.delete",&json!({"incarnation":incarnation,"op":op,"issue":parent,"scopeDigest":preview["scopeDigest"],"viewSequence":state.head().to_string(),"expected":expected["revision"]}))?;
        let e = state.event(&op).unwrap();
        let mut parts = split(profile, &e)?;
        assert_eq!(parts.len(), 64);
        let backup = parts[1].clone();
        parts[1] = parts[0].clone();
        assert!(combine(profile, &parts).is_err());
        parts[1] = backup;
        assert!(combine(profile, &[b"[0,1,7]".to_vec()]).is_err());
        let overflow = Stamp {
            id: [0; 16],
            first: u64::MAX,
            last: u64::MAX,
            digest: [0; 32],
        };
        assert!(matches!(
            next(
                &Some(overflow),
                parts.clone(),
                uuid::Uuid::new_v4().into_bytes()
            ),
            Err(Error::Limit)
        ));
        let (stamp, parts) = next(&None, parts, uuid::Uuid::new_v4().into_bytes())?;
        let owner = Keys::generate()?;
        let access = Access::fresh(random()?)?;
        let handle = access.handle;
        let mut sender = owner.create(handle)?;
        let candidate = Candidate::new()?;
        let (_, welcome) = sender.propose(Rotation::Add(&candidate.package), vec![])?;
        sender.accept()?;
        let (keys, receiver) = candidate.join(handle, 2, owner.fingerprint(), &welcome.unwrap())?;
        let scope = Scope {
            handle,
            origin: "synthetic".into(),
            owner: owner.fingerprint(),
            verifier: vec![],
        };
        let at = Head {
            r#gen: 2,
            head: 0,
            prev: random()?,
        };
        let members = vec![
            Member {
                pin: scope.owner,
                device,
                person: author,
                writer: 0,
                slot: random()?,
                alias: random()?,
                digest: random()?,
                stamp: None,
                label: None,
            },
            Member {
                pin: keys.fingerprint(),
                device: peer,
                person: guest,
                writer: 1,
                slot: access.slot,
                alias: access.slot,
                digest: hash(&access.bearer),
                stamp: None,
                label: None,
            },
        ];
        let mut r = Record {
            outstanding: None,
            reply: None,
            profile,
            scope,
            access,
            keys,
            signer: None,
            snapshot: receiver.save()?.into(),
            at,
            floor: Floor {
                r#gen: 2,
                digest: random()?,
            },
            roster: members,
            serial: 2,
            seconds: 42,
            base: crate::device::Accepted::new(base)?,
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
            trash: Default::default(),
        };
        let now = Clock {
            local: 42,
            server: None,
        };
        let mut frames = seal(
            &mut sender,
            handle,
            at,
            profile,
            &stamp,
            &batches(profile, &parts),
        )?;
        let original = hash(&r.snapshot);
        assert_eq!(frames.len(), frame_count);
        for boundary in 0..frame_count {
            assert!(r.receive(None, &frames[..boundary], &[], now).is_err());
            assert!(r.at == at && r.roster[0].stamp.is_none() && hash(&r.snapshot) == original);
        }
        frames[frame_count - 1].data[0] ^= 1;
        assert!(r.receive(None, &frames, &[], now).is_err());
        assert!(r.at == at && r.roster[0].stamp.is_none() && hash(&r.snapshot) == original);
        frames[frame_count - 1].data[0] ^= 1;
        let (_, events) = r.receive(None, &frames, &[], now)?;
        assert_eq!(events.len(), 1);
        assert_eq!(r.at.head as usize, frame_count);
        assert!(r.roster[0].stamp == Some(stamp));
        assert_eq!(r.base.state(None)?.deleted_ops(), vec![op]);
        assert!(r.receive(None, &frames, &[], now).is_err());
        Ok(())
    }
}
