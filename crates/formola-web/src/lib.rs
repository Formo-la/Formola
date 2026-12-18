//! Browser ABI over the same local command engine and row codec as SQLite.
//!
//! Generated objects are owned by the trusted browser adapter. A handle is a
//! disposable projection of one IndexedDB generation, never commit evidence.
//! Drop it on any abort. A new origin or untrusted import must not call
//! `hydrate` with arbitrary records. Use `import_jsonl` instead.
#![forbid(unsafe_code)]

use formola_core::{
    Context, IssueId, IssueIndex, METHODS, OperationId, Segment, State, StorageRow, Window,
    is_write,
};
use formola_protocol as protocol;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wasm_bindgen::prelude::*;

const MAX_ROWS: usize = 100_000;
const HISTORY_PAGE: usize = 64;
const MAX_BYTES: usize = 64 << 20;
type Result<T> = std::result::Result<T, String>;

fn code(error: formola_core::Error) -> String {
    error.code().into()
}

/// Select the IndexedDB transaction mode from the Rust method table.
/// The engine still validates the original packet before any effect.
#[wasm_bindgen]
pub fn requires_write(method: &str) -> bool {
    is_write(method)
}

/// These queries need every issue (including ancestors) and person, but no
/// event, receipt, comment or history payload. The host counts history keys.
#[wasm_bindgen]
pub fn can_browse(method: &str) -> bool {
    matches!(
        method,
        "hello"
            | "workspace.settings"
            | "workspace.status"
            | "people.list"
            | "person.alternatives"
            | "issue.get"
            | "issue.list"
            | "issue.count"
            | "issue.alternatives"
            | "plan.list"
    )
}

// The reducer owns validation and authorization. This selects only the
// dependency closure for operations that cannot inspect other records.
fn selection(method: &str, p: &Value) -> Option<Vec<String>> {
    let mut keys = vec!["local".to_owned(), "0".to_owned()];
    let mut add = |kind: &str, id: &str| {
        keys.push(kind.to_owned());
        keys.push(id.to_owned());
    };
    match method {
        "hello" | "workspace.status" | "workspace.settings" => {}
        "operation.get" => {
            let op = OperationId::parse(p["op"].as_str()?).ok()?;
            add("receipt", op.as_str());
        }
        "issue.update" | "issue.resolve" | "issue.create" => {
            let issue = IssueId::parse(p["issue"].as_str()?).ok()?;
            let op = OperationId::parse(p["op"].as_str()?).ok()?;
            add("issue", issue.as_str());
            add("receipt", op.as_str());
            add("event", op.as_str());
            let fields = if method == "issue.create" {
                // A source excerpt or a move requires the full placement
                // dependency closure. Do not guess it from one row.
                if p.get("source").is_some() || !p["fields"]["parent"].is_null() {
                    return None;
                }
                add("comment", issue.as_str());
                add("retired", issue.as_str());
                add("person", issue.as_str());
                &p["fields"]
            } else {
                &p["patch"]
            };
            if let Some(person) = fields["assignee"].as_str()
                && (method != "issue.create" || person != issue.as_str())
                && let Ok(id) = IssueId::parse(person)
            {
                add("person", id.as_str());
            }
        }
        _ => return None,
    }
    Some(keys)
}

/// Pairs of exact IndexedDB keys. An empty plan uses the general path.
#[wasm_bindgen]
pub fn select_keys(request: &[u8]) -> Result<Vec<String>> {
    let req = protocol::decode(request)
        .and_then(protocol::request)
        .map_err(|e| e.code())?;
    Ok(selection(&req.method, &req.params).unwrap_or_default())
}

/// Keep the common protocol's recovery and retry policy, even on a browser.
#[wasm_bindgen]
pub fn fault(code: &str, unknown: bool) -> String {
    protocol::failure(Value::Null, code, unknown)["error"].to_string()
}

