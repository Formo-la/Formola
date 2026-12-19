//! Transaction-local read sets for IndexedDB. The directory is derived solely
//! from checked engine rows. It supplies keys, never field values or decisions.
use super::*;
use formola_core::{CountMemo, Selection, Window};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    rc::Rc,
};

mod review;
pub(super) use review::Review;

fn header(local: &Batch) -> Result<Segment> {
    let row = local
        .rows
        .iter()
        .find(|row| row.kind == "local")
        .ok_or("storage")?;
    Segment::read(vec![StorageRow {
        kind: row.kind.clone(),
        id: row.id.clone(),
        data: row.data.clone(),
    }])
    .map_err(|_| String::from("storage"))
}

impl Directory {
    fn evidence(bytes: &[u8]) -> (DigestBytes, Option<Box<[u8]>>) {
        (
            Sha256::digest(bytes).into(),
            (bytes.len() <= CACHE_PAGE).then(|| Box::from(bytes)),
        )
    }

    fn check_issue<'a>(
        items: &'a BTreeMap<String, Item>,
        id: &str,
        sequence: u64,
    ) -> Result<&'a Item> {
        items
            .get(id)
            .filter(|item| item.sequence == sequence)
            .ok_or_else(|| "storage".into())
    }

    fn check_loaded<'a>(
        &self,
        rows: impl ExactSizeIterator<Item = (&'a str, u64)>,
        complete: bool,
    ) -> Result<()> {
        if complete && rows.len() != self.items.len() {
            return Err("storage".into());
        }
        for (id, sequence) in rows {
            Self::check_issue(&self.items, id, sequence)?;
        }
        Ok(())
    }

    fn scope<'a>(&'a self, id: &'a str, restore: bool, descendants: bool) -> BTreeSet<&'a str> {
        let mut scope = BTreeSet::from([id]);
        if restore {
            if let Some(group) = self.items.get(id).and_then(|r| r.group.as_ref()) {
                scope.extend(
                    self.items
                        .iter()
                        .filter(|(_, r)| r.group.as_ref() == Some(group))
                        .map(|(k, _)| k.as_str()),
                );
            }
        } else if descendants {
            let mut children: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
            for (child, item) in &self.items {
                if let Some(parent) = item.parent.as_deref() {
                    children.entry(parent).or_default().push(child)
                }
            }
            let mut queue = vec![id];
            while let Some(parent) = queue.pop() {
                for child in children.remove(parent).unwrap_or_default() {
                    if scope.insert(child) {
                        queue.push(child)
                    }
                }
            }
        }

        scope
    }
    fn paths<'a>(&'a self, keys: &mut BTreeSet<(&'static str, &'a str)>, mut issues: Vec<&'a str>) {
        while let Some(id) = issues.pop() {
            if keys.insert(("issue", id))
                && let Some(item) = self.items.get(id)
            {
                issues.extend(item.parent.as_deref());
            }
        }
    }
    fn stage(&mut self, plan: Plan, encoded: Option<String>) -> Result<Option<String>> {
        if encoded.is_some() {
            self.pending = Some(plan);
        }
        Ok(encoded)
    }
    fn encode(keys: &BTreeSet<(&str, &str)>) -> Result<Option<String>> {
        if keys.len() > 1024 {
            return Ok(None);
        }
        let encoded = serde_json::to_string(keys).map_err(|_| "storage")?;

        Ok(Some(encoded))
    }
}

const SHARDS: usize = 64;
// At most 4 MiB of exact witnesses per retained directory. Fall back to
// SHA-256 for a larger page, without changing the durable root or format.
const CACHE_PAGE: usize = 64 * 1024;
type DigestBytes = [u8; 32];
// Only the private derived cache uses positional fields. Keep semantic
// field names in memory and in the authoritative records.
#[derive(Deserialize)]
struct Item {
    key: String,
    sequence: u64,
    live: bool,
    deleted: bool,
    terms: i64,
    status: String,
    priority: String,
    assignee: Option<String>,
    cycle: Option<i64>,
    parent: Option<String>,
    labels: Vec<String>,
    group: Option<String>,
    comments: Vec<String>,
    history: Vec<(usize, u8)>,
}

impl Serialize for Item {
    fn serialize<S: serde::Serializer>(&self, s: S) -> std::result::Result<S::Ok, S::Error> {
        (
            &self.key,
            &self.sequence,
            &self.live,
            &self.deleted,
            &self.terms,
            &self.status,
            &self.priority,
            &self.assignee,
            &self.cycle,
            &self.parent,
            &self.labels,
            &self.group,
            &self.comments,
            &self.history,
        )
            .serialize(s)
    }
}

