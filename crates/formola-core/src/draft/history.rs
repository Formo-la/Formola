//! Verify edit groups against original history rows and events in one snapshot.
use super::*;
use std::borrow::Cow;

// Both hosts use the same reverse cursor. Use absolute append positions so
// filtering by issue cannot stitch together nonadjacent transactions. A
// failed witness can resume immediately before the proposed end of a group.
type Previous<'a> = dyn FnMut(&str, usize) -> Result<Option<(usize, Cow<'a, History>)>> + 'a;
type Event<'a> = dyn FnMut(&str) -> Result<Option<Cow<'a, DomainEvent>>> + 'a;
struct Journal<'a> {
    previous: &'a mut Previous<'a>,
    event: &'a mut Event<'a>,
}

impl Segment {
    /// Review draft history from a single checked snapshot. Supply metadata
    /// and the issue in this segment. Return the last history row of this
    /// issue strictly before the supplied *absolute* row number (initially
    /// usize::MAX), or None at the start. Return original events by op.
    /// Check row digests before returning data. Do not convert I/O failures
    /// to absent witnesses. Neither callback may change the snapshot.
    pub fn draft_history(
        &self,
        context: &Context,
        command: &Value,
        checkpoint: Option<&[u8]>,
        mut previous: impl FnMut(usize) -> Result<Option<StorageRow>>,
        mut event: impl FnMut(&str) -> Result<Option<StorageRow>>,
    ) -> Result<Value> {
        let corrupt = Error::storage_error();
        self.0.review(
            context,
            command,
            checkpoint,
            Journal {
                previous: &mut |issue, before| {
                    let Some(r) = previous(before)? else {
                        return Ok(None);
                    };
                    let i: usize = r.id.parse().map_err(|_| corrupt)?;
                    let h: History = serde_json::from_slice(&r.data).map_err(|_| corrupt)?;
                    if r.kind != "history"
                        || i >= before
                        || r.id != format!("{i:020}")
                        || h.issue.as_deref() != Some(issue)
                        || !valid_id(&h.op)
                        || !valid_id(&h.revision)
                        || !h
                            .sequence
                            .parse::<u64>()
                            .is_ok_and(|n| (1..=self.0.head).contains(&n))
                    {
                        return Err(corrupt);
                    }
                    Ok(Some((i, Cow::Owned(h))))
                },
                event: &mut |op| {
                    let Some(r) = event(op)? else { return Ok(None) };
                    let e: DomainEvent = serde_json::from_slice(&r.data).map_err(|_| corrupt)?;
                    if r.kind != "event"
                        || r.id != op
                        || e.op != op
                        || e.workspace != self.0.workspace
                        || e.version != 2
                        || !is_write(&e.method)
                    {
                        return Err(corrupt);
                    }
                    Ok(Some(Cow::Owned(e)))
                },
            },
        )
    }
}