// Checksums detect accidental damage and substitutions across keys. They do
// not authenticate a restored database or a hostile script in this origin.
fn checksum(workspace: &str, kind: &str, id: &str, data: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(b"formola-indexeddb-v2");
    for field in [workspace.as_bytes(), kind.as_bytes(), id.as_bytes(), data] {
        hash.update((field.len() as u64).to_be_bytes());
        hash.update(field);
    }
    hash.finalize().into()
}

/// Check the preimage of a changed record, including on warm writes.
#[wasm_bindgen]
pub fn verified(workspace: &str, kind: &str, id: &str, data: &[u8], digest: &[u8]) -> bool {
    checksum(workspace, kind, id, data) == digest
}

/// One compact projection for the checked browser generation. Render from
/// verified full rows only after Rust has discovered the page's dependencies.
#[wasm_bindgen]
pub struct BrowserList {
    workspace: String,
    local: Vec<u8>,
    header: Segment,
    index: IssueIndex,
    page: Option<PendingPage>,
}

struct PendingPage {
    request: protocol::Request,
    window: Option<Window>,
    rows: Vec<StorageRow>,
}

#[wasm_bindgen]
impl BrowserList {
    pub fn supports(request: &[u8]) -> Result<bool> {
        let req = protocol::decode(request)
            .and_then(protocol::request)
            .map_err(|e| e.code())?;
        Ok(match req.method.as_str() {
            "issue.list" | "issue.count" => req.params["text"].as_str().is_none_or(str::is_empty),
            "issue.get" | "plan.list" | "issue.alternatives" => true,
            _ => false,
        })
    }

    pub fn start(
        workspace: &str,
        incarnation: &str,
        head: &str,
        data: Vec<u8>,
        digest: &[u8],
    ) -> Result<BrowserList> {
        if !verified(workspace, "local", "0", &data, digest) {
            return Err("storage".into());
        }
        let header = Batch::segment(vec![Self::local_row(&data)], workspace, incarnation, head)?;
        Ok(Self {
            workspace: workspace.into(),
            local: data,
            header,
            index: IssueIndex::default(),
            page: None,
        })
    }

    pub fn matches(&self, name: &str, prefix: &str, sample: bool) -> bool {
        self.header.name() == name
            && self.header.prefix() == prefix
            && self.header.is_sample() == sample
    }

    pub fn candidate(&mut self, id: String, data: Vec<u8>, digest: &[u8]) -> Result<()> {
        self.index
            .push(self.issue(id, data, digest)?)
            .map_err(|_| "storage".into())
    }

    pub fn select(&mut self, request: &[u8]) -> Result<Vec<String>> {
        if !Self::supports(request)? || self.page.is_some() {
            return Err("storage".into());
        }
        let req = protocol::decode(request)
            .and_then(protocol::request)
            .map_err(|e| e.code())?;
        let ctx = Context::local("", 0);
        let window = match req.method.as_str() {
            "issue.list" | "issue.count" => {
                let q = self
                    .header
                    .selection(&ctx, &req.method, &req.params)
                    .map_err(code)?;
                Some(
                    self.index
                        .list(&q, &req.method, &req.params)
                        .map_err(code)?,
                )
            }
            _ => None,
        };
        let rows = if let Some(window) = &window {
            self.index
                .with_ancestors(window.ids.iter().map(|(_, id)| id.clone()))
        } else {
            let children = req.method != "issue.alternatives";
            self.index
                .with_ancestors(self.index.detail(&req.params, children))
        };
        self.page = Some(PendingPage {
            request: req,
            window,
            rows: vec![Self::local_row(&self.local)],
        });
        Ok(rows)
    }

    pub fn detail(&mut self, id: String, data: Vec<u8>, digest: &[u8]) -> Result<()> {
        let row = self.issue(id, data, digest)?;
        self.page.as_mut().ok_or("storage")?.rows.push(row);
        Ok(())
    }

