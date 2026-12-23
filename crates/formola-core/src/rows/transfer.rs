//! A staged v2 transfer. Neither codec attests to an incomplete database.
//! The source remains one audited snapshot. The destination must pass Audit
//! before the host atomically publishes its registration.
use super::*;

pub const MAX_ARCHIVE: usize = 1 << 30;
const KINDS: [&str; 5] = ["person", "issue", "comment", "retired", "history"];

impl StorageRow {
    pub fn directory_owner(&self) -> Result<Option<String>> {
        match self.kind.as_str() {
            "history" => Ok(self.decode::<History>()?.issue),
            "comment" => Ok(Some(self.decode::<Record>()?.issue)),
            _ => Err(INVALID),
        }
    }

    pub fn history_sequence(&self) -> Result<String> {
        check(self.kind == "history")?;
        Ok(self.decode::<History>()?.sequence)
    }

    pub fn reservation_key(&self) -> Result<String> {
        match self.kind.as_str() {
            "issue" => Ok(self.decode::<Record>()?.key),
            "retired" => Ok(self.decode::<Retirement>()?.key().into()),
            _ => Err(INVALID),
        }
    }
}

#[derive(Default)]
struct Chain {
    bytes: usize,
    counts: BTreeMap<String, u64>,
    last: Option<(usize, String)>,
    hash: Sha256,
}

impl Chain {
    fn track(&mut self, line: &[u8]) -> Result<()> {
        if line.len() > MAX_ARCHIVE - self.bytes {
            return Err(LIMIT);
        }
        self.bytes += line.len();
        self.hash.update(line);
        Ok(())
    }

    fn advance(&mut self, kind: &str, id: &str) -> Result<()> {
        let order = KINDS.iter().position(|k| *k == kind).ok_or(INVALID)?;
        if let Some((n, old)) = &self.last {
            check(order > *n || (order == *n && id > old.as_str()))?;
        }
        let count = self.counts.entry(kind.into()).or_default();
        if kind == "history" {
            check(id == format!("{count:020}"))?;
        } else {
            check(valid_id(id))?;
        }
        *count += 1;
        self.last = Some((order, id.into()));
        Ok(())
    }

    fn trailer(self) -> Result<Vec<u8>> {
        check(self.counts.contains_key("person"))?;
        let out =
            canonical(json!({"counts":self.counts,"sha256":hex::encode(self.hash.finalize())}))?;
        if out.len() > MAX_ARCHIVE - self.bytes {
            return Err(LIMIT);
        }
        Ok(out)
    }
}

/// Supply only rows from the same validated, read-locked workspace. Throw
/// away the output if any step fails. Never include events or private rows.
pub struct ArchiveWriter {
    local: Local,
    first: String,
    chain: Chain,
    history: bool,
    started: bool,
}
impl ArchiveWriter {
    pub fn new(local: &StorageRow, history_start: &str) -> Result<Self> {
        check(local.kind == "local" && local.id == "0")?;
        let local: Local = local.decode()?;
        check(number(history_start)? <= local.head)?;
        Ok(Self {
            local,
            first: history_start.into(),
            chain: Chain::default(),
            history: false,
            started: false,
        })
    }

    /// Shared issuers can own sparse numbers above the initial local range.
    /// Reserve every retained or retired issue number before the header.
    pub fn reserve(&mut self, key: &str) -> Result<()> {
        check(!self.started)?;
        if let Some((p, n)) = key.split_once('-')
            && p == self.local.prefix
        {
            self.local.issued = self.local.issued.max(number(n)?);
        }
        Ok(())
    }

    pub fn header(&mut self) -> Result<Vec<u8>> {
        check(!self.started)?;
        self.started = true;
        let s = &self.local;
        let mut out = canonical(
            json!({"format":"formola","schema":2,"workspace":s.workspace,"head":s.head.to_string(),"historyStart":self.first}),
        )?;
        let value = json!({"name":s.name,"prefix":s.prefix,"issued":s.issued.to_string(),
            "sample":s.sample,"settings":s.settings,"importedPolicies":s.imported_policies});
        out.extend(canonical(
            json!({"kind":"workspace","id":s.workspace,"value":value}),
        )?);
        self.chain.track(&out)?;
        self.chain.counts.insert("workspace".into(), 1);
        Ok(out)
    }

    pub fn row(&mut self, row: &StorageRow) -> Result<Vec<u8>> {
        check(self.started)?;
        self.chain.advance(&row.kind, &row.id)?;
        let value = row.decode::<Value>()?;
        if row.kind == "history" && !self.history {
            check(value["sequence"] == self.first)?;
            self.history = true;
        }
        if matches!(row.kind.as_str(), "issue" | "retired") {
            let key = row.reservation_key()?;
            if let Some((p, n)) = key.split_once('-')
                && p == self.local.prefix
            {
                check(number(n)? <= self.local.issued)?;
            }
        }
        let data = canonical(json!({"kind":row.kind,"id":row.id,"value":value}))?;
        self.chain.track(&data)?;
        Ok(data)
    }

