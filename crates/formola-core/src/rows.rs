//! Durable row and account-free transfer codecs shared by every storage host.
//! Internal rows contain local identity and must never be sent as an export.
use super::*;
use serde::de::DeserializeOwned;

impl Error {
    /// Convert a failed streaming transfer sink without exposing host diagnostics.
    pub fn storage_error() -> Self {
        Error("storage")
    }
}

/// A single opaque local row. Empty bytes mean deletion in a delta only.
pub struct StorageRow {
    pub kind: String,
    pub id: String,
    pub data: Vec<u8>,
}

impl StorageRow {
    fn encoded<T: Serialize>(kind: &str, id: &str, record: Option<&T>) -> Result<Self> {
        let data = match record {
            Some(record) => serde_json::to_vec(record).map_err(|_| INVALID)?,
            None => Vec::new(),
        };
        Ok(Self {
            kind: kind.into(),
            id: id.into(),
            data,
        })
    }
    fn decode<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.data).map_err(|_| INVALID)
    }
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Local {
    workspace: String,
    name: String,
    person: String,
    device: String,
    incarnation: String,
    prefix: String,
    issued: u64,
    head: u64,
    sample: bool,
    settings: Record,
    bindings: BTreeMap<String, (String, u64)>,
    owner: String,
    shared: bool,
    ordinals: BTreeMap<u64, u64>,
    #[serde(default)]
    imported_policies: Vec<Value>,
}

/// Rebuildable indexes. They are never read as the authority for a command.
#[derive(PartialEq, Eq)]
pub struct IndexedIssue<'a> {
    pub group: Option<&'a str>,
    pub key: &'a str,
    pub sequence: u64,
    pub live: bool,
    pub deleted: bool,
    pub terms: i64,
    pub status: &'a str,
    pub priority: &'a str,
    pub assignee: Option<&'a str>,
    pub cycle: Option<i64>,
    pub parent: Option<&'a str>,
    pub labels: Vec<&'a str>,
}

