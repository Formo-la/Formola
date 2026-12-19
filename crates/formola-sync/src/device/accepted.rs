//! Authenticated private storage only. Preserve the State JSON byte-string
//! contract. Keep untouched rows as validated JSON rather than decoding their
//! candidate maps into a duplicate live workspace on every sync operation.
use super::*;
use formola_core::{Segment, StorageRow};
use std::collections::BTreeMap;

type Bytes = Zeroizing<Vec<u8>>;
type Rows = BTreeMap<String, Bytes>;

#[derive(Default)]
pub(crate) struct Accepted {
    people: Rows,
    issues: Rows,
    comments: Rows,
    retired: Rows,
    events: Rows,
    local: Bytes,
}

impl Accepted {
    pub fn new(s: State) -> Result<Self> {
        Self::from_rows(s.into_accepted_rows()?)
    }
    /// A validated join already has no local history, receipts or policies.
    pub fn joined(s: &State) -> Result<Self> {
        Self::from_rows(s.snapshot()?)
    }
    fn from_rows(rows: Vec<StorageRow>) -> Result<Self> {
        let mut accepted = Self::default();
        for row in rows {
            accepted.set(row)?;
        }
        Ok(accepted)
    }
    pub fn state(&self) -> Result<State> {
        self.materialize(true)
    }
    /// Checkpoint projection never observes the private event journal.
    pub fn checkpoint_state(&self) -> Result<State> {
        self.materialize(false)
    }
    fn materialize(&self, events: bool) -> Result<State> {
        let mut rows = vec![self.metadata()];
        for (kind, table) in [
            ("person", &self.people),
            ("issue", &self.issues),
            ("comment", &self.comments),
            ("retired", &self.retired),
            ("event", &self.events),
        ] {
            if kind == "event" && !events {
                continue;
            }
            rows.extend(table.iter().map(|(id, row)| storage(kind, id, row)));
        }
        Ok(State::hydrate(rows)?)
    }
    fn metadata(&self) -> StorageRow {
        storage("local", "0", &self.local)
    }
    pub fn header(&self) -> Result<Segment> {
        Ok(Segment::read(vec![self.metadata()])?)
    }
    fn table(&mut self, kind: &str) -> std::result::Result<&mut Rows, formola_core::Error> {
        match kind {
            "person" => Ok(&mut self.people),
            "issue" => Ok(&mut self.issues),
            "comment" => Ok(&mut self.comments),
            "retired" => Ok(&mut self.retired),
            "event" => Ok(&mut self.events),
            _ => Err(formola_core::Error::storage_error()),
        }
    }
    fn set(&mut self, row: StorageRow) -> Result<()> {
        match row.kind.as_str() {
            "history" => (), // Local SQLite owns history and receipts.
            "local" => self.local = Zeroizing::new(row.data),
            _ => {
                self.table(&row.kind)?
                    .insert(row.id, Zeroizing::new(row.data));
            }
        }
        Ok(())
    }

    pub fn apply(
        &mut self,
        person: &str,
        device: &str,
        events: &[DomainEvent],
        now: u64,
        ledger: Option<&mut Trash>,
    ) -> Result<()> {
        let header = self.header()?;
        let workspace = header.workspace();
        let mut contexts = Vec::with_capacity(events.len());
        for e in events {
            check(e.actor() == person && e.device() == device && e.workspace() == workspace)?;
            contexts.push(Context::local(&id(), now).authenticated(person, device));
        }
        let mut roots = vec![self.metadata()];
        roots.extend(
            self.people
                .iter()
                .map(|(id, row)| storage("person", id, row)),
        );
        let result = Segment::replay_page(roots, &contexts, events, 0, |kind, id| {
            Ok(self.table(kind)?.get(id).map(|row| storage(kind, id, row)))
        })?;
        if let Some((segment, delta, before)) = result {
            let after = segment.deleted_ops();
            for row in delta {
                self.set(row)?;
            }
            if let Some(trash) = ledger {
                // One operation can delete multiple records. Removing the
                // last local witness requires checking outside the page too.
                if before.iter().any(|op| after.binary_search(op).is_err()) {
                    observe(trash, &self.state()?, now);
                } else {
                    for op in after {
                        trash.entry(op).or_insert(now);
                    }
                }
            }
        } else {
            let mut state = self.state()?;
            for (ctx, event) in contexts.iter().zip(events) {
                state.replay(ctx, event)?;
            }
            state.validate()?;
            if let Some(trash) = ledger {
                observe(trash, &state, now);
            }
            *self = Self::new(state)?;
        }
        Ok(())
    }
}