impl From<formola_core::rows::IndexedIssue<'_>> for Item {
    fn from(r: formola_core::rows::IndexedIssue<'_>) -> Self {
        Self {
            key: r.key.into(),
            group: None,
            comments: Vec::new(),
            history: Vec::new(),
            sequence: r.sequence,
            live: r.live,
            deleted: r.deleted,
            terms: r.terms,
            status: r.status.into(),
            priority: r.priority.into(),
            assignee: r.assignee.map(String::from),
            cycle: r.cycle,
            parent: r.parent.map(String::from),
            labels: r.labels.into_iter().map(String::from).collect(),
        }
    }
}

fn shard(id: &str) -> usize {
    // Spread sequential fixture IDs and random IDs alike.
    id.bytes()
        .fold(0usize, |n, b| (n * 31 + usize::from(b)) % SHARDS)
}

impl Item {
    fn matches(&self, q: &Selection, p: &Value) -> bool {
        (if q.trash { self.deleted } else { self.live })
            && q.statuses.contains(&self.status.as_str())
            && (q.priority.is_empty() || self.priority == q.priority)
            && (p.get("assignee").is_none() || self.assignee.as_deref() == q.assignee.as_str())
            && (p.get("cycle").is_none() || self.cycle == p["cycle"].as_i64())
            && p["label"]
                .as_str()
                .is_none_or(|s| self.labels.iter().any(|l| l == s))
    }
    fn number(&self) -> Option<(&str, u64)> {
        self.key
            .split_once('-')
            .map(|(s, n)| (s, n.parse().unwrap_or_default()))
    }
}

// A root bound to the exact header generation covers all shards in order.
// Altering an unrelated shard, dropping one or replaying old pages is detected
// on hydration. As with record digests, this is integrity, not authentication.
#[wasm_bindgen]
pub struct Directory {
    items: BTreeMap<String, Item>,
    digests: [DigestBytes; SHARDS],
    witnesses: [Option<Box<[u8]>>; SHARDS],
    dirty: [bool; SHARDS],
    bytes: usize,
    loaded: usize,
    memo: Rc<CountMemo>,
    pending: Option<Plan>,
}

#[wasm_bindgen]
impl Directory {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(&mut self, bytes: &[u8]) -> Result<()> {
        self.bytes = self.bytes.checked_add(bytes.len()).ok_or("storage")?;
        if self.loaded >= SHARDS || self.bytes > MAX_BYTES {
            return Err("storage".into());
        }
        let page: Vec<(String, Item)> = serde_json::from_slice(bytes).map_err(|_| "storage")?;
        for (id, row) in page {
            if self.items.len() >= MAX_ROWS
                || shard(&id) != self.loaded
                || self.items.insert(id, row).is_some()
            {
                return Err("storage".into());
            }
        }
        (self.digests[self.loaded], self.witnesses[self.loaded]) = Self::evidence(bytes);
        self.dirty[self.loaded] = false;
        self.loaded += 1;
        Ok(())
    }

    pub fn root(&self, workspace: &str, generation: &str, head: &str) -> Result<Vec<u8>> {
        if self.dirty.contains(&true) {
            return Err("storage".into());
        }
        Ok(checksum(workspace, generation, head, self.digests.as_flattened()).to_vec())
    }

    /// Only sealed pages have a content address. The entire ordered address
    /// table is bound to the workspace, generation and head by root().
    pub fn addresses(&self) -> Result<Vec<u8>> {
        if self.dirty.contains(&true) {
            return Err("storage".into());
        }
        Ok(self.digests.as_flattened().to_vec())
    }

    /// A verified legacy directory has no separate address table yet.
    /// Publish all pages once within the first committing edit.
    pub fn rewrite(&mut self) {
        self.dirty.fill(true);
    }

    /// Check durable page bytes on a warm write without reparsing the index.
    pub fn verify_page(&self, page: usize, bytes: &[u8]) -> Result<()> {
        if page >= SHARDS
            || self.dirty[page]
            || bytes.len() > MAX_BYTES
            || match &self.witnesses[page] {
                Some(witness) => witness.as_ref() != bytes,
                None => Sha256::digest(bytes).as_slice() != self.digests[page],
            }
        {
            return Err("storage".into());
        }
        Ok(())
    }

    /// Complete and unplanned fallback reads must contain the entire issue
    /// set. Planned segments were already checked before their handle escaped.
    pub fn verify_engine(&self, engine: &Engine) -> Result<()> {
        match &engine.0 {
            View::Browse(_, _, Some(_)) => Ok(()),
            View::Browse(s, _, None) => self.check_loaded(s.issue_sequences(), true),
            View::Complete(s) => self.check_loaded(s.issue_sequences(), true),
        }
    }