    pub fn finish(self) -> Result<Vec<u8>> {
        check(self.started && (self.history || self.first == "0"))?;
        self.chain.trailer()
    }
}

// One decoder for both destinations. The direct path consumes typed values,
// avoiding a storage encode/decode round trip or a second set of key indexes.
enum Part {
    Boundary,
    Workspace(Box<State>),
    Record(String, String, Record),
    Retired(String, Retirement),
    History(String, History),
}

impl State {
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
        let fresh = Self::new(workspace, "Import", person, device, incarnation)?;
        // The portable API has no trusted clock. Only start_import_grace
        // can establish the retention origin after a successful import.
        let mut reader = ArchiveReader::open(fresh, suffix, None)?;
        let mut state = None;
        let mut size = 0;
        let mut line = Vec::new();
        for chunk in source {
            let chunk = chunk?;
            let bytes = chunk.as_ref();
            check(!bytes.is_empty())?;
            if bytes.len() > MAX_TRANSFER - size {
                return Err(LIMIT);
            }
            size += bytes.len();
            for part in bytes.split_inclusive(|b| *b == b'\n') {
                if part.len() > MAX_LINE - line.len() {
                    return Err(LIMIT);
                }
                line.extend_from_slice(part);
                if line.last() != Some(&b'\n') {
                    continue;
                }
                match reader.read(&line)? {
                    Part::Boundary => {}
                    Part::Workspace(workspace) => state = Some(*workspace),
                    Part::Record(kind, id, record) => {
                        let target = state.as_mut().ok_or(INVALID)?;
                        let records = match kind.as_str() {
                            "issue" => &mut target.issues,
                            "comment" => &mut target.comments,
                            "person" => &mut target.people,
                            _ => return Err(INVALID),
                        };
                        records.insert(id, record);
                    }
                    Part::Retired(id, retired) => {
                        state.as_mut().ok_or(INVALID)?.retired.insert(id, retired);
                    }
                    Part::History(_, history) => {
                        state.as_mut().ok_or(INVALID)?.history.push(history)
                    }
                }
                line.clear();
            }
        }
        check(line.is_empty())?;
        reader.finish()?;
        let state = state.ok_or(INVALID)?;
        // The chain proves strict per-kind order. Validate cross-kind identity,
        // number uniqueness and causal links over the complete destination.
        state.validate()?;
        Ok(state)
    }
}

/// Validate framing, order, keys, identity rebinding and integrity while
/// emitting provisional rows. ArchiveReader deliberately cannot issue a
/// State or a success receipt. Audit every staged row before installation.
pub struct ArchiveReader {
    fresh: Option<State>,
    header: Option<Header>,
    suffix: String,
    now: Option<u64>,
    prefix: String,
    issued: u64,
    binding: [String; 4],
    recovery: Option<Recovery>,
    chain: Chain,
    first: Option<String>,
    finished: bool,
    failed: bool,
}

impl ArchiveReader {
    pub fn new(fresh: State, suffix: &str, now: u64) -> Result<Self> {
        Self::open(fresh, suffix, Some(now))
    }

    fn open(fresh: State, suffix: &str, now: Option<u64>) -> Result<Self> {
        check(
            fresh.head == 0
                && fresh.people.len() == 1
                && !fresh.shared
                && fresh.issues.is_empty()
                && fresh.history.is_empty()
                && fresh.comments.is_empty()
                && fresh.events.is_empty()
                && fresh.receipts.is_empty()
                && fresh.retired.is_empty()
                && !fresh.sample
                && suffix.len() == 12,
        )?;
        let binding = [
            fresh.workspace.clone(),
            fresh.person.clone(),
            fresh.device.clone(),
            fresh.incarnation.clone(),
        ];
        Ok(Self {
            fresh: Some(fresh),
            header: None,
            suffix: suffix.into(),
            now,
            prefix: String::new(),
            issued: 0,
            binding,
            recovery: None,
            chain: Chain::default(),
            first: None,
            finished: false,
            failed: false,
        })
    }

    /// Feed one complete LF-terminated canonical line. Any error is terminal.
    pub fn line(&mut self, bytes: &[u8]) -> Result<Vec<StorageRow>> {
        check(!self.failed)?;
        self.failed = true;
        let parts = match self.read(bytes)? {
            Part::Boundary => Vec::new(),
            Part::Workspace(state) => state.snapshot()?,
            Part::Record(kind, id, r) => vec![StorageRow::encoded(&kind, &id, Some(&r))?],
            Part::Retired(id, r) => vec![StorageRow::encoded("retired", &id, Some(&r))?],
            Part::History(id, r) => vec![StorageRow::encoded("history", &id, Some(&r))?],
        };
        self.failed = false;
        Ok(parts)
    }

