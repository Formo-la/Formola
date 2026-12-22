//! One selection, independent conditional reversals. The locally confirmed
//! receipt and observed event values are the authority for each reversal.
//! No preimage, authority or success flag is taken from a client.
use super::*;

/// Validated address of one conditional reversal. Neither operation is
/// presumed present. Look up both event and receipt for both addresses.
pub struct UndoTarget {
    pub issue: String,
    pub original: String,
    pub op: String,
}

/// Additional dependencies of an original event. The scope is the inverse
/// action for issue.deletePreview, including attached discussions.
#[derive(Default)]
pub struct UndoDependencies {
    pub events: BTreeSet<String>,
    pub scope: Option<&'static str>,
}

impl StorageRow {
    /// Inspect only a trusted, checksum-verified original event row. A
    /// packed receipt must be split into its logical rows first.
    pub fn undo_dependencies(&self) -> Result<UndoDependencies> {
        if self.kind != "event" {
            return Err(Error::storage_error());
        }
        let event: DomainEvent =
            serde_json::from_slice(&self.data).map_err(|_| Error::storage_error())?;
        if self.id != event.op
            || !valid_id(&event.op)
            || event.version != 2
            || !is_write(&event.method)
        {
            return Err(Error::storage_error());
        }
        let mut deps = UndoDependencies::default();
        match event.method.as_str() {
            "issue.update" => {
                let change = event.changes.first().ok_or_else(Error::storage_error)?;
                for (field, tags) in &change.observed {
                    if field != "life" {
                        if tags.len() > 512 || !tags.iter().all(|tag| valid_id(tag)) {
                            return Err(Error::storage_error());
                        }
                        deps.events.extend(tags.iter().cloned());
                    }
                }
            }
            "issue.delete" => deps.scope = Some("restore"),
            "issue.restore" => deps.scope = Some("delete"),
            _ => {}
        }
        Ok(deps)
    }
}

impl Segment {
    /// Validate the request and local identity before requesting dependencies.
    pub fn undo_targets(&self, context: &Context, request: &Value) -> Result<Vec<UndoTarget>> {
        self.0.undo_targets(context, request)
    }

    /// Include metadata, people, each target issue, the requested operation
    /// pairs and all [StorageRow::undo_dependencies] in one checked view.
    /// As for issue.deletePreview, include the complete scope and ancestors.
    pub fn prepare_undo(&self, context: &Context, request: &Value) -> Result<Value> {
        self.0.validate_ops().map_err(|_| Error::storage_error())?;
        if self
            .0
            .issues
            .iter()
            .chain(&self.0.comments)
            .any(|(id, row)| {
                *id != row.id || row.sequence > self.0.head || !valid_id(&row.revision)
            })
        {
            return Err(Error::storage_error());
        }
        self.0.prepare_undo(context, request)
    }
}

impl State {
    /// Prepare the next local commands for one Undo action. Supply the
    /// current incarnation and items with issue, original operation UUID and
    /// fresh op UUID. Missing acknowledgments require reconciliation. Query
    /// again for remaining Trash groups after every committed head change.
    /// Apply commands normally and retain each independent final outcome.
    pub fn prepare_undo(&self, context: &Context, request: &Value) -> Result<Value> {
        let items = self.undo_targets(context, request)?;
        let mut results = Vec::with_capacity(items.len());
        let mut size = 0;
        for UndoTarget {
            issue,
            original,
            op,
        } in items
        {
            let mut result = json!({"issue":issue,"original":original,"op":op});
            match self.inverse(&issue, &original, &op) {
                Ok(command) => result["command"] = command,
                Err(error) => result["error"] = json!(error.code()),
            }
            size += serde_json::to_vec(&result).map_err(|_| INVALID)?.len();
            if size > 255 * 1024 {
                return Err(LIMIT);
            }
            results.push(result);
        }
        let mut response = json!({});
        response["items"] = Value::Array(results);
        Ok(response)
    }

    fn undo_targets(&self, context: &Context, request: &Value) -> Result<Vec<UndoTarget>> {
        self.authorize(context)?;
        if context.source != "person" {
            return Err(DENIED);
        }
        if context.read_only {
            return Err(Error("read_only"));
        }
        closed(request, "incarnation items")?;
        if id(request, "incarnation")? != self.incarnation {
            return Err(STALE);
        }
        let items = request["items"].as_array().ok_or(INVALID)?;
        check((1..=100).contains(&items.len()))?;
        let mut seen = BTreeSet::new();
        let mut operations = BTreeSet::new();
        let mut targets = Vec::with_capacity(items.len());
        for item in items {
            closed(item, "issue original op")?;
            let issue = id(item, "issue")?;
            let original = id(item, "original")?;
            let op = id(item, "op")?;
            check(seen.insert(issue) && operations.insert(original) && operations.insert(op))?;
            targets.push(UndoTarget {
                issue: issue.into(),
                original: original.into(),
                op: op.into(),
            });
        }
        Ok(targets)
    }

