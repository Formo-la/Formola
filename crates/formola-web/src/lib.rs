//! Browser ABI over the same local command engine and row codec as SQLite.
//!
//! Generated objects are owned by the trusted browser adapter. A handle is a
//! disposable projection of one IndexedDB generation, never commit evidence.
//! Drop it on any abort. A new origin or untrusted import must not call
//! `hydrate` with arbitrary records. Use the checked transfer methods instead.
#![forbid(unsafe_code)]
mod archive;
mod draft;
#[cfg(target_arch = "wasm32")]
mod transfer;

mod bridge;

use formola_core::{Context, METHODS, Segment, State, StorageRow, is_write};
use formola_protocol as protocol;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use wasm_bindgen::prelude::*;

mod directory;
pub use directory::Directory;
// Transfer batches, physical records and logical history have independent
// bounds. Even a one-byte entry cannot exceed the archive byte ceiling.
const MAX_ROWS: usize = 2_000_000;
const MAX_HISTORY: usize = formola_core::rows::MAX_ARCHIVE;
// A page position already occupies one byte in the checked directory.
// Retain earlier short pages and stop at a byte boundary as well. This
// keeps an unusually large change from expanding every sibling read.
const HISTORY_PAGE: usize = u8::MAX as usize + 1;
const HISTORY_BYTES: usize = 256 * 1024;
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
            | "view.list"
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

/// Bind a cache preimage to its previously checked content address even
/// after the in-memory projection has moved on to the new generation.
#[wasm_bindgen]
pub fn checked_page(data: &[u8], address: &[u8]) -> bool {
    Sha256::digest(data).as_slice() == address
}

/// Opaque durable records, loaded only from the selected origin store.
/// All row buffers transfer by value. Never send internal rows to a peer.
#[wasm_bindgen]
#[derive(Default)]
pub struct Batch {
    deferred: Vec<String>,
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
            self.unpack_operations();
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

    /// Only for a previously validated local store with checked rows.
    /// This projection can never be the source of a write or export.
    pub fn browse(
        self,
        workspace: &str,
        incarnation: &str,
        head: &str,
        history: usize,
    ) -> Result<Engine> {
        let segment = Segment::read(self.rows).map_err(|_| "storage")?;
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
        Ok(Engine(View::Browse(segment, history, None)))
    }
}