    pub fn update(&mut self, engine: &Engine, batch: &Batch) -> Result<()> {
        self.memo = Rc::default();
        let changed = batch
            .rows
            .iter()
            .filter(|row| row.kind == "issue")
            .map(|r| (&r.id, r.data.is_empty()));
        for (id, removed) in changed.chain(batch.deferred.iter().map(|id| (id, false))) {
            self.dirty[shard(id)] = true;
            if removed {
                self.items.remove(id);
            } else {
                let item = match &engine.0 {
                    View::Complete(s) => s.indexed_issue(id),
                    View::Browse(s, ..) => s.indexed_issue(id),
                }
                .map_err(code)?;
                let mut updated: Item = item.into();
                updated.group = match &engine.0 {
                    View::Complete(s) => s.deletion_group(id),
                    View::Browse(s, ..) => s.deletion_group(id),
                }
                .map(String::from);
                if let Some(old) = self.items.remove(id) {
                    updated.comments = old.comments;
                    updated.history = old.history;
                }
                self.items.insert(id.clone(), updated);
            }
        }
        let mut base = None;
        // A complete fallback may emit absolute positions 9 and 10
        // in lexical dirty-key order. Reduce in logical order instead.
        let mut references = batch
            .rows
            .iter()
            .filter(|r| matches!(r.kind.as_str(), "comment" | "history"))
            .collect::<Vec<_>>();
        references.sort_by(|a, b| a.id.cmp(&b.id));
        for row in references {
            if row.kind == "comment" {
                let owner = match &engine.0 {
                    View::Complete(s) => s.comment_issue(&row.id),
                    View::Browse(s, ..) => s.comment_issue(&row.id),
                }
                .ok_or("storage")?;
                let item = self.items.get_mut(owner).ok_or("storage")?;
                if let Err(pos) = item.comments.binary_search(&row.id) {
                    item.comments.insert(pos, row.id.clone());
                    self.dirty[shard(owner)] = true;
                }
            } else if row.kind == "history" {
                let end = history_end(&row.id)?;
                let len = row.data.split(|b| *b == b'\n').count();
                let first = end.checked_sub(len).ok_or("storage")?;
                if len > HISTORY_PAGE {
                    return Err("storage".into());
                }
                let origin = *base.get_or_insert(first);
                for pos in first..end {
                    let owner = match &engine.0 {
                        View::Complete(s) => s.history_issue(pos),
                        View::Browse(s, ..) => {
                            s.history_issue(pos.checked_sub(origin).ok_or("storage")?)
                        }
                    };
                    if let Some(id) = owner
                        && let Some(item) = self.items.get_mut(id)
                    {
                        self.dirty[shard(id)] = true;
                        if item.history.len() == 101 {
                            item.history.remove(0);
                        }
                        item.history.push((end, (pos - first) as u8));
                    }
                }
            }
        }
        Ok(())
    }

    /// Emit just the changed buckets. Group once on a rebuild.
    pub fn changes(&mut self) -> Result<Batch> {
        let mut pages: [Vec<_>; SHARDS] = std::array::from_fn(|_| Vec::new());
        for (id, item) in &self.items {
            let key = shard(id);
            if self.dirty[key] {
                pages[key].push((id, item))
            }
        }
        let mut changed = Batch::new();
        for (key, page) in pages.into_iter().enumerate() {
            if self.dirty[key] {
                let bytes = serde_json::to_vec(&page).map_err(|_| "storage")?;
                (self.digests[key], self.witnesses[key]) = Self::evidence(&bytes);
                self.dirty[key] = false;
                changed.push("directory".into(), format!("{key:02}"), bytes)?;
            }
        }
        Ok(changed)
    }

