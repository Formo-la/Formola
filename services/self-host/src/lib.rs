//! Transactional relay protocol shared by the Linux relay and the Worker.
//! Handles opaque authenticated records, never issue commands or keys.
#![forbid(unsafe_code)]
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use subtle::ConstantTimeEq;
#[cfg(all(not(target_arch = "wasm32"), feature = "server"))]
mod enroll;
#[cfg(all(not(target_arch = "wasm32"), feature = "server"))]
mod mailbox;
#[cfg(all(not(target_arch = "wasm32"), feature = "server"))]
pub mod native;
mod quota;
#[cfg(target_arch = "wasm32")]
mod wasm;

pub const PAGE: usize = 524288;
pub const HEADER: usize = 32768;
/// In place of a cut, `pause` with this gives up the one before.
const NO_CUT: &str = "00000000000000000000000000000000";
pub type Result<T> = std::result::Result<T, Fault>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Invalid,
    Denied,
    /// A cut adds a device whose invitation is over. That never changes back.
    Invitation,
    Stale,
    Capacity,
    Busy,
    Conflict,
    Missing,
    Storage,
    Version,
    Rate(u64),
}
impl Fault {
    pub fn status(self) -> (u16, &'static str) {
        match self {
            Self::Invalid => (400, "invalid"),
            Self::Denied => (403, "denied"),
            Self::Invitation => (403, "invitation"),
            Self::Stale => (409, "stale"),
            Self::Capacity => (413, "capacity"),
            Self::Busy => (409, "paused"),
            Self::Conflict => (409, "conflict"),
            Self::Missing => (404, "absent"),
            Self::Storage => (503, "unknown"),
            Self::Version => (400, "incompatible"),
            Self::Rate(_) => (429, "throttled"),
        }
    }
    pub fn body(self) -> Vec<u8> {
        let (_, code) = self.status();
        let mut v = json!({"v":1,"error":code});
        if let Self::Rate(n) = self {
            v["retryAfter"] = n.into();
        }
        v.to_string().into_bytes()
    }
}
use Fault::*;
pub fn hash(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}
pub fn valid(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|x| x.is_ascii_digit() || matches!(x, b'a'..=b'f'))
}
pub fn credential(s: &str) -> Result<String> {
    if !valid(s, 64) {
        return Err(Denied);
    }
    Ok(hash(&hex::decode(s).map_err(|_| Denied)?))
}
fn equal(a: &str, b: &str) -> bool {
    a.as_bytes().ct_eq(b.as_bytes()).into()
}

