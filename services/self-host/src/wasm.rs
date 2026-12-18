//! The Worker supplies a capability restricted to this object's current SQL transaction.
use super::*;
use js_sys::{Function, Uint8Array};
use wasm_bindgen::prelude::*;
struct JsDb(Function);
impl JsDb {
    fn call(&self, op: &str, k: &str, v: JsValue) -> Result<JsValue> {
        self.0
            .call3(&JsValue::UNDEFINED, &op.into(), &k.into(), &v)
            .map_err(|_| Storage)
    }
}
impl Records for JsDb {
    fn get(&self, k: &str) -> Result<Option<Vec<u8>>> {
        let bytes = self.call("get", k, JsValue::NULL)?;
        Ok(if bytes.is_null() {
            None
        } else {
            Some(Uint8Array::new(&bytes).to_vec())
        })
    }
    fn set(&self, k: &str, v: &[u8]) -> Result<()> {
        self.call("set", k, Uint8Array::from(v).into())?;
        Ok(())
    }
    fn delete(&self, k: &str) -> Result<()> {
        self.call("delete", k, JsValue::NULL)?;
        Ok(())
    }
    fn clean(&self, k: &str) -> Result<u32> {
        self.call("clean", k, JsValue::NULL)?
            .as_f64()
            .map(|n| n as u32)
            .ok_or(Storage)
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    handle: String,
    alias: String,
    digest: String,
    now: u64,
    initialize: bool,
    recovery: bool,
    admitted: Vec<String>,
}
#[wasm_bindgen]
pub fn execute(op: &str, b: &[u8], identity: &str, records: Function) -> Vec<u8> {
    let result = (|| {
        if op == "capabilities" && b.is_empty() {
            return capabilities(true);
        }
        let i: Identity = serde_json::from_str(identity).map_err(|_| Denied)?;
        let p = parse(op, b)?;
        if i.handle != p.handle() || i.admitted.is_empty() {
            return Err(Denied);
        }
        handle(
            &JsDb(records),
            op,
            p,
            Auth {
                alias: &i.alias,
                digest: &i.digest,
                now: i.now,
                initialize: i.initialize,
                recovery: i.recovery,
                admitted: &i.admitted,
            },
        )
    })();
    // Host must throw inside transactionSync for every non-200 status.
    let (status, body) = match result {
        Ok(bytes) => (200u16, bytes),
        Err(e) => (e.status().0, e.body()),
    };
    let mut out = status.to_be_bytes().to_vec();
    out.extend(body);
    out
}

// Called only after the policy adapter verifies the current role and consent.
// The caller must roll back the entire SQL transaction on failure or delay.
#[wasm_bindgen]
pub fn debit(
    slot: &str,
    op: &str,
    removed: u32,
    now: u32,
    records: Function,
) -> std::result::Result<u32, JsValue> {
    let db = JsDb(records);
    let failure = || JsValue::from_str("quota unavailable");
    let mut state = load_state(&db)
        .map_err(|_| failure())?
        .ok_or_else(failure)?;
    if removed > 512 || state.pending.is_some() || state.retired {
        return Err(failure());
    }
    match state.budgets.admit(slot, op, removed, now.into()) {
        Ok(()) => {
            save(&db, "state", &state).map_err(|_| failure())?;
            Ok(0)
        }
        Err(Fault::Rate(delay)) => Ok(delay as u32),
        Err(_) => Err(failure()),
    }
}
