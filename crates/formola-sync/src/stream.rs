//! One durable pending append. Reassemble grouped events before the reducer sees a command.
use crate::{
    device::Record,
    mls::Session,
    wire::{Frame, Head},
    *,
};
use formola_core::{Context, DomainEvent, State};
use serde_json::{Value, json};
use std::collections::BTreeSet;

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub(crate) struct Stamp {
    id: Id,
    first: u64,
    last: u64,
    digest: Hash,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Pending {
    pub stamp: Stamp,
    pub ops: Vec<String>,
    pub frames: Vec<Frame>,
}
#[derive(Serialize, Deserialize)]
struct Payload {
    stamp: Stamp,
    #[serde(with = "serde_bytes")]
    event: Vec<u8>,
}
struct Group {
    op: String,
    parts: Vec<Vec<u8>>,
}
fn split(event: &DomainEvent) -> Result<Group> {
    let mut value = serde_json::to_value(event).map_err(|_| Error::Invalid)?;
    let parts = value["changes"].take();
    let a = parts.as_array().ok_or(Error::Invalid)?;
    if !(1..=64).contains(&a.len()) {
        return Err(Error::Limit);
    }
    let mut events = vec![];
    for (i, part) in a.iter().enumerate() {
        value["changes"] = json!([part]);
        let b = serde_json::to_vec(&(i, a.len(), &value)).map_err(|_| Error::Invalid)?;
        if b.len() > 120 * 1024 {
            return Err(Error::Limit);
        }
        events.push(b);
    }
    Ok(Group {
        op: event.op().into(),
        parts: events,
    })
}
fn combine(parts: &[Vec<u8>]) -> Result<Vec<DomainEvent>> {
    let mut events = vec![];
    let mut start = 0;
    let mut seen = BTreeSet::new();
    while start < parts.len() {
        let (index, n, mut event): (usize, usize, Value) =
            serde_json::from_slice(&parts[start]).map_err(|_| Error::Invalid)?;
        check(index == 0 && (1..=parts.len() - start).contains(&n))?;
        let mut all = vec![];
        check(event.is_object())?;
        event["changes"] = Value::Null;
        for (i, raw) in parts[start..start + n].iter().enumerate() {
            let (j, count, mut v): (usize, usize, Value) =
                serde_json::from_slice(raw).map_err(|_| Error::Invalid)?;
            check(v.is_object())?;
            let a = v["changes"].take();
            check(
                i == j && n == count && event == v && a.as_array().is_some_and(|a| a.len() == 1),
            )?;
            all.push(a[0].clone())
        }
        event["changes"] = Value::Array(all);
        let op: DomainEvent = serde_json::from_value(event).map_err(|_| Error::Invalid)?;
        check(seen.insert(op.op().to_owned()) && split(&op)?.parts == parts[start..start + n])?;
        events.push(op);
        start += n;
    }
    Ok(events)
}
fn digest_parts(parts: &[Vec<u8>]) -> Hash {
    let mut input = vec![];
    for part in parts {
        input.extend((part.len() as u32).to_be_bytes());
        input.extend(part);
    }
    hash(&input)
}
fn last(stamp: &Option<Stamp>) -> u64 {
    stamp.as_ref().map_or(0, |s| s.last)
}
fn next(stamp: &Option<Stamp>, parts: Vec<Vec<u8>>, id: Id) -> Result<(Stamp, Vec<Vec<u8>>)> {
    if parts.is_empty() || parts.len() > 64 || id[6] >> 4 != 4 || id[8] >> 6 != 2 {
        return Err(Error::Invalid);
    }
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
fn apply(
    state: &mut State,
    person: &str,
    device: &str,
    events: &[DomainEvent],
    now: u64,
) -> Result<()> {
    for e in events {
        check(e.actor() == person && e.device() == device && e.workspace() == state.workspace())?;
        state.replay(&Context::local(&id(), now).authenticated(person, device), e)?;
    }
    Ok(())
}
fn seal(
    session: &mut Session,
    handle: Hash,
    mut at: Head,
    stamp: &Stamp,
    parts: Vec<Vec<u8>>,
) -> Result<Vec<Frame>> {
    let mut frames = vec![];
    let mut size = 0;
    let count = parts.len() as u16;
    for (i, event) in parts.into_iter().enumerate() {
        let id = random()?;
        let data = session.seal(
            &encode(&Payload {
                stamp: stamp.clone(),
                event,
            })?,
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
    pub(crate) fn verify(&self, queue: &[DomainEvent]) -> Result<()> {
        let events = queue.get(..self.ops.len()).ok_or(Error::Continuity)?;
        let mut parts = vec![];
        for (op, e) in self.ops.iter().zip(events) {
            check(op == e.op())?;
            parts.extend(split(e)?.parts);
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
        for event in queue {
            let group = split(event)?;
            let extra = group.parts.iter().map(|p| p.len() + 4096).sum::<usize>();
            if bytes + extra > PAGE
                || parts.len() + group.parts.len() > 64
                || retry.is_some_and(|old| ops.len() >= old.ops.len())
            {
                break;
            }
            bytes += extra;
            ops.push(group.op);
            parts.extend(group.parts);
        }
        if ops.is_empty() || self.skipped + parts.len() > 256 {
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
        let mut session = self.session()?;
        let frames = seal(&mut session, self.scope.handle, self.at, &stamp, parts)?;
        self.snapshot = session.save()?.into();
        self.pending = Some(Pending { stamp, ops, frames });
        Ok(())
    }
    /// Verify a complete atomic page before applying anything. Discard this transient
    /// record on any failure. A self echo is byte comparison, never self-decryption.
    pub fn receive(
        &mut self,
        frames: &[Frame],
        queue: &[DomainEvent],
        now: u64,
    ) -> Result<(Vec<String>, Vec<DomainEvent>)> {
        if frames.is_empty() || frames.len() > 64 || frames.iter().any(|f| f.kind.is_some()) {
            return Err(Error::Invalid);
        }
        let new = end(self.at, frames)?;
        if self.pending.as_ref().is_some_and(|p| p.frames == frames) {
            let p = self.pending.take().ok_or(Error::Continuity)?;
            let events = queue.get(..p.ops.len()).ok_or(Error::Continuity)?;
            p.verify(queue)?;
            let me = self.keys.fingerprint();
            let member = self
                .roster
                .iter_mut()
                .find(|m| m.pin == me)
                .ok_or(Error::Authentication)?;
            apply(&mut self.base, &member.person, &member.device, events, now)?;
            member.stamp = Some(p.stamp);
            self.at = new;
            self.observe_deletions(now);
            return Ok((p.ops, vec![]));
        }
        let mut session = self.session()?;
        let mut at = self.at;
        let mut received = None;
        let mut parts = vec![];
        for (i, f) in frames.iter().enumerate() {
            let aad = at.aad(self.scope.handle, 1, f.id, i as u16, frames.len() as u16);
            let (sender, data) = session.open(&f.data, &aad)?;
            check(sender != self.keys.fingerprint())?;
            let payload: Payload = decode(&data)?;
            if let Some((pin, s)) = &received {
                check(&sender == pin && s == &payload.stamp)?
            } else {
                received = Some((sender, payload.stamp));
            }
            parts.push(payload.event);
            at.advance(f)?;
        }
        let (sender, stamp) = received.ok_or(Error::Invalid)?;
        let member = self
            .roster
            .iter_mut()
            .find(|m| m.pin == sender)
            .ok_or(Error::Authentication)?;
        let (expected, parts) = next(&member.stamp, parts, stamp.id)?;
        check(stamp == expected)?;
        let events = combine(&parts)?;
        apply(&mut self.base, &member.person, &member.device, &events, now)?;
        member.stamp = Some(stamp);
        self.snapshot = session.save()?.into();
        self.at = new;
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
        self.observe_deletions(now);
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
    #[test]
    fn grouped_delete_is_one_64_frame_transition() -> Result<()> {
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
        let mut parts = split(&e)?.parts;
        assert_eq!(parts.len(), 64);
        let backup = parts[1].clone();
        parts[1] = parts[0].clone();
        assert!(combine(&parts).is_err());
        parts[1] = backup;
        assert!(combine(&[b"[0,1,7]".to_vec()]).is_err());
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
            },
        ];
        let mut r = Record {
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
            base,
            pending: None,
            stage: None,
            skipped: 0,
            skipped_handshakes: 0,
            paused: false,
            unlinked: false,
            retired: false,
            trash: Default::default(),
        };
        let mut frames = seal(&mut sender, handle, at, &stamp, parts)?;
        let original = hash(&r.snapshot);
        for boundary in 0..64 {
            assert!(r.receive(&frames[..boundary], &[], 42).is_err());
            assert!(r.at == at && r.roster[0].stamp.is_none() && hash(&r.snapshot) == original);
        }
        frames[63].data[0] ^= 1;
        assert!(r.receive(&frames, &[], 42).is_err());
        assert!(r.at == at && r.roster[0].stamp.is_none() && hash(&r.snapshot) == original);
        frames[63].data[0] ^= 1;
        let (_, events) = r.receive(&frames, &[], 42)?;
        assert_eq!(events.len(), 1);
        assert_eq!(r.at.head, 64);
        assert!(r.roster[0].stamp == Some(stamp));
        assert_eq!(r.base.deleted_ops(), vec![op]);
        assert!(r.receive(&frames, &[], 42).is_err());
        Ok(())
    }
}
