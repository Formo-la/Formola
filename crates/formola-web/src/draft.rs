//! Private ABI. Call only inside the trusted host's generation-checked
//! recovery transaction. This interface cannot issue workspace writes.
use super::*;
use formola_core::draft::{self, Evidence, ReviewRanges, transition};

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
    let owner = serde_json::from_slice(owner.as_bytes()).map_err(|_| "storage")?;
    let issue = serde_json::from_slice(issue.as_bytes()).map_err(|_| "storage")?;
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

/// Whether to look up the issue before this command's transaction.
#[wasm_bindgen]
pub fn draft_needs_issue(command: &[u8]) -> Result<bool> {
    let request = protocol::decode(command).map_err(|e| e.code())?;
    Ok(draft::needs_issue(&request))
}

/// What stays of an entry with nothing left to save. Nothing while it has.
#[wasm_bindgen]
pub fn finished_draft(bytes: &[u8], owner: &str, issue: &str) -> Result<Option<Vec<u8>>> {
    let owner = serde_json::from_slice(owner.as_bytes()).map_err(|_| "storage")?;
    draft::finished(bytes, &owner, issue).map_err(code)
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

// One review owns one IndexedDB snapshot. Missing witnesses are distinct
// from unrequested operations. Keep absolute positions across packed pages,
// since two changes to an issue can have unrelated operations between them.
#[wasm_bindgen]
pub struct Journal {
    command: Value,
    ranges: ReviewRanges,
    checkpoint: Option<Vec<u8>>,
    history: Vec<(usize, StorageRow)>,
    // The key already stores the operation ID. Retain only the event's
    // UTF-8 payload. An empty value records a completed lookup with no row.
    events: std::collections::BTreeMap<String, String>,
    earlier: bool,
    wanted: Vec<String>,
    bytes: usize,
}
fn copy_row(r: &StorageRow) -> StorageRow {
    StorageRow {
        kind: r.kind.clone(),
        id: r.id.clone(),
        data: r.data.clone(),
    }
}
#[wasm_bindgen]
impl Journal {
    #[wasm_bindgen(constructor)]
    pub fn new(command: &[u8], checkpoint: Option<Vec<u8>>, earlier: bool) -> Result<Journal> {
        Ok(Self {
            command: protocol::decode(command).map_err(|e| e.code())?,
            ranges: checkpoint
                .as_deref()
                .map(ReviewRanges::from_checkpoint)
                .transpose()
                .map_err(code)?
                .unwrap_or_default(),
            checkpoint,
            earlier,
            history: Vec::new(),
            events: Default::default(),
            wanted: Vec::new(),
            bytes: 0,
        })
    }

    /// Pages arrive newest first. The directory supplies recent positions.
    /// Older groups can cross the truncation witness, requiring a reverse seek.
    pub fn page(&mut self, page: Batch) -> Result<()> {
        for row in page.rows {
            let end = history_end(&row.id)?;
            let n = row.data.split(|b| *b == b'\n').count();
            if n > HISTORY_PAGE || n > end || row.kind != "history" {
                return Err("storage".into());
            }
            for (i, part) in row.data.rsplit(|b| *b == b'\n').enumerate() {
                let index = end - 1 - i;
                let entry = StorageRow {
                    kind: "history".into(),
                    id: format!("{index:020}"),
                    data: part.to_vec(),
                };
                let (matches, op) = self
                    .ranges
                    .select(&entry, self.command["issue"].as_str().ok_or("invalid")?)
                    .map_err(code)?;
                if !matches {
                    continue;
                }
                if let Some(op) = op
                    && !self.events.contains_key(&op)
                    && !self.wanted.contains(&op)
                {
                    self.wanted.push(op);
                }
                if self.history.last().is_some_and(|(pos, _)| *pos <= index) {
                    return Err("storage".into());
                }
                self.charge(entry.data.len())?;
                self.history.push((index, entry));
            }
        }
        Ok(())
    }

    pub fn exhaust(&mut self) {
        self.earlier = false;
    }

    pub fn wanted(&self) -> Vec<String> {
        self.wanted.iter().take(32).cloned().collect()
    }

    pub fn accept(&mut self, mut batch: Batch) -> Result<()> {
        batch.unpack_operations();
        for id in self.wanted.drain(..self.wanted.len().min(32)) {
            self.events.insert(id, String::new());
        }
        for r in batch.rows {
            if r.kind == "event" {
                self.charge(r.data.len())?;
                let slot = self.events.get_mut(&r.id).ok_or("storage")?;
                if !slot.is_empty() || r.data.is_empty() {
                    return Err("storage".into());
                }
                *slot = String::from_utf8(r.data).map_err(|_| "storage")?;
            }
        }
        Ok(())
    }

    pub fn inspect(&mut self, handle: &Engine) -> Result<Option<String>> {
        if !self.wanted.is_empty() {
            return Ok(None);
        }
        let ctx = Context::local("", 0);
        let checkpoint = self.checkpoint.as_deref();
        let mut rewind = false;
        let result = match &handle.0 {
            View::Complete(state) => state.draft_history(&ctx, &self.command, checkpoint),
            View::Browse(segment, ..) => segment.draft_history(
                &ctx,
                &self.command,
                checkpoint,
                |before| {
                    let n = self.history.partition_point(|(pos, _)| *pos >= before);
                    let row = self.history.get(n);
                    rewind |= row.is_none() && self.earlier;
                    Ok(row.map(|(_, r)| copy_row(r)))
                },
                |op| {
                    if let Some(witness) = self.events.get(op) {
                        return Ok((!witness.is_empty()).then(|| StorageRow {
                            kind: "event".into(),
                            id: op.to_owned(),
                            data: witness.as_bytes().to_vec(),
                        }));
                    }
                    if !self.wanted.iter().any(|s| s == op) {
                        self.wanted.push(op.into())
                    }
                    Ok(None)
                },
            ),
        };
        if rewind || !self.wanted.is_empty() {
            return Ok(None);
        }
        Ok(Some(result.map_err(code)?.to_string()))
    }
}

impl Journal {
    fn charge(&mut self, n: usize) -> Result<()> {
        self.bytes = self
            .bytes
            .checked_add(n)
            .filter(|v| *v <= MAX_BYTES)
            .ok_or("limit")?;
        Ok(())
    }
}