    pub fn finish(&mut self) -> Result<String> {
        let page = self.page.take().ok_or("storage")?;
        let view = Segment::read(page.rows).map_err(|_| "storage")?;
        let req = page.request;
        let ctx = Context::local("", 0);
        let result = if let Some(window) = &page.window {
            view.list(&ctx, &req.method, &req.params, window)
        } else {
            view.query(&ctx, &req.method, &req.params, 0)
        }
        .map_err(code)?;
        reply(&req.id, result)
    }
}

impl BrowserList {
    fn local_row(bytes: &[u8]) -> StorageRow {
        StorageRow {
            kind: "local".into(),
            id: "0".into(),
            data: bytes.into(),
        }
    }

    fn issue(&self, id: String, data: Vec<u8>, digest: &[u8]) -> Result<StorageRow> {
        if !verified(&self.workspace, "issue", &id, &data, digest) {
            return Err("storage".into());
        }
        Ok(StorageRow {
            kind: "issue".into(),
            id,
            data,
        })
    }
}

fn reply(id: &str, result: Value) -> Result<String> {
    let frame = protocol::success(id, result).to_string();
    if frame.len() >= protocol::MAX_FRAME {
        return Err("limit".into());
    }
    Ok(frame)
}

/// Opaque durable records, loaded only from the selected origin store.
/// All row buffers transfer by value. Never send internal rows to a peer.
#[wasm_bindgen]
#[derive(Default)]
pub struct Batch {
    rows: Vec<StorageRow>,
    bytes: usize,
    packed: bool,
}

#[wasm_bindgen]
impl Batch {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Batch {
        Self::default()
    }

    pub fn push(&mut self, kind: String, id: String, data: Vec<u8>) -> Result<()> {
        self.bytes = self.bytes.checked_add(data.len()).ok_or("limit")?;
        if self.rows.len() >= MAX_ROWS
            || self.bytes > MAX_BYTES
            || kind.len() > 32
            || id.len() > 128
            || data.is_empty()
        {
            return Err("storage".into());
        }
        self.rows.push(StorageRow { kind, id, data });
        Ok(())
    }

    /// Verify and transfer the same buffer, avoiding a second Wasm copy.
    pub fn push_verified(
        &mut self,
        workspace: &str,
        kind: String,
        id: String,
        data: Vec<u8>,
        digest: &[u8],
    ) -> Result<()> {
        if !verified(workspace, &kind, &id, &data, digest) {
            return Err("storage".into());
        }
        self.packed = true;
        self.push(kind, id, data)
    }

    pub fn pop(&mut self) -> Option<Row> {
        self.rows.pop().map(Row)
    }

    pub fn hydrate(mut self, workspace: &str, incarnation: &str, head: &str) -> Result<Engine> {
        if self.packed {
            self.rows = unpack_history(self.rows)?;
            unpack_operations(&mut self.rows);
        }
        let state = State::hydrate(self.rows).map_err(|_| "storage")?;
        if state.workspace() != workspace
            || state.incarnation() != incarnation
            || state.head().to_string() != head
        {
            return Err("storage".into());
        }
        Ok(Engine(View::Complete(state)))
    }

    /// Checked rows for a single request in one local transaction. The
    /// caller must load the complete key plan and keep the exact request.
    pub fn select(
        mut self,
        workspace: &str,
        incarnation: &str,
        head: &str,
        history: usize,
        request: Vec<u8>,
    ) -> Result<Engine> {
        if !self.packed {
            return Err("storage".into());
        }
        unpack_operations(&mut self.rows);
        let segment = Self::segment(self.rows, workspace, incarnation, head)?;
        if segment.shared() {
            return Err("storage".into());
        }
        Ok(Engine(View::Selected(
            segment,
            history,
            request,
            Vec::new(),
        )))
    }

    /// Only for a previously validated local store with checked rows.
    /// This projection can never be the source of a write or export.
    pub fn browse(
        self,
        workspace: &str,
        incarnation: &str,
        head: &str,
        history: usize,
    ) -> Result<Engine> {
        let segment = Self::segment(self.rows, workspace, incarnation, head)?;
        Ok(Engine(View::Browse(segment, history)))
    }
}