/// All calls must use one synchronous rollback-on-error transaction.
/// Keys are scoped by authenticated handle by the storage adapter.
pub trait Records {
    fn get(&self, k: &str) -> Result<Option<Vec<u8>>>;
    fn set(&self, k: &str, v: &[u8]) -> Result<()>;
    fn delete(&self, k: &str) -> Result<()>;
    fn clean(&self, prefix: &str) -> Result<u32>;
}
fn load<T: serde::de::DeserializeOwned>(db: &dyn Records, k: &str) -> Result<Option<T>> {
    db.get(k)?
        .map(|bytes| serde_json::from_slice(&bytes).map_err(|_| Storage))
        .transpose()
}
fn save(db: &dyn Records, k: &str, v: &impl Serialize) -> Result<()> {
    db.set(k, &serde_json::to_vec(v).map_err(|_| Storage)?)
}
// Derived struct decoders also accept positional arrays. The v1 protocol
// requires JSON objects, including each descriptor in the frame and roster lists.
struct Object<T>(T);
impl<'de, T: Deserialize<'de>> Deserialize<'de> for Object<T> {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        struct Named<T>(std::marker::PhantomData<T>);
        impl<'de, T: Deserialize<'de>> serde::de::Visitor<'de> for Named<T> {
            type Value = Object<T>;
            fn expecting(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
                f.write_str("a JSON object")
            }
            fn visit_map<M: serde::de::MapAccess<'de>>(
                self,
                map: M,
            ) -> std::result::Result<Self::Value, M::Error> {
                T::deserialize(serde::de::value::MapAccessDeserializer::new(map)).map(Object)
            }
        }
        d.deserialize_map(Named(std::marker::PhantomData))
    }
}
// Optional fields may be absent. A supplied null (or an empty array in
// place of an omitted command field) must not bypass the closed wire schema.
fn present<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<T>, D::Error> {
    T::deserialize(d).map(Some)
}
fn populated<'de, T: Deserialize<'de>, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Vec<T>, D::Error> {
    let items = Vec::<Object<T>>::deserialize(d)?;
    if items.is_empty() {
        return Err(serde::de::Error::custom("empty command array"));
    }
    Ok(items.into_iter().map(|item| item.0).collect())
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Frame {
    id: String,
    size: u32,
    digest: String,
    #[serde(
        default,
        deserialize_with = "present",
        skip_serializing_if = "Option::is_none"
    )]
    kind: Option<String>,
}
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
struct Device {
    slot: String,
    digest: String,
    alias: String,
}
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Header {
    v: u32,
    handle: String,
    slot: String,
    r#gen: u32,
    #[serde(default, deserialize_with = "present")]
    head: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    prev: Option<String>,
    #[serde(default, deserialize_with = "present")]
    cut: Option<String>,
    #[serde(default, deserialize_with = "present")]
    index: Option<u32>,
    #[serde(default, deserialize_with = "present")]
    total: Option<u32>,
    #[serde(default, deserialize_with = "populated")]
    frames: Vec<Frame>,
    #[serde(default, deserialize_with = "populated")]
    roster: Vec<Device>,
}
pub struct Packet<'a> {
    h: Header,
    data: &'a [u8],
}
impl Packet<'_> {
    pub fn handle(&self) -> &str {
        &self.h.handle
    }
}
pub fn parse<'a>(op: &str, b: &'a [u8]) -> Result<Packet<'a>> {
    parse_limited(op, b, 8)
}

fn split_record(b: &[u8]) -> Result<(&[u8], &[u8])> {
    let len =
        u32::from_be_bytes(b.get(..4).ok_or(Invalid)?.try_into().map_err(|_| Invalid)?) as usize;
    if len > HEADER || b.len() < 4 + len {
        return Err(Invalid);
    }
    let raw = &b[4..4 + len];
    Ok((raw, &b[4 + len..]))
}