    fn read(&mut self, bytes: &[u8]) -> Result<Part> {
        check(!self.finished)?;
        let value = read_line(bytes)?;
        if value.get("sha256").is_some() {
            check(self.recovery.is_some())?;
            let trailer = std::mem::take(&mut self.chain).trailer()?;
            check(bytes == trailer)?;
            self.finished = true;
            return Ok(Part::Boundary);
        }
        self.chain.track(bytes)?;
        let Some(h) = &self.header else {
            closed(&value, "format schema workspace historyStart head")?;
            if text(&value, "format")? != "formola" || value["schema"].as_u64().ok_or(INVALID)? != 2
            {
                return Err(Error("incompatible"));
            }
            let workspace = id(&value, "workspace")?.to_owned();
            let head = number(text(&value, "head")?)?;
            let history_start = text(&value, "historyStart")?.to_owned();
            check(!self.binding.contains(&workspace) && number(&history_start)? <= head)?;
            self.header = Some(Header {
                workspace,
                head,
                history_start,
            });
            return Ok(Part::Boundary);
        };
        // read_line already checked the canonical object, including duplicate
        // keys. Consume the payload directly and parse the header sequence once.
        closed(&value, "kind id value")?;
        let kind = text(&value, "kind")?.to_owned();
        let id = text(&value, "id")?.to_owned();
        let mut value = value;
        let mut value = value.get_mut("value").ok_or(INVALID)?.take();
        if let Some(mut fresh) = self.fresh.take() {
            check(kind == "workspace" && id == h.workspace)?;
            closed(
                &value,
                "prefix issued name settings sample importedPolicies",
            )?;
            let settings: Record = decode(value["settings"].take())?;
            let prefix = text(&value, "prefix")?;
            let name = text(&value, "name")?;
            check(
                valid_prefix(prefix)
                    && settings.id == h.workspace
                    && settings.sequence <= h.head
                    && settings.value("name") == name,
            )?;
            title(name, 240)?;
            self.prefix = prefix.into();
            self.issued = number(text(&value, "issued")?)?;
            fresh.name = name.into();
            if let Some(items) = value.get_mut("importedPolicies") {
                fresh.imported_policies = std::mem::take(items.as_array_mut().ok_or(INVALID)?);
            }
            fresh.settings = settings;
            fresh.sample = value["sample"].as_bool().ok_or(INVALID)?;
            fresh.head = h.head;
            let ready = fresh.finish_import(&self.suffix, &self.prefix)?;
            self.recovery = Some(Recovery {
                prefix: ready.prefix.clone(),
                incarnation: ready.incarnation.clone(),
                now: self.now,
                current: None,
            });
            self.chain.counts.insert("workspace".into(), 1);
            return Ok(Part::Workspace(Box::new(ready)));
        }
        self.chain.advance(&kind, &id)?;
        check(!self.binding.contains(&id) && id != h.workspace)?;
        let recovery = self.recovery.as_mut().ok_or(INVALID)?;
        let row = match kind.as_str() {
            "history" => {
                let r: History = decode(value)?;
                if self.first.is_none() {
                    self.first = Some(r.sequence.clone());
                }
                Part::History(id, r)
            }
            "retired" => {
                let r: Retirement = decode(value)?;
                self.check_key(r.key())?;
                Part::Retired(id, r)
            }
            "person" | "issue" | "comment" => {
                let mut r: Record = decode(value)?;
                check(
                    r.id == id
                        && valid_id(&r.revision)
                        && r.sequence <= h.head
                        && r.group.as_deref().is_none_or(valid_id),
                )?;
                recovery.rebind(&mut r, &kind)?;
                if kind == "issue" {
                    self.check_key(&r.key)?;
                }
                Part::Record(kind, id, r)
            }
            _ => return Err(INVALID),
        };
        Ok(row)
    }

    fn check_key(&self, key: &str) -> Result<()> {
        if key.is_empty() {
            return Ok(());
        }
        check(historical_key(key))?;
        let (prefix, n) = key.split_once('-').ok_or(INVALID)?;
        check(
            prefix != self.recovery.as_ref().ok_or(INVALID)?.prefix
                && (prefix != self.prefix || number(n)? <= self.issued),
        )
    }

    pub fn finish(self) -> Result<()> {
        check(
            !self.failed
                && self.finished
                && self.first.as_deref().unwrap_or("0")
                    == self.header.ok_or(INVALID)?.history_start,
        )
    }
}