    fn inverse(&self, issue: &str, original: &str, op: &str) -> Result<Value> {
        let receipt = self.receipts.get(original).ok_or(Error("unknown"))?;
        if receipt.actor != self.person || receipt.source != "person" {
            return Err(DENIED);
        }
        if self.receipts.contains_key(op) || self.events.contains_key(op) {
            return Err(Error("op_reused"));
        }
        let after = receipt.response();
        check(id(&after, "issue")? == issue)?;
        let record = self.issues.get(issue).ok_or(ABSENT)?;
        record.expect(&after, "revision")?;
        let event = self.events.get(original).ok_or(CONFLICT)?;
        let change = event.changes.first().ok_or(CONFLICT)?;
        check(
            event.actor == self.person
                && event.source == "person"
                && change.kind == "issue"
                && change.id == issue,
        )?;
        // A valid receipt and an independently well-formed event are
        // insufficient if the two describe different commits. Bind the
        // inverse to the local writer, the actual changed fields and their
        // surviving postimages. Missing witnesses require explicit review.
        let sequence = record.sequence.to_string();
        if event.device != self.device
            || after["sequence"].as_str() != Some(sequence.as_str())
            || after["key"] != record.key
        {
            return Err(CONFLICT);
        }
        let witnessed = |change: &Change, row: &Record| {
            change.kind == "issue"
                && change.id == row.id
                && change.key == row.key
                && change.values.iter().all(|(field, value)| {
                    row.fields.get(field).and_then(|tags| tags.get(original)) == Some(value)
                })
        };
        let mut params = json!({"op":op, "issue":issue, "incarnation":self.incarnation, "expected":record.revision});
        let method = match event.method.as_str() {
            "issue.update" => {
                let fields = change
                    .values
                    .keys()
                    .filter(|k| *k != "life")
                    .collect::<Vec<_>>();
                if event.changes.len() != 1
                    || !record.live()
                    || record.deleted()
                    || !witnessed(change, record)
                    || change.values.get("life") != Some(&json!("live"))
                    || after["changed"] != json!(fields)
                {
                    return Err(CONFLICT);
                }
                let mut patch = json!({});
                for field in fields {
                    let witnesses = change.observed.get(field).ok_or(CONFLICT)?;
                    // A checkpoint or purge may have removed the preimage.
                    // Reversing a resolved conflict would invent a winner.
                    let mut previous = None;
                    for tag in witnesses {
                        let value = self
                            .events
                            .get(tag)
                            .and_then(|e| {
                                e.changes
                                    .iter()
                                    .find(|c| c.kind == "issue" && c.id == issue)
                            })
                            .and_then(|c| c.values.get(field))
                            .ok_or(CONFLICT)?;
                        if previous.is_some_and(|old| old != value) {
                            return Err(CONFLICT);
                        }
                        previous = Some(value);
                    }
                    patch[field] = previous.ok_or(CONFLICT)?.clone();
                }
                params["patch"] = patch;
                self.update_issue(&params, record, false)?;
                "issue.update"
            }
            "issue.delete" | "issue.restore" => {
                let (method, action) = if event.method == "issue.delete" {
                    ("issue.restore", "restore")
                } else {
                    ("issue.delete", "delete")
                };
                let (members, digest) = self.scope(record, action)?;
                if after["changed"] != json!(["life"]) {
                    return Err(CONFLICT);
                }
                // The reducer admits at most 64 changes and names each target once.
                let mut remaining = event.changes.iter().collect::<Vec<_>>();
                // A new child, independently changed sibling, different
                // cascade or intervening discussion needs a new review.
                for (kind, row) in members {
                    if kind == "issue" {
                        let expected = if row.id == issue {
                            record.revision.clone()
                        } else {
                            derive_id(&record.revision, &row.id)
                        };
                        let found = remaining.iter().position(|c| c.id == row.id);
                        let effect = remaining.swap_remove(found.ok_or(STALE)?);
                        if row.revision != expected
                            || row.disputed("life")
                            || row.sequence != record.sequence
                        {
                            return Err(STALE);
                        }
                        if effect.values.len() != 1
                            || !effect.values.contains_key("life")
                            || !witnessed(effect, row)
                        {
                            return Err(CONFLICT);
                        }
                    } else if row.sequence > record.sequence {
                        return Err(STALE);
                    }
                }
                if !remaining.is_empty() {
                    return Err(STALE);
                }
                params["viewSequence"] = json!(self.head.to_string());
                params["scopeDigest"] = json!(digest);
                self.trash(&params, record, method)?;
                method
            }
            _ => return Err(Error("unsupported")),
        };
        Ok(json!({"method":method,"params":params}))
    }
}