fn parse_limited<'a>(op: &str, b: &'a [u8], limit: usize) -> Result<Packet<'a>> {
    let (raw, data) = split_record(b)?;
    let Object(h): Object<Header> = serde_json::from_slice(raw).map_err(|_| Invalid)?;
    let allowed = match op {
        "head" | "transitions" | "retire" | "cleanup" => "",
        "activate" => "cut",
        "read" => "head",
        "append" => "head prev frames",
        "receipt" => "head frames",
        "pause" => "head prev cut",
        "transition" => "head prev cut roster frames",
        "stage" => "cut index frames",
        "publish" => "cut total",
        "checkpoint" | "recovery" => "index",
        _ => return Err(Invalid),
    };
    if h.head.is_some() != allowed.contains("head")
        || h.prev.is_some() != allowed.contains("prev")
        || h.cut.is_some() != allowed.contains("cut")
        || h.index.is_some() != allowed.contains("index")
        || h.total.is_some() != allowed.contains("total")
        || h.frames.is_empty() == allowed.contains("frames")
        || h.roster.is_empty() == allowed.contains("roster")
    {
        return Err(Invalid);
    }
    if h.v != 1 {
        return Err(Version);
    }
    if !valid(&h.handle, 64)
        || !valid(&h.slot, 32)
        || h.r#gen == 0
        || h.cut.as_ref().is_some_and(|v| !valid(v, 32))
        || h.prev.as_ref().is_some_and(|v| !valid(v, 64))
    {
        return Err(Invalid);
    }
    if h.frames.len() > 64 || h.roster.len() > limit {
        return Err(Capacity);
    }
    let mut offset = 0;
    let mut ids = BTreeSet::new();
    for f in &h.frames {
        if !valid(&f.id, 32)
            || !ids.insert(&f.id)
            || !valid(&f.digest, 64)
            || f.size == 0
            || f.size > 131072
            || f.kind.is_some() != (op == "stage")
        {
            return Err(Invalid);
        }
        let end = offset + f.size as usize;
        if end > PAGE {
            return Err(Capacity);
        }
        if op != "receipt" && hash(data.get(offset..end).ok_or(Invalid)?) != f.digest {
            return Err(Invalid);
        }
        offset = end;
    }
    if data.len() != if op == "receipt" { 0 } else { offset } {
        return Err(Invalid);
    }
    Ok(Packet { h, data })
}
#[derive(Default, Serialize, Deserialize)]
struct State {
    format: u8,
    // Require the matching activation marker so a version edit alone
    // cannot turn an ordinary record into a larger group.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    team_devices: Option<u8>,
    r#gen: u32,
    head: u32,
    prev: String,
    bytes: u32,
    total: u32,
    welcome: bool,
    owner: String,
    roster: Vec<Device>,
    /// The cut that may commit next, and until when nobody else writes.
    pause: Option<(String, u64)>,
    /// Cuts the owner gave up at this position. None of them can commit later.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    dropped: Vec<String>,
    pending: Option<Stage>,
    published: String,
    retired: bool,
    obsolete: Option<u32>,
    budgets: quota::Quota,
}
impl State {
    // A first member must be able to catch up after the remaining devices join.
    fn window(&self) -> u32 {
        if self.format == 2 { 16 } else { 8 }
    }
    fn paused(&self, now: u64) -> bool {
        self.pause.as_ref().is_some_and(|(_, end)| *end > now)
    }
    /// One device owns the group, so its newer cut takes the place of the one
    /// before. A copy of the older request may still be on its way and must not
    /// commit after that. Without a cut, everyone can write again at once.
    fn fence(&mut self, cut: Option<String>, now: u64) -> Result<()> {
        if cut.as_ref().is_some_and(|c| self.dropped.contains(c)) {
            return Err(Stale);
        }
        let old = self.pause.take();
        match old {
            Some((held, end)) if Some(&held) == cut.as_ref() && end > now => {
                self.pause = Some((held, end));
                return Ok(());
            }
            Some((held, _)) if Some(&held) != cut.as_ref() => {
                if self.dropped.len() == 16 {
                    self.dropped.remove(0);
                }
                self.dropped.push(held);
            }
            _ => {}
        }
        self.pause = cut.map(|c| (c, now + 120));
        Ok(())
    }
    /// The position moved. Every cut made for the one before is void already.
    fn moved(&mut self) {
        self.pause = None;
        self.dropped.clear();
    }
}
#[derive(Serialize, Deserialize)]
struct Stage {
    cut: String,
    op: String,
    start: u64,
    uploaded: u32,
    parts: Vec<Frame>,
    bytes: u32,
    manifest: String,
    added: Vec<String>,
}
impl Stage {
    /// After a day the parts have to be sent once more, from the first one on.
    fn over(&self, now: u64) -> bool {
        now >= self.start + 86400
    }
}
#[derive(Serialize, Deserialize)]
struct Batch {
    frames: Vec<Frame>,
    slot: String,
    prev: String,
}
#[derive(Serialize, Deserialize)]
struct Change {
    r#gen: u32,
    head: u32,
    prev: String,
    cut: String,
    frame: Frame,
    roster: Vec<Device>,
}
#[derive(Serialize, Deserialize)]
struct CutPart {
    meta: Frame,
}
/// Verified by the local credential adapter or trusted Worker binding, never deserialized from the public body.
pub struct Auth<'a> {
    pub digest: &'a str,
    pub alias: &'a str,
    pub now: u64,
    pub initialize: bool,
    pub recovery: bool,
    pub admitted: &'a [String],
}
fn response(v: Value, data: &[u8]) -> Result<Vec<u8>> {
    let bytes = serde_json::to_vec(&v).map_err(|_| Storage)?;
    if bytes.len() > HEADER || data.len() > PAGE {
        return Err(Storage);
    }
    let mut out = Vec::with_capacity(4 + bytes.len() + data.len());
    out.extend_from_slice(&(bytes.len() as u32).to_be_bytes());
    out.extend(bytes);
    out.extend_from_slice(data);
    Ok(out)
}
pub fn capabilities(hosted: bool) -> Result<Vec<u8>> {
    let mut operations = vec![
        "activate",
        "head",
        "append",
        "read",
        "receipt",
        "pause",
        "transition",
        "transitions",
        "stage",
        "publish",
        "checkpoint",
        "recovery",
        "cleanup",
        "retire",
    ];
    if !hosted && cfg!(all(not(target_arch = "wasm32"), feature = "server")) {
        operations.push("activate-team16");
    }
    response(
        json!({"v":1,"auth":if hosted{"session"}else{"operator"},"frame":131072,"page":PAGE,"frames":64,"header":HEADER,"operations":operations}),
        &[],
    )
}
fn summary(s: &State, now: u64) -> Result<Vec<u8>> {
    let mut reply = json!({"v":1,"gen":s.r#gen,"head":s.head,"prev":s.prev,"frames":[],"pending":s.pending.as_ref().map(|x|&x.cut),"published":s.published,"cleanup":s.obsolete.is_some(),"cutRequested":s.bytes>=8388608||s.head>=8192,"retired":s.retired});
    if let Some(p) = &s.pending {
        reply["index"] = if p.over(now) { 0 } else { p.uploaded }.into();
    }
    response(reply, &[])
}
fn stage(cut: String, op: String, start: u64, added: Vec<String>) -> Stage {
    Stage {
        cut,
        op,
        start,
        uploaded: 0,
        parts: vec![],
        bytes: 0,
        manifest: String::new(),
        added,
    }
}
fn batch(
    db: &dyn Records,
    h: &Header,
    s: &mut State,
    data: &[u8],
    op: &str,
    now: u64,
) -> Result<Vec<u8>> {
    let pos = h.head.ok_or(Invalid)?;
    let key = format!("g{}/log/{pos}", s.r#gen);
    if pos == s.head && op == "read" {
        return summary(s, now);
    }
    if let Some(b) = load::<Batch>(db, &key)? {
        if op != "read"
            && (h.frames != b.frames
                || b.slot != h.slot
                || op == "append" && h.prev.as_ref() != Some(&b.prev))
        {
            return Err(Conflict);
        }
        let prev = &b.frames.last().ok_or(Storage)?.digest;
        let mut reply = json!({"v":1,"gen":s.r#gen,"head":pos+b.frames.len() as u32,"prev":prev,"frames":b.frames});
        let out = if op == "read" {
            // A device that knows something else in front of these frames can
            // tell that this server came back from an older copy of its data.
            reply["after"] = b.prev.as_str().into();
            db.get(&format!("{key}/data"))?.ok_or(Storage)?
        } else {
            vec![]
        };
        return response(reply, &out);
    }
    if op != "append" {
        return Err(Missing);
    }
    if pos != s.head || h.prev.as_ref() != Some(&s.prev) {
        return Err(Stale);
    }
    if s.paused(now) {
        return Err(Busy);
    }
    if s.head + h.frames.len() as u32 > 16384 || s.bytes + data.len() as u32 > 16777216 {
        return Err(Capacity);
    }
    for f in &h.frames {
        let id = format!("g{}/id/{}", s.r#gen, f.id);
        if db.get(&id)?.is_some() {
            return Err(Conflict);
        }
        db.set(&id, &pos.to_be_bytes())?;
    }
    save(
        db,
        &key,
        &Batch {
            frames: h.frames.clone(),
            slot: h.slot.clone(),
            prev: s.prev.clone(),
        },
    )?;
    db.set(&format!("{key}/data"), data)?;
    s.head += h.frames.len() as u32;
    s.bytes += data.len() as u32;
    s.prev = h.frames.last().ok_or(Invalid)?.digest.clone();
    s.moved();
    response(
        json!({"v":1,"gen":s.r#gen,"head":s.head,"prev":s.prev,"frames":h.frames}),
        &[],
    )
}
fn checkpoint(db: &dyn Records, h: &Header, s: &State, recovery: bool) -> Result<Vec<u8>> {
    let i = h.index.ok_or(Invalid)?;
    let start = u32::from(recovery);
    let total = s.total - start - u32::from(recovery && s.welcome);
    if i >= total {
        return Err(Missing);
    }
    let mut frames = vec![];
    let mut bytes = vec![];
    for j in i + start..(total + start).min(i + start + 64) {
        let k = format!("g{}/cp/{j}", s.r#gen);
        let (f, body) = if s.format == 2 {
            let record = db.get(&k)?.ok_or(Storage)?;
            let (raw, body) = split_record(&record).map_err(|_| Storage)?;
            let Object(f): Object<Frame> = serde_json::from_slice(raw).map_err(|_| Storage)?;
            if f.size as usize != body.len() || hash(body) != f.digest {
                return Err(Storage);
            }
            (f, body.to_vec())
        } else {
            let f = load::<CutPart>(db, &k)?.ok_or(Storage)?.meta;
            if bytes.len() + f.size as usize > PAGE {
                break;
            }
            (f, db.get(&format!("{k}/data"))?.ok_or(Storage)?)
        };
        if bytes.len() + f.size as usize > PAGE {
            break;
        }
        if recovery && !matches!(f.kind.as_deref(), Some("archive" | "descriptor")) {
            return Err(Storage);
        }
        frames.push(f);
        bytes.extend(body);
    }
    response(
        json!({"v":1,"gen":s.r#gen,"head":s.head,"prev":s.prev,"frames":frames,"index":i,"total":total}),
        &bytes,
    )
}

fn start_cut(
    db: &dyn Records,
    h: &Header,
    s: &mut State,
    data: &[u8],
    a: &Auth<'_>,
) -> Result<Vec<u8>> {
    let cut = h.cut.clone().ok_or(Invalid)?;
    if h.head != Some(s.head) || h.prev.as_ref() != Some(&s.prev) {
        return Err(Stale);
    }
    if h.frames.len() != 1 || h.frames[0].id != cut {
        return Err(Invalid);
    }
    if let Some(p) = &s.pending {
        if p.op != hash(&h.encode()?) {
            return Err(Conflict);
        }
        return summary(s, a.now);
    }
    if !s.paused(a.now) || s.pause.as_ref().map(|p| &p.0) != Some(&cut) {
        return Err(Stale);
    }
    if s.r#gen == u32::MAX || s.obsolete.is_some() {
        return Err(Busy);
    }
    let owner = s.roster.iter().find(|d| d.slot == s.owner).ok_or(Storage)?;
    if !h.roster.contains(owner) {
        return Err(Denied);
    }
    let mut slots = BTreeSet::new();
    let mut creds = BTreeSet::new();
    let mut added = vec![];
    for d in &h.roster {
        if !valid(&d.slot, 32)
            || !valid(&d.digest, 64)
            || !valid(&d.alias, 32)
            || !slots.insert(&d.slot)
            || !creds.insert(&d.digest)
        {
            return Err(Invalid);
        }
        if !s.roster.contains(d) {
            // Self-host has no directory aliases. Hosted grants bind one
            // generation so an old invitation cannot undo a later removal.
            let hosted = !a.admitted.is_empty();
            if !hosted && d.alias != d.slot
                || s.roster
                    .iter()
                    .any(|known| known.slot == d.slot || known.digest == d.digest)
            {
                return Err(Denied);
            }
            let grant = format!("{}:{}:{}:{}", s.r#gen, d.alias, d.slot, d.digest);
            if hosted && !a.admitted.contains(&grant) {
                return Err(Invitation);
            }
            added.push(d.slot.clone())
        }
    }
    let k = format!("commit/{}", s.r#gen % s.window());
    save(
        db,
        &k,
        &Change {
            r#gen: s.r#gen,
            head: s.head,
            prev: s.prev.clone(),
            cut: cut.clone(),
            frame: h.frames[0].clone(),
            roster: s.roster.clone(),
        },
    )?;
    db.set(&format!("{k}/data"), data)?;
    s.roster = h.roster.clone();
    s.moved();
    s.pending = Some(stage(cut, hash(&h.encode()?), a.now, added));
    summary(s, a.now)
}
impl Header {
    fn encode(&self) -> Result<Vec<u8>> {
        serde_json::to_vec(self).map_err(|_| Storage)
    }
}
fn upload(db: &dyn Records, h: &Header, s: &mut State, data: &[u8], now: u64) -> Result<Vec<u8>> {
    let p = s.pending.as_mut().ok_or(Stale)?;
    let index = h.index.ok_or(Invalid)? as usize;
    if h.cut.as_ref() != Some(&p.cut) || index > p.parts.len() {
        return Err(Stale);
    }
    if p.over(now) {
        // Re-stage the exact same authenticated cut. Retain fingerprints as an equivocation fence.
        if s.r#gen == 0 {
            return Err(Stale);
        }
        if index != 0 {
            return Err(Stale);
        }
        p.start = now;
        p.bytes = 0;
        p.uploaded = 0;
    }
    let mut offset = 0;
    if index + h.frames.len() > 512 {
        return Err(Capacity);
    }
    for (idx, f) in h.frames.iter().enumerate() {
        let i = idx + index;
        let kind = f.kind.as_deref().ok_or(Invalid)?;
        match (i, kind) {
            (0, "manifest") | (1, "descriptor") => {}
            (2.., "archive") | (3.., "welcome") => {}
            _ => return Err(Invalid),
        }
        if p.parts.get(i).is_some_and(|old| old != f) {
            return Err(Conflict);
        }
        if i == p.parts.len() {
            if p.parts
                .iter()
                .any(|part| part.id == f.id || part.kind.as_deref() == Some("welcome"))
            {
                return Err(Conflict);
            }
            if i == 0 {
                p.manifest = f.digest.clone();
            }
            p.parts.push(f.clone());
        }
        let end = offset + f.size as usize;
        if i < p.uploaded as usize {
            offset = end;
            continue;
        }
        if i > p.uploaded as usize {
            return Err(Stale);
        }
        p.bytes += f.size;
        if p.bytes > 33554432 {
            return Err(Capacity);
        }
        let k = format!("g{}/cp/{i}", s.r#gen + 1);
        if s.format == 2 {
            // Reuse the existing length-prefixed envelope. One SQLite row
            // holds the opaque bytes and descriptor in the new profile.
            db.set(&k, &response(json!(f), &data[offset..end])?)?;
        } else {
            save(db, &k, &CutPart { meta: f.clone() })?;
            db.set(&format!("{k}/data"), &data[offset..end])?;
        }
        offset = end;
        p.uploaded += 1;
    }
    summary(s, now)
}
fn publish(h: &Header, s: &mut State, now: u64) -> Result<Vec<u8>> {
    if h.cut.as_ref() == Some(&s.published) && s.r#gen == h.r#gen && h.total == Some(s.total) {
        return summary(s, now);
    }
    let p = s.pending.take().ok_or(Stale)?;
    if h.cut.as_ref() != Some(&p.cut)
        || h.total != Some(p.parts.len() as u32)
        || p.uploaded != p.parts.len() as u32
        || p.parts.len() < 3
        || p.over(now)
    {
        return Err(Stale);
    }
    s.welcome = p.parts.last().and_then(|f| f.kind.as_deref()) == Some("welcome");
    if s.welcome == p.added.is_empty() {
        return Err(Invalid);
    }
    if s.r#gen > 0 {
        s.obsolete = Some(s.r#gen)
    }
    s.r#gen += 1;
    s.head = 0;
    s.prev = p.manifest;
    s.total = p.uploaded;
    s.bytes = 0;
    s.published = p.cut;
    summary(s, now)
}
fn consume(
    db: &dyn Records,
    h: &Header,
    s: &mut State,
    data: &[u8],
    op: &str,
    a: &Auth<'_>,
) -> Result<Vec<u8>> {
    let owner = h.slot == s.owner;
    // A fresh recovery client has no enrolled slot. Only the ticket or fresh owner session authorizes this route.
    if a.recovery != (op == "recovery") || a.recovery && s.roster.iter().any(|d| d.slot == h.slot) {
        return Err(Denied);
    }
    if !a.recovery
        && !s
            .roster
            .iter()
            .any(|d| d.slot == h.slot && d.alias == a.alias && equal(&d.digest, a.digest))
    {
        return Err(Denied);
    }
    // The first answer to the owner may never have arrived. Say it again.
    let again = s.retired && owner && op == "retire";
    if s.retired && !again {
        return Err(Denied);
    }
    // This device is on its way in. Its copy is there once the cut is published.
    if !owner
        && !a.recovery
        && s.pending
            .as_ref()
            .is_some_and(|p| p.added.contains(&h.slot))
    {
        return Err(Busy);
    }
    if !owner
        && !a.recovery
        && !matches!(
            op,
            "read" | "head" | "receipt" | "append" | "checkpoint" | "transitions"
        )
    {
        return Err(Denied);
    }

    let r#gen = match op {
        "stage" | "activate" => s.r#gen.checked_add(1).ok_or(Capacity)?,
        "publish" if s.pending.is_some() => s.r#gen.checked_add(1).ok_or(Capacity)?,
        "head" | "transitions" => h.r#gen,
        "retire" if s.pending.is_some() && h.r#gen != s.r#gen => {
            s.r#gen.checked_add(1).ok_or(Capacity)?
        }
        _ => s.r#gen,
    };
    // Someone recovering holds only an older kit. Their first authorized read
    // may start below the current generation, and the reply names it. Every
    // later page has to name that generation exactly.
    let behind = op == "recovery" && h.index == Some(0) && h.r#gen < r#gen;
    if h.r#gen != r#gen && !behind {
        return Err(Stale);
    }
    if s.r#gen == 0 && !matches!(op, "retire" | "head" | "stage" | "publish" | "activate") {
        return Err(Stale);
    }
    if s.pending.is_some()
        && !matches!(
            op,
            "head" | "activate" | "stage" | "publish" | "retire" | "recovery" | "transition"
        )
    {
        return Err(Busy);
    }
    let charged_slot = if a.recovery { &s.owner } else { &h.slot };
    let rows = if op == "stage" && s.format == 1 { 2 } else { 1 };
    // Giving a cut up needs no room for the one it was to become.
    let resume = op == "pause" && h.cut.as_deref() == Some(NO_CUT);
    let charge = if resume { "resume" } else { op };
    s.budgets
        .admit(charged_slot, charge, rows * h.frames.len() as u32, a.now)?;
    match op {
        "activate" => {
            if s.r#gen == 0 && s.pending.as_ref().map(|p| &p.cut) == h.cut.as_ref() {
                summary(s, a.now)
            } else {
                Err(Stale)
            }
        }
        "head" => summary(s, a.now),
        "retire" => {
            s.retired = true;
            summary(s, a.now)
        }
        "read" | "receipt" | "append" => batch(db, h, s, data, op, a.now),
        "pause" => {
            let cut = h.cut.clone().ok_or(Invalid)?;
            if h.head != Some(s.head) || h.prev.as_ref() != Some(&s.prev) {
                return Err(Stale);
            }
            if s.obsolete.is_some() || cut == s.published {
                return Err(Busy);
            }
            s.fence((!resume).then_some(cut), a.now)?;
            summary(s, a.now)
        }
        "transition" => start_cut(db, h, s, data, a),
        "stage" => upload(db, h, s, data, a.now),
        "publish" => publish(h, s, a.now),
        "cleanup" => {
            if let Some(g) = s.obsolete {
                let deleted = db.clean(&format!("g{g}/"))?;
                if s.format == 2 {
                    s.budgets.settle_cleanup(deleted)?;
                }
                if deleted < 128 {
                    s.obsolete = None
                }
            }
            summary(s, a.now)
        }
        "checkpoint" | "recovery" => checkpoint(db, h, s, a.recovery),
        "transitions" => {
            let k = format!("commit/{}", h.r#gen % s.window());
            let c = load::<Change>(db, &k)?.ok_or(Missing)?;
            if c.r#gen != h.r#gen
                || !c
                    .roster
                    .iter()
                    .any(|d| d.slot == h.slot && equal(&d.digest, a.digest))
            {
                return Err(Denied);
            }
            response(
                json!({"v":1,"gen":c.r#gen,"head":c.head,"prev":c.prev,"cut":c.cut,"frames":[c.frame]}),
                &db.get(&format!("{k}/data"))?.ok_or(Storage)?,
            )
        }
        _ => Err(Invalid),
    }
}
fn load_state(db: &dyn Records) -> Result<Option<State>> {
    let state = load::<State>(db, "state")?;
    if state.as_ref().is_some_and(|s| {
        let team = cfg!(all(not(target_arch = "wasm32"), feature = "server"))
            && s.format == 2
            && s.team_devices == Some(16);
        ((s.format != 1 || s.team_devices.is_some()) && !team)
            || s.roster.len() > s.window() as usize
    }) {
        return Err(Version);
    }
    Ok(state)
}
/// The caller must commit only on success and await durable storage before replying.
pub fn handle(db: &dyn Records, op: &str, p: Packet<'_>, a: Auth<'_>) -> Result<Vec<u8>> {
    handle_group(db, op, p, a, false)
}
fn handle_group(
    db: &dyn Records,
    op: &str,
    p: Packet<'_>,
    a: Auth<'_>,
    team_activation: bool,
) -> Result<Vec<u8>> {
    let h = p.h;
    let mut s = match load_state(db)? {
        Some(s) => s,
        None if op == "activate" && a.initialize && valid(a.digest, 64) && valid(a.alias, 32) => {
            let owner = Device {
                slot: h.slot.clone(),
                digest: a.digest.to_string(),
                alias: a.alias.to_string(),
            };
            State {
                format: if team_activation { 2 } else { 1 },
                team_devices: team_activation.then_some(16),
                owner: h.slot.clone(),
                roster: vec![owner],
                pending: Some(stage(
                    h.cut.clone().ok_or(Invalid)?,
                    String::new(),
                    a.now,
                    vec![],
                )),
                ..State::default()
            }
        }
        _ => return Err(Denied),
    };
    if op == "activate" && team_activation != (s.format == 2) {
        return Err(Version);
    }
    if h.roster.len() > s.window() as usize {
        return Err(Capacity);
    }
    let reply = consume(db, &h, &mut s, p.data, op, &a)?;
    save(db, "state", &s)?;
    Ok(reply)
}
