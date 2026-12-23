//! Compare-and-swap for the separate trusted sync adapter. No key material
//! or cryptographic processing enters ordinary domain decisions.
use super::*;
use formola_core::{DomainEvent, Segment};
use rusqlite::OptionalExtension;

const MAX_SEALED: usize = 128 * 1024 * 1024;
fn check_sealed(blob: &[u8]) -> Result<()> {
    if blob.is_empty() || blob.len() > MAX_SEALED {
        return Err(Error::limit());
    }
    Ok(())
}

// Only after saving a new domain event in this same transaction. Copy the
// canonical bytes, never a second serialization of the input command.
pub(super) fn enqueue(tx: &Connection, p: &Value) -> Result<()> {
    if tx.prepare_cached("SELECT 1 FROM sync_record")?.exists([])? {
        let op = p["op"].as_str().ok_or_else(Error::invalid)?;
        if tx.execute("INSERT INTO outbox(op,event) SELECT id,payload FROM records WHERE kind='event' AND id=? AND length(payload)<=524288",[op])?!=1 {
            return Err(Error::storage());
        }
        sql::clean(tx)?;
    }
    Ok(())
}

// Compare the original accepted event, even if a later edit superseded its
// values. A left join makes a missing authority row a storage failure. The
// audit streams every pending operation, while the sender reads one page.
pub(super) fn checked_outbox(
    db: &Connection,
    (workspace, person, device): (&str, &str, &str),
    limit: i64,
    mut emit: impl FnMut(DomainEvent),
) -> Result<()> {
    try_outbox(db, (workspace, person, device), limit, |e| {
        emit(e);
        Ok(())
    })
}

fn try_outbox(
    db: &Connection,
    (workspace, person, device): (&str, &str, &str),
    limit: i64,
    mut emit: impl FnMut(DomainEvent) -> Result<()>,
) -> Result<()> {
    let mut stmt = db.prepare(
        "SELECT r.kind,r.id,r.payload,r.checksum,o.event
         FROM outbox o LEFT JOIN records r ON r.kind='event' AND r.id=o.op
         ORDER BY o.position LIMIT ?",
    )?;
    let mut rows = stmt.query([limit])?;
    while let Some(row) = rows.next()? {
        let accepted = pages::record(row).map_err(|_| Error::storage())?;
        let decode = |bytes: &[u8]| {
            serde_json::from_slice::<DomainEvent>(bytes).map_err(|_| Error::storage())
        };
        let event = decode(&accepted.data)?;
        let queued = row.get_ref(4)?.as_blob().map_err(|_| Error::storage())?;
        if event.op() != accepted.id
            || event.workspace() != workspace
            || event.actor() != person
            || event.device() != device
            || (queued != accepted.data.as_slice() && decode(queued)? != event)
        {
            return Err(Error::storage());
        }
        emit(event)?;
    }
    Ok(())
}

/// Every entry counts, including those beyond one page.
pub(super) fn waiting(db: &Connection) -> Result<usize> {
    let count: i64 = db.query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))?;
    usize::try_from(count).map_err(|_| Error::storage())
}

/// One page of the queue, as an outline a person can review.
pub(super) fn pending(db: &Connection, h: &Segment, c: &Context, p: &Value) -> Result<Value> {
    let front: Option<String> = db
        .query_row("SELECT op FROM outbox ORDER BY position LIMIT 1", [], |r| {
            r.get(0)
        })
        .optional()?;
    let read = |start: usize, limit: usize| {
        let mut stmt = db
            .prepare_cached("SELECT event FROM outbox ORDER BY position LIMIT ? OFFSET ?")
            .map_err(|_| formola_core::Error::storage_error())?;
        stmt.query_map([limit as i64, start as i64], |r| r.get::<_, Vec<u8>>(0))
            .and_then(Iterator::collect::<rusqlite::Result<Vec<_>>>)
            .map_err(|_| formola_core::Error::storage_error())?
            .iter()
            .map(|event| {
                serde_json::from_slice(event).map_err(|_| formola_core::Error::storage_error())
            })
            .collect()
    };
    let key = |issue: &str| {
        db.prepare_cached("SELECT human_key FROM issues WHERE id=?")
            .and_then(|mut stmt| stmt.query_row([issue], |r| r.get(0)).optional())
            .ok()
            .flatten()
    };
    Ok(h.waiting(
        c,
        p,
        (waiting(db)?, front.as_deref().unwrap_or_default()),
        &read,
        &key,
    )?)
}

