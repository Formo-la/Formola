//! A single reducer for a checked local generation and the independently
//! authenticated accepted base. The storage host supplies records, never
//! decisions. A segment has no conversion to a workspace or checkpoint.
use super::*;

type Delta = (Segment, Vec<StorageRow>, Vec<String>);
type Keys = BTreeSet<(&'static str, String)>;

impl Segment {
    /// Replay one authenticated page in order. Supply local metadata and all
    /// people, then exact checked lookups in the same snapshot. None means a
    /// global dependency requires State::replay on the complete snapshot.
    pub fn replay_page(
        roots: Vec<StorageRow>,
        contexts: &[Context],
        events: &[DomainEvent],
        history_len: usize,
        mut lookup: impl FnMut(&str, &str) -> Result<Option<StorageRow>>,
    ) -> Result<Option<Delta>> {
        check((1..=64).contains(&events.len()) && contexts.len() == events.len())?;
        check(
            roots
                .iter()
                .all(|r| matches!(r.kind.as_str(), "local" | "person")),
        )?;
        let mut state = State::decode_rows(roots)?;
        if state.sample || !state.shared {
            return Err(DENIED);
        }
        let mut todo = Keys::new();
        let mut seen = Keys::new();
        let mut status = BTreeSet::new();
        for e in events {
            // A change to cycle boundaries may require a witness anywhere in
            // the workspace, including hidden assignments on deleted issues.
            if e.method == "workspace.update"
                && e.changes.iter().any(|c| c.values.contains_key("cycles"))
            {
                return Ok(None);
            }
            if e.changes.len() > 64 {
                return Err(LIMIT);
            }
            todo.insert(("event", e.op.clone()));
            for c in &e.changes {
                match c.kind.as_str() {
                    "issue" => {
                        todo.insert(("issue", c.id.clone()));
                        if c.values.contains_key("status") {
                            status.insert(c.id.as_str());
                        }
                        if let Some(parent) =
                            c.values.get("placement").and_then(|p| p["parent"].as_str())
                        {
                            todo.insert(("issue", parent.into()));
                        }
                    }
                    "comment" => {
                        todo.insert(("comment", c.id.clone()));
                        if let Some(parent) = &c.reply_to {
                            todo.insert(("comment", parent.clone()));
                        }
                    }
                    _ => {}
                }
                if matches!(e.method.as_str(), "issue.create" | "comment.create") {
                    // IDs share a namespace across kinds, even after retirement.
                    for kind in ["issue", "comment", "retired"] {
                        todo.insert((kind, c.id.clone()));
                    }
                }
            }
        }
        let mut bytes = 0usize;
        while let Some((kind, id)) = todo.pop_first() {
            if !seen.insert((kind, id.clone())) {
                continue;
            }
            if seen.len() > 4096 {
                return Ok(None);
            }
            let Some(row) = lookup(kind, &id)? else {
                if kind == "issue" {
                    todo.insert(("retired", id));
                }
                continue;
            };
            check(row.kind == kind && row.id == id)?;
            bytes = bytes.checked_add(row.data.len()).ok_or(LIMIT)?;
            if bytes > 32 * 1024 * 1024 {
                return Ok(None);
            }
            match kind {
                "event" => {
                    state.events.insert(id, decode(&row)?);
                }
                "retired" => {
                    state.retired.insert(id, decode(&row)?);
                }
                "issue" => {
                    let issue: Record = decode(&row)?;
                    if let Some(tags) = issue.fields.get("placement") {
                        for parent in tags.values().filter_map(|v| v["parent"].as_str()) {
                            todo.insert(("issue", parent.into()));
                        }
                    }
                    // Status arbitration needs the original event source for
                    // every surviving tag, including concurrent GitHub writes.
                    if status.contains(id.as_str())
                        && let Some(tags) = issue.fields.get("status")
                    {
                        todo.extend(tags.keys().map(|tag| ("event", tag.clone())));
                    }
                    state.issues.insert(id, issue);
                }
                "comment" => {
                    let comment: Record = decode(&row)?;
                    todo.insert(("issue", comment.issue.clone()));
                    if let Some(parent) = &comment.reply_to {
                        todo.insert(("comment", parent.clone()));
                    }
                    state.comments.insert(id, comment);
                }
                _ => return Err(INVALID),
            }
        }
        state.validate().map_err(|_| Error::storage_error())?;
        let before = state.deleted_ops();
        let mut dirty = BTreeSet::new();
        for (ctx, e) in contexts.iter().zip(events) {
            if !state.events.contains_key(&e.op) {
                // Consumed seed tags can require a witness in an earlier
                // operation. Do not decide absence from a partial event log.
                for c in &e.changes {
                    for (field, tags) in &c.observed {
                        let values = state
                            .lookup(&c.kind, &c.id)
                            .and_then(|r| r.fields.get(field));
                        let missing = tags
                            .iter()
                            .filter(|tag| values.is_none_or(|v| !v.contains_key(tag.as_str())))
                            .collect::<Vec<_>>();
                        if missing.is_empty() {
                            continue;
                        }
                        // First try the original producer and the surviving
                        // alternatives. A one-step concurrent edit of a
                        // checkpoint seed is witnessed by the new candidate.
                        let candidates = values
                            .into_iter()
                            .flat_map(|v| v.keys())
                            .chain(missing.iter().copied())
                            .cloned()
                            .collect::<BTreeSet<_>>();
                        for op in candidates {
                            if state.events.contains_key(&op) || !seen.insert(("event", op.clone()))
                            {
                                continue;
                            }
                            if seen.len() > 4096 {
                                return Ok(None);
                            }
                            if let Some(row) = lookup("event", &op)? {
                                check(row.kind == "event" && row.id == op)?;
                                bytes = bytes.checked_add(row.data.len()).ok_or(LIMIT)?;
                                if bytes > 32 * 1024 * 1024 {
                                    return Ok(None);
                                }
                                state.events.insert(op, decode(&row)?);
                            }
                        }
                        if missing
                            .iter()
                            .any(|tag| !state.historical_witness(c, field, tag))
                        {
                            return Ok(None);
                        }
                    }
                }
            }
            state.replay(ctx, e)?;
            dirty.append(&mut state.dirty);
        }
        state.validate()?;
        state.dirty = dirty;
        let mut rows = state.delta()?;
        for row in &mut rows {
            if row.kind == "history" {
                let pos = history_len
                    .checked_add(row.id.parse::<usize>().map_err(|_| INVALID)?)
                    .ok_or(LIMIT)?;
                row.id = format!("{pos:020}");
            }
        }
        Ok(Some((Self(state), rows, before)))
    }

    /// Deletion observations for just the replayed closure.
    pub fn deleted_ops(&self) -> Vec<String> {
        self.0.deleted_ops()
    }
}

fn decode<T: serde::de::DeserializeOwned>(row: &StorageRow) -> Result<T> {
    serde_json::from_slice(&row.data).map_err(|_| Error::storage_error())
}