impl Batch {
    fn segment(
        rows: Vec<StorageRow>,
        workspace: &str,
        incarnation: &str,
        head: &str,
    ) -> Result<Segment> {
        let segment = Segment::read(rows).map_err(|_| "storage")?;
        if !segment.matches(
            workspace,
            incarnation,
            segment.person(),
            segment.device(),
            segment.head(),
        ) || segment.head().to_string() != head
        {
            return Err("storage".into());
        }
        Ok(segment)
    }
}

#[wasm_bindgen]
pub struct Row(StorageRow);

#[wasm_bindgen]
impl Row {
    pub fn kind(&self) -> String {
        self.0.kind.clone()
    }
    pub fn key(&self) -> String {
        self.0.id.clone()
    }
    pub fn digest(&self, workspace: &str) -> Vec<u8> {
        checksum(workspace, &self.0.kind, &self.0.id, &self.0.data).to_vec()
    }

    pub fn take(self) -> Vec<u8> {
        self.0.data
    }
}

// A snapshot has immutable history in ascending order. A page's key is
// the last logical position it contains, so later appends never rewrite it.
// Single history rows written by older clients and deltas remain valid.
fn history_end(id: &str) -> Result<usize> {
    if id.len() != 20 || !id.bytes().all(|ch| ch.is_ascii_digit()) {
        return Err("storage".into());
    }
    let index = id.parse::<usize>().map_err(|_| "storage")?;
    if index >= MAX_ROWS {
        return Err("limit".into());
    }
    Ok(index + 1)
}

#[wasm_bindgen]
pub fn history_length(workspace: &str, id: &str, data: &[u8], digest: &[u8]) -> Result<usize> {
    if !verified(workspace, "history", id, data, digest) {
        return Err("storage".into());
    }
    history_end(id)
}

fn pack_history(rows: Vec<StorageRow>) -> Vec<StorageRow> {
    let mut out: Vec<StorageRow> = Vec::with_capacity(rows.len());
    let mut used = 0;
    for row in rows {
        if row.kind == "history"
            && used > 0
            && used < HISTORY_PAGE
            && let Some(page) = out.last_mut()
        {
            page.id = row.id;
            page.data.push(b'\n');
            page.data.extend_from_slice(&row.data);
            used += 1;
        } else {
            used = usize::from(row.kind == "history");
            out.push(row);
        }
    }
    out
}

fn unpack_history(rows: Vec<StorageRow>) -> Result<Vec<StorageRow>> {
    let mut out = Vec::with_capacity(rows.len());
    let mut next = 0;
    for row in rows {
        if row.kind != "history" {
            out.push(row);
            continue;
        }
        let end = history_end(&row.id)?;
        if end <= next || end - next > HISTORY_PAGE {
            return Err("storage".into());
        }
        if end == next + 1 {
            out.push(row);
            next = end;
            continue;
        }
        for value in row.data.split(|b| *b == b'\n') {
            if next >= end || value.is_empty() {
                return Err("storage".into());
            }
            out.push(StorageRow {
                kind: "history".into(),
                id: format!("{next:020}"),
                data: value.to_vec(),
            });
            next += 1;
        }
        if next != end {
            return Err("storage".into());
        }
    }
    Ok(out)
}

// One local operation appends an event and its retry receipt. Keep them in
// one physical record. Both are compact JSON with literal newlines escaped.
// Standalone events, legacy receipts and tombstones remain independent.
fn pack_operations(rows: &mut Vec<StorageRow>) {
    let mut events = std::collections::BTreeMap::new();
    rows.retain_mut(|row| {
        if row.kind != "event" || row.data.is_empty() {
            return true;
        }
        events.insert(std::mem::take(&mut row.id), std::mem::take(&mut row.data));
        false
    });
    for row in rows.iter_mut() {
        if row.kind == "receipt"
            && !row.data.is_empty()
            && let Some(event) = events.remove(&row.id)
        {
            row.data.push(b'\n');
            row.data.extend_from_slice(&event);
        }
    }
    rows.extend(events.into_iter().map(|(id, data)| StorageRow {
        kind: "event".into(),
        id,
        data,
    }));
}

