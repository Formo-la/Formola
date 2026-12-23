//! Authenticated private storage only. The legacy format embeds all rows.
//! With layout four the four large maps hold only as-yet unstaged changes.
mod pages;
use super::*;
use crate::clock::UNDATED;
use formola_core::{Segment, StorageRow};
use formola_store::SyncPages;
use pages::Tree;
use std::collections::BTreeMap;

type Bytes = Zeroizing<Vec<u8>>;
type Rows = BTreeMap<String, Bytes>;

#[derive(Default)]
pub(crate) struct Accepted {
    pub(crate) review: bool,
    roots: Option<[Tree; 2]>,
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
    /// A full replay or maintenance cut must never clear a pending
    /// recipient decision as a side effect of replacing the accepted rows.
    pub(crate) fn replace(&mut self, state: State) -> Result<()> {
        let mut next = Self::new(state)?;
        next.review = self.review;
        *self = next;
        Ok(())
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
    pub fn state(&self, w: Option<&Workspace>) -> Result<State> {
        self.materialize(w, true)
    }
    /// Checkpoint projection never observes the private event journal.
    pub fn checkpoint_state(&self, w: Option<&Workspace>) -> Result<State> {
        self.materialize(w, false)
    }
    fn materialize(&self, w: Option<&Workspace>, events: bool) -> Result<State> {
        let mut rows = vec![self.metadata()];
        if let Some(roots) = &self.roots {
            let reader = w.ok_or(Error::Continuity)?.sync_reader()?;
            for (index, tree) in roots.iter().enumerate().take(1 + usize::from(events)) {
                tree.visit(Some(&reader), 0, &mut |key, row| {
                    let (kind, id) = key.split_once(':').ok_or(Error::Continuity)?;
                    let overlay = match (index, kind) {
                        (0, "issue") => &self.issues,
                        (0, "comment") => &self.comments,
                        (0, "retired") => &self.retired,
                        (1, "event") => &self.events,
                        _ => return Err(Error::Continuity),
                    };
                    if !overlay.contains_key(id) {
                        rows.push(storage(kind, id, row));
                    }
                    Ok(())
                })?;
            }
        }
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

    pub(super) fn stage(&mut self, w: Option<&Workspace>) -> Result<SyncPages> {
        if w.is_some_and(|db| !db.sync_paged()) {
            check(self.roots.is_none())?;
            return Ok(SyncPages::default());
        }
        // Full replacement on enrollment, adoption, migration or a global
        // rebase. Otherwise old pages outside the write set stay untouched.
        let mut delta = SyncPages {
            replace: self.roots.is_none(),
            ..Default::default()
        };
        let reader = if self.roots.is_some() && !self.no_overlay() {
            Some(w.ok_or(Error::Continuity)?.sync_reader()?)
        } else {
            None
        };
        let roots = self.roots.get_or_insert_with(Default::default);
        for (kind, table) in [
            ("issue", &mut self.issues),
            ("comment", &mut self.comments),
            ("retired", &mut self.retired),
            ("event", &mut self.events),
        ] {
            let tree = &mut roots[usize::from(kind == "event")];
            for (id, row) in std::mem::take(table) {
                tree.put(reader.as_ref(), format!("{kind}:{id}"), row, 0)?;
            }
        }
        for tree in roots {
            tree.seal(&mut delta)?;
        }
        Ok(delta)
    }

    pub fn apply(
        &mut self,
        w: Option<&Workspace>,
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
        let reader = if self.roots.is_some() {
            Some(w.ok_or(Error::Continuity)?.sync_reader()?)
        } else {
            None
        };
        let result = Segment::replay_page(roots, &contexts, events, 0, |kind, id| {
            if let Some(row) = self.table(kind)?.get(id) {
                return Ok(Some(storage(kind, id, row)));
            }
            let Some(roots) = &mut self.roots else {
                return Ok(None);
            };
            Ok(roots[usize::from(kind == "event")]
                .get(reader.as_ref(), &format!("{kind}:{id}"), 0)
                .map_err(|_| formola_core::Error::storage_error())?
                .map(|row| storage(kind, id, row)))
        })?;
        drop(reader);
        if let Some((segment, delta, before)) = result {
            let after = segment.deleted_ops();
            for row in delta {
                self.set(row)?;
            }
            if let Some(trash) = ledger {
                // One operation can delete multiple records. Removing the
                // last local witness requires checking outside the page too.
                if before.iter().any(|op| after.binary_search(op).is_err()) {
                    observe(trash, &self.state(w)?);
                } else {
                    for op in after {
                        trash.entry(op).or_insert(UNDATED);
                    }
                }
            }
        } else {
            let mut state = self.state(w)?;
            for (ctx, event) in contexts.iter().zip(events) {
                state.replay(ctx, event)?;
            }
            state.validate()?;
            if let Some(trash) = ledger {
                observe(trash, &state);
            }
            self.replace(state)?;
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

/// Follow what is deleted now. Whoever knows the time dates the new ones.
pub(crate) fn observe(trash: &mut Trash, state: &State) {
    let active = state.deleted_ops();
    trash.retain(|op, _| active.binary_search(op).is_ok());
    for op in active {
        trash.entry(op).or_insert(UNDATED);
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
// Older control readers must reject a held queue, even on layout three.
// A new optional field silently ignored by older readers would be unsafe.
const REVIEW: &[u8] = b"recipient-review-v1\n";
const PAGED: &[u8] = b"pages-v1\n";
const INTRO: &[u8] = b"{\n\n";
const END: &[u8] = br#","receipts":{},"history":[]}"#;
const TABLES: [&str; 5] = ["people", "issues", "comments", "retired", "events"];

impl Accepted {
    fn no_overlay(&self) -> bool {
        self.issues.is_empty()
            && self.comments.is_empty()
            && self.retired.is_empty()
            && self.events.is_empty()
    }

    fn bytes(&self) -> Result<Bytes> {
        let mut bytes = self.encode_rows()?;
        if self.review {
            bytes.splice(0..0, REVIEW.iter().copied());
        }
        Ok(bytes)
    }

    fn encode_rows(&self) -> Result<Bytes> {
        let Some(roots) = &self.roots else {
            return self.embedded();
        };
        check(self.no_overlay())?;
        let mut out = Zeroizing::new(PAGED.to_vec());
        let metadata = self.embedded()?;
        ciborium::into_writer(&(serde_bytes::Bytes::new(&metadata), roots), &mut *out)
            .map_err(|_| Error::Invalid)?;
        Ok(out)
    }

    fn embedded(&self) -> Result<Bytes> {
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
        if let Some(data) = bytes.strip_prefix(REVIEW) {
            let mut accepted = Self::read_rows(data)?;
            accepted.review = true;
            return Ok(accepted);
        }
        Self::read_rows(bytes)
    }

    fn read_rows(bytes: &[u8]) -> Result<Self> {
        if let Some(data) = bytes.strip_prefix(PAGED) {
            let (metadata, roots): (serde_bytes::ByteBuf, [Tree; 2]) = decode(data)?;
            let mut base = Self::read_embedded(&Zeroizing::new(metadata.into_vec()))?;
            check(base.no_overlay())?;
            base.roots = Some(roots);
            return Ok(base);
        }
        Self::read_embedded(bytes)
    }

    fn read_embedded(bytes: &[u8]) -> Result<Self> {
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
        let mut round_trip = Accepted::read(&encoded)?;
        assert_eq!(&*round_trip.bytes()?, &*encoded);
        round_trip.review = true;
        round_trip.replace(round_trip.state(None)?)?;
        let held = round_trip.bytes()?;
        assert!(serde_json::from_slice::<State>(&held).is_err());
        assert!(Accepted::read_rows(&held).is_err());
        assert!(Accepted::read(&held)?.review);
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
                None,
                &id(),
                s.device(),
                std::slice::from_ref(&create),
                1,
                Some(&mut trash)
            )
            .is_err()
        );
        base.apply(None, s.person(), s.device(), &[create], 1, Some(&mut trash))?;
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
                None,
                s.person(),
                s.device(),
                std::slice::from_ref(&e),
                2,
                Some(&mut trash),
            )?;
            base.apply(
                None,
                s.person(),
                s.device(),
                std::slice::from_ref(&e),
                3,
                Some(&mut trash),
            )?;
            assert_eq!(base.state(None)?.deleted_ops(), s.deleted_ops());
            // Reading a page says when nothing. The clocks do that afterwards.
            if action == "delete" {
                assert_eq!(trash.get(e.op()), Some(&crate::clock::UNDATED));
            } else {
                assert!(trash.is_empty());
            }
        }
        Ok(())
    }

    #[test]
    fn legacy_import_is_atomic_and_incremental_paths_require_authentication() -> Result<()> {
        let mut state = local()?;
        for _ in 0..256 {
            edit(
                &mut state,
                "issue.create",
                json!({"issue":id(),"fields":{"title":"Private content"}}),
            )?;
        }
        let mut base = Accepted::new(state.clone())?;
        let total = base.bytes()?.len();
        let first = base.stage(None)?;
        assert!(first.replace && first.inserted.len() >= 32);
        assert!(
            first
                .inserted
                .iter()
                .all(|(digest, sealed)| hash(sealed) == *digest
                    && !sealed.windows(15).any(|w| w == b"Private content"))
        );
        let root = base.bytes()?;
        assert!(root.len() < total / 10);
        let d = tempfile::tempdir().unwrap();
        let mut w = Workspace::join_pages(&d.path().join("w"), state.clone(), b"fixture", &first)?;
        let mut base = Accepted::read(&root)?;
        assert_eq!(base.state(Some(&w))?.checkpoint(), state.checkpoint());
        assert!(base.state(None).is_err());
        let clean = base.stage(Some(&w))?;
        assert!(!clean.replace && clean.removed.is_empty() && clean.inserted.is_empty());
        let issue = id();
        let mut reference = state.clone();
        let create = edit(
            &mut state,
            "issue.create",
            json!({"issue":issue,"fields":{"title":"Final"}}),
        )?;
        base.apply(
            Some(&w),
            state.person(),
            state.device(),
            std::slice::from_ref(&create),
            1,
            None,
        )?;
        assert!(base.bytes().is_err());
        let observed = base.state(Some(&w))?.checkpoint();
        // Revisions are minted per receiver, including by complete replay.
        // Feed the same opaque context revision to the independent reducer.
        let revision = observed["issues"][&issue]["revision"].as_str().unwrap();
        reference.replay(
            &Context::local(revision, 1).authenticated(state.person(), state.device()),
            &create,
        )?;
        assert!(observed == reference.checkpoint());
        let delta = base.stage(Some(&w))?;
        assert!(!delta.replace && !delta.removed.is_empty());
        assert!(delta.inserted.len() < first.inserted.len() / 2);
        w.sync_ack_pages(1, b"next", &[], &delta)?;
        assert!(Accepted::read(&root)?.state(Some(&w)).is_err());
        let mut current = Accepted::read(&base.bytes()?)?;
        assert!(current.state(Some(&w))?.checkpoint() == reference.checkpoint());
        assert!(current.checkpoint_state(Some(&w))?.checkpoint() == reference.checkpoint());
        current.apply(
            Some(&w),
            state.person(),
            state.device(),
            std::slice::from_ref(&create),
            2,
            None,
        )?;
        assert_eq!(current.state(Some(&w))?.head(), state.head());

        // A stale ciphertext at a current address must never become a
        // missing-row proof, even with a clean SQLite consistency marker.
        let stale = SyncPages {
            removed: delta.inserted.iter().map(|(digest, _)| *digest).collect(),
            inserted: delta
                .inserted
                .iter()
                .map(|(digest, _)| (*digest, first.inserted[0].1.clone()))
                .collect(),
            ..Default::default()
        };
        w.sync_ack_pages(2, b"bad", &[], &stale)?;
        let mut stale_base = Accepted::read(&base.bytes()?)?;
        assert!(stale_base.state(Some(&w)).is_err());
        assert!(
            stale_base
                .apply(Some(&w), state.person(), state.device(), &[create], 3, None)
                .is_err()
        );
        Ok(())
    }
}