fn storage(kind: &str, id: &str, row: &[u8]) -> StorageRow {
    StorageRow {
        kind: kind.into(),
        id: id.into(),
        data: row.to_vec(),
    }
}

pub(crate) fn observe(trash: &mut Trash, state: &State, now: u64) {
    let active = state.deleted_ops();
    trash.retain(|op, _| active.binary_search(op).is_ok());
    for op in active {
        trash.entry(op).or_insert(now);
    }
}

pub(super) fn serialize<S: serde::Serializer>(
    v: &Accepted,
    s: S,
) -> std::result::Result<S::Ok, S::Error> {
    let bytes = v
        .bytes()
        .map_err(|_| serde::ser::Error::custom("invalid base"))?;
    s.serialize_bytes(&bytes)
}
pub(super) fn deserialize<'de, D: serde::Deserializer<'de>>(
    d: D,
) -> std::result::Result<Accepted, D::Error> {
    let b: serde_bytes::ByteBuf = Deserialize::deserialize(d)?;
    let bytes = Zeroizing::new(b.into_vec());
    Accepted::read(&bytes).map_err(|_| serde::de::Error::custom("invalid base"))
}

// A local, versioned whitespace convention inside the original JSON byte
// string. The complete ciphertext was authenticated before entering read().
// Only canonical, single-line storage rows from Rust are inserted. Earlier
// readers still see an ordinary State and can rewrite it in compact form.
const INTRO: &[u8] = b"{\n\n";
const END: &[u8] = br#","receipts":{},"history":[]}"#;
const TABLES: [&str; 5] = ["people", "issues", "comments", "retired", "events"];

impl Accepted {
    fn bytes(&self) -> Result<Bytes> {
        let mut out = Zeroizing::new(INTRO.to_vec());
        let fields = self
            .local
            .strip_prefix(b"{")
            .and_then(|s| s.strip_suffix(b"}"))
            .ok_or(Error::Invalid)?;
        out.extend_from_slice(fields);
        out.push(b'\n');
        for (name, rows) in TABLES.into_iter().zip([
            &self.people,
            &self.issues,
            &self.comments,
            &self.retired,
            &self.events,
        ]) {
            out.extend_from_slice(format!(",\"{name}\":{{\n").as_bytes());
            for (i, (key, row)) in rows.iter().enumerate() {
                if i > 0 {
                    out.push(b',');
                }
                check(formola_core::valid_id(key))?;
                out.push(b'"');
                out.extend_from_slice(key.as_bytes());
                out.extend_from_slice(b"\":");
                out.extend_from_slice(row);
                out.push(b'\n');
            }
            out.extend_from_slice(b"}\n");
        }
        out.extend_from_slice(END);
        Ok(out)
    }