fn remove_prefix(db: &Connection, acked: &[String]) -> Result<()> {
    for op in acked {
        if db.execute(
            "DELETE FROM outbox WHERE op=? AND position=(SELECT min(position) FROM outbox)",
            [op],
        )? != 1
        {
            return Err(Error::stale());
        }
    }
    Ok(())
}

/// Which waiting local edits a control update settles.
enum Queue<'a> {
    /// The front of the queue arrived. The others lost what they were about.
    Settled(&'a [String], &'a [String]),
    All,
}
impl Queue<'_> {
    fn settle(&self, db: &Connection) -> Result<()> {
        let Self::Settled(acked, lost) = self else {
            db.execute("DELETE FROM outbox", [])?;
            return Ok(());
        };
        remove_prefix(db, acked)?;
        for op in *lost {
            if db
                .prepare_cached("DELETE FROM outbox WHERE op=?")?
                .execute([op])?
                != 1
            {
                return Err(Error::stale());
            }
        }
        Ok(())
    }
}

fn version(tx: &Connection) -> Result<u64> {
    Ok(tx
        .query_row("SELECT version FROM sync_record WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or(0))
}

/// Opaque copy-on-write pages staged by the trusted adapter. Publish with
/// their new authenticated root or roll back the entire transaction.
#[derive(Default)]
pub struct SyncPages {
    pub replace: bool,
    pub removed: Vec<[u8; 32]>,
    pub inserted: Vec<([u8; 32], Vec<u8>)>,
}
impl SyncPages {
    fn apply(&self, db: &Connection) -> Result<()> {
        if self.replace {
            db.execute("DELETE FROM sync_pages", [])?;
        } else {
            for digest in &self.removed {
                if db
                    .prepare_cached("DELETE FROM sync_pages WHERE digest=?")?
                    .execute([digest])?
                    != 1
                {
                    return Err(Error::storage());
                }
            }
        }
        for (digest, sealed) in &self.inserted {
            db.prepare_cached("INSERT INTO sync_pages(digest,sealed) VALUES(?,?)")?
                .execute(params![digest, sealed])?;
        }
        Ok(())
    }
}

/// Immutable page lookups from one generation. The holder also needs the
/// protected root and sync lease. Ordinary local writes can proceed in WAL.
pub struct SyncReader<'a>(rusqlite::Transaction<'a>);
impl SyncReader<'_> {
    pub fn page(&self, digest: &[u8; 32]) -> Result<Vec<u8>> {
        Ok(self
            .0
            .prepare_cached("SELECT sealed FROM sync_pages WHERE digest=?")?
            .query_row([digest], |r| r.get(0))?)
    }
}

impl Workspace {
    /// Layout three remains usable with the embedded format until an
    /// explicit backup-first upgrade. No schema change during a sync.
    pub fn sync_paged(&self) -> bool {
        self.identity.layout >= 4
    }