impl State {
    pub fn indexed_issue(&self, id: &str) -> Result<IndexedIssue<'_>> {
        Self::project(self.issues.get(id).ok_or(ABSENT)?)
    }
    fn project(r: &Record) -> Result<IndexedIssue<'_>> {
        Ok(IndexedIssue {
            group: r.group.as_deref(),
            key: &r.key,
            sequence: r.sequence,
            live: r.live(),
            deleted: r.deleted(),
            terms: read::terms(r),
            status: r.value("status").as_str().ok_or(INVALID)?,
            priority: r.value("priority").as_str().ok_or(INVALID)?,
            assignee: r.value("assignee").as_str(),
            cycle: r.value("cycle").as_i64(),
            parent: r.value("placement")["parent"].as_str(),
            labels: r
                .value("labels")
                .as_array()
                .ok_or(INVALID)?
                .iter()
                .map(|v| v.as_str().ok_or(INVALID))
                .collect::<Result<_>>()?,
        })
    }

    fn metadata(&self) -> Result<StorageRow> {
        let local = Local {
            workspace: self.workspace.clone(),
            name: self.name.clone(),
            person: self.person.clone(),
            device: self.device.clone(),
            incarnation: self.incarnation.clone(),
            prefix: self.prefix.clone(),
            issued: self.issued,
            head: self.head,
            sample: self.sample,
            settings: self.settings.clone(),
            bindings: self.bindings.clone(),
            owner: self.owner.clone(),
            shared: self.shared,
            ordinals: self.ordinals.clone(),
            imported_policies: self.imported_policies.clone(),
        };
        StorageRow::encoded("local", "0", Some(&local))
    }

    /// Capture a consistent state. Keep rows with their original metadata.
    pub fn snapshot(&self) -> Result<Vec<StorageRow>> {
        let mut rows = vec![];
        self.visit_rows(|row| {
            rows.push(row);
            Ok(())
        })?;
        Ok(rows)
    }

    /// Stream a single consistent local snapshot without retaining a second
    /// encoded copy. Rows carry private identity and are not an export. Write
    /// into a new generation and discard the entire staging area on failure.
    pub fn visit_rows(&self, mut sink: impl FnMut(StorageRow) -> Result<()>) -> Result<()> {
        self.visit_partition(&mut sink, None)
    }

    /// Separate the large issue bodies from the other snapshot rows. Use
    /// snapshot_issue on this same immutable state for every returned key.
    pub fn snapshot_keys(
        &self,
        mut sink: impl FnMut(StorageRow) -> Result<()>,
    ) -> Result<Vec<String>> {
        let mut keys = Vec::with_capacity(self.issues.len());
        self.visit_partition(&mut sink, Some(&mut keys))?;
        Ok(keys)
    }

    pub fn snapshot_issue(&self, key: &str) -> Result<StorageRow> {
        StorageRow::encoded("issue", key, Some(self.issues.get(key).ok_or(ABSENT)?))
    }

    fn visit_partition(
        &self,
        sink: &mut dyn FnMut(StorageRow) -> Result<()>,
        keys: Option<&mut Vec<String>>,
    ) -> Result<()> {
        sink(self.metadata()?)?;
        macro_rules! add {
            ($kind:literal,$table:ident) => {
                for (id, value) in &self.$table {
                    sink(StorageRow::encoded($kind, id, Some(value))?)?;
                }
            };
        }
        add!("person", people);
        if let Some(keys) = keys {
            keys.extend(self.issues.keys().cloned());
        } else {
            add!("issue", issues);
        }
        add!("comment", comments);
        add!("retired", retired);
        add!("receipt", receipts);
        add!("event", events);
        for (index, value) in self.history.iter().enumerate() {
            sink(StorageRow::encoded(
                "history",
                &format!("{index:020}"),
                Some(value),
            )?)?;
        }
        Ok(())
    }

    /// Install only immediately after one successful local mutation.
    /// Use a fresh snapshot after maintenance, restore, or multiple changes.
    pub fn delta(&self) -> Result<Vec<StorageRow>> {
        let mut rows = vec![self.metadata()?];
        for (kind, id) in &self.dirty {
            rows.push(match kind.as_str() {
                "issue" => StorageRow::encoded(kind, id, self.issues.get(id))?,
                "person" => StorageRow::encoded(kind, id, self.people.get(id))?,
                "comment" => StorageRow::encoded(kind, id, self.comments.get(id))?,
                "retired" => StorageRow::encoded(kind, id, self.retired.get(id))?,
                "receipt" => StorageRow::encoded(kind, id, self.receipts.get(id))?,
                "event" => StorageRow::encoded(kind, id, self.events.get(id))?,
                "history" => {
                    let index: usize = id.parse().map_err(|_| INVALID)?;
                    StorageRow::encoded(kind, &format!("{index:020}"), self.history.get(index))?
                }
                "workspace" | "settings" => continue,
                _ => return Err(INVALID),
            });
        }
        Ok(rows)
    }

    /// Load internal rows from a single, verified local storage generation.
    /// Supply history in index order. Reject ambiguous or unknown data.
    pub fn hydrate(rows: Vec<StorageRow>) -> Result<Self> {
        Self::hydrate_rows(rows.into_iter().map(Ok))
    }

    /// Like [Self::hydrate], accepting a fallible stream from one verified
    /// generation. Report missing or unreadable source rows as errors. The
    /// host must check completeness before exposing the resulting state.
    pub fn hydrate_rows(rows: impl IntoIterator<Item = Result<StorageRow>>) -> Result<Self> {
        let state = Self::collect_rows(&mut rows.into_iter())?;
        state.validate()?;
        Ok(state)
    }
    pub(super) fn decode_rows(rows: Vec<StorageRow>) -> Result<Self> {
        Self::collect_rows(&mut rows.into_iter().map(Ok))
    }
    fn collect_rows(rows: &mut dyn Iterator<Item = Result<StorageRow>>) -> Result<Self> {
        let mut local = None;
        let mut people = BTreeMap::new();
        let mut issues = BTreeMap::new();
        let mut comments = BTreeMap::new();
        let mut retired = BTreeMap::new();
        let mut receipts = BTreeMap::new();
        let mut events = BTreeMap::new();
        let mut history = Vec::new();
        for row in rows {
            let row = row?;
            macro_rules! put {
                ($m:ident,$t:ty) => {{
                    let v: $t = row.decode()?;
                    if $m.insert(row.id, v).is_some() {
                        return Err(INVALID);
                    }
                }};
            }
            match row.kind.as_str() {
                "local" if row.id == "0" && local.is_none() => local = Some(row.decode::<Local>()?),
                "person" => put!(people, Record),
                "issue" => put!(issues, Record),
                "comment" => put!(comments, Record),
                "retired" => put!(retired, Retirement),
                "receipt" => put!(receipts, Receipt),
                "event" => put!(events, DomainEvent),
                "history" if row.id == format!("{:020}", history.len()) => {
                    history.push(row.decode()?)
                }
                _ => return Err(INVALID),
            }
        }
        let Local {
            workspace,
            name,
            person,
            device,
            incarnation,
            prefix,
            issued,
            head,
            sample,
            settings,
            bindings,
            owner,
            shared,
            ordinals,
            imported_policies,
        } = local.ok_or(INVALID)?;
        let state = Self {
            workspace,
            name,
            person,
            device,
            incarnation,
            prefix,
            issued,
            head,
            sample,
            settings,
            bindings,
            owner,
            shared,
            ordinals,
            imported_policies,
            people,
            issues,
            comments,
            retired,
            receipts,
            events,
            history,
            dirty: BTreeSet::new(),
            plans: Default::default(),
            count_memo: Default::default(),
            list_memo: Default::default(),
        };
        Ok(state)
    }

    /// Is the currently bound device the owner device?
    pub fn is_owner(&self) -> bool {
        self.owner == self.device
    }
    /// Conservative gate. The broker must still verify a live grant.
    pub fn can_delegate(&self) -> bool {
        !self.sample
            && !self.shared
            && self.prefix.len() == 3
            && self.owner == self.device
            && self
                .bindings
                .get(&self.device)
                .is_some_and(|(p, _)| p == &self.person)
    }
}