    fn read(bytes: &[u8]) -> Result<Self> {
        let Some(body) = bytes.strip_prefix(INTRO) else {
            // Legacy format. Validate the entire authenticated State once
            // before its rows can become dependency-scoped replay evidence.
            return Self::new(serde_json::from_slice(bytes).map_err(|_| Error::Invalid)?);
        };
        let mut lines = body.split(|b| *b == b'\n');
        let mut s = Self::default();
        s.local.push(b'{');
        s.local
            .extend_from_slice(lines.next().ok_or(Error::Invalid)?);
        s.local.push(b'}');
        for (name, rows) in TABLES.into_iter().zip([
            &mut s.people,
            &mut s.issues,
            &mut s.comments,
            &mut s.retired,
            &mut s.events,
        ]) {
            check(lines.next() == Some(format!(",\"{name}\":{{").as_bytes()))?;
            loop {
                let line = lines.next().ok_or(Error::Invalid)?;
                if line == b"}" {
                    break;
                }
                let entry = if rows.is_empty() {
                    line
                } else {
                    line.strip_prefix(b",").ok_or(Error::Invalid)?
                };
                let (quoted, rest) = entry.split_at_checked(38).ok_or(Error::Invalid)?;
                let key: String = serde_json::from_slice(quoted).map_err(|_| Error::Invalid)?;
                let data = rest.strip_prefix(b":").ok_or(Error::Invalid)?;
                check(
                    !data.is_empty()
                        && formola_core::valid_id(&key)
                        && rows.insert(key, Zeroizing::new(data.to_vec())).is_none(),
                )?;
            }
        }
        check(lines.next() == Some(END) && lines.next().is_none())?;
        Ok(s)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::{Value, json};

    fn local() -> Result<State> {
        let (actor, owner) = (id(), id());
        let mut s = State::new(&id(), "Private", &actor, &owner, &id())?;
        s.bind(&actor, &owner, "Owner", 0)?;
        Ok(s)
    }
    fn edit(s: &mut State, method: &str, mut p: Value) -> Result<DomainEvent> {
        let op = id();
        p["incarnation"] = json!(s.incarnation());
        p["op"] = json!(op);
        s.apply(&Context::local(&id(), 1), method, &p)?;
        Ok(s.event(&op).unwrap())
    }
    #[test]
    fn old_and_new_readers_agree_without_copying_local_journals() -> Result<()> {
        let mut s = local()?;
        let mut last = id();
        for _ in 0..100 {
            let e = edit(
                &mut s,
                "issue.create",
                json!({"issue":id(),"fields":{"title":"Local","body":"Unicode 🦀\n}\n,\\\"".repeat(12)}}),
            )?;
            last = e.op().into();
        }
        let mut expected = json!(s);
        for key in ["device", "person", "incarnation"] {
            expected[key] = json!("");
        }
        for key in ["receipts", "events"] {
            expected[key] = json!({});
        }
        expected["history"] = json!([]);
        expected["imported_policies"] = json!([]);
        assert_eq!(expected, s.checkpoint());
        let old = serde_json::to_vec(&s).unwrap();
        let compact = Accepted::read(&old)?;
        let encoded = compact.bytes()?;
        let round_trip = Accepted::read(&encoded)?;
        assert_eq!(&*round_trip.bytes()?, &*encoded);
        let old_reader: State = serde_json::from_slice(&encoded).unwrap();
        assert_eq!(old_reader.checkpoint(), expected);
        assert_eq!(json!(old_reader.event(&last)), json!(s.event(&last)));
        assert_eq!(json!(old_reader)["receipts"], json!({}));
        assert_eq!(json!(old_reader)["history"], json!([]));
        assert!(encoded.len() < old.len());
        eprintln!(
            "accepted projection old_bytes={} new_bytes={}",
            old.len(),
            encoded.len()
        );
        assert!(Accepted::read(&encoded[..encoded.len() - 1]).is_err());
        let mut bad = json!(s);
        bad["workspace"] = json!("invalid identity");
        assert!(Accepted::read(&serde_json::to_vec(&bad).unwrap()).is_err());
        Ok(())
    }

    #[test]
    fn owner_ledger_starts_at_delete_and_clears_at_restore() -> Result<()> {
        let mut s = local()?;
        let mut base = Accepted::new(s.clone())?;
        let mut trash = Trash::new();
        let issue = id();
        let create = edit(
            &mut s,
            "issue.create",
            json!({"issue":issue,"fields":{"title":"Local"}}),
        )?;
        assert!(
            base.apply(
                &id(),
                s.device(),
                std::slice::from_ref(&create),
                1,
                Some(&mut trash)
            )
            .is_err()
        );
        base.apply(s.person(), s.device(), &[create], 1, Some(&mut trash))?;
        assert!(trash.is_empty());
        for action in ["delete", "restore"] {
            let ctx = Context::local(&id(), 2);
            let preview = s.query(
                &ctx,
                "issue.deletePreview",
                &json!({"issue":issue,"action":action}),
            )?;
            let expected = s.query(&ctx, "issue.get", &json!({"issue":issue}))?;
            let p = json!({"issue":issue,"scopeDigest":preview["scopeDigest"],"viewSequence":s.head().to_string(),"expected":expected["revision"]});
            let e = edit(&mut s, &format!("issue.{action}"), p)?;
            base.apply(
                s.person(),
                s.device(),
                std::slice::from_ref(&e),
                2,
                Some(&mut trash),
            )?;
            base.apply(
                s.person(),
                s.device(),
                std::slice::from_ref(&e),
                3,
                Some(&mut trash),
            )?;
            assert_eq!(base.state()?.deleted_ops(), s.deleted_ops());
            if action == "delete" {
                assert_eq!(trash.get(e.op()), Some(&2));
            } else {
                assert!(trash.is_empty());
            }
        }
        Ok(())
    }
}
