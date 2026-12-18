//! Browser ABI over the same local command engine and row codec as SQLite.
//!
//! Generated objects are owned by the trusted browser adapter. A handle is a
//! disposable projection of one IndexedDB generation, never commit evidence.
//! Drop it on any abort. A new origin or untrusted import must not call
//! `hydrate` with arbitrary records. Use `import_jsonl` instead.
#![forbid(unsafe_code)]

use formola_core::{Context, METHODS, State, StorageRow, is_write};
use formola_protocol as protocol;
use serde_json::{Value, json};
use wasm_bindgen::prelude::*;

const MAX_ROWS: usize = 100_000;
const MAX_BYTES: usize = 64 << 20;
type Result<T> = std::result::Result<T, String>;

fn code(error: formola_core::Error) -> String {
    error.code().into()
}

/// Keep the common protocol's recovery and retry policy, even on a browser.
#[wasm_bindgen]
pub fn fault(code: &str, unknown: bool) -> String {
    protocol::failure(Value::Null, code, unknown)["error"].to_string()
}

/// Opaque durable records, loaded only from the selected origin store.
/// All row buffers transfer by value. Never send internal rows to a peer.
#[wasm_bindgen]
#[derive(Default)]
pub struct Batch {
    rows: Vec<StorageRow>,
    bytes: usize,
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

    pub fn pop(&mut self) -> Option<Row> {
        self.rows.pop().map(Row)
    }

    pub fn hydrate(self, workspace: &str, incarnation: &str, head: &str) -> Result<Engine> {
        let state = State::hydrate(self.rows).map_err(|_| "storage")?;
        if state.workspace() != workspace
            || state.incarnation() != incarnation
            || state.head().to_string() != head
        {
            return Err("storage".into());
        }
        Ok(Engine(state))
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
    pub fn take(self) -> Vec<u8> {
        self.0.data
    }
}

#[wasm_bindgen]
pub struct Engine(State);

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
            .map(Self)
            .map_err(code)
    }

    pub fn sample(
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
    ) -> Result<Engine> {
        State::sample(workspace, person, device, incarnation)
            .map(Self)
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
        Ok(Self(state))
    }

    pub fn export_jsonl(&self) -> Result<Vec<u8>> {
        let mut bytes = Vec::new();
        self.0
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
        let result = self.0.query(&ctx, &req.method, &req.params).map_err(code)?;
        let frame = protocol::success(&req.id, result).to_string();
        if frame.len() >= protocol::MAX_FRAME {
            return Err("limit".into());
        }
        Ok(frame)
    }

    pub fn current(&self, workspace: &str, incarnation: &str, head: &str) -> bool {
        self.0.workspace() == workspace
            && self.0.incarnation() == incarnation
            && self.head() == head
    }

    pub fn name(&self) -> String {
        self.0.name().to_owned()
    }
    pub fn prefix(&self) -> String {
        self.0.prefix().to_owned()
    }
    pub fn head(&self) -> String {
        self.0.head().to_string()
    }
    pub fn is_sample(&self) -> bool {
        self.0.is_sample()
    }

    pub fn batch(&self, initial: bool) -> Result<Batch> {
        let rows = if initial {
            self.0.snapshot()
        } else {
            self.0.delta()
        }
        .map_err(code)?;
        let mut bytes = 0usize;
        for row in &rows {
            bytes = bytes.checked_add(row.data.len()).ok_or("limit")?;
        }
        if rows.len() > MAX_ROWS || bytes > MAX_BYTES {
            return Err("limit".into());
        }
        Ok(Batch { rows, bytes })
    }

    /// A transaction-local candidate only. Do not return to a caller until
    /// the browser's transaction complete event. Discard on any error.
    pub fn execute(&mut self, request: &[u8], revision: &str, now_secs: u64) -> Result<String> {
        let req = protocol::decode(request)
            .and_then(protocol::request)
            .map_err(|e| e.code())?;
        let ctx = Context::local(revision, now_secs);
        let mut result = if req.method == "hello" {
            protocol::hello(self.base(), &req.params).map_err(|e| e.code())?
        } else if !METHODS.contains(&req.method.as_str()) {
            return Err("unsupported".into());
        } else if is_write(&req.method) {
            self.0.apply(&ctx, &req.method, &req.params).map_err(code)?
        } else {
            self.0.query(&ctx, &req.method, &req.params).map_err(code)?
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
    fn base(&self) -> Value {
        let s = &self.0;
        let rights = if s.is_owner() {
            json!(["read", "write", "owner"])
        } else {
            json!(["read", "write"])
        };
        json!({"workspace":s.workspace(),"incarnation":s.incarnation(),"person":s.person(),"device":s.device(),
           "changeCursor":s.cursor(),"operations":METHODS,"rights":rights})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let mut reopened = engine
            .batch(true)
            .unwrap()
            .hydrate(ws, incarnation, &engine.head())
            .unwrap();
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
