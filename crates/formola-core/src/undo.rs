//! One selection, independent conditional reversals. The locally confirmed
//! receipt and observed event values are the authority for each reversal.
//! No preimage, authority or success flag is taken from a client.
use super::*;

impl State {
    /// Prepare the next local commands for one Undo action. Supply the
    /// current incarnation and items with issue, original operation UUID and
    /// fresh op UUID. Missing acknowledgments require reconciliation. Query
    /// again for remaining Trash groups after every committed head change.
    /// Apply commands normally and retain each independent final outcome.
    pub fn prepare_undo(&self, context: &Context, request: &Value) -> Result<Value> {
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
        let mut results = Vec::with_capacity(items.len());
        let mut size = 0;
        for item in items {
            closed(item, "issue original op")?;
            let issue = id(item, "issue")?;
            let original = id(item, "original")?;
            let op = id(item, "op")?;
            check(seen.insert(issue) && operations.insert(original) && operations.insert(op))?;
            let mut result = item.clone();
            match self.inverse(issue, original, op) {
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
        let mut params = json!({"op":op, "issue":issue, "incarnation":self.incarnation, "expected":record.revision});
        let method = match event.method.as_str() {
            "issue.update" => {
                if event.changes.len() != 1 || !record.live() || record.deleted() {
                    return Err(CONFLICT);
                }
                let mut patch = json!({});
                for field in change.values.keys().filter(|k| *k != "life") {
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
                let mut remaining = event
                    .changes
                    .iter()
                    .map(|c| c.id.as_str())
                    .collect::<BTreeSet<_>>();
                // A new child, independently changed sibling, different
                // cascade or intervening discussion needs a new review.
                for (kind, row) in members {
                    if kind == "issue" {
                        let expected = if row.id == issue {
                            record.revision.clone()
                        } else {
                            derive_id(&record.revision, &row.id)
                        };
                        if !remaining.remove(row.id.as_str())
                            || row.revision != expected
                            || row.disputed("life")
                            || row.sequence != record.sequence
                        {
                            return Err(STALE);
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
