#![forbid(unsafe_code)]
//! Pure decisions for local v2. See [State] and [Context].
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error(&'static str);
type Result<T> = std::result::Result<T, Error>;
impl Error {
    pub fn code(&self) -> &'static str {
        self.0
    }
}
/// Absolute validation ceiling for a verified, versioned team roster.
/// Conventional groups have a lower protocol bound.
pub const TEAM_DEVICES: usize = 16;
const INVALID: Error = Error("invalid");
const ABSENT: Error = Error("absent");
const DENIED: Error = Error("denied");
const STALE: Error = Error("stale");
const CONFLICT: Error = Error("conflict");
const RESET: Error = Error("cursor_reset");
const LIMIT: Error = Error("limit");
const EXHAUSTED: Error = Error("key_exhausted");

// One field list for the invariant-preserving public type and the private
// storage decoder. A checkpoint has no local device, so only State::join
// can complete its binding before validation.
macro_rules! state_fields {
 ($( $(#[$meta:meta])* $name:ident : $ty:ty),* $(,)?) => {
  #[derive(Clone,PartialEq,Serialize)]
  pub struct State { $( $(#[$meta])* $name:$ty, )* }
  #[derive(Deserialize)]
  #[serde(deny_unknown_fields)]
  struct UncheckedState { $( $(#[$meta])* $name:$ty, )* }
  impl UncheckedState {
   fn into_inner(self)->State { State{ $( $name:self.$name, )* } }
  }
 };
}
state_fields! {
 workspace:String, name:String, person:String, device:String, incarnation:String,
 prefix:String, issued:u64, head:u64, sample:bool,
 settings:Record,
 #[serde(default,skip_serializing_if="Option::is_none")] personal:Option<Value>,
 #[serde(default,skip_serializing_if="Vec::is_empty")] kept:Vec<kept::Kept>,
 #[serde(default)] imported_policies:Vec<Value>,
 // device -> (person,writer serial), owner is the designated device.
 bindings:BTreeMap<String,(String,u64)>, owner:String,
 shared:bool, ordinals:BTreeMap<u64,u64>,
 people:BTreeMap<String,Record>,
 issues:BTreeMap<String,Record>,
 comments:BTreeMap<String,Record>,
 // IDs -> reserved key including retired records
 retired:BTreeMap<String,Retirement>,
 receipts:BTreeMap<String,Receipt>,
 events:BTreeMap<String,DomainEvent>,
 history:Vec<History>,
 #[serde(skip)] dirty:BTreeSet<(String,String)>,
 #[serde(skip)] count_memo:read::CountMemo,
 #[serde(skip)] list_memo:read::ListMemo,
 #[serde(skip)] plans:std::sync::OnceLock<read::PlanIndex>,
}
// A legacy reservation carries no invented observations. New cuts preserve
// the life frontier, including the original parent cut for cascaded comments.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
enum Retirement {
    Legacy(String),
    Cut {
        key: String,
        life: Vec<String>,
        cut: u64,
    },
}
impl Retirement {
    fn marker(record: &Record, cut: u64) -> Self {
        let life = record
            .fields
            .get("life")
            .into_iter()
            .flat_map(|m| m.keys().cloned())
            .collect();
        Self::Cut {
            key: record.key.clone(),
            life,
            cut,
        }
    }
    fn key(&self) -> &String {
        match self {
            Self::Legacy(key) | Self::Cut { key, .. } => key,
        }
    }
    fn valid_at(&self, head: u64) -> bool {
        match self {
            Self::Legacy(_) => true,
            Self::Cut { life, cut, .. } => {
                (1..=head).contains(cut)
                    && (1..=512).contains(&life.len())
                    && life.windows(2).all(|pair| pair[0] < pair[1])
                    && life.iter().all(|v| valid_id(v))
            }
        }
    }
}
impl<'de> Deserialize<'de> for State {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> std::result::Result<Self, D::Error> {
        let state = UncheckedState::deserialize(d)?.into_inner();
        state.validate().map_err(serde::de::Error::custom)?;
        Ok(state)
    }
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Record {
    id: String,
    key: String,
    revision: String,
    sequence: u64,
    #[serde(default)]
    created_sequence: u64,
    // for comments only
    issue: String,
    author: String,
    source: String,
    reply_to: Option<String>,
    // field -> op -> value
    fields: BTreeMap<String, Flat<Value>>,
    deleted_at: Option<u64>,
    group: Option<String>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Receipt {
    actor: String,
    source: String,
    fingerprint: String,
    value: Flat<Value>,
}
impl Receipt {
    fn response(&self) -> Value {
        let mut value = serde_json::Map::new();
        value.extend(self.value.iter().cloned());
        Value::Object(value)
    }
}

// Keep the alphabetical order formerly provided by serde_json's object map.
// Project only requested rows to JSON. Legacy imports may record a status,
// but a present null is invalid, just like any other non-string value.
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct History {
    actor: String,
    changed: Box<[String]>,
    issue: Option<String>,
    kind: String,
    op: String,
    ordinal: String,
    revision: String,
    sequence: String,
    source: String,
    #[serde(
        default,
        deserialize_with = "present_status",
        skip_serializing_if = "Option::is_none"
    )]
    status: Option<String>,
    target: String,
}
fn present_status<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Option<String>, D::Error> {
    String::deserialize(d).map(Some)
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DomainEvent {
    workspace: String,
    device: String,
    actor: String,
    op: String,
    source: String,
    version: u8,
    method: String,
    ordinal: Option<u64>,
    changes: Box<[Change]>,
}
#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Change {
    kind: String,
    id: String,
    key: String,
    issue: String,
    reply_to: Option<String>,
    values: Flat<Value>,
    observed: Flat<Box<[String]>>,
}

pub mod draft;
mod embedding;
pub mod preview;
pub use embedding::{
    Command, Decision, DomainError, Incarnation, Issue, IssueId, OperationId, Query, Revision,
    Status,
};
mod edit;
mod flat;
mod kept;
use flat::Flat;
mod maintenance;
pub mod query;
mod read;
mod undo;
mod views;
pub use read::{CountMemo, Segment, Selection, Window};
pub use undo::{UndoDependencies, UndoTarget};
mod replication;
mod values;
use values::*;
pub use values::{cycle_bounds, cycle_windows, key_number};

/// Supported local domain operations. Hosts negotiate their own setup and job methods.
pub const METHODS: &[&str] = &[
    "view.list",
    "view.put",
    "issue.get",
    "issue.list",
    "issue.count",
    "issue.alternatives",
    "issue.history",
    "issue.deletePreview",
    "plan.list",
    "comment.list",
    "comment.alternatives",
    "person.alternatives",
    "people.list",
    "workspace.settings",
    "workspace.status",
    "operation.get",
    "changes.list",
    "issue.create",
    "issue.update",
    "issue.resolve",
    "issue.delete",
    "issue.restore",
    "plan.move",
    "comment.create",
    "comment.update",
    "comment.delete",
    "comment.restore",
    "comment.react",
    "person.update",
    "workspace.update",
];
pub fn is_write(method: &str) -> bool {
    matches!(
        method,
        "view.put"
            | "issue.create"
            | "issue.update"
            | "issue.resolve"
            | "issue.delete"
            | "issue.restore"
            | "plan.move"
            | "comment.create"
            | "comment.update"
            | "comment.delete"
            | "comment.restore"
            | "comment.react"
            | "person.update"
            | "workspace.update"
    )
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}
impl std::error::Error for Error {}

/// Trusted inputs supplied by a host *after* verifying OS and session authority.
/// Never deserialize this from a caller. Supply a fresh random UUIDv4 revision
/// for a mutation and a Unix time in seconds from the trusted store clock.
#[derive(Clone)]
pub struct Context {
    revision: String,
    now: u64,
    source: String,
    authenticated: Option<(String, String)>,
    read_only: bool,
}
impl Context {
    pub fn local(revision: &str, now_secs: u64) -> Self {
        Self {
            revision: revision.into(),
            now: now_secs,
            source: "person".into(),
            authenticated: None,
            read_only: false,
        }
    }
    pub fn delegated(revision: &str, now_secs: u64) -> Self {
        Self::local(revision, now_secs).with_source("agent")
    }
    pub fn command(revision: &str, now_secs: u64) -> Self {
        Self::local(revision, now_secs).with_source("command")
    }
    pub fn github(revision: &str, now_secs: u64) -> Self {
        Self::local(revision, now_secs).with_source("github")
    }
    pub fn authenticated(mut self, actor: &str, device: &str) -> Self {
        self.authenticated = Some((actor.into(), device.into()));
        self
    }
    pub fn read_only(mut self) -> Self {
        self.read_only = true;
        self
    }
    pub fn with_source(mut self, source: &str) -> Self {
        self.source = source.into();
        self
    }
}

impl Record {
    fn new(id: &str, revision: &str, sequence: u64) -> Self {
        Self {
            id: id.into(),
            revision: revision.into(),
            sequence,
            created_sequence: sequence,
            key: String::new(),
            issue: String::new(),
            author: String::new(),
            source: String::new(),
            reply_to: None,
            fields: BTreeMap::new(),
            deleted_at: None,
            group: None,
        }
    }
    fn value(&self, field: &str) -> &Value {
        self.fields
            .get(field)
            .and_then(|m| m.values().next_back())
            .unwrap_or(&Value::Null)
    }
    fn set(&mut self, field: &str, op: &str, value: Value) {
        self.fields
            .insert(field.into(), Flat::single(op.into(), value));
    }
    fn live(&self) -> bool {
        self.fields
            .get("life")
            .is_some_and(|m| m.values().any(|v| v == "live"))
    }
    fn deleted(&self) -> bool {
        self.fields
            .get("life")
            .is_some_and(|m| m.values().any(|v| v == "deleted"))
    }
    /// Every deletion is past its grace, and nobody still edits or restores it.
    fn expired(&self, ops: &BTreeSet<&String>) -> bool {
        let gone = |tags: &Flat<Value>| tags.keys().all(|op| ops.contains(op));
        self.deleted() && !self.live() && self.fields.get("life").is_some_and(gone)
    }
    fn deletion_group(&self) -> Option<&String> {
        self.fields
            .get("life")?
            .iter()
            .rev()
            .find(|(_, value)| value == "deleted")
            .map(|(op, _)| op)
    }
    fn disputed(&self, f: &str) -> bool {
        self.fields
            .get(f)
            .is_some_and(|m| m.windows(2).any(|pair| pair[0].1 != pair[1].1))
    }
    fn digest(&self, field: &str) -> String {
        let mut d = Sha256::new();
        for tag in self.fields.get(field).into_iter().flat_map(|m| m.keys()) {
            if let Ok(id) = uuid::Uuid::parse_str(tag) {
                d.update(id.as_bytes());
            }
        }
        hex::encode(d.finalize())
    }
    fn expect(&self, p: &Value, field: &str) -> Result<()> {
        if id(p, field)? != self.revision {
            return Err(STALE);
        }
        Ok(())
    }
    fn check_observed(&self, p: &Value, f: &str) -> Result<()> {
        if let Some(obs) = p.get("observed").and_then(|o| o.get(f)) {
            if obs != &self.digest(f) {
                return Err(STALE);
            }
        } else if self.disputed(f) {
            return Err(CONFLICT);
        }
        Ok(())
    }
}

impl State {
    /// Initialize an empty local workspace. The host generates all IDs.
    pub fn new(
        workspace: &str,
        name: &str,
        person: &str,
        device: &str,
        incarnation: &str,
    ) -> Result<Self> {
        let ids = [workspace, person, device, incarnation];
        let mut seen = BTreeSet::new();
        check(ids.into_iter().all(|s| valid_id(s) && seen.insert(s)))?;
        title(name, 240)?;
        let mut prefix = name
            .chars()
            .filter(char::is_ascii_alphabetic)
            .take(3)
            .collect::<String>()
            .to_ascii_uppercase();
        if prefix.is_empty() {
            prefix = "ISS".into()
        }
        while prefix.len() < 3 {
            prefix.push('X')
        }
        let rev = derive_id(incarnation, "settings");
        let mut settings = Record::new(workspace, &rev, 0);
        for (field, v) in [
            ("name", json!(name)),
            ("cycles", json!({"enabled":false,"length":14,"anchor":null})),
            ("publishing", json!(false)),
            ("membersMayPublish", json!(false)),
            ("palette", json!({})),
        ] {
            settings.set(field, &rev, v)
        }
        let me = Self::profile(person, "Me", incarnation);
        Ok(Self {
            workspace: workspace.into(),
            name: name.into(),
            person: person.into(),
            device: device.into(),
            incarnation: incarnation.into(),
            prefix,
            issued: 0,
            head: 0,
            sample: false,
            settings,
            personal: None,
            kept: Vec::new(),
            imported_policies: Vec::new(),
            bindings: BTreeMap::from([(device.into(), (person.into(), 0))]),
            owner: device.into(),
            shared: false,
            ordinals: BTreeMap::new(),
            people: BTreeMap::from([(person.into(), me)]),
            issues: BTreeMap::new(),
            comments: BTreeMap::new(),
            retired: BTreeMap::new(),
            receipts: BTreeMap::new(),
            events: BTreeMap::new(),
            history: Vec::new(),
            dirty: BTreeSet::new(),
            plans: Default::default(),
            count_memo: Default::default(),
            list_memo: Default::default(),
        })
    }
    fn profile(person: &str, name: &str, seed: &str) -> Record {
        let rev = derive_id(seed, person);
        let mut r = Record::new(person, &rev, 0);
        r.set("name", &rev, json!(name));
        r.set("avatar", &rev, Value::Null);
        r
    }
    pub fn workspace(&self) -> &str {
        &self.workspace
    }
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn device(&self) -> &str {
        &self.device
    }
    pub fn person(&self) -> &str {
        &self.person
    }
    pub fn incarnation(&self) -> &str {
        &self.incarnation
    }
    pub fn prefix(&self) -> &str {
        &self.prefix
    }
    pub fn head(&self) -> u64 {
        self.head
    }
    pub fn is_sample(&self) -> bool {
        self.sample
    }

    fn authorize(&self, c: &Context) -> Result<()> {
        if c.authenticated
            .as_ref()
            .is_some_and(|(actor, device)| actor != &self.person || device != &self.device)
            || self
                .bindings
                .get(&self.device)
                .is_none_or(|(actor, _)| actor != &self.person)
            || !matches!(c.source.as_str(), "person" | "command" | "agent" | "github")
            || (self.sample && c.source != "person")
        {
            return Err(DENIED);
        }
        Ok(())
    }
    fn reserved(&self, id: &str) -> bool {
        id == self.workspace
            || self.people.contains_key(id)
            || self.issues.contains_key(id)
            || self.comments.contains_key(id)
            || self.retired.contains_key(id)
    }
    fn lookup(&self, kind: &str, target: &str) -> Option<&Record> {
        match kind {
            "issue" => self.issues.get(target),
            "comment" => self.comments.get(target),
            "person" => self.people.get(target),
            "workspace" if target == self.workspace => Some(&self.settings),
            _ => None,
        }
    }
}

/// A lower-case, hyphenated RFC 9562 version 4 UUID.
pub fn valid_id(value: &str) -> bool {
    id_order(value).is_some()
}

/// For a canonical ID, unsigned numeric and lexical order are identical.
/// Indexes may compare this value without walking the same string for every
/// tree insertion. Never normalize a noncanonical input into a valid ID.
pub fn id_order(value: &str) -> Option<u128> {
    if value.len() != 36 {
        return None;
    }
    let id = uuid::Uuid::parse_str(value).ok()?;
    (id.get_version_num() == 4
        && id.get_variant() == uuid::Variant::RFC4122
        && id.hyphenated().encode_lower(&mut [0; 36]) == value)
        .then(|| id.as_u128())
}

fn derive_id(seed: &str, label: &str) -> String {
    let mut d = Sha256::new();
    d.update(seed.as_bytes());
    d.update([0]);
    d.update(label.as_bytes());
    let mut bytes = [0u8; 16];
    bytes.copy_from_slice(&d.finalize()[..16]);
    uuid::Builder::from_bytes(bytes)
        .with_variant(uuid::Variant::RFC4122)
        .with_version(uuid::Version::Random)
        .into_uuid()
        .to_string()
}

/// Hash exact local intent. Member order is sorted and inputs are length-prefixed.
/// Transport IDs and deadlines never enter the command parameters.
pub fn fingerprint(method: &str, params: &Value) -> Result<String> {
    let mut d = Sha256::new();
    feed(&mut d, b"local/v2")?;
    feed(&mut d, method.as_bytes())?;
    let mut sorted = params.clone();
    sorted.sort_all_objects();
    for (key, v) in sorted.as_object().ok_or(INVALID)? {
        feed(&mut d, key.as_bytes())?;
        d.update([1]);
        feed(&mut d, &serde_json::to_vec(v).map_err(|_| INVALID)?)?;
    }
    d.update([0]);
    Ok(hex::encode(d.finalize()))
}

pub mod rows;
pub use rows::StorageRow;

impl Error {
    pub fn stale() -> Self {
        STALE
    }
}