pub const MAX_TRANSFER: usize = 128 * 1024 * 1024;
mod transfer;
pub use transfer::{ArchiveReader, ArchiveWriter, MAX_ARCHIVE};
pub const MAX_LINE: usize = 256 * 1024;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Header {
    format: String,
    schema: u8,
    workspace: String,
    head: String,
    #[serde(rename = "historyStart")]
    history_start: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Portable {
    name: String,
    prefix: String,
    issued: String,
    #[serde(default, rename = "importedPolicies")]
    imported_policies: Vec<Value>,
    sample: bool,
    settings: Record,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    kind: String,
    id: String,
    value: Value,
}

fn number(text: &str) -> Result<u64> {
    let n = text.parse::<u64>().map_err(|_| INVALID)?;
    if n > i64::MAX as u64 || n.to_string() != text {
        return Err(INVALID);
    }
    Ok(n)
}
fn canonical(mut v: Value) -> Result<Vec<u8>> {
    canonical_bytes(&mut v)
}
fn canonical_bytes(v: &mut Value) -> Result<Vec<u8>> {
    v.sort_all_objects();
    let mut bytes = serde_json::to_vec(&v).map_err(|_| INVALID)?;
    bytes.push(b'\n');
    if bytes.len() > MAX_LINE {
        return Err(LIMIT);
    }
    Ok(bytes)
}
fn read_line(bytes: &[u8]) -> Result<Value> {
    if bytes.len() > MAX_LINE {
        return Err(LIMIT);
    }
    let mut v: Value = serde_json::from_slice(bytes).map_err(|_| INVALID)?;
    // The canonical re-encoding also detects duplicate names and missing LF.
    if canonical_bytes(&mut v)? != bytes {
        return Err(INVALID);
    }
    Ok(v)
}
fn decode<T: DeserializeOwned>(v: Value) -> Result<T> {
    serde_json::from_value(v).map_err(|_| INVALID)
}
fn valid_prefix(s: &str) -> bool {
    (s.len() == 3 || s.len() == 15)
        && s.is_ascii()
        && s[..3].bytes().all(|b| b.is_ascii_uppercase())
        && s[3..]
            .bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_lowercase())
}
fn historical_key(key: &str) -> bool {
    key.split_once('-')
        .is_some_and(|(p, n)| valid_prefix(p) && number(n).is_ok_and(|n| n > 0))
}

impl State {
    /// Start a fresh grace period for imported tombstones on first trusted
    /// local observation. This never advances established deletion clocks.
    pub fn start_import_grace(&mut self, now: u64) -> Result<()> {
        check(self.prefix.len() == 15 && !self.shared && !self.imported_policies.is_empty())?;
        for row in self.issues.values_mut().chain(self.comments.values_mut()) {
            if row.deleted()
                && !row.live()
                && row.deleted_at.is_none()
                && (row.issue.is_empty() || row.fields.contains_key("content"))
            {
                row.deleted_at = Some(now)
            }
        }
        Ok(())
    }