    /// Return a bounded set of primary keys or request the complete codec.
    /// The host only transports rows. It cannot interpret the command.
    pub fn prepare(&mut self, local: &Batch, bytes: &[u8]) -> Result<Option<String>> {
        self.pending = None;
        let r = protocol::decode(bytes)
            .and_then(protocol::request)
            .map_err(|e| e.code())?;
        let m = r.method.as_str();
        let p = &r.params;
        let mut plan = Plan {
            request: bytes.to_owned(),
            ..Default::default()
        };
        let mut keys = BTreeSet::new();
        let mut issues = Vec::new();
        let mut offsets = Vec::new();
        if (is_write(m) || m == "operation.get")
            && let Some(op) = p["op"].as_str()
        {
            keys.insert(("receipt", op));
            keys.insert(("event", op));
        }
        match m {
            "issue.list" | "issue.count" => {
                let q = header(local)?
                    .selection(&Context::local("", 0), m, p)
                    .map_err(code)?;
                let window = self.window(q, m, p, &mut plan)?;
                if plan.count.is_some() {
                    for (_, id) in &window.ids {
                        keys.insert(("issue", id.as_str()));
                    }
                    // Count only uses checked row bytes. The index owns these IDs.
                    let encoded = serde_json::to_string(&keys).map_err(|_| "storage")?;
                    plan.window = Some(window);
                    self.pending = Some(plan);
                    return Ok(Some(encoded));
                }
                plan.window = Some(window);
                for (_, id) in &plan.window.as_ref().ok_or("storage")?.ids {
                    issues.push(id.as_str());
                }
            }
            "issue.get"
            | "issue.alternatives"
            | "plan.list"
            | "issue.history"
            | "issue.deletePreview"
            | "issue.delete"
            | "issue.restore"
            | "comment.list"
            | "comment.alternatives" => {
                let id = p["issue"].as_str().or_else(|| {
                    let key = p["key"].as_str()?;
                    self.items
                        .iter()
                        .find(|(_, r)| r.key == key)
                        .map(|(id, _)| id.as_str())
                });
                if m == "comment.alternatives"
                    && let Some(comment) = p["comment"].as_str()
                {
                    keys.insert(("comment", comment));
                    issues.extend(
                        self.items
                            .iter()
                            .filter(|(_, item)| item.comments.iter().any(|id| id == comment))
                            .map(|(id, _)| id.as_str()),
                    );
                }
                if let Some(id) = id {
                    issues.push(id);
                    if m == "issue.history" {
                        if let Some(item) = self.items.get(id) {
                            plan.detail = item.history.clone();
                            offsets.extend(
                                item.history
                                    .iter()
                                    .map(|(end, _)| format!("{:020}", end - 1)),
                            );
                            keys.extend(offsets.iter().map(|k| ("history", k.as_str())));
                        }
                    } else if matches!(
                        m,
                        "comment.list" | "issue.delete" | "issue.restore" | "issue.deletePreview"
                    ) {
                        let restore = m == "issue.restore"
                            || (m == "issue.deletePreview" && p["action"] == "restore");
                        let scope = self.scope(id, restore, m != "comment.list");
                        for member in scope {
                            issues.push(member);
                            if let Some(item) = self.items.get(member) {
                                keys.extend(item.comments.iter().map(|k| ("comment", k.as_str())));
                            }
                        }
                    } else if matches!(m, "issue.get" | "plan.list") {
                        issues.extend(
                            self.items
                                .iter()
                                .filter(|(_, r)| r.parent.as_deref() == Some(id))
                                .map(|(k, _)| k.as_str()),
                        );
                    }
                }
            }
            "hello"
            | "workspace.status"
            | "workspace.settings"
            | "operation.get"
            | "people.list"
            | "person.alternatives"
            | "person.update" => {}
            "changes.list" => {
                plan.history = Some(header(local)?.page(m, p).map_err(code)?);
            }
            "issue.create" | "issue.update" | "issue.resolve" | "plan.move" | "comment.create"
            | "comment.update" | "comment.delete" | "comment.restore" | "comment.react" => {
                issues.extend(p["issue"].as_str());
                if matches!(m, "issue.create" | "comment.create")
                    && let Some(id) = p[if m == "issue.create" {
                        "issue"
                    } else {
                        "comment"
                    }]
                    .as_str()
                {
                    keys.insert(("comment", id));
                    keys.insert(("retired", id));
                    issues.push(id);
                }
                if m == "issue.create" {
                    issues.extend(p["source"]["issue"].as_str());
                    issues.extend(p["fields"]["parent"].as_str());
                } else if m == "plan.move" {
                    issues.extend(p["parent"].as_str());
                    issues.extend(
                        p["rewrite"]
                            .as_array()
                            .into_iter()
                            .flatten()
                            .filter_map(|v| v["issue"].as_str()),
                    );
                } else if m.starts_with("comment.")
                    && let Some(id) = p[if m == "comment.create" {
                        "replyTo"
                    } else {
                        "comment"
                    }]
                    .as_str()
                {
                    keys.insert(("comment", id));
                }
            }
            _ => return Ok(None),
        }
        self.paths(&mut keys, issues);
        let encoded = Self::encode(&keys)?;
        self.stage(plan, encoded)
    }

    pub fn required(&self, id: &str) -> bool {
        self.items.contains_key(id)
    }

