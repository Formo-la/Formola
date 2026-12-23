//! Reuse the ordinary read-set machinery for trusted local review actions.
//! The second phase follows only witnesses from verified original events.
use super::*;

pub(crate) enum Review {
    Copy(String, bool),
    Pending,
    Undo(Vec<u8>),
}

#[wasm_bindgen]
impl Directory {
    pub fn recent(&self, issue: &str) -> Vec<u32> {
        let mut pages = Vec::new();
        if let Some(item) = self.items.get(issue) {
            pages.push(u32::from(item.history.len() >= 100));
            for &(end, _) in item.history.iter().rev() {
                if pages.len() == 1 || pages.last() != Some(&(end as u32)) {
                    pages.push(end as u32)
                }
            }
        }
        pages
    }

    pub fn review(&mut self, local: &Batch, kind: &str, request: &[u8]) -> Result<Option<String>> {
        self.live_index()?;
        self.pending = None;
        let mut plan = Plan::default();
        let mut keys = BTreeSet::new();
        let value = protocol::decode(request).map_err(|e| e.code())?;
        let offsets;
        let targets;
        match kind {
            "history" => {
                keys.insert(("issue", value["issue"].as_str().ok_or("invalid")?));
            }
            "copy" => {
                let id = value["issue"].as_str().ok_or("invalid")?;
                let mut members = vec![id];
                members.extend(self.index.children(id));
                self.paths(&mut keys, members);
                if !value["historyLimit"].is_null()
                    && let Some(item) = self.items.get(id)
                {
                    // Older derived pages kept only 100 offsets. If the
                    // truncation witness is ambiguous use the full reader.
                    if item.history.len() == 100 {
                        return Ok(None);
                    }
                    plan.detail = item.history.clone();
                    offsets = item
                        .history
                        .iter()
                        .map(|(end, _)| format!("{:020}", end - 1))
                        .collect::<Vec<_>>();
                    keys.extend(offsets.iter().map(|k| ("history", k.as_str())));
                }
                plan.review = Some(Review::Copy(id.into(), !value["historyLimit"].is_null()));
            }
            "undo" => {
                targets = header(local)?
                    .undo_targets(&Context::local("", 0), &value)
                    .map_err(code)?;
                for target in &targets {
                    for id in [&target.original, &target.op] {
                        keys.insert(("event", id.as_str()));
                        keys.insert(("receipt", id.as_str()));
                    }
                }
                plan.review = Some(Review::Pending);
                plan.request = request.to_vec();
            }
            _ => return Err("invalid".into()),
        }
        let encoded = Self::encode(&keys)?;
        self.stage(plan, encoded)
    }

    pub fn witnesses(&mut self, batch: &mut Batch) -> Result<Option<String>> {
        let mut plan = self.pending.take().ok_or("storage")?;
        if !matches!(plan.review, Some(Review::Pending)) {
            return Err("storage".into());
        }
        let request = std::mem::take(&mut plan.request);
        let value = protocol::decode(&request).map_err(|e| e.code())?;
        let targets = header(batch)?
            .undo_targets(&Context::local("", 0), &value)
            .map_err(code)?;
        batch.unpack_operations();
        let mut events = BTreeSet::new();
        let mut keys = BTreeSet::new();
        let mut members = Vec::new();
        for target in &targets {
            let id = target.issue.as_str();
            members.push(id);
            if let Some(event) = batch
                .rows
                .iter()
                .find(|r| r.kind == "event" && r.id == target.original)
            {
                let deps = event.undo_dependencies().map_err(code)?;
                events.extend(deps.events);
                if events.len() > MAX_ROWS {
                    return Err("limit".into());
                }
                if let Some(scope) = deps.scope {
                    for member in self.scope(id, scope == "restore", true) {
                        members.push(member);
                        if let Some(item) = self.items.get(member) {
                            keys.extend(item.comments.iter().map(|c| ("comment", c.as_str())));
                        }
                    }
                }
            }
        }
        self.paths(&mut keys, members);
        for op in &events {
            if !targets.iter().any(|t| t.original == *op || t.op == *op) {
                keys.insert(("event", op.as_str()));
                keys.insert(("receipt", op.as_str()));
            }
        }
        plan.review = Some(Review::Undo(request));
        let encoded = Self::encode(&keys)?;
        self.stage(plan, encoded)
    }
}