    /// Informational only. Wall time cannot establish clock continuity.
    pub fn maintenance_summary(&self, now: u64) -> Value {
        let mut scan = Maintenance::new(self, now);
        for row in self
            .issues
            .values()
            .chain(self.comments.values())
            .chain(self.people.values())
        {
            scan.add(row);
        }
        for h in &self.history {
            scan.change(h);
        }
        scan.finish()
    }

    /// Inert values for explicit local review. These never confer permission.
    pub fn imported_policies(&self) -> &[Value] {
        &self.imported_policies
    }

    /// Stream an unencrypted portable v2 file. The sink must discard partial output on error.
    pub fn write_jsonl(&self, sink: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        self.write_bounded(MAX_TRANSFER, sink)
    }
    /// Explicit archive output for a streaming sink. The sink must discard
    /// partial data on any error, including late size-limit failures.
    pub fn write_archive(&self, sink: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        self.write_bounded(MAX_ARCHIVE, sink)
    }
    fn write_bounded(&self, limit: usize, mut sink: impl FnMut(&[u8]) -> Result<()>) -> Result<()> {
        self.validate()?;
        let mut hash = Sha256::new();
        let mut size = 0usize;
        let mut counts = BTreeMap::<&str, u64>::new();
        let mut put = |v| -> Result<()> {
            let bytes = canonical(v)?;
            size = size.checked_add(bytes.len()).ok_or(LIMIT)?;
            if size > limit {
                return Err(LIMIT);
            }
            hash.update(&bytes);
            sink(&bytes)
        };
        let history_start = self
            .history
            .first()
            .map(|h| h.sequence.as_str())
            .unwrap_or("0");
        put(
            json!({"format":"formola","schema":2,"workspace":self.workspace,"head":self.head.to_string(),"historyStart":history_start}),
        )?;
        let mut row = |kind: &'static str, id: &str, value: Value| -> Result<()> {
            *counts.entry(kind).or_default() += 1;
            put(json!({"kind":kind,"id":id,"value":value}))
        };
        let mut issued = self.issued;
        for key in self
            .issues
            .values()
            .map(|i| &i.key)
            .chain(self.retired.values().map(Retirement::key))
        {
            if let Some((prefix, n)) = key.split_once('-')
                && prefix == self.prefix
            {
                issued = issued.max(number(n)?);
            }
        }
        row(
            "workspace",
            &self.workspace,
            json!({"name":self.name,"prefix":self.prefix,"issued":issued.to_string(),"sample":self.sample,"settings":self.settings,"importedPolicies":self.imported_policies}),
        )?;
        for (kind, records) in [
            ("person", &self.people),
            ("issue", &self.issues),
            ("comment", &self.comments),
        ] {
            for (id, r) in records {
                row(kind, id, json!(r))?;
            }
        }
        for (id, k) in &self.retired {
            row("retired", id, json!(k))?;
        }
        for (n, h) in self.history.iter().enumerate() {
            row("history", &format!("{n:020}"), json!(h))?;
        }
        let trailer = canonical(json!({"counts":counts,"sha256":hex::encode(hash.finalize())}))?;
        if size + trailer.len() > limit {
            return Err(LIMIT);
        }
        sink(&trailer)
    }

    /// For a bounded host without a streaming sink. Contains plaintext, including Trash.
    pub fn export_jsonl(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.write_jsonl(|line| {
            bytes.extend_from_slice(line);
            Ok(())
        })?;
        Ok(bytes)
    }

    /// Import into a new, disconnected owner context. Supply independent random IDs
    /// and a fresh 12-digit uppercase hexadecimal namespace suffix.
    pub fn import_jsonl(
        bytes: &[u8],
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
        suffix: &str,
    ) -> Result<Self> {
        if bytes.len() > MAX_TRANSFER {
            return Err(LIMIT);
        }
        Self::import_chunks([Ok(bytes)], workspace, person, device, incarnation, suffix)
    }

    /// Stream untrusted portable input. Bound a line before decoding, hash
    /// exactly the validated source bytes and expose nothing until EOF.
    /// Supply nonempty, consecutive chunks or a terminal transport error.
    pub fn import_chunks<B: AsRef<[u8]>>(
        source: impl IntoIterator<Item = Result<B>>,
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
        suffix: &str,
    ) -> Result<Self> {
        let mut chunks = source.into_iter();
        let mut current = chunks.next().transpose()?;
        let mut offset = 0;
        let mut size = 0usize;
        let mut line = Vec::new();
        let mut digest = Sha256::new();
        let mut next = || -> Result<(Value, bool)> {
            line.clear();
            loop {
                let bytes = current.as_ref().ok_or(INVALID)?.as_ref();
                if bytes.is_empty() {
                    return Err(INVALID);
                }
                let left = &bytes[offset..];
                let part = left
                    .split_inclusive(|b| *b == b'\n')
                    .next()
                    .ok_or(INVALID)?;
                if part.len() > MAX_LINE - line.len() || part.len() > MAX_TRANSFER - size {
                    return Err(LIMIT);
                }
                line.extend_from_slice(part);
                size += part.len();
                offset += part.len();
                if offset == bytes.len() {
                    current = chunks.next().transpose()?;
                    offset = 0;
                }
                if line.last() == Some(&b'\n') {
                    break;
                }
            }
            let value = read_line(&line)?;
            let last = current.is_none();
            if !last {
                digest.update(&line);
            }
            Ok((value, last))
        };
        let header: Header = decode(next()?.0)?;
        if header.format != "formola" || header.schema != 2 {
            return Err(Error("incompatible"));
        }
        if !valid_id(&header.workspace) || header.workspace == workspace {
            return Err(INVALID);
        }
        let entry: Entry = decode(next()?.0)?;
        if entry.kind != "workspace" || entry.id != header.workspace {
            return Err(INVALID);
        }
        let p: Portable = decode(entry.value)?;
        let head = number(&header.head)?;
        let issued = number(&p.issued)?;
        if !valid_prefix(&p.prefix)
            || p.settings.id != header.workspace
            || p.settings.sequence > head
            || p.settings.value("name") != p.name.as_str()
        {
            return Err(INVALID);
        }
        let mut state = Self::new(workspace, &p.name, person, device, incarnation)?;
        state.imported_policies = p.imported_policies;
        state.settings = p.settings;
        state.sample = p.sample;
        state.head = head;
        let mut previous = None;
        let mut imported_ids = BTreeSet::new();
        let mut counts = BTreeMap::from([("workspace".to_owned(), 1_u64)]);
        let mut keys = BTreeSet::new();
        loop {
            let (line, last) = next()?;
            if last {
                let digest = digest.finalize();
                let trailer = line;
                if trailer != json!({"counts":counts,"sha256":hex::encode(digest)}) {
                    return Err(INVALID);
                }
                if state
                    .history
                    .first()
                    .map(|h| h.sequence.as_str())
                    .unwrap_or("0")
                    != header.history_start
                {
                    return Err(INVALID);
                }
                if !counts.contains_key("person") {
                    return Err(INVALID);
                }
                return state.finish_import(suffix, &p.prefix, issued, keys);
            }
            let Entry { kind, id, value } = decode(line)?;
            let order = ["person", "issue", "comment", "retired", "history"]
                .iter()
                .position(|s| *s == kind)
                .ok_or(INVALID)?;
            if order != 4
                && (!valid_id(&id)
                    || !imported_ids.insert(id.clone())
                    || id == header.workspace
                    || [workspace, person, device, incarnation].contains(&id.as_str()))
            {
                return Err(INVALID);
            }
            let position = (order, id.clone());
            if previous.as_ref().is_some_and(|prev| prev >= &position) {
                return Err(INVALID);
            }
            previous = Some(position);
            *counts.entry(kind.clone()).or_default() += 1;
            match kind.as_str() {
                "person" | "issue" | "comment" => {
                    let r: Record = decode(value)?;
                    if r.id != id || r.sequence > head || !valid_id(&r.revision) {
                        return Err(INVALID);
                    }
                    match kind.as_str() {
                        "person" => {
                            state.people.insert(id, r);
                        }
                        "issue" => {
                            if !historical_key(&r.key) || !keys.insert(r.key.clone()) {
                                return Err(INVALID);
                            }
                            state.issues.insert(id, r);
                        }
                        _ => {
                            state.comments.insert(id, r);
                        }
                    }
                }
                "retired" => {
                    let reservation: Retirement = decode(value)?;
                    let k = reservation.key();
                    if (!k.is_empty() && (!historical_key(k) || !keys.insert(k.clone())))
                        || state.issues.contains_key(&id)
                    {
                        return Err(INVALID);
                    }
                    state.retired.insert(id, reservation);
                }
                _ => {
                    // State::validate owns history schema and causal reference checks.
                    if id != format!("{:020}", state.history.len()) {
                        return Err(INVALID);
                    }
                    state
                        .history
                        .push(serde_json::from_value(value).map_err(|_| INVALID)?);
                }
            }
        }
    }

    fn finish_import(
        mut self,
        suffix: &str,
        prefix: &str,
        issued: u64,
        keys: BTreeSet<String>,
    ) -> Result<Self> {
        check(valid_prefix(prefix))?;
        let proposed = format!("{}{suffix}", &prefix[..3]);
        if suffix.len() != 12 || !valid_prefix(&proposed) || proposed == prefix {
            return Err(INVALID);
        }
        for key in keys {
            let (p, n) = key.split_once('-').ok_or(INVALID)?;
            if p == proposed || (p == prefix && number(n)? > issued) {
                return Err(INVALID);
            }
        }
        self.prefix = proposed;
        self.issued = 0;
        self.validate_record(&self.settings, "workspace", None)?;
        self.imported_policies.push(json!({
            "workspace":self.settings.id,
            "publishing":self.settings.fields.get("publishing"),
            "membersMayPublish":self.settings.fields.get("membersMayPublish")
        }));
        for origin in &self.imported_policies {
            closed(origin, "workspace publishing membersMayPublish")?;
            id(origin, "workspace")?;
            for field in ["publishing", "membersMayPublish"] {
                let tags = origin[field].as_object().ok_or(INVALID)?;
                if tags.is_empty()
                    || tags.len() > 512
                    || tags
                        .iter()
                        .any(|(tag, v)| !valid_id(tag) || !v.is_boolean())
                {
                    return Err(INVALID);
                }
            }
        }
        self.settings.id = self.workspace.clone();
        self.settings.revision = derive_id(&self.incarnation, "settings");
        for f in ["publishing", "membersMayPublish"] {
            self.settings
                .set(f, &self.settings.revision.clone(), json!(false));
        }
        for r in self
            .people
            .values_mut()
            .chain(self.issues.values_mut())
            .chain(self.comments.values_mut())
        {
            if r.group.as_deref().is_some_and(|v| !valid_id(v)) {
                return Err(INVALID);
            }
            // A transfer never proves elapsed trusted retention time.
            r.deleted_at = None;
            r.revision = derive_id(&self.incarnation, &r.id);
        }
        self.validate()?;
        Ok(self)
    }
}