    pub fn history_start(&self) -> Option<usize> {
        self.pending.as_ref()?.history.map(|(start, _)| start)
    }
    pub fn history_limit(&self) -> Option<usize> {
        self.pending.as_ref()?.history.map(|(_, limit)| limit)
    }
    /// A cold text-count continuation may need an arbitrarily long verified
    /// prefix. Reduce and release every transport group before fetching more.
    pub fn reduce(&mut self, batch: &mut Batch) -> Result<()> {
        let plan = self.pending.as_mut().ok_or("storage")?;
        let Some(count) = &mut plan.count else {
            return Ok(());
        };
        let w = plan.window.as_mut().ok_or("storage")?;
        let sums = w.counts.as_mut().ok_or("storage")?;
        let start = batch
            .rows
            .iter()
            .position(|r| r.kind == "issue")
            .unwrap_or(batch.rows.len());
        for row in batch.rows.drain(start..) {
            if w.ids.get(count.seen).is_none_or(|(_, id)| *id != row.id) {
                return Err("storage".into());
            }
            count.seen += 1;
            let (matches, sequence) = count
                .selection
                .text_match_with_sequence(&row)
                .map_err(|_| "storage")?;
            let item = Self::check_issue(&self.items, &row.id, sequence)?;
            if matches {
                sums[Selection::position(&item.status).map_err(code)?] += 1;
            }
        }
        Ok(())
    }
    pub fn open(&mut self, mut batch: Batch, history: usize) -> Result<Engine> {
        self.reduce(&mut batch)?;
        let mut plan = self.pending.take().ok_or("storage")?;
        if let Some(count) = &plan.count {
            let w = plan.window.as_mut().ok_or("storage")?;
            if count.seen != w.ids.len() {
                return Err("storage".into());
            }
            w.ids.clear();
        }
        if let Some((start, limit)) = plan.history {
            let first = batch
                .rows
                .iter()
                .position(|r| r.kind == "history")
                .unwrap_or(batch.rows.len());
            let pages = batch.rows.split_off(first);
            let mut next = start;
            let stop = history.min(start.saturating_add(limit));
            for page in pages {
                let end = history_end(&page.id)?;
                let lines = page.data.split(|b| *b == b'\n');
                let n = lines.clone().count();
                let begin = end.checked_sub(n).ok_or("storage")?;
                if begin > next || n > HISTORY_PAGE || (begin < next && next != start) {
                    return Err("storage".into());
                }
                for (i, line) in lines.enumerate() {
                    if i + begin == next && next < stop {
                        batch.push(
                            "history".into(),
                            format!("{:020}", next - start),
                            line.to_vec(),
                        )?;
                        next += 1;
                    }
                }
                if next >= stop {
                    break;
                }
            }
            if next < stop {
                return Err("storage".into());
            }
        }
        if !plan.detail.is_empty() {
            let mut selected = Vec::new();
            let mut offsets = plan.detail.iter().peekable();
            for row in batch.rows.iter().filter(|r| r.kind == "history") {
                let end = history_end(&row.id)?;
                for (i, data) in row.data.split(|b| *b == b'\n').enumerate() {
                    if offsets
                        .peek()
                        .is_some_and(|&&(key, offset)| key == end && offset as usize == i)
                    {
                        selected.push(StorageRow {
                            kind: "history".into(),
                            id: format!("{:020}", selected.len()),
                            data: data.to_vec(),
                        });
                        offsets.next();
                    }
                }
            }
            if offsets.next().is_some() {
                return Err("storage".into());
            }
            batch.rows.retain(|r| r.kind != "history");
            batch.rows.extend(selected);
        }
        batch.unpack_operations();
        let segment = Segment::read(batch.rows).map_err(|_| "storage")?;
        // A digest binds the row to its key, but an older row at that same
        // key also has a valid digest. The sealed directory fixes its sequence.
        self.check_loaded(segment.issue_sequences(), false)?;
        Ok(Engine(View::Browse(segment, history, Some(Box::new(plan)))))
    }
}

impl Default for Directory {
    fn default() -> Self {
        Self {
            items: BTreeMap::new(),
            digests: [[0; 32]; SHARDS],
            witnesses: std::array::from_fn(|_| None),
            dirty: [true; SHARDS],
            bytes: 0,
            loaded: 0,
            memo: Rc::default(),
            pending: None,
        }
    }
}

