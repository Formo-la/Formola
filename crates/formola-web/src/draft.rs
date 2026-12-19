//! Private ABI. Call only inside the trusted host's generation-checked
//! recovery transaction. This interface cannot issue workspace writes.
use super::*;
use formola_core::draft::{Evidence, transition};

#[wasm_bindgen]
pub struct DraftReply {
    view: Value,
    checkpoint: Option<Vec<u8>>,
}

#[wasm_bindgen]
impl DraftReply {
    pub fn view(&self) -> String {
        self.view.to_string()
    }
    pub fn take(&mut self) -> Option<Vec<u8>> {
        self.checkpoint.take()
    }
}

/// Receipt bytes have already passed the same keyed checksum as hydration.
/// Format 2 may pack an event after the first LF in the receipt row.
#[wasm_bindgen]
pub fn edit_draft(
    command: &[u8],
    previous: Option<Vec<u8>>,
    fresh: &str,
    owner: &str,
    issue: &str,
    receipt: Option<Vec<u8>>,
) -> Result<DraftReply> {
    let request = protocol::decode(command).map_err(|e| e.code())?;
    let owner = serde_json::from_str(owner).map_err(|_| "storage")?;
    let issue = serde_json::from_str(issue).map_err(|_| "storage")?;
    let evidence = Evidence {
        owner: &owner,
        issue: &issue,
        receipt: receipt
            .as_deref()
            .and_then(|row| row.split(|b| *b == b'\n').next()),
    };
    let (view, checkpoint) =
        transition(&request, previous.as_deref(), fresh, evidence).map_err(code)?;
    Ok(DraftReply { view, checkpoint })
}

#[wasm_bindgen]
pub fn settled_draft(
    bytes: &[u8],
    workspace: &str,
    incarnation: &str,
    issue: &str,
) -> Result<bool> {
    formola_core::draft::settled_draft(bytes, workspace, incarnation, issue).map_err(code)
}

#[wasm_bindgen]
impl Engine {
    /// Materialize verified local history only for an explicit review.
    pub fn draft_history(&self, command: &[u8], checkpoint: Option<Vec<u8>>) -> Result<String> {
        let request = protocol::decode(command).map_err(|e| e.code())?;
        Ok(self
            .complete()?
            .draft_history(&Context::local("", 0), &request, checkpoint.as_deref())
            .map_err(code)?
            .to_string())
    }
}
