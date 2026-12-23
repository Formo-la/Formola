//! Transaction-local read sets for IndexedDB. The directory is derived solely
//! from checked engine rows. It supplies keys, never field values or decisions.
use super::*;
use formola_core::{
    Selection, Window,
    query::{Grouping, Totals},
};
use std::cell::RefCell;
mod index;
use index::{Entry, Index, Intersection, Order};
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
                scope.extend(self.index.restores(group));
            }
        } else if descendants {
            let mut queue = vec![id];
            while let Some(parent) = queue.pop() {
                for child in self.index.children(parent) {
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
        // The host transports in groups of 64. A long discussion or
        // subtree must not force unrelated history into a full hydration.
        if keys.len() > MAX_ROWS {
            return Err("limit".into());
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
            group: r.group.map(String::from),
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
    index: Index,
    archive: bool,
    combined: Intersection,
    list_seek: Resume,
    count_seek: Resume,
    pending: Option<Plan>,
}

#[wasm_bindgen]
impl Directory {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Self {
        Self::default()
    }

    pub fn load(&mut self, bytes: &[u8]) -> Result<()> {
        self.live_index()?;
        self.bytes = self.bytes.checked_add(bytes.len()).ok_or("storage")?;
        if self.loaded >= SHARDS || self.bytes > MAX_BYTES {
            return Err("storage".into());
        }
        let page: Vec<(String, Item)> = serde_json::from_slice(bytes).map_err(|_| "storage")?;
        for (id, row) in page {
            if self.items.len() >= MAX_ROWS || shard(&id) != self.loaded {
                return Err("storage".into());
            }
            self.index.change(&id, &row, false, true)?;
            if self.items.insert(id, row).is_some() {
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
        self.live_index()?;
        match &engine.0 {
            View::Browse(_, _, Some(_)) => Ok(()),
            View::Browse(s, _, None) => self.check_loaded(s.issue_sequences(), true),
            View::Complete(s) => self.check_loaded(s.issue_sequences(), true),
        }
    }

    pub fn update(&mut self, engine: &Engine, batch: &Batch) -> Result<()> {
        self.live_index()?;
        self.list_seek = Resume::default();
        self.count_seek = Resume::default();
        self.combined = Intersection::default();
        let changed = batch
            .rows
            .iter()
            .filter(|row| row.kind == "issue")
            .map(|r| (&r.id, r.data.is_empty()));
        for (id, removed) in changed.chain(batch.deferred.iter().map(|id| (id, false))) {
            self.dirty[shard(id)] = true;
            let old = self.items.remove(id);
            if let Some(previous) = &old {
                self.index.change(id, previous, true, removed)?;
            }
            if !removed {
                let item = match &engine.0 {
                    View::Complete(s) => s.indexed_issue(id),
                    View::Browse(s, ..) => s.indexed_issue(id),
                }
                .map_err(code)?;
                let mut updated: Item = item.into();
                self.index.change(id, &updated, false, false)?;
                if let Some(old) = old {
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
                self.comment(owner, &row.id)?;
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
                    if let Some(id) = owner {
                        self.track(id, end, (pos - first) as u8);
                    }
                }
            }
        }
        Ok(())
    }

    /// Membership is ordered by issue ID, preserving the serialized bytes
    /// without walking the other buckets after a local edit.
    pub fn changes(&mut self) -> Result<Batch> {
        let mut changed = Batch::new();
        if self.archive {
            self.archive_pages(Some(&mut changed))?;
            return Ok(changed);
        }
        for key in 0..SHARDS {
            if self.dirty[key] {
                let page = self
                    .index
                    .bucket(key)
                    .map(|id| Ok((id, self.items.get(id).ok_or("storage")?)))
                    .collect::<Result<Vec<_>>>()?;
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
        self.live_index()?;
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
                let id = p["issue"]
                    .as_str()
                    .or_else(|| self.index.human(p["key"].as_str()?));
                if m == "comment.alternatives"
                    && let Some(comment) = p["comment"].as_str()
                {
                    keys.insert(("comment", comment));
                    issues.extend(self.index.comment(comment));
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
                        issues.extend(self.index.children(id));
                        if m == "plan.list" {
                            plan.parent =
                                Some((id.into(), header(local)?.page(m, p).map_err(code)?));
                        }
                    }
                }
            }
            "hello"
            | "workspace.status"
            | "workspace.settings"
            | "view.list"
            | "view.put"
            | "operation.get"
            | "people.list"
            | "person.alternatives"
            | "person.update" => {}
            "workspace.update" => {
                if p["patch"].get("cycles").is_some() {
                    if let Some((id, _)) = self.items.iter().find(|(_, i)| i.cycle.is_some()) {
                        keys.insert(("issue", id.as_str()));
                    } else if !self.items.is_empty() {
                        // A hidden competing assignment can block changing the calendar.
                        // Check one bounded group at a time until the first witness.
                        plan.cycle_scan = Some(0);
                    }
                }
            }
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

    pub fn needs_assignments(&self) -> bool {
        self.pending
            .as_ref()
            .is_some_and(|p| p.cycle_scan.is_some())
    }

    pub fn assignments(&mut self, batch: &mut Batch, page: Batch) -> Result<bool> {
        let plan = self.pending.as_mut().ok_or("storage")?;
        let seen = plan.cycle_scan.as_mut().ok_or("storage")?;
        for row in page.rows {
            let (sequence, assigned) = row.cycle_witness().map_err(|_| "storage")?;
            Self::check_issue(&self.items, &row.id, sequence)?;
            if plan
                .last_assignment
                .as_ref()
                .is_some_and(|last| last >= &row.id)
            {
                return Err("storage".into());
            }
            *seen += 1;
            if assigned {
                batch.push(row.kind, row.id, row.data)?;
                plan.cycle_scan = None;
                return Ok(true);
            }
            plan.last_assignment = Some(row.id);
        }
        if *seen == self.items.len() {
            plan.cycle_scan = None;
            return Ok(true);
        }
        Ok(false)
    }

    pub fn required(&self, kind: &str, id: &str) -> bool {
        match kind {
            "issue" => self.items.contains_key(id),
            "comment" => self.index.comment(id).is_some(),
            // Explicit history IDs always come from checked page offsets.
            "history" => true,
            _ => false,
        }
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
            // Charge the live batch, not every earlier transport group
            // replayed to authenticate a cold continuation.
            batch.bytes = batch.bytes.saturating_sub(row.data.len());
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
                sums.add(
                    Selection::position(&item.status).map_err(code)?,
                    Some(formola_core::query::priority(&item.priority)),
                    1,
                )
                .map_err(code)?;
            }
        }
        Ok(())
    }
    pub fn open(&mut self, mut batch: Batch, history: usize) -> Result<Engine> {
        self.reduce(&mut batch)?;
        let mut plan = self.pending.take().ok_or("storage")?;
        if plan.cycle_scan.is_some() {
            return Err("storage".into());
        }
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
        let mut segment = Segment::read(batch.rows).map_err(|_| "storage")?;
        // A digest binds the row to its key, but an older row at that same
        // key also has a valid digest. The sealed directory fixes its sequence.
        self.check_loaded(segment.issue_sequences(), false)?;
        if let Some((root, page)) = plan.parent.take() {
            for parent in segment.plan_targets(&root, page) {
                for id in self.index.children(&parent) {
                    let item = self.items.get(id).ok_or("storage")?;
                    if item.live {
                        segment.plan_witness(&parent, id, &item.status);
                    }
                }
            }
        }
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
            index: Index::default(),
            archive: false,
            combined: Intersection::default(),
            list_seek: Resume::default(),
            count_seek: Resume::default(),
            pending: None,
        }
    }
}

impl Directory {
    fn comment(&mut self, owner: &str, comment: &str) -> Result<()> {
        let item = self.items.get_mut(owner).ok_or("storage")?;
        if let Err(pos) = item.comments.binary_search_by(|s| s.as_str().cmp(comment)) {
            if !self.archive {
                self.index.add_comment(comment, owner, item)?;
                self.dirty[shard(owner)] = true;
            }
            item.comments.insert(pos, comment.to_owned());
        }
        Ok(())
    }

    fn track(&mut self, id: &str, end: usize, pos: u8) {
        // History may refer to a retired issue. There is no live page for it.
        if let Some(item) = self.items.get_mut(id) {
            if !self.archive {
                self.dirty[shard(id)] = true;
            }
            if item.history.len() == 101 {
                item.history.remove(0);
            }
            item.history.push((end, pos));
        }
    }

    /// A staging handle emits complete, ordered directory images only.
    /// Never let it serve queries or accept a delta as a live generation.
    pub(crate) fn archive() -> Self {
        Self {
            archive: true,
            ..Self::default()
        }
    }

    fn live_index(&self) -> Result<()> {
        if self.archive {
            return Err("storage".into());
        }
        Ok(())
    }

    /// The checked issue map already has canonical ID order. Partition
    /// borrowed references once, without building a query index. Export
    /// discards each page immediately after hashing its serialized bytes.
    pub(crate) fn archive_pages(&mut self, mut output: Option<&mut Batch>) -> Result<()> {
        if !self.archive {
            return Err("storage".into());
        }
        if !self.dirty.contains(&true) {
            return Ok(());
        }
        let mut pages: [Vec<_>; SHARDS] = std::array::from_fn(|_| Vec::new());
        for (id, item) in &self.items {
            pages[shard(id)].push((id.as_str(), item));
        }
        let mut size = 0usize;
        for (key, page) in pages.into_iter().enumerate() {
            let mut bytes = serde_json::to_vec(&page).map_err(|_| "storage")?;
            size = size
                .checked_add(bytes.len())
                .filter(|n| *n <= MAX_BYTES)
                .ok_or("storage")?;
            self.digests[key] = Sha256::digest(&bytes).into();
            if let Some(changed) = &mut output {
                // Do not retain spare serializer capacity for all 64 shards.
                bytes.shrink_to_fit();
                changed.push("directory".into(), format!("{key:02}"), bytes)?;
            }
        }
        self.dirty.fill(false);
        Ok(())
    }

    /// Populate a new directory as Audit inspects issues, then comments,
    /// then ordered history. Discard it if *any* part of the audit fails.
    pub(crate) fn archive_push(
        &mut self,
        row: &StorageRow,
        issue: Option<formola_core::rows::IndexedIssue<'_>>,
        offset: Option<(u64, u8)>,
    ) -> std::result::Result<(), formola_core::Error> {
        let invalid = formola_core::Error::storage_error;
        if !self.archive || !self.dirty[0] {
            return Err(invalid());
        }
        match (row.kind.as_str(), issue, offset) {
            ("issue", Some(projection), None) => {
                if self.items.len() >= MAX_ROWS {
                    return Err(invalid());
                }
                let item = Item::from(projection);
                if self.items.insert(row.id.clone(), item).is_some() {
                    return Err(invalid());
                }
            }
            ("comment", None, None) => {
                let id = row.directory_owner()?.ok_or_else(invalid)?;
                self.comment(&id, &row.id).map_err(|_| invalid())?;
            }
            ("history", None, Some((end, i))) => {
                let end = usize::try_from(end).map_err(|_| invalid())?;
                if usize::from(i) >= HISTORY_PAGE || usize::from(i) >= end {
                    return Err(invalid());
                }
                if let Some(id) = row.directory_owner()? {
                    self.track(&id, end, i);
                }
            }
            ("local" | "person" | "retired" | "event" | "receipt", None, None) => {}
            _ => return Err(invalid()),
        }
        Ok(())
    }

    fn window(&mut self, q: Selection, m: &str, p: &Value, plan: &mut Plan) -> Result<Window> {
        // The core has already checked authorization, filters and cursor.
        let view = self
            .index
            .select(&mut self.combined, &q, &self.items, m == "issue.count")?;
        let total = view.counts.total();
        let search = q.has_text();
        let count = m == "issue.count";
        let mut w = Window {
            total,
            end: total,
            counts: (!search).then_some(view.counts),
            ids: Vec::new(),
        };
        if count && !search {
            return Ok(w);
        }

        let small = search && !count && !q.bounded(m, total);
        let start = if small { 0 } else { q.start() };
        if start > total {
            return Err("cursor_reset".into());
        }
        w.end = total.min(if count {
            q.count_end().map_err(code)?
        } else {
            start.saturating_add(if search { 100 } else { q.limit() })
        });
        let memo = if count {
            &self.count_seek
        } else {
            &self.list_seek
        };
        let prior = memo.borrow();
        let resume = prior
            .as_ref()
            .filter(|h| p["cursor"] == h.token)
            .and_then(|h| {
                let next = start.checked_sub(h.begin)?.checked_sub(1)?;
                Some((h.rows.get(next)?, h.sums))
            });
        // Counts resume a verified subtotal or replay the entire prefix.
        // A cold list can skip its offset, since it has no such subtotal.
        let offset = if view.ordered.is_some() && resume.is_some() {
            start
        } else if count || resume.is_some() {
            0
        } else {
            start
        };
        let take = if count && resume.is_none() {
            w.end
        } else {
            w.end - start
        };
        let order = if count {
            Order::Id
        } else if q.by_key() {
            Order::Key
        } else {
            Order::Recent
        };
        let mask = q.mask();
        let mut visited = 0;
        // A frame or a short result limit may cut a text page at any
        // candidate, even one that failed the mask. Retain their order keys
        // until the next request supplies the validated continuation offset.
        // For counts only the final key is needed, even on a cold replay.
        let mut rows = Vec::with_capacity(if count { 1 } else { take });
        for row in view
            .scan(
                order,
                q.grouping() == Grouping::Status && !count,
                resume.map(|h| h.0),
                offset,
            )
            .take(take)
        {
            if row.terms & mask == mask {
                w.ids
                    .push((if count { 0 } else { visited }, row.id.clone()));
            }
            visited += 1;
            if !small && (!count || visited == take) {
                rows.push(row.clone());
            }
        }
        if visited != take {
            return Err("storage".into());
        }
        if !rows.is_empty() {
            plan.seek = Some((memo.clone(), rows));
        }
        if count {
            w.counts = Some(resume.and_then(|h| h.1).unwrap_or_default());
            plan.count = Some(Count {
                selection: q,
                seen: 0,
            });
        }
        Ok(w)
    }
}

struct Count {
    selection: Selection,
    seen: usize,
}

type Resume = Rc<RefCell<Option<Seek>>>;
struct Seek {
    token: String,
    begin: usize,
    rows: Vec<Rc<Entry>>,
    sums: Option<Totals>,
}

#[derive(Default)]
pub(super) struct Plan {
    pub review: Option<Review>,
    pub request: Vec<u8>,
    parent: Option<(String, (usize, usize))>,
    window: Option<Window>,
    count: Option<Count>,
    cycle_scan: Option<usize>,
    last_assignment: Option<String>,
    seek: Option<(Resume, Vec<Rc<Entry>>)>,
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
            if let (Some(next), Some((memo, rows))) = (result["next"].as_str(), self.seek.take()) {
                *memo.borrow_mut() = Some(Seek {
                    token: next.into(),
                    begin: w.end - rows.len(),
                    rows,
                    sums: w.counts,
                });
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
        d.reduce(&mut b).unwrap();
        assert_eq!(b.bytes, b.rows.iter().map(|r| r.data.len()).sum::<usize>());
        d.open(b, history)
            .unwrap_or_else(|e| panic!("{} {e}", String::from_utf8_lossy(request)))
    }
    #[test]
    fn posting_ids_preserve_canonical_uuid_order_and_reject_aliases() {
        let ids = [
            "00000000-0000-4000-8000-00000000000f",
            "00000000-0000-4000-8000-000000000010",
            "00000000-0000-4000-bfff-ffffffffffff",
            "00000000-0000-4001-8000-000000000000",
            "80000000-0000-4000-8000-000000000000",
            "ffffffff-ffff-4fff-bfff-ffffffffffff",
        ];
        let keys = ids.map(|id| formola_core::id_order(id).unwrap());
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]));
        for bad in [
            ids[0].to_uppercase(),
            ids[0].replace('-', ""),
            ids[0].replace("4000", "1000"),
            ids[0].replace("8000", "c000"),
        ] {
            assert_eq!(formola_core::id_order(&bad), None);
        }
    }
    #[test]
    fn warm_pages_counts_and_dirty_buckets_have_structural_bounds() {
        let state = Engine::create(&id(1), "Fixture", &id(2), &id(3), &id(4)).unwrap();
        let local = state.batch(true).unwrap();
        let n = 1024;
        let mut d = super::cost::fixture(n);
        let measure = |d: &mut Directory, method: &str, params: Value| {
            index::VISITS.set(0);
            let keys = d
                .prepare(&local, &packet(method, &params))
                .unwrap()
                .unwrap();
            (
                index::VISITS.get(),
                serde_json::from_str::<Vec<(String, String)>>(&keys)
                    .unwrap()
                    .len(),
            )
        };
        index::ORDERED.set(0);
        for params in [
            json!({}),
            json!({"assignee":null,"cycle":null}),
            json!({"priority":"urgent"}),
            json!({"label":"red"}),
            json!({"status":"done"}),
            json!({"query":{"groupBy":"priority"}}),
            json!({"query":"all"}),
            json!({"query":"mine"}),
            json!({"query":"urgent"}),
        ] {
            assert_eq!(measure(&mut d, "issue.count", params), (0, 0));
        }
        assert_eq!(index::ORDERED.get(), 0);
        for params in [
            json!({}),
            json!({"groupBy":"none","sortBy":"key"}),
            json!({"priority":"urgent"}),
        ] {
            index::ORDERED.set(0);
            measure(&mut d, "issue.list", params.clone());
            assert!((1..n).contains(&index::ORDERED.get()));
            if params.get("groupBy").is_none() {
                assert!(index::ORDERED.get() < n / 2);
            }
            index::ORDERED.set(0);
            let (visited, loaded) = measure(&mut d, "issue.list", params);
            assert_eq!(index::ORDERED.get(), 0);
            assert_eq!(loaded, 50);
            assert!(visited <= 55, "too many visited {visited}");
        }
        let compound = json!({"query":{"where":{"not":{"priority":["urgent"]}},"groupBy":"priority","order":["cycle","-key"]}});
        index::PARTITIONS.set(0);
        assert_eq!(measure(&mut d, "issue.count", compound.clone()), (n, 0));
        assert_eq!(index::PARTITIONS.replace(0), 6);
        assert_eq!(measure(&mut d, "issue.count", compound.clone()), (0, 0));
        assert_eq!(index::PARTITIONS.get(), 0);
        assert_eq!(measure(&mut d, "issue.list", compound.clone()).1, 50);
        assert_eq!(index::PARTITIONS.replace(0), 6);
        assert_eq!(measure(&mut d, "issue.list", compound.clone()), (0, 50));
        assert_eq!(measure(&mut d, "issue.count", compound.clone()), (0, 0));
        assert_eq!(measure(&mut d, "issue.list", compound), (0, 50));
        assert_eq!(index::PARTITIONS.get(), 0);
        let (visited, loaded) = measure(&mut d, "issue.list", json!({"text":"rare"}));
        assert_eq!(loaded, 0);
        assert!(visited <= 100);
        let (visited, loaded) = measure(&mut d, "issue.count", json!({"text":"rare"}));
        assert_eq!(loaded, 0);
        assert!(visited <= 261);
        let combo = json!({"priority":"urgent","label":"red"});
        assert_eq!(measure(&mut d, "issue.count", combo.clone()), (8, 0));
        assert_eq!(measure(&mut d, "issue.count", combo), (0, 0));
        assert_eq!(
            measure(&mut d, "issue.get", json!({"key":"COR-901"})),
            (1, 1)
        );
        let key = shard(&id(900));
        let expected = d.items.keys().filter(|id| shard(id) == key).count();
        d.dirty[key] = true;
        index::VISITS.set(0);
        assert_eq!(d.changes().unwrap().rows.len(), 1);
        assert_eq!(index::VISITS.get(), expected);
        assert!(expected < n / 8);
    }

    #[test]
    fn all_orders_counts_and_continuations_survive_indexed_edits() {
        let inc = id(4);
        let mut state = Engine::create(&id(1), "Fixture", &id(2), &id(3), &inc).unwrap();
        let settings: Value = serde_json::from_str(
            &state
                .execute(&packet("workspace.settings", &json!({})), "", 0)
                .unwrap(),
        )
        .unwrap();
        let cycles = packet(
            "workspace.update",
            &json!({
                "op":id(5),"incarnation":inc,"expected":settings["result"]["revision"],
                "patch":{"cycles":{"enabled":true,"anchor":"2028-02-18","length":14}}
            }),
        );
        state.execute(&cycles, &id(6), 5).unwrap();
        for i in 0..320 {
            let issue = id(i + 1000);
            let status = ["todo", "progress", "review", "backlog", "done", "canceled"][i % 6];
            let label = if i % 3 == 0 { "red" } else { "blue" };
            let assignee = if i % 7 == 0 { Some(id(2)) } else { None };
            let msg = packet(
                "issue.create",
                &json!({
                    "op":id(i+2000),"issue":issue,"incarnation":inc,
                    "fields":{"title":if i%31==0 {"Sparse hit Café"} else {"Other"},
                    "labels":[label],"priority":if i%2==1{"urgent"}else{"low"},
                    "status":status,"assignee":assignee,"cycle":if i%5==0 {Some(1 + i%2)}else{None},
                    "parent":if i%11==1 { Some(id(1000)) } else { None },
                    "rank":if i%11==1 { Some(i.to_string()) } else { None }}
                }),
            );
            state.execute(&msg, &id(i + 3000), 10).unwrap();
        }
        assert_eq!(state.head(), "321");
        let mut d = Directory::new();
        let mut rows = state.batch(true).unwrap();
        d.update(&state, &rows).unwrap();
        d.changes().unwrap();
        for pass in 0..2 {
            for (method, mut p) in [
                ("issue.list", json!({"limit":17})),
                ("issue.list", json!({"limit":9,"cycle":1,"groupBy":"none"})),
                (
                    "issue.list",
                    json!({"limit":2,"text":"CAFÉ","sortBy":"key"}),
                ),
                (
                    "issue.count",
                    json!({"cycle":1,"priority":"low","label":"red","assignee":null}),
                ),
                ("issue.count", json!({"status":"canceled"})),
                (
                    "issue.list",
                    json!({"limit":30,"showDone":true,"sortBy":"key","groupBy":"none"}),
                ),
                (
                    "issue.list",
                    json!({"limit":11,"sortBy":"key","groupBy":"status","priority":"urgent"}),
                ),
                (
                    "issue.list",
                    json!({"limit":13,"showDone":true,"groupBy":"none","assignee":null,"priority":"urgent"}),
                ),
                (
                    "issue.list",
                    json!({"limit":13,"showDone":true,"groupBy":"none","assignee":"me","cycle":null}),
                ),
                (
                    "issue.list",
                    json!({"limit":3,"label":"blue","priority":"low","assignee":null}),
                ),
                (
                    "issue.list",
                    json!({"limit":2,"text":"sparse","groupBy":"none"}),
                ),
                ("issue.list", json!({"limit":1,"label":"red","text":"hit"})),
                (
                    "issue.list",
                    json!({"limit":10,"text":"absent","sortBy":"key"}),
                ),
                ("issue.count", json!({"showDone":true,"text":"hit"})),
                (
                    "issue.count",
                    json!({"label":"red","assignee":null,"priority":"low"}),
                ),
                ("issue.count", json!({"view":"trash"})),
                ("issue.count", json!({"label":"absent"})),
            ].into_iter().chain(
                serde_json::from_str::<Vec<Value>>(include_str!("../../../contracts/local/v2/view-pages.json")).unwrap()
                .into_iter().flat_map(|v|[("issue.list",v.clone()),("issue.count",v)])
            ){
                for step in 0..100 {
                    let msg = packet(method, &p);
                    index::VISITS.set(0);
                    let mut projected = project(&mut d, &rows, &msg);
                    if method == "issue.list" && step >= 2 {
                        assert!(
                            index::VISITS.get() <= 105,
                            "warm seek visited {} at {p}",
                            index::VISITS.get()
                        );
                    }
                    if method == "issue.count" && pass == 1 && step == 1 {
                        if p["query"].get("text").is_some() && p["query"].get("where").is_none() {
                            // All 320 issues are candidates. The first window
                            // consumed 256. Visit exactly the remaining tail.
                            assert_eq!(index::VISITS.get(), 320 - 256, "{p}");
                        } else {
                            assert!(index::VISITS.get() <= 16, "count subtotal was lost for {p}");
                        }
                    }
                    let frame = state.execute(&msg, "", 0).unwrap();
                    assert_eq!(
                        projected.execute(&msg, "", 0).unwrap(),
                        frame,
                        "pass={pass}, query={p}"
                    );
                    let parsed: Value = serde_json::from_str(&frame).unwrap();
                    let next = &parsed["result"]["next"];
                    if next.is_null() {
                        break;
                    }
                    p["cursor"] = next.clone();
                    assert!(step < 99);
                    if step == 0 {
                        // An interleaved page can evict the hint. It may never
                        // alter continuation semantics.
                        d.list_seek = Resume::default();
                        if pass == 0 {
                            d.count_seek = Resume::default();
                        }
                    }
                }
            }
            if pass == 0 {
                let first: Value = serde_json::from_str(
                    &state
                        .execute(&packet("issue.list", &json!({})), "", 0)
                        .unwrap(),
                )
                .unwrap();
                let cursor = first["result"]["next"].as_str().unwrap();
                let update = packet(
                    "issue.update",
                    &json!({
                        "issue":id(1007),"op":id(4001),"expected":id(3007),"incarnation":inc,
                        "patch":{"priority":"medium","labels":["blue","red"],"status":"done","assignee":null}
                    }),
                );
                let mut projected = project(&mut d, &rows, &update);
                assert_eq!(
                    projected.execute(&update, &id(4010), 11),
                    state.execute(&update, &id(4010), 11)
                );
                let delta = projected.batch(false).unwrap();
                d.update(&projected, &delta).unwrap();
                let dirty = d.changes().unwrap();
                assert_eq!(dirty.rows.len(), 1);
                // A snapshot would repack the last partial history page.
                // Rebuild from the actual prior pages and appended delta.
                let prior = std::mem::replace(&mut rows, state.batch(true).unwrap());
                rows.rows.retain(|r| r.kind != "history");
                rows.rows.extend(
                    prior
                        .rows
                        .into_iter()
                        .chain(delta.rows)
                        .filter(|r| r.kind == "history"),
                );
                let mut fresh = Directory::new();
                fresh.update(&state, &rows).unwrap();
                fresh.changes().unwrap();
                assert_eq!(
                    d.root(&id(1), &id(8), &state.head()),
                    fresh.root(&id(1), &id(8), &state.head())
                );
                assert_eq!(
                    d.prepare(&rows, &packet("issue.list", &json!({"cursor":cursor})))
                        .unwrap_err(),
                    "cursor_reset"
                );
            }
        }
    }

    #[test]
    fn plan_comment_history_and_trash_match_complete_state_after_restore_and_reopen() {
        let inc = id(4);
        let mut state = Engine::create(&id(1), "Fixture", &id(2), &id(3), &inc).unwrap();
        let mut d = Directory::new();
        let mut compare = |d: &mut Directory, m: &str, mut p: Value, n: usize| {
            let rev = if n == 0 { String::new() } else { id(100 + n) };
            if n > 0 {
                p["op"] = json!(id(n));
                p["incarnation"] = json!(inc);
            }
            let msg = packet(m, &p);
            // This fixture applies each delta independently. Reconstruct
            // those page boundaries rather than repacking the full log.
            let mut rows = state.batch(true).unwrap();
            rows.rows = unpack_history(rows.rows).unwrap();
            let mut projected = project(d, &rows, &msg);
            let frame = state.execute(&msg, &rev, 100).unwrap();
            assert_eq!(projected.execute(&msg, &rev, 100).unwrap(), frame, "{m}");
            let parsed: Value = serde_json::from_str(&frame).unwrap();
            assert!(parsed.get("result").is_some(), "{m} {parsed}");
            if n > 0 {
                d.update(&projected, &projected.batch(false).unwrap())
                    .unwrap();
            }
            parsed["result"].clone()
        };
        for i in 10..20 {
            compare(
                &mut d,
                "issue.create",
                json!({"issue":id(i),"fields":{"title":"Test"}}),
                i + 20,
            );
        }
        for n in 11..13 {
            let head = if n == 11 { "10" } else { "11" };
            compare(
                &mut d,
                "plan.move",
                json!({"issue":id(n),"expected":id(120+n),"viewSequence":head,"parent":id(n-1),"rank":"0"}),
                n + 30,
            );
        }
        compare(
            &mut d,
            "comment.create",
            json!({"issue":id(12),"comment":id(21),"expected":id(142),"body":"Reply"}),
            43,
        );
        for (action, op) in [("delete", 44), ("restore", 45)] {
            let root = compare(&mut d, "issue.get", json!({"key":"FIX-1"}), 0);
            assert_eq!(root["issue"], id(10));
            let scope = compare(
                &mut d,
                "issue.deletePreview",
                json!({"issue":id(10),"action":action}),
                0,
            );
            let params = json!({"issue":id(10),"scopeDigest":scope["scopeDigest"],"expected":root["revision"],"viewSequence":scope["viewSequence"],"observed":root["observed"]});
            compare(&mut d, &format!("issue.{action}"), params, op);
            assert_eq!(
                compare(&mut d, "issue.count", json!({"view":"trash"}), 0)["counts"]["total"],
                if action == "delete" { 3 } else { 0 }
            );
            compare(&mut d, "issue.list", json!({"view":"trash"}), 0);
            compare(&mut d, "issue.list", json!({}), 0);
            if action == "delete" {
                let mut fresh = Directory::new();
                for row in d.changes().unwrap().rows {
                    fresh.load(&row.data).unwrap();
                }
                d = fresh;
            }
        }
        index::VISITS.set(0);
        let page = compare(&mut d, "plan.list", json!({"issue":id(10)}), 0);
        assert_eq!(page["items"][0]["plan"], json!({"total":1,"done":0}));
        // One direct placement plus one indexed grandchild. No body read
        // for the latter. The other detail paths still visit one posting.
        assert_eq!(index::VISITS.get(), 2);
        index::VISITS.set(0);
        let discussion = compare(&mut d, "comment.list", json!({"issue":id(12)}), 0);
        compare(
            &mut d,
            "comment.alternatives",
            json!({"comment":id(21),"revision":discussion["items"][0]["revision"],"field":"content"}),
            0,
        );
        compare(&mut d, "issue.history", json!({"issue":id(12)}), 0);
        assert_eq!(index::VISITS.get(), 1);
        let page = compare(
            &mut d,
            "issue.list",
            json!({"query":{"where":{"all":[
            {"priority":["medium","high"]},{"status":["review"]},{"label":["red"]}]}}}),
            0,
        );
        assert_eq!(
            page["prefill"],
            json!([{"field":"priority","value":"high"},
            {"field":"status","value":"review"},{"field":"labels","value":["red"]}])
        );
        assert_eq!(d.index.comment(&id(21)), Some(id(12).as_str()));
    }

    #[test]
    fn large_discussion_stays_on_its_own_issue() {
        let state = Engine::create(&id(1), "Fixture", &id(2), &id(3), &id(4)).unwrap();
        let mut d = super::cost::fixture(10);
        let owner = id(9);
        for i in 100..1200 {
            d.comment(&owner, &id(i)).unwrap();
        }
        let list = packet("comment.list", &json!({"issue":owner,"limit":1}));
        let keys = d
            .prepare(&state.batch(true).unwrap(), &list)
            .unwrap()
            .unwrap();
        let selected: Vec<(String, String)> = serde_json::from_str(&keys).unwrap();
        assert_eq!(selected.len(), 1101);
        for (kind, key) in selected {
            assert!(d.required(&kind, &key));
            assert!(kind == "comment" || (kind == "issue" && key == owner));
        }
        assert!(!d.required("comment", &id(1200)));
        assert!(!d.required("receipt", &owner));
        assert!(d.required("history", "00000000000000000001"));
    }
    #[test]
    fn calendar_assignment_requires_a_complete_scan_or_a_verified_witness() {
        fn apply(s: &mut State, m: &str, op: usize, mut p: Value) {
            p["op"] = json!(id(op));
            p["incarnation"] = json!(s.incarnation());
            s.apply(&Context::local(&id(op + 1000), 100), m, &p)
                .unwrap();
        }
        let get = |s: &State, m: &str, p: Value| s.query(&Context::local("", 0), m, &p).unwrap();
        let mut owner = State::new(&id(1), "Fixture", &id(2), &id(3), &id(4)).unwrap();
        for n in [10, 11] {
            apply(
                &mut owner,
                "issue.create",
                n + 100,
                json!({"issue":id(n),"fields":{"title":"Test"}}),
            );
        }
        owner.bind(&id(2), &id(3), "Me", 0).unwrap();
        owner.bind(&id(5), &id(6), "Peer", 1).unwrap();
        let mut peer = State::join(&owner.checkpoint(), &id(6), &id(7)).unwrap();
        let previous = get(&owner, "workspace.settings", json!({}));
        apply(
            &mut owner,
            "workspace.update",
            60,
            json!({"expected":previous["revision"],"patch":{"cycles":{"enabled":true,"anchor":"2028-02-18","length":14}}}),
        );
        let change = |s: &mut State, op, cycle: Value| {
            let row = get(s, "issue.get", json!({"issue":id(11)}));
            apply(
                s,
                "issue.update",
                op,
                json!({"issue":id(11),"expected":row["revision"],"patch":{"cycle":cycle}}),
            );
        };
        change(&mut owner, 61, json!(1));
        let deliver = |from: &State, to: &mut State, op| {
            let event = from.event(&id(op)).unwrap();
            to.replay(
                &Context::local(&id(op + 1100), 100).authenticated(event.actor(), event.device()),
                &event,
            )
            .unwrap();
        };
        for op in [60, 61] {
            deliver(&owner, &mut peer, op);
        }
        change(&mut owner, 62, json!(2));
        change(&mut peer, 63, Value::Null);
        deliver(&peer, &mut owner, 63);
        let displayed = get(&owner, "issue.get", json!({"issue":id(11)}));
        assert_eq!(displayed["cycle"], Value::Null);
        assert_eq!(displayed["conflicts"], json!(["cycle"]));
        let settings = get(&owner, "workspace.settings", json!({}));
        let command = packet(
            "workspace.update",
            &json!({"op":id(64),"incarnation":id(4),"expected":settings["revision"],"patch":{"cycles":{"enabled":false,"anchor":null,"length":14}}}),
        );
        let mut full = Engine(View::Complete(owner));
        let source = full.batch(true).unwrap();
        let mut d = Directory::new();
        d.update(&full, &source).unwrap();
        let copy = |kind: &str, n: usize| {
            let mut out = Batch::new();
            for row in &source.rows {
                if (kind == "issue" && row.kind == kind && row.id == id(n))
                    || (kind == "base" && matches!(row.kind.as_str(), "person" | "local"))
                {
                    out.push(row.kind.clone(), row.id.clone(), row.data.clone())
                        .unwrap();
                }
            }
            out
        };
        for attempt in 0..3 {
            let mut batch = copy("base", 0);
            d.prepare(&batch, &command).unwrap().unwrap();
            assert!(d.needs_assignments());
            assert!(!d.assignments(&mut batch, copy("issue", 10)).unwrap());
            if attempt == 0 {
                assert_eq!(d.open(batch, 0).err().as_deref(), Some("storage"));
            } else if attempt == 1 {
                assert_eq!(
                    d.assignments(&mut batch, copy("issue", 10)).unwrap_err(),
                    "storage"
                );
            } else {
                assert!(d.assignments(&mut batch, copy("issue", 11)).unwrap());
                assert!(!d.needs_assignments());
                assert_eq!(batch.rows.iter().filter(|r| r.kind == "issue").count(), 1);
                let mut projected = d.open(batch, 0).unwrap();
                let complete = full.execute(&command, &id(1064), 100);
                assert_eq!(complete.as_deref(), Err(&String::from("conflict")));
                assert_eq!(projected.execute(&command, &id(1064), 100), complete);
            }
        }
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
        let mut archive = Directory::archive();
        for kind in ["issue", "comment", "history"] {
            for row in rows.rows.iter().filter(|r| r.kind == kind) {
                if kind == "history" {
                    let end = history_end(&row.id).unwrap();
                    let lines = row.data.split(|b| *b == b'\n');
                    let first = end - lines.clone().count();
                    for (i, data) in lines.enumerate() {
                        let logical = StorageRow {
                            kind: kind.into(),
                            id: format!("{:020}", first + i),
                            data: data.to_vec(),
                        };
                        archive
                            .archive_push(&logical, None, Some((end as u64, i as u8)))
                            .unwrap();
                    }
                } else {
                    let issue = (kind == "issue")
                        .then(|| full.complete().unwrap().indexed_issue(&row.id).unwrap());
                    archive.archive_push(row, issue, None).unwrap();
                }
            }
        }
        assert!(archive.verify_engine(&full).is_err());
        assert!(
            archive
                .prepare(&rows, &packet("issue.count", &json!({})))
                .is_err()
        );
        assert!((0..SHARDS).all(|n| archive.index.bucket(n).next().is_none()));
        archive.archive_pages(None).unwrap();
        assert!(archive.witnesses.iter().all(Option::is_none));
        assert_eq!(
            archive.root(&ws, &id(5), &full.head()),
            builder.root(&ws, &id(5), &full.head())
        );
        assert!(archive.changes().unwrap().rows.is_empty());
        archive.rewrite();
        let out = archive.changes().unwrap();
        assert_eq!(out.rows.len(), chunks.rows.len());
        for (a, b) in out.rows.iter().zip(&chunks.rows) {
            assert_eq!((&a.id, &a.data), (&b.id, &b.data));
        }
        assert_eq!(
            archive.root(&ws, &id(5), &full.head()),
            builder.root(&ws, &id(5), &full.head())
        );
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

#[cfg(test)]
mod cost;