/// Two-pass maintenance audit over one immutable snapshot. Keep identities and
/// graph edges, never the body, event or receipt collection. No State escapes.
pub struct Audit {
    state: State,
    issue_keys: BTreeMap<String, String>,
    current: Option<Record>,
    previous: Option<(u64, u64)>,
    ordinal: usize,
}
impl Audit {
    pub fn summary(&self) -> (&str, &str, bool) {
        (
            self.state.name(),
            self.state.prefix(),
            self.state.is_sample(),
        )
    }
    pub fn binding(&self) -> (&str, &str, &str, &str, u64) {
        let s = &self.state;
        (
            s.workspace(),
            s.incarnation(),
            s.person(),
            s.device(),
            s.head(),
        )
    }
    /// Local metadata, people and retired keys precede the reference pass.
    pub fn new(rows: Vec<StorageRow>) -> Result<Self> {
        check(
            rows.iter()
                .all(|r| matches!(r.kind.as_str(), "local" | "person" | "retired")),
        )?;
        let state = State::decode_rows(rows)?;
        Ok(Self {
            state,
            issue_keys: BTreeMap::new(),
            current: None,
            previous: None,
            ordinal: 0,
        })
    }
    pub fn reference(&mut self, row: StorageRow) -> Result<()> {
        let mut r: Record = row.decode()?;
        check(row.id == r.id)?;
        match row.kind.as_str() {
            "issue" => check(self.issue_keys.insert(row.id, r.key).is_none()),
            "comment" => {
                r.fields.clear();
                check(self.state.comments.insert(row.id, r).is_none())
            }
            _ => Err(INVALID),
        }
    }
    pub fn references_complete(&self) -> Result<()> {
        self.state.validate_structure(Some(&self.issue_keys))
    }
    /// Call for every row, with history in primary-key order. Issue projections
    /// are borrowed only for the current row.
    pub fn inspect(&mut self, row: &StorageRow) -> Result<Option<IndexedIssue<'_>>> {
        let s = &mut self.state;
        match row.kind.as_str() {
            "person" | "local" | "retired" => {}
            "issue" | "comment" => {
                let r: Record = row.decode()?;
                check(row.id == r.id)?;
                if row.kind == "issue" {
                    check(self.issue_keys.get(&row.id) == Some(&r.key))?;
                }
                s.validate_record(&r, &row.kind, Some(&self.issue_keys))?;
                if row.kind == "issue" {
                    return Ok(Some(State::project(self.current.insert(r))?));
                }
            }
            "history" => {
                check(row.id == format!("{:020}", self.ordinal))?;
                s.history.push(row.decode()?);
                s.validate_history(&mut self.previous, Some(&self.issue_keys))?;
                s.history.clear();
                self.ordinal += 1;
            }
            "receipt" | "event" => {
                if row.kind == "event" {
                    s.events.insert(row.id.clone(), row.decode()?);
                } else {
                    s.receipts.insert(row.id.clone(), row.decode()?);
                }
                s.validate_ops()?;
                s.receipts.clear();
                s.events.clear();
            }
            _ => return Err(INVALID),
        }
        Ok(None)
    }
}