    /// Pin identity, generation and the clean marker once per decision.
    pub fn sync_reader(&self) -> Result<SyncReader<'_>> {
        if !self.sync_paged() {
            return Err(Error::incompatible());
        }
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        Ok(SyncReader(tx))
    }

    #[cfg(test)]
    pub(crate) fn sync_page(&self, digest: &[u8; 32]) -> Result<Vec<u8>> {
        self.sync_reader()?.page(digest)
    }

    /// Install an authenticated joined state and sealed W8 control record together.
    /// The caller owns group validation, anti-rollback and platform key protection.
    pub fn join(path: &Path, state: State, sealed: &[u8]) -> Result<Self> {
        Self::join_pages(path, state, sealed, &SyncPages::default())
    }

    pub fn join_pages(path: &Path, state: State, sealed: &[u8], pages: &SyncPages) -> Result<Self> {
        check_sealed(sealed)?;
        if state.is_sample() {
            return Err(Error::denied());
        }
        Self::stage(path, state, Some(sealed), |conn| {
            let tx = conn.transaction()?;
            pages.apply(&tx)?;
            sql::clean(&tx)?;
            sql::commit(tx)
        })
    }

    /// Hold this exclusive lease throughout a synchronization session. Ordinary
    /// local storage calls use a separate shared lease and may continue.
    pub fn sync_lease(&self) -> Result<File> {
        sql::locked_file(&self.path, true, ".sync")
    }

    pub fn state(&self) -> Result<State> {
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::load(&tx)
    }

    /// Version zero and an empty blob indicate no enrollment.
    pub fn sync_record(&self) -> Result<(u64, Vec<u8>)> {
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        Ok(tx
            .query_row(
                "SELECT version,sealed FROM sync_record WHERE id=1",
                [],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?
            .unwrap_or_default())
    }

    /// Text of this person's edits whose issue a cut removed for good, and what
    /// they were still typing there, one page at a time. With `discard`, first
    /// let go of everything about one issue.
    pub fn kept(&mut self, request: &Value) -> Result<Value> {
        let known = |map: &serde_json::Map<String, Value>| {
            map.keys()
                .all(|k| matches!(k.as_str(), "incarnation" | "from" | "discard"))
        };
        if !request.as_object().is_some_and(known) {
            return Err(Error::invalid());
        }
        if request["incarnation"] != self.incarnation() {
            return Err(Error::stale());
        }
        let from = match request.get("from") {
            Some(from) => from.as_u64().ok_or_else(Error::invalid)?,
            None => 0,
        };
        let from = usize::try_from(from).map_err(|_| Error::invalid())?;
        let scope = self.draft_scope()?;
        let Some(issue) = request.get("discard") else {
            return self.read(|db, h| Ok(h.kept(from, &scope.stranded(db)?)?));
        };
        let issue = issue
            .as_str()
            .filter(|id| valid_id(id))
            .ok_or_else(Error::invalid)?;
        self.check_file()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let generation = self.identity.check(&tx)?;
        let mut header = pages::header(&tx)?;
        let mut typed = scope.stranded(&tx)?;
        let count = typed.len();
        typed.retain(|text| text["issue"] != issue);
        let typing = typed.len() < count;
        match header.discard_kept(issue) {
            Err(e) if typing && e.code() == "absent" => {}
            row => {
                let none = |_: &str| Err(Error::storage());
                sql::save(&tx, header.head(), vec![row?], none, true)?;
                sql::commit(tx)?;
                self.identity.floor.publish(generation + 1)?;
            }
        }
        if typing {
            scope.discard(issue)?;
        }
        Ok(header.kept(from, &typed)?)
    }

    /// Exact size of the durable overlay, including entries beyond one page.
    pub fn sync_pending(&self) -> Result<u64> {
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        let query = if self.sync_paged() {
            "SELECT pending FROM metadata WHERE id=1"
        } else {
            "SELECT count(*) FROM outbox"
        };
        Ok(tx.query_row(query, [], |r| r.get(0))?)
    }

    /// First 64 unacknowledged operations, in durable local acceptance order.
    pub fn sync_outbox(&self) -> Result<Vec<DomainEvent>> {
        self.read(|tx, _| {
            let mut events = Vec::new();
            checked_outbox(
                tx,
                (self.workspace(), self.person(), self.device()),
                64,
                |event| events.push(event),
            )?;
            Ok(events)
        })
    }

    /// Stream a reviewed local overlay during a foreground adoption. Stay
    /// in one read snapshot and consume the exact already-accepted prefix.
    /// The caller must still compare this head at its final write.
    pub fn sync_overlay(
        &self,
        expected_head: u64,
        acknowledged: &[String],
        cancel: &dyn Fn() -> bool,
        mut replay: impl FnMut(&DomainEvent) -> std::result::Result<(), formola_core::Error>,
    ) -> Result<()> {
        if acknowledged.len() > 64 {
            return Err(Error::limit());
        }
        self.read(|tx, h| {
            if h.head() != expected_head {
                return Err(Error::stale());
            }
            let mut prefix = acknowledged.iter();
            try_outbox(
                tx,
                (self.workspace(), self.person(), self.device()),
                -1,
                |event| {
                    if cancel() {
                        return Err(Error::new("cancelled"));
                    }
                    if let Some(id) = prefix.next() {
                        if event.op() != id {
                            return Err(Error::stale());
                        }
                    } else {
                        replay(&event)?;
                    }
                    Ok(())
                },
            )?;
            if prefix.next().is_some() {
                return Err(Error::stale());
            }
            Ok(())
        })
    }

    pub fn sync_cas(&mut self, expected: u64, sealed: &[u8]) -> Result<u64> {
        if expected == 0 {
            return self.sync_apply(expected, sealed, &[], |_| Ok(()));
        }
        self.sync_ack(expected, sealed, &[])
    }

    /// Publish an authenticated sender acknowledgment with no incoming
    /// decisions. Concurrent local writers can append but cannot alter this
    /// prefix. Version, order, removal, sealed state and generation commit
    /// together. Enrollment and inbound changes require their own domain checks.
    pub fn sync_ack(&mut self, expected: u64, sealed: &[u8], acked: &[String]) -> Result<u64> {
        self.sync_ack_pages(expected, sealed, acked, &SyncPages::default())
    }

    pub fn sync_ack_pages(
        &mut self,
        expected: u64,
        sealed: &[u8],
        acked: &[String],
        pages: &SyncPages,
    ) -> Result<u64> {
        self.ack_inner(expected, sealed, acked, pages, None)
    }

    /// Publish the recipient decision only if the reviewed local head
    /// still matches inside the same transaction as the control CAS.
    pub fn sync_review_cas(
        &mut self,
        expected: u64,
        sealed: &[u8],
        pages: &SyncPages,
        head: u64,
    ) -> Result<u64> {
        self.ack_inner(expected, sealed, &[], pages, Some(head))
    }

    fn ack_inner(
        &mut self,
        expected: u64,
        sealed: &[u8],
        acked: &[String],
        pages: &SyncPages,
        head: Option<u64>,
    ) -> Result<u64> {
        if expected == 0 {
            return Err(Error::stale());
        }
        if acked.len() > 64 {
            return Err(Error::limit());
        }
        check_sealed(sealed)?;
        self.check_file()?;
        let next = expected
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or_else(Error::limit)?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let generation = self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        if let Some(head) = head
            && !tx
                .prepare_cached("SELECT 1 FROM metadata WHERE id=1 AND head=?")?
                .exists([head])?
        {
            return Err(Error::stale());
        }
        if tx.execute(
            "UPDATE sync_record SET version=?,sealed=? WHERE id=1 AND version=?",
            params![next, sealed, expected],
        )? != 1
        {
            return Err(Error::stale());
        }
        remove_prefix(&tx, acked)?;
        tx.execute("UPDATE metadata SET generation=generation+1 WHERE id=1", [])?;
        pages.apply(&tx)?;
        sql::clean(&tx)?;
        sql::commit(tx)?;
        self.identity.floor.publish(generation + 1)?;
        Ok(next)
    }

    /// Read the checked revision for a subsequent compare-and-swap. No
    /// unrelated entity, receipt or historical operation is materialized.
    pub fn sync_head(&self) -> Result<u64> {
        self.read(|_, h| Ok(h.head()))
    }

    /// Install a page already authenticated by the sync host. Like sync_apply,
    /// validate against one snapshot and fence all decisions at the write.
    /// Do not enqueue remote edits as locally issued operations.
    pub fn sync_replay(
        &mut self,
        expected: u64,
        sealed: &[u8],
        acked: &[String],
        contexts: &[Context],
        events: &[DomainEvent],
    ) -> Result<u64> {
        self.sync_replay_pages(
            expected,
            sealed,
            acked,
            &SyncPages::default(),
            contexts,
            events,
        )
    }

    pub fn sync_replay_pages(
        &mut self,
        expected: u64,
        sealed: &[u8],
        acked: &[String],
        pages: &SyncPages,
        contexts: &[Context],
        events: &[DomainEvent],
    ) -> Result<u64> {
        if expected == 0 {
            return Err(Error::stale());
        }
        if acked.len() > 64 || events.len() > 64 {
            return Err(Error::limit());
        }
        check_sealed(sealed)?;
        self.check_file()?;
        let next = expected
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or_else(Error::limit)?;
        let tx = self.conn.transaction()?;
        let generation = self.identity.check(&tx)?;
        if version(&tx)? != expected {
            return Err(Error::stale());
        }
        pages::header(&tx)?;
        let mut roots = pages::base(&tx)?;
        pages::people(&tx, &mut roots)?;
        let page = Segment::replay_page(
            roots,
            contexts,
            events,
            pages::history_len(&tx)?,
            |kind, id| {
                pages::lookup(&tx, kind, id).map_err(|_| formola_core::Error::storage_error())
            },
        )?;
        tx.commit()?;
        let Some((segment, delta, _)) = page else {
            // Global dependencies need a complete, fresh snapshot. The
            // sealed version and outbox prefix are still checked atomically.
            return self.sync_apply_pages(expected, sealed, acked, pages, |state| {
                for (ctx, e) in contexts.iter().zip(events) {
                    state.replay(ctx, e)?;
                }
                Ok(())
            });
        };
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if self.identity.check(&tx)? != generation || version(&tx)? != expected {
            return Err(Error::stale());
        }
        sql::consistent(&tx)?;
        remove_prefix(&tx, acked)?;
        sql::save(
            &tx,
            segment.head(),
            delta,
            |id| Ok(segment.indexed_issue(id)?),
            true,
        )?;
        if tx.execute(
            "UPDATE sync_record SET version=?,sealed=? WHERE id=1 AND version=?",
            params![next, sealed, expected],
        )? != 1
        {
            return Err(Error::stale());
        }
        pages.apply(&tx)?;
        sql::clean(&tx)?;
        sql::commit(tx)?;
        self.identity.floor.publish(generation + 1)?;
        self.name = segment.name().into();
        Ok(next)
    }

    /// Optimistic apply. Stage pure domain decisions outside the write transaction.
    /// The enrolling caller must verify its cut against the state supplied here.
    /// A racing writer invalidates the entire grant, cursor and receipt update.
    pub fn sync_apply(
        &mut self,
        expected: u64,
        sealed: &[u8],
        acked: &[String],
        apply: impl FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    ) -> Result<u64> {
        self.sync_apply_pages(expected, sealed, acked, &SyncPages::default(), apply)
    }

    pub fn sync_apply_pages(
        &mut self,
        expected: u64,
        sealed: &[u8],
        acked: &[String],
        pages: &SyncPages,
        apply: impl FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    ) -> Result<u64> {
        if acked.len() > 64 {
            return Err(Error::limit());
        }
        self.apply_inner(expected, sealed, Queue::Settled(acked, &[]), pages, apply)
    }

    /// As [Self::sync_apply_pages], when an owner's cut leaves some waiting
    /// edits without the issue they were about. Those never travel. The caller
    /// keeps their text in the state it installs with this same commit.
    pub fn sync_adopt_pages(
        &mut self,
        expected: u64,
        sealed: &[u8],
        (acked, lost): (&[String], &[String]),
        pages: &SyncPages,
        apply: impl FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    ) -> Result<u64> {
        if acked.len() > 64 {
            return Err(Error::limit());
        }
        self.apply_inner(expected, sealed, Queue::Settled(acked, lost), pages, apply)
    }

    /// Replace an ended group with a new one whose first checkpoint already
    /// holds every local edit, so nothing waits in the queue afterwards.
    pub fn sync_restart_pages(
        &mut self,
        expected: u64,
        sealed: &[u8],
        pages: &SyncPages,
        apply: impl FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    ) -> Result<u64> {
        if expected == 0 {
            return Err(Error::stale());
        }
        self.apply_inner(expected, sealed, Queue::All, pages, apply)
    }

    fn apply_inner(
        &mut self,
        expected: u64,
        sealed: &[u8],
        queue: Queue<'_>,
        pages: &SyncPages,
        apply: impl FnOnce(&mut State) -> std::result::Result<(), formola_core::Error>,
    ) -> Result<u64> {
        check_sealed(sealed)?;
        self.check_file()?;
        let next = expected
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or_else(Error::limit)?;
        let tx = self.conn.transaction()?;
        let generation = self.identity.check(&tx)?;
        if version(&tx)? != expected {
            return Err(Error::stale());
        }
        let mut state = sql::load(&tx)?;
        tx.commit()?;
        if state.is_sample() {
            return Err(Error::denied());
        }
        apply(&mut state)?;
        state.validate()?;
        if state.workspace() != self.workspace()
            || state.incarnation() != self.incarnation()
            || state.device() != self.device()
            || state.person() != self.person()
        {
            return Err(Error::denied());
        }
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        if self.identity.check(&tx)? != generation || version(&tx)? != expected {
            return Err(Error::stale());
        }
        sql::consistent(&tx)?;
        queue.settle(&tx)?;
        sql::write(&tx, &state, true)?;
        tx.execute("INSERT INTO sync_record VALUES(1,?,?) ON CONFLICT(id) DO UPDATE SET version=excluded.version,sealed=excluded.sealed",params![next,sealed])?;
        pages.apply(&tx)?;
        sql::clean(&tx)?;
        sql::commit(tx)?;
        self.identity.floor.publish(generation + 1)?;
        self.name = state.name().into();
        Ok(next)
    }
}