#[wasm_bindgen]
pub struct Row(StorageRow);
impl Batch {
    fn unpack_operations(&mut self) {
        for index in 0..self.rows.len() {
            let row = &mut self.rows[index];
            if row.kind == "receipt"
                && let Some(at) = row.data.iter().position(|b| *b == b'\n')
            {
                let data = row.data.split_off(at + 1);
                row.data.truncate(at);
                let id = row.id.clone();
                self.rows.push(StorageRow {
                    kind: "event".into(),
                    id,
                    data,
                });
            }
        }
    }
}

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
    if index >= MAX_HISTORY {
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

#[derive(Default)]
struct Snapshot {
    rows: Vec<StorageRow>,
    used: usize,
}
impl Snapshot {
    fn push(&mut self, row: StorageRow) {
        if row.kind == "history"
            && self.used > 0
            && self.used < HISTORY_PAGE
            && let Some(page) = self.rows.last_mut()
            && page.data.len() + row.data.len() < HISTORY_BYTES
        {
            page.id = row.id;
            page.data.push(b'\n');
            page.data.extend_from_slice(&row.data);
            self.used += 1;
        } else {
            self.used = usize::from(row.kind == "history");
            self.rows.push(row);
        }
    }
}

#[cfg(test)]
fn pack_history(rows: Vec<StorageRow>) -> Vec<StorageRow> {
    let mut packed = Snapshot::default();
    for row in rows {
        packed.push(row)
    }
    packed.rows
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

enum View {
    Complete(State),
    Browse(Segment, usize, Option<Box<directory::Plan>>),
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
        let frame = protocol::success(&req.id, result).to_string();
        if frame.len() >= protocol::MAX_FRAME {
            return Err("limit".into());
        }
        Ok(frame)
    }

    pub fn partial(&self) -> bool {
        matches!(self.0, View::Browse(..))
    }

    pub fn current(&self, workspace: &str, incarnation: &str, head: &str) -> bool {
        let (ws, inc) = match &self.0 {
            View::Complete(s) => (s.workspace(), s.incarnation()),
            View::Browse(s, ..) => (s.workspace(), s.incarnation()),
        };
        ws == workspace && inc == incarnation && self.head() == head
    }

    pub fn name(&self) -> String {
        match &self.0 {
            View::Complete(s) => s.name(),
            View::Browse(s, ..) => s.name(),
        }
        .to_owned()
    }
    pub fn prefix(&self) -> String {
        match &self.0 {
            View::Complete(s) => s.prefix(),
            View::Browse(s, ..) => s.prefix(),
        }
        .to_owned()
    }
    pub fn head(&self) -> String {
        match &self.0 {
            View::Complete(s) => s.head(),
            View::Browse(s, ..) => s.head(),
        }
        .to_string()
    }
    pub fn is_sample(&self) -> bool {
        match &self.0 {
            View::Complete(s) => s.is_sample(),
            View::Browse(s, ..) => s.is_sample(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn batch(&self, initial: bool) -> Result<Batch> {
        self.collect(initial, false)
    }

    /// Never materialize every encoded issue alongside the decoded state.
    /// The transaction owns this immutable view until the final IDB callback.
    pub fn write_batch(&self, initial: bool) -> Result<Batch> {
        self.collect(initial, true)
    }
    pub fn next_record(&self, batch: &mut Batch) -> Result<Option<Row>> {
        if let Some(id) = batch.deferred.pop() {
            let row = self.complete()?.snapshot_issue(&id).map_err(code)?;
            batch.bytes = batch
                .bytes
                .checked_add(row.data.len())
                .filter(|n| *n <= MAX_BYTES)
                .ok_or("limit")?;
            return Ok(Some(Row(row)));
        }
        Ok(batch.pop())
    }
    fn collect(&self, initial: bool, defer: bool) -> Result<Batch> {
        let mut deferred = Vec::new();
        let mut rows = if let View::Browse(_, _, Some(plan)) = &self.0 {
            if initial {
                return Err("read_only".into());
            }
            plan.delta.take().ok_or("read_only")?
        } else if initial {
            let mut packed = Snapshot::default();
            let collect = |row| {
                packed.push(row);
                Ok(())
            };
            if defer {
                deferred = self.complete()?.snapshot_keys(collect).map_err(code)?;
            } else {
                self.complete()?.visit_rows(collect).map_err(code)?;
            }
            packed.rows
        } else {
            self.complete()?.delta().map_err(code)?
        };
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
        if rows.len() + deferred.len() > MAX_ROWS || bytes > MAX_BYTES {
            return Err("limit".into());
        }
        Ok(Batch {
            deferred,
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
        let ctx = Context::local(revision, now_secs);
        if let View::Browse(_, _, Some(plan)) = &mut self.0 {
            if plan.request != request {
                return Err("read_only".into());
            }
            plan.request.clear();
        }
        let mut result = if req.method == "hello" {
            protocol::hello(self.base(), &req.params).map_err(|e| e.code())?
        } else if let View::Browse(s, history, Some(plan)) = &mut self.0 {
            plan.execute(s, *history, &ctx, &req.method, &req.params)?
        } else if !METHODS.contains(&req.method.as_str()) {
            return Err("unsupported".into());
        } else {
            let method = &req.method;
            let params = &req.params;
            match &mut self.0 {
                View::Complete(s) if is_write(method) => s.apply(&ctx, method, params),
                View::Complete(s) => s.query(&ctx, method, params),
                View::Browse(s, history, ..) if can_browse(method) => {
                    s.query(&ctx, method, params, *history)
                }
                View::Browse(..) => return Err("read_only".into()),
            }
            .map_err(code)?
        };
        // Mark the candidate response only. The adapter discards it unless
        // IndexedDB's transaction complete event confirms the whole batch.
        if is_write(&req.method) || req.method == "operation.get" {
            result["durability"] = json!("local");
        }
        let frame = protocol::success(&req.id, result).to_string();
        if frame.len() >= protocol::MAX_FRAME {
            return Err("limit".into());
        }
        Ok(frame)
    }
}

impl Engine {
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

    fn complete(&self) -> Result<&State> {
        match &self.0 {
            View::Complete(s) => Ok(s),
            View::Browse(..) => Err("read_only".into()),
        }
    }

    fn base(&self) -> Value {
        let (workspace, incarnation, person, device, change_cursor, owner) = match &self.0 {
            View::Complete(s) => (
                s.workspace(),
                s.incarnation(),
                s.person(),
                s.device(),
                s.cursor(),
                s.is_owner(),
            ),
            View::Browse(s, history, ..) => (
                s.workspace(),
                s.incarnation(),
                s.person(),
                s.device(),
                s.cursor(*history),
                s.owner(),
            ),
        };
        let rights = if owner {
            json!(["read", "write", "owner"])
        } else {
            json!(["read", "write"])
        };
        json!({"workspace":workspace,"incarnation":incarnation,"person":person,"device":device,
           "changeCursor":change_cursor,"operations":METHODS,"rights":rights})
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
    fn history_pages_have_checked_positions_and_independent_appends() {
        let item = |n: usize| StorageRow {
            kind: "history".into(),
            id: format!("{n:020}"),
            data: format!(r#"{{"value":"line\n{n}"}}"#).into_bytes(),
        };
        let mut legacy = pack_history((0..64).map(item).collect());
        legacy.extend(pack_history((64..320).map(item).collect()));
        assert_eq!(legacy.len(), 2);
        assert_eq!(unpack_history(legacy).unwrap().len(), 320);
        let mut large = item(0);
        large.data.resize(HISTORY_BYTES - 1, b' ');
        assert_eq!(pack_history(vec![large, item(1)]).len(), 2);
        let mut pages = pack_history((0..514).map(item).collect());
        assert_eq!(pages.len(), 3);
        let last = &pages[2];
        let digest = checksum("ws", "history", &last.id, &last.data);
        assert_eq!(
            history_length("ws", &last.id, &last.data, &digest).unwrap(),
            514
        );
        assert!(history_length("ws", &item(512).id, &last.data, &digest).is_err());
        pages.push(item(514));
        let decoded = unpack_history(pages).unwrap();
        assert_eq!(decoded.len(), 515);
        for (i, row) in decoded.into_iter().enumerate() {
            assert_eq!(row.id, item(i).id);
            assert_eq!(row.data, item(i).data);
        }
        assert!(unpack_history(vec![item(1)]).is_err());
        assert!(unpack_history(vec![item(MAX_HISTORY)]).is_err());
        let mut missing = pack_history((0..514).map(item).collect());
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