fn unpack_operations(rows: &mut Vec<StorageRow>) {
    for index in 0..rows.len() {
        let row = &mut rows[index];
        if row.kind == "receipt"
            && let Some(at) = row.data.iter().position(|b| *b == b'\n')
        {
            let data = row.data.split_off(at + 1);
            row.data.truncate(at);
            let id = row.id.clone();
            rows.push(StorageRow {
                kind: "event".into(),
                id,
                data,
            });
        }
    }
}

enum View {
    Complete(State),
    Browse(Segment, usize),
    Selected(Segment, usize, Vec<u8>, Vec<StorageRow>),
}

#[wasm_bindgen]
pub struct Engine(View);

#[wasm_bindgen]
impl Engine {
    pub fn create(
        workspace: &str,
        name: &str,
        person: &str,
        device: &str,
        incarnation: &str,
    ) -> Result<Engine> {
        State::new(workspace, name, person, device, incarnation)
            .map(|state| Self(View::Complete(state)))
            .map_err(code)
    }

    pub fn sample(
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
    ) -> Result<Engine> {
        State::sample(workspace, person, device, incarnation)
            .map(|state| Self(View::Complete(state)))
            .map_err(code)
    }

    pub fn import_jsonl(
        bytes: &[u8],
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
        suffix: &str,
        now_secs: u64,
    ) -> Result<Engine> {
        if bytes.len() > MAX_BYTES {
            return Err("limit".into());
        }
        let mut state = State::import_jsonl(bytes, workspace, person, device, incarnation, suffix)
            .map_err(code)?;
        state.start_import_grace(now_secs).map_err(code)?;
        Ok(Self(View::Complete(state)))
    }

    pub fn export_jsonl(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.complete()?
            .write_jsonl(|row| {
                if bytes.len() <= MAX_BYTES {
                    bytes.extend_from_slice(row);
                }
                Ok(())
            })
            .map_err(code)?;
        if bytes.len() > MAX_BYTES {
            return Err("limit".into());
        }
        Ok(bytes)
    }

    /// Temporary import inspection for a host with no persistence. This path
    /// cannot issue operation receipts or claim a durable save.
    pub fn inspect(&self, request: &[u8], now_secs: u64) -> Result<String> {
        let req = protocol::decode(request)
            .and_then(protocol::request)
            .map_err(|e| e.code())?;
        if is_write(&req.method) || req.method == "hello" {
            return Err("read_only".into());
        }
        let ctx = Context::local("", now_secs).read_only();
        let result = self
            .complete()?
            .query(&ctx, &req.method, &req.params)
            .map_err(code)?;
        reply(&req.id, result)
    }

    pub fn partial(&self) -> bool {
        matches!(self.0, View::Browse(..))
    }

    pub fn reusable(&self) -> bool {
        !matches!(self.0, View::Selected(..))
    }

    pub fn current(&self, workspace: &str, incarnation: &str, head: &str) -> bool {
        let (ws, inc) = match &self.0 {
            View::Complete(s) => (s.workspace(), s.incarnation()),
            View::Browse(s, _) | View::Selected(s, ..) => (s.workspace(), s.incarnation()),
        };
        ws == workspace && inc == incarnation && self.head() == head
    }

    pub fn name(&self) -> String {
        match &self.0 {
            View::Complete(s) => s.name(),
            View::Browse(s, _) | View::Selected(s, ..) => s.name(),
        }
        .to_owned()
    }
    pub fn prefix(&self) -> String {
        match &self.0 {
            View::Complete(s) => s.prefix(),
            View::Browse(s, _) | View::Selected(s, ..) => s.prefix(),
        }
        .to_owned()
    }
    pub fn head(&self) -> String {
        match &self.0 {
            View::Complete(s) => s.head(),
            View::Browse(s, _) | View::Selected(s, ..) => s.head(),
        }
        .to_string()
    }
    pub fn is_sample(&self) -> bool {
        match &self.0 {
            View::Complete(s) => s.is_sample(),
            View::Browse(s, _) | View::Selected(s, ..) => s.is_sample(),
        }
    }