impl Directory {
    fn window(&self, q: Selection, m: &str, p: &Value, plan: &mut Plan) -> Result<Window> {
        let mut counts = [0; 6];
        let mask = q.mask();
        if m == "issue.count" && !q.search.is_empty() {
            let end = q.count_end().map_err(code)?;
            let (mut last, sums, mut scanned) = self
                .memo
                .resume(p)
                .map_or((String::new(), [0; 6], 0), |(id, sums)| (id, sums, q.start));
            let mut ids = Vec::new();
            let mut more = false;
            use std::ops::Bound::{Excluded, Unbounded};
            for (id, r) in self.items.range((Excluded(last.clone()), Unbounded)) {
                if !r.matches(&q, p) {
                    continue;
                }
                if scanned == end {
                    more = true;
                    break;
                }
                last.clone_from(id);
                scanned += 1;
                if r.terms & mask == mask {
                    ids.push((0, id.clone()));
                }
            }
            if q.start > scanned {
                return Err("cursor_reset".into());
            }
            plan.count = Some(Count {
                selection: q,
                seen: 0,
                memo: self.memo.clone(),
                last,
            });
            return Ok(Window {
                total: scanned + usize::from(more),
                end: scanned,
                counts: Some(sums),
                ids,
            });
        }
        let mut candidates = Vec::new();
        for (id, r) in &self.items {
            if r.matches(&q, p) {
                let status = Selection::position(&r.status).map_err(code)?;
                counts[status] += 1;
                if m != "issue.count" {
                    candidates.push((if q.group { status } else { 0 }, id, r));
                }
            }
        }
        let total = counts.iter().sum();
        let mut w = Window {
            total,
            end: total,
            counts: q.search.is_empty().then_some(counts),
            ids: Vec::new(),
        };
        if m == "issue.count" {
            return Ok(w);
        }
        let (start, n) = if q.search.is_empty() {
            (q.start, q.limit)
        } else if q.bounded(m, total) {
            (q.start, 100)
        } else {
            (0, 100)
        };
        if start > total {
            return Err("cursor_reset".into());
        }
        w.end = total.min(start.saturating_add(n));
        let order = |a: &(usize, &String, &Item), b: &(usize, &String, &Item)| {
            a.0.cmp(&b.0)
                .then_with(|| {
                    if q.by_key {
                        a.2.number().cmp(&b.2.number())
                    } else {
                        b.2.sequence.cmp(&a.2.sequence)
                    }
                })
                .then_with(|| a.1.cmp(b.1))
        };
        if w.end < total {
            candidates.select_nth_unstable_by(w.end, order);
        }
        if start > 0 && start < w.end {
            candidates[..w.end].select_nth_unstable_by(start, order);
        }
        let page = &mut candidates[start..w.end];
        page.sort_unstable_by(order);
        for (offset, (_, id, row)) in page.iter().enumerate() {
            if row.terms & mask == mask {
                w.ids.push((offset, (*id).clone()));
            }
        }
        Ok(w)
    }
}

struct Count {
    selection: Selection,
    seen: usize,
    memo: Rc<CountMemo>,
    last: String,
}