/// Stream a verified, immutable native backup into a new local identity.
/// Only these portable collections may cross. The installation must verify
/// the complete destination before exposing it.
pub struct Recovery {
    prefix: String,
    incarnation: String,
    now: u64,
    current: Option<Record>,
}
impl Recovery {
    fn rebind(&self, value: &mut Record, kind: &str) -> Result<()> {
        check(!value.key.starts_with(&self.prefix))?;
        value.revision = derive_id(&self.incarnation, &value.id);
        value.deleted_at = (value.deleted()
            && !value.live()
            && (kind == "issue" || value.fields.contains_key("content")))
        .then_some(self.now);
        Ok(())
    }
    pub fn start(
        local: StorageRow,
        mut destination: State,
        suffix: &str,
        now: u64,
    ) -> Result<(Self, State)> {
        check(
            local.kind == "local"
                && local.id == "0"
                && destination.head == 0
                && !destination.shared
                && destination.people.len() == 1,
        )?;
        let from: Local = local.decode()?;
        check(
            from.workspace != destination.workspace && from.incarnation != destination.incarnation,
        )?;
        destination.head = from.head;
        destination.name = from.name;
        destination.settings = from.settings;
        destination.sample = from.sample;
        destination.imported_policies = from.imported_policies;
        let state =
            destination.finish_import(suffix, &from.prefix, from.issued, BTreeSet::new())?;
        Ok((
            Self {
                prefix: state.prefix.clone(),
                incarnation: state.incarnation.clone(),
                now,
                current: None,
            },
            state,
        ))
    }
    pub fn transfer(&mut self, row: &mut StorageRow) -> Result<Option<IndexedIssue<'_>>> {
        match row.kind.as_str() {
            "person" | "issue" | "comment" => {
                let mut value: Record = row.decode()?;
                self.rebind(&mut value, &row.kind)?;
                row.data = serde_json::to_vec(&value).map_err(|_| INVALID)?;
                if row.kind == "issue" {
                    return Ok(Some(State::project(self.current.insert(value))?));
                }
            }
            "retired" => check(!row.decode::<Retirement>()?.key().starts_with(&self.prefix))?,
            "history" => {}
            _ => return Err(INVALID),
        }
        Ok(None)
    }
}