    pub fn batch(&mut self, initial: bool) -> Result<Batch> {
        let mut rows = match &mut self.0 {
            View::Selected(_, _, _, delta) if !initial => std::mem::take(delta),
            _ if initial => self.complete()?.snapshot().map_err(code)?,
            _ => self.complete()?.delta().map_err(code)?,
        };
        if initial {
            rows = pack_history(rows);
        }
        pack_operations(&mut rows);
        let mut bytes = 0usize;
        for row in &rows {
            if row.kind == "history" {
                // Keep the existing logical history bound even when a
                // snapshot occupies fewer physical records.
                history_end(&row.id)?;
            }
            bytes = bytes.checked_add(row.data.len()).ok_or("limit")?;
        }
        if rows.len() > MAX_ROWS || bytes > MAX_BYTES {
            return Err("limit".into());
        }
        Ok(Batch {
            rows,
            bytes,
            packed: true,
        })
    }

    /// A transaction-local candidate only. Do not return to a caller until
    /// the browser's transaction complete event. Discard on any error.
    pub fn execute(&mut self, request: &[u8], revision: &str, now_secs: u64) -> Result<String> {
        let req = protocol::decode(request)
            .and_then(protocol::request)
            .map_err(|e| e.code())?;
        if let View::Selected(_, _, packet, _) = &mut self.0
            && (packet != request || selection(&req.method, &req.params).is_none())
        {
            return Err("storage".into());
        }
        let ctx = Context::local(revision, now_secs);
        let mut result = if req.method == "hello" {
            protocol::hello(self.base(), &req.params).map_err(|e| e.code())?
        } else if !METHODS.contains(&req.method.as_str()) {
            return Err("unsupported".into());
        } else {
            let method = &req.method;
            let params = &req.params;
            match &mut self.0 {
                View::Complete(s) if is_write(method) => s.apply(&ctx, method, params),
                View::Complete(s) => s.query(&ctx, method, params),
                View::Browse(s, history) if can_browse(method) => {
                    s.query(&ctx, method, params, *history)
                }
                View::Selected(s, history, _, delta) if is_write(method) => s
                    .local_edit(&ctx, method, params, *history)
                    .map(|(result, rows)| {
                        *delta = rows;
                        result
                    }),
                View::Selected(s, history, _, _) => s.query(&ctx, method, params, *history),
                View::Browse(..) => return Err("read_only".into()),
            }
            .map_err(code)?
        };
        // Mark the candidate response only. The adapter discards it unless
        // IndexedDB's transaction complete event confirms the whole batch.
        if is_write(&req.method) || req.method == "operation.get" {
            result["durability"] = json!("local");
        }
        reply(&req.id, result)
    }
}

impl Engine {
    fn complete(&self) -> Result<&State> {
        match &self.0 {
            View::Complete(s) => Ok(s),
            View::Browse(..) | View::Selected(..) => Err("read_only".into()),
        }
    }