#[derive(Default)]
pub(super) struct Plan {
    pub review: Option<Review>,
    pub request: Vec<u8>,
    window: Option<Window>,
    count: Option<Count>,
    history: Option<(usize, usize)>,
    detail: Vec<(usize, u8)>,
    pub delta: std::cell::Cell<Option<Vec<StorageRow>>>,
}
impl Plan {
    pub fn execute(
        &mut self,
        s: &mut Segment,
        history: usize,
        c: &Context,
        m: &str,
        p: &Value,
    ) -> Result<Value> {
        if let Some(w) = &self.window {
            let result = s.list(c, m, p, w).map_err(code)?;
            if let (Some(next), Some(count), Some(sums)) =
                (result["next"].as_str(), &self.count, w.counts)
            {
                count.memo.remember(next, count.last.clone(), sums);
            }
            Ok(result)
        } else if is_write(m) {
            let (receipt, delta) = s.local_edit(c, m, p, history).map_err(code)?;
            self.delta.set(Some(delta));
            Ok(receipt)
        } else {
            s.query(c, m, p, history).map_err(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn id(i: usize) -> String {
        format!("00000000-0000-4000-8000-{i:012}")
    }
    fn packet(m: &str, p: &Value) -> Vec<u8> {
        serde_json::to_vec(&json!({"v":2,"id":"a","method":m,"params":p})).unwrap()
    }
    fn project(d: &mut Directory, rows: &Batch, request: &[u8]) -> Engine {
        let mut b = Batch::new();
        let mut history = 0;
        for row in &rows.rows {
            if matches!(row.kind.as_str(), "local" | "person") {
                b.push(row.kind.clone(), row.id.clone(), row.data.clone())
                    .unwrap()
            }
            if row.kind == "history" {
                history = history_end(&row.id).unwrap()
            }
        }
        let keys: BTreeSet<(String, String)> =
            serde_json::from_str(&d.prepare(&b, request).unwrap().unwrap()).unwrap();
        for row in &rows.rows {
            if keys.contains(&(row.kind.clone(), row.id.clone()))
                || (row.kind == "history"
                    && d.history_start()
                        .is_some_and(|s| s < history_end(&row.id).unwrap()))
            {
                b.push(row.kind.clone(), row.id.clone(), row.data.clone())
                    .unwrap();
            }
        }
        d.open(b, history).unwrap()
    }
    #[test]
    fn exact_and_digest_witnesses_reject_old_bytes_when_a_shard_changes_size() {
        let mut d = Directory::new();
        for n in [CACHE_PAGE, CACHE_PAGE + 1, CACHE_PAGE - 1] {
            let mut bytes = vec![32; n];
            (d.digests[0], d.witnesses[0]) = Directory::evidence(&bytes);
            d.dirty[0] = false;
            assert_eq!(d.witnesses[0].is_some(), n <= CACHE_PAGE);
            d.verify_page(0, &bytes).unwrap();
            bytes[n - 1] ^= 1;
            assert_eq!(d.verify_page(0, &bytes).unwrap_err(), "storage");
        }
    }

    #[test]
    fn previous_valid_issue_and_swapped_durable_pages_fail_closed() {
        let ws = id(1);
        let inc = id(2);
        let issue = id(5);
        let mut full = Engine::create(&ws, "Fixture", &id(3), &id(4), &inc).unwrap();
        full.execute(
            &packet(
                "issue.create",
                &json!({"issue":issue,"op":id(6),
            "incarnation":inc,"fields":{"title":"orange"}}),
            ),
            &id(7),
            10,
        )
        .unwrap();
        let old = full
            .batch(true)
            .unwrap()
            .hydrate(&ws, &inc, &full.head())
            .unwrap();
        let previous = old.complete().unwrap().snapshot_issue(&issue).unwrap();
        let digest = checksum(&ws, "issue", &issue, &previous.data);
        full.execute(
            &packet(
                "issue.update",
                &json!({"issue":issue,"op":id(8),
            "incarnation":inc,"expected":id(7),"patch":{"title":"banana"}}),
            ),
            &id(9),
            11,
        )
        .unwrap();
        let latest = full.batch(true).unwrap();
        let mut directory = Directory::new();
        directory.update(&full, &latest).unwrap();
        let pages = directory.changes().unwrap();
        for page in &pages.rows {
            let key = page.id.parse::<usize>().unwrap();
            directory.verify_page(key, &page.data).unwrap();
            let mut changed = page.data.clone();
            changed[0] ^= 1;
            assert_eq!(directory.verify_page(key, &changed).unwrap_err(), "storage");
        }
        assert_eq!(directory.verify_page(SHARDS, b"[]").unwrap_err(), "storage");
        directory.verify_engine(&full).unwrap();
        assert_eq!(directory.verify_engine(&old).unwrap_err(), "storage");
        let load = || {
            let mut batch = Batch::new();
            for r in latest
                .rows
                .iter()
                .filter(|r| matches!(r.kind.as_str(), "local" | "person"))
            {
                batch
                    .push(r.kind.clone(), r.id.clone(), r.data.clone())
                    .unwrap();
            }
            batch
                .push_verified(
                    &ws,
                    "issue".into(),
                    issue.clone(),
                    previous.data.clone(),
                    &digest,
                )
                .unwrap();
            batch
        };
        let fallback = load().browse(&ws, &inc, &full.head(), 2).unwrap();
        assert_eq!(directory.verify_engine(&fallback).unwrap_err(), "storage");
        for (method, params) in [
            ("issue.get", json!({"issue":issue})),
            (
                "issue.update",
                json!({"issue":issue,"op":id(10),"incarnation":inc,"expected":id(7),"patch":{"title":"later"}}),
            ),
            ("issue.count", json!({"text":"banana"})),
        ] {
            let mut batch = load();
            let keys = directory
                .prepare(&batch, &packet(method, &params))
                .unwrap()
                .unwrap();
            assert!(keys.contains(&issue));
            if method == "issue.count" {
                // The stale text is a non-match, so even discarded rows must be checked.
                assert_eq!(directory.reduce(&mut batch).unwrap_err(), "storage");
            } else {
                assert_eq!(directory.open(batch, 2).err().as_deref(), Some("storage"));
            }
        }
    }

    #[test]
    fn checked_directory_preserves_frames_receipts_and_packed_history() {
        let ws = id(1);
        let inc = id(2);
        let mut full = Engine::sample(&ws, &id(3), &id(4), &inc).unwrap();
        let mut create = Vec::new();
        for i in 1..=280 {
            create = packet(
                "issue.create",
                &json!({"op":id(i+1000),"incarnation":inc,"issue":id(i+2000),
                "fields":{"title":format!("Fixture {i}"),"labels":["red"],"priority":if i%2==1{"urgent"}else{"low"}}}),
            );
            full.execute(&create, &id(i + 3000), 10).unwrap();
        }
        let rows = full.batch(true).unwrap();
        let mut builder = Directory::new();
        builder.update(&full, &rows).unwrap();
        let chunks = builder.changes().unwrap();
        // Streaming the large bodies must leave each physical record and
        // every generation-bound index shard byte-for-byte unchanged.
        let mut deferred = full.write_batch(true).unwrap();
        assert!(!deferred.deferred.is_empty());
        assert!(!deferred.rows.iter().any(|r| r.kind == "issue"));
        let mut streamed = Directory::new();
        streamed.update(&full, &deferred).unwrap();
        let pages = streamed.changes().unwrap();
        assert_eq!(pages.rows.len(), chunks.rows.len());
        for (a, b) in pages.rows.iter().zip(&chunks.rows) {
            assert_eq!((&a.id, &a.data), (&b.id, &b.data));
        }
        let mut physical = BTreeMap::new();
        while let Some(Row(r)) = full.next_record(&mut deferred).unwrap() {
            assert!(physical.insert((r.kind, r.id), r.data).is_none());
        }
        assert_eq!(physical.len(), rows.rows.len());
        for row in &rows.rows {
            assert_eq!(
                physical.get(&(row.kind.clone(), row.id.clone())),
                Some(&row.data)
            );
        }
        let mut directory = Directory::new();
        for row in &chunks.rows {
            directory.load(&row.data).unwrap();
        }
        let root = builder.root(&ws, &id(5), &full.head()).unwrap();
        assert_eq!(root, directory.root(&ws, &id(5), &full.head()).unwrap());
        assert_ne!(root, directory.root(&ws, &id(6), &full.head()).unwrap());
        assert!(directory.load(b"[]").is_err());
        for (m, mut p) in [
            (
                "issue.list",
                json!({"limit":27,"sortBy":"key","groupBy":"none","showDone":true}),
            ),
            (
                "issue.list",
                json!({"text":"fixture 1","limit":13,"assignee":null,"cycle":null}),
            ),
            ("issue.list", json!({"text":"absent"})),
            ("issue.count", json!({"text":"Fixture","label":"red"})),
            ("issue.count", json!({"text":"x","priority":"low"})),
            ("issue.count", json!({"status":"done"})),
            ("issue.get", json!({"key":"COR-128"})),
            ("plan.list", json!({"key":"COR-128"})),
            ("issue.history", json!({"issue":id(2012)})),
            (
                "issue.deletePreview",
                json!({"key":"COR-128","action":"delete"}),
            ),
            ("comment.list", json!({"issue":id(2012)})),
            ("changes.list", json!({"limit":41})),
            ("operation.get", json!({"op":id(1280)})),
        ] {
            loop {
                let bytes = packet(m, &p);
                let mut handle = project(&mut directory, &rows, &bytes);
                let frame = full.execute(&bytes, "", 10).unwrap();
                assert_eq!(handle.execute(&bytes, "", 10).unwrap(), frame, "{m} {p}");
                assert_eq!(
                    handle.execute(&create, &id(7000), 10).unwrap_err(),
                    "read_only"
                );
                let output: Value = serde_json::from_str(&frame).unwrap();
                if output["result"]["next"].is_null() {
                    break;
                }
                p["cursor"] = output["result"]["next"].clone();
            }
        }
        let mut retry = project(&mut directory, &rows, &create);
        assert_eq!(
            retry.execute(&create, &id(7000), 11),
            full.execute(&create, &id(7000), 11)
        );
        assert_eq!(retry.head(), full.head());
        let update = packet(
            "issue.update",
            &json!({"issue":id(2280),"incarnation":inc,
            "expected":id(3280),"op":id(5000),"patch":{"priority":"urgent"}}),
        );
        let mut handle = project(&mut directory, &rows, &update);
        assert_eq!(
            handle.execute(&update, &id(6000), 12).unwrap(),
            full.execute(&update, &id(6000), 12).unwrap()
        );
        let changed = handle.batch(false).unwrap();
        let encode = |batch: Batch| {
            batch
                .rows
                .into_iter()
                .map(|r| (r.kind, r.id, r.data))
                .collect::<BTreeSet<_>>()
        };
        directory.update(&handle, &changed).unwrap();
        assert_eq!(encode(changed), encode(full.batch(false).unwrap()));
        assert_eq!(directory.changes().unwrap().rows.len(), 1);
        assert!(handle.batch(false).is_err());
    }
}