impl State {
    // A private range is a hint about editing intent only. Recheck every
    // position against local history and the original device's events. Hold
    // one entry at a time, even for a long run of adjacent edits.
    fn witnessed_group<'a>(
        &self,
        record: &Record,
        last: usize,
        range: &Value,
        journal: &mut Journal<'a>,
        mut h: Cow<'a, History>,
    ) -> Result<Option<(usize, Value)>> {
        let issue = record.id.as_str();
        let key = text(range, "field")?;
        let first = decimal(range, "firstSequence")?;
        let end = decimal(range, "sequence")?;
        let mut position = last;
        let mut group = range.clone();
        for sequence in (first..=end).rev() {
            if h.kind != "issue"
                || h.target != issue
                || h.issue.as_deref() != Some(issue)
                || h.actor != self.person
                || h.source != "person"
                || h.ordinal != "0"
                || h.changed.as_ref() != [key]
                || h.sequence != sequence.to_string()
                || (sequence == first && h.op != range["firstOp"])
            {
                return Ok(None);
            }
            let Some(e) = (journal.event)(&h.op)? else {
                return Ok(None);
            };
            if e.actor != self.person
                || e.device != self.device
                || e.source != "person"
                || e.method != "issue.update"
                || e.changes.len() != 1
                || e.changes[0].id != issue
                || e.changes[0].kind != "issue"
            {
                return Ok(None);
            }
            let change = &e.changes[0];
            let Some(value) = change.values.get(key).and_then(Value::as_str) else {
                return Ok(None);
            };
            // Only a single text update can belong to this range. Old
            // candidates can have been superseded. If the tag survives,
            // its value must still agree with the stored event.
            let survivor = record.fields.get(key).and_then(|tags| tags.get(&h.op));
            if change.key != record.key
                || change.values.len() != 2
                || change.values.get("life").and_then(Value::as_str) != Some("live")
                || survivor.is_some_and(|v| v != value)
                || (h.revision == record.revision
                    && (record.sequence != sequence || survivor.is_none()))
            {
                return Ok(None);
            }
            if sequence == end {
                group["after"] = json!(value);
            }
            if sequence == first {
                let Some(tags) = change.observed.get(key) else {
                    return Ok(None);
                };
                let mut before = None;
                for tag in tags {
                    let Some(source) = (journal.event)(tag)? else {
                        return Ok(None);
                    };
                    let Some(stored) = source
                        .changes
                        .iter()
                        .find(|c| c.kind == "issue" && c.id == issue && c.key == record.key)
                        .and_then(|c| c.values.get(key))
                        .and_then(Value::as_str)
                    else {
                        return Ok(None);
                    };
                    if before.as_deref().is_some_and(|v| v != stored) {
                        return Ok(None);
                    }
                    before.get_or_insert_with(|| stored.to_owned());
                }
                let Some(before) = before else {
                    return Ok(None);
                };
                group["before"] = Value::String(before);
                return Ok(Some((position, group)));
            }
            let Some((prev, entry)) = (journal.previous)(issue, position)? else {
                return Ok(None);
            };
            if prev + 1 != position {
                return Ok(None);
            }
            if !change
                .observed
                .get(key)
                .is_some_and(|tags| tags.as_ref() == [entry.op.as_str()])
            {
                return Ok(None);
            }
            (position, h) = (prev, entry);
        }
        Ok(None)
    }

    /// Local person-only display projection. No cursor, receipt or append
    /// position changes. Return the last 100 displayed entries. A selected
    /// last op requests its text even when the default byte budget is full.
    pub fn draft_history(
        &self,
        context: &Context,
        command: &Value,
        checkpoint: Option<&[u8]>,
    ) -> Result<Value> {
        self.review(
            context,
            command,
            checkpoint,
            Journal {
                previous: &mut |issue, before| {
                    Ok(self
                        .previous_change(issue, before)
                        .map(|i| (i, Cow::Borrowed(&self.history[i]))))
                },
                event: &mut |op| Ok(self.events.get(op).map(Cow::Borrowed)),
            },
        )
    }

    fn review(
        &self,
        context: &Context,
        command: &Value,
        checkpoint: Option<&[u8]>,
        mut journal: Journal<'_>,
    ) -> Result<Value> {
        self.authorize(context)?;
        if context.source != "person" {
            return Err(DENIED);
        }
        closed(command, "v action issue incarnation selected")?;
        check(command["action"] == "history" && command["v"] == 1)?;
        if id(command, "incarnation")? != self.incarnation {
            return Err(STALE);
        }
        let issue = id(command, "issue")?;
        let record = self.issues.get(issue).ok_or(ABSENT)?;
        if record.id != issue || record.sequence > self.head || !valid_id(&record.revision) {
            return Err(Error::storage_error());
        }
        if !record.live() || record.deleted() {
            return Err(ABSENT);
        }
        let selected = command
            .get("selected")
            .map(|_| id(command, "selected"))
            .transpose()?;
        let ranges = if let Some(data) = checkpoint {
            let row = Draft::checkpoint_row(data)?;
            let owner = json!({"workspace":self.workspace,"device":self.device,"person":self.person,"incarnation":self.incarnation});
            if row.get("generation").is_none() {
                Draft::retained(data, &row, &owner, issue)?
            } else {
                Draft::recover(data, &row, &owner, issue)?.0.ranges
            }
        } else {
            Vec::new()
        };
        let mut items = Vec::new();
        let mut truncated = false;
        let mut position = usize::MAX;
        let mut text_bytes = 0;
        while let Some((last, h)) = (journal.previous)(issue, position)? {
            if items.len() == 100 {
                truncated = true;
                break;
            }
            let mut item = json!(h.as_ref());
            position = last;
            if let Some(range) = ranges.iter().find(|v| v["op"] == h.op)
                && let Some((first, group)) =
                    self.witnessed_group(record, last, range, &mut journal, h)?
            {
                position = first;
                let len = group.to_string().len();
                item["group"] =
                    if selected.map_or(text_bytes + len <= 128 * 1024, |op| op == item["op"]) {
                        text_bytes += len;
                        group
                    } else {
                        range.clone()
                    };
            }
            items.push(item);
        }
        let result =
            json!({"generation":null,"draft":null,"history":{"items":items,"truncated":truncated}});
        if result.to_string().len() > 255 * 1024 {
            return Err(LIMIT);
        }
        Ok(result)
    }
}

/// Conservative hints for asynchronous storage. These only schedule reads.
/// Segment::draft_history independently validates ownership and every witness.
#[derive(Default)]
pub struct ReviewRanges(Vec<(u64, u64)>);

impl ReviewRanges {
    pub fn from_checkpoint(data: &[u8]) -> Result<Self> {
        let row = Draft::checkpoint_row(data)?;
        let mut ranges = Vec::new();
        for r in Draft::ranges(&row)? {
            ranges.push((decimal(&r, "firstSequence")?, decimal(&r, "sequence")?));
        }
        Ok(Self(ranges))
    }

    pub fn select(&self, row: &StorageRow, issue: &str) -> Result<(bool, Option<String>)> {
        check(row.kind == "history")?;
        let h: History = serde_json::from_slice(&row.data).map_err(|_| CORRUPT)?;
        if h.issue.as_deref() != Some(issue) {
            return Ok((false, None));
        }
        let n = h.sequence.parse::<u64>().map_err(|_| CORRUPT)?;
        let i = self.0.partition_point(|(_, last)| *last < n);
        let fetch = self.0.get(i).is_some_and(|(first, _)| *first <= n) && h.ordinal == "0";
        Ok((true, fetch.then_some(h.op)))
    }
}