    fn base(&self) -> Value {
        match &self.0 {
            View::Complete(state) => state.local_capabilities(),
            View::Browse(segment, history) | View::Selected(segment, history, ..) => {
                segment.local_capabilities(*history)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn record_checksum_binds_location_and_content() {
        let row = Row(StorageRow {
            kind: "issue".into(),
            id: "ab".into(),
            data: b"cd".to_vec(),
        });
        let digest = row.digest("one");
        assert!(verified("one", "issue", "ab", b"cd", &digest));
        assert!(!verified("two", "issue", "ab", b"cd", &digest));
        assert!(!verified("one", "issue", "a", b"bcd", &digest));
        assert!(!verified("one", "issue", "ab", b"ce", &digest));
        let mut batch = Batch::new();
        assert!(
            batch
                .push_verified("one", row.kind(), row.key(), row.take(), &[])
                .is_err()
        );
        assert!(batch.pop().is_none());
    }

    #[test]
    fn browsing_preserves_views_and_cannot_write_or_export() {
        let ws = "00000000-0000-4000-8000-000000000001";
        let incarnation = "00000000-0000-4000-8000-000000000002";
        let mut full = Engine::sample(
            ws,
            "00000000-0000-4000-8000-000000000011",
            "00000000-0000-4000-8000-000000000012",
            incarnation,
        )
        .unwrap();
        let mut records = full.batch(true).unwrap();
        let history = records
            .rows
            .iter()
            .rfind(|r| r.kind == "history")
            .map_or(0, |r| history_end(&r.id).unwrap());
        records
            .rows
            .retain(|r| matches!(r.kind.as_str(), "local" | "person" | "issue"));
        let mut scope = records
            .browse(ws, incarnation, &full.head(), history)
            .unwrap();
        for (method, params) in [
            (
                "hello",
                json!({"workspace":ws,"maxMinor":0,"require":["issue.get"]}),
            ),
            ("workspace.status", json!({})),
            ("issue.list", json!({"limit":2})),
            ("issue.get", json!({"key":"COR-128"})),
            ("issue.count", json!({"priority":"urgent"})),
            ("plan.list", json!({"key":"COR-128"})),
            ("people.list", json!({})),
        ] {
            let call = json!({"v":2,"id":"r","method":method,"params":params}).to_string();
            assert_eq!(
                scope.execute(call.as_bytes(), "", 3).unwrap(),
                full.execute(call.as_bytes(), "", 3).unwrap()
            );
        }
        assert_eq!(scope.export_jsonl().unwrap_err(), "read_only");
        assert!(scope.batch(false).is_err());
        let write = json!({"v":2,"id":"x","method":"issue.create","params":{
            "op":"00000000-0000-4000-8000-000000000033","incarnation":incarnation,
            "issue":"00000000-0000-4000-8000-000000000034","fields":{"title":"Denied"}
        }})
        .to_string();
        assert_eq!(
            scope.execute(write.as_bytes(), "", 3).unwrap_err(),
            "read_only"
        );
    }

    #[test]
    fn compact_pages_match_full_rows_with_filters_and_ancestors() {
        let fixture = |n: u8| format!("00000000-0000-4000-8000-{n:012x}");
        let (workspace, incarnation) = (fixture(1), fixture(2));
        let mut engine =
            Engine::sample(&workspace, &fixture(3), &fixture(4), &incarnation).unwrap();
        let rows = engine.batch(true).unwrap().rows;
        let local = rows.iter().find(|row| row.kind == "local").unwrap();
        let mut view = BrowserList::start(
            &workspace,
            &incarnation,
            &engine.head(),
            local.data.clone(),
            &checksum(&workspace, "local", "0", &local.data),
        )
        .unwrap();
        let issues: std::collections::BTreeMap<_, _> = rows
            .iter()
            .filter(|row| row.kind == "issue")
            .map(|row| (row.id.as_str(), row))
            .collect();
        for row in issues.values() {
            let digest = checksum(&workspace, "issue", &row.id, &row.data);
            view.candidate(row.id.clone(), row.data.clone(), &digest)
                .unwrap();
        }
        let mut cursor = Value::Null;
        for (method, params) in [
            ("issue.list", json!({"limit":1})),
            ("issue.list", json!({"limit":2})),
            (
                "issue.list",
                json!({"label":"missing","view":"trash","sortBy":"key","groupBy":"none"}),
            ),
            ("issue.count", json!({"priority":"urgent"})),
            ("issue.get", json!({"key":"COR-128"})),
            ("plan.list", json!({"key":"COR-128"})),
        ] {
            let mut params = params;
            if method == "issue.list" && params["limit"] == 2 {
                params["cursor"] = cursor.clone();
            }
            let packet = json!({"v":2,"id":"r","method":method,"params":params}).to_string();
            for id in view.select(packet.as_bytes()).unwrap() {
                let row = issues[id.as_str()];
                let digest = checksum(&workspace, "issue", &id, &row.data);
                view.detail(id, row.data.clone(), &digest).unwrap();
            }
            let expected = engine.execute(packet.as_bytes(), "", 0).unwrap();
            let actual = view.finish().unwrap();
            assert_eq!(actual, expected);
            cursor = serde_json::from_str::<Value>(&actual).unwrap()["result"]["next"].clone();
        }
    }

    #[test]
    fn history_pages_have_checked_positions_and_independent_appends() {
        let item = |n: usize| StorageRow {
            kind: "history".into(),
            id: format!("{n:020}"),
            data: format!(r#"{{"value":"line\n{n}"}}"#).into_bytes(),
        };
        let mut pages = pack_history((0..130).map(item).collect());
        assert_eq!(pages.len(), 3);
        let last = &pages[2];
        let digest = checksum("ws", "history", &last.id, &last.data);
        assert_eq!(
            history_length("ws", &last.id, &last.data, &digest).unwrap(),
            130
        );
        assert!(history_length("ws", &item(128).id, &last.data, &digest).is_err());
        pages.push(item(130));
        let decoded = unpack_history(pages).unwrap();
        assert_eq!(decoded.len(), 131);
        for (i, row) in decoded.into_iter().enumerate() {
            assert_eq!(row.id, item(i).id);
            assert_eq!(row.data, item(i).data);
        }
        assert!(unpack_history(vec![item(1)]).is_err());
        assert!(unpack_history(vec![item(MAX_ROWS)]).is_err());
        let mut missing = pack_history((0..130).map(item).collect());
        missing.remove(1);
        assert!(unpack_history(missing).is_err());
        let mut damaged = pack_history((0..20).map(item).collect());
        damaged[0].data = vec![b'\n'; 19];
        assert!(unpack_history(damaged).is_err());
    }

    #[test]
    fn same_authority_across_restart() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/local/v2/vectors.json")).unwrap();
        let valid = &fixture["valid"];
        let ws = "00000000-0000-4000-8000-000000000001";
        let incarnation = "00000000-0000-4000-8000-000000000002";
        let rev = "00000000-0000-4000-8000-000000000006";
        let mut engine = Engine::create(
            ws,
            "Core",
            "00000000-0000-4000-8000-000000000011",
            "00000000-0000-4000-8000-000000000012",
            incarnation,
        )
        .unwrap();
        engine
            .execute(valid[0].to_string().as_bytes(), rev, 10)
            .unwrap();
        engine
            .execute(valid[1].to_string().as_bytes(), rev, 10)
            .unwrap();
        let packed = engine.batch(true).unwrap();
        assert!(!packed.rows.iter().any(|r| r.kind == "event"));
        assert!(
            packed
                .rows
                .iter()
                .any(|r| r.kind == "receipt" && r.data.contains(&b'\n'))
        );
        let mut reopened = packed.hydrate(ws, incarnation, &engine.head()).unwrap();
        assert_eq!(
            engine.export_jsonl().unwrap(),
            reopened.export_jsonl().unwrap()
        );
        let lookup = json!({"v":2,"id":"check","method":"operation.get","params":{"op":valid[1]["params"]["op"]}}).to_string();
        assert_eq!(
            engine.execute(lookup.as_bytes(), "", 11).unwrap(),
            reopened.execute(lookup.as_bytes(), "", 11).unwrap()
        );
        let list = reopened
            .execute(valid[2].to_string().as_bytes(), rev, 11)
            .unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&list).unwrap()["result"]["items"][0]["status"],
            "todo"
        );
        for invalid in fixture["invalid"].as_array().unwrap() {
            assert!(
                reopened
                    .execute(invalid.to_string().as_bytes(), rev, 11)
                    .is_err()
            );
        }
        assert_eq!(engine.head(), reopened.head());
    }
}