/// Same counters for streaming and memory-backed hosts.
pub struct Maintenance {
    now: u64,
    shared: bool,
    head: u64,
    policies: usize,
    due: u64,
    pending: u64,
    conflicts: u64,
    last: u64,
    gap: bool,
    history: u64,
}
impl Maintenance {
    fn new(s: &State, now: u64) -> Self {
        let mut scan = Self {
            now,
            shared: s.shared,
            head: s.head,
            policies: s.imported_policies.len(),
            due: 0,
            pending: 0,
            conflicts: 0,
            last: 0,
            gap: false,
            history: 0,
        };
        scan.add(&s.settings);
        scan
    }
    pub fn start(row: StorageRow, now: u64) -> Result<Self> {
        Ok(Self::new(&State::decode_rows(vec![row])?, now))
    }
    pub fn inspect(&mut self, row: &StorageRow) -> Result<()> {
        match row.kind.as_str() {
            "issue" | "person" | "comment" => self.add(&row.decode()?),
            "history" => self.change(&row.decode()?),
            _ => return Err(INVALID),
        }
        Ok(())
    }
    fn change(&mut self, row: &History) {
        if let Ok(n) = row.sequence.parse::<u64>() {
            self.gap |= n > self.last.saturating_add(1);
            self.last = n;
        }
        self.history += 1;
    }
    fn add(&mut self, row: &Record) {
        if row.fields.keys().any(|k| row.disputed(k)) {
            self.conflicts += 1;
        }
        if row.deleted() && (row.issue.is_empty() || row.fields.contains_key("content")) {
            if self.shared || row.live() || row.deleted_at.is_none_or(|t| self.now < t) {
                self.pending += 1;
            } else if row
                .deleted_at
                .is_some_and(|t| self.now.saturating_sub(t) >= 2_592_000)
                && (row.issue.is_empty() || row.fields.contains_key("content"))
            {
                self.due += 1;
            }
        }
    }
    pub fn finish(self) -> Value {
        json!({"historyGap":self.gap||self.last!=self.head,"historyEntries":self.history.to_string(),
            "retentionPending":self.pending.to_string(),"retentionDue":self.due.to_string(),
            "conflictedRecords":self.conflicts.to_string(),"importedPolicies":self.policies})
    }
}
impl StorageRow {
    /// A calendar edit must preserve every assignment including non-displayed alternatives.
    pub fn cycle_witness(&self) -> Result<(u64, bool)> {
        check(self.kind == "issue")?;
        let record: Record = self.decode()?;
        check(record.id == self.id)?;
        Ok((record.sequence, record.assigned_cycle()))
    }
    pub fn project<T>(&self, consume: impl FnOnce(IndexedIssue<'_>) -> T) -> Result<T> {
        check(self.kind == "issue")?;
        let r: Record = self.decode()?;
        check(self.id == r.id)?;
        Ok(consume(State::project(&r)?))
    }
}

/// Retention cut over checked tombstones and all comments on expiring issues.
/// Apply only to local, unenrolled data after elapsed-time confirmation.
pub struct Purge {
    pub count: usize,
    pub rows: Vec<StorageRow>,
    pub head: u64,
    scrub: BTreeSet<String>,
}
impl Purge {
    pub fn prepare(rows: Vec<StorageRow>, now: u64) -> Result<Self> {
        let mut s = State::decode_rows(rows)?;
        let comments = s
            .comments
            .iter()
            .filter(|(_, c)| c.fields.contains_key("content"))
            .map(|(id, _)| id.clone())
            .collect::<BTreeSet<_>>();
        let count = s.purge(now)?;
        let mut scrub = s.retired.keys().cloned().collect::<BTreeSet<_>>();
        let mut rows = vec![];
        if count > 0 {
            rows.push(s.metadata()?);
            for (id, v) in &s.retired {
                let kind = if v.key().is_empty() {
                    "comment"
                } else {
                    "issue"
                };
                rows.push(StorageRow {
                    kind: kind.into(),
                    id: id.clone(),
                    data: vec![],
                });
                rows.push(StorageRow::encoded("retired", id, Some(v))?);
            }
            for (id, c) in &s.comments {
                if comments.contains(id) && !c.fields.contains_key("content") {
                    scrub.insert(id.clone());
                    rows.push(StorageRow::encoded("comment", id, Some(c))?);
                }
            }
        }
        Ok(Self {
            head: s.head,
            count,
            rows,
            scrub,
        })
    }
    pub fn inspect_event(&mut self, mut row: StorageRow) -> Result<()> {
        check(row.kind == "event")?;
        let event: DomainEvent = row.decode()?;
        check(row.id == event.op)?;
        if event.changes.iter().any(|c| self.scrub.contains(&c.id)) {
            row.data.clear();
            self.rows.push(row);
        }
        Ok(())
    }
}
