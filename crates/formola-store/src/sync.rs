//! Compare-and-swap for the separate trusted sync adapter. No key material
//! or cryptographic processing enters ordinary domain decisions.
use super::*;
use formola_core::DomainEvent;
use rusqlite::OptionalExtension;

const MAX_SEALED: usize = 128 * 1024 * 1024;
fn check_sealed(blob: &[u8]) -> Result<()> {
    if blob.is_empty() || blob.len() > MAX_SEALED {
        return Err(Error::limit());
    }
    Ok(())
}

pub(super) fn enqueue(tx: &Connection, s: &State, p: &Value) -> Result<()> {
    if tx.prepare_cached("SELECT 1 FROM sync_record")?.exists([])? {
        let op = p["op"].as_str().ok_or_else(Error::invalid)?;
        let event = s.event(op).ok_or_else(Error::storage)?;
        let data = serde_json::to_vec(&event).map_err(|_| Error::storage())?;
        if data.len() > 524288 {
            return Err(Error::limit());
        }
        tx.execute(
            "INSERT INTO outbox(op,event) VALUES(?,?)",
            params![op, data],
        )?;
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
        emit(event);
    }
    Ok(())
}

fn version(tx: &Connection) -> Result<u64> {
    Ok(tx
        .query_row("SELECT version FROM sync_record WHERE id=1", [], |r| {
            r.get(0)
        })
        .optional()?
        .unwrap_or(0))
}

impl Workspace {
    /// Install an authenticated joined state and sealed W8 control record together.
    /// The caller owns group validation, anti-rollback and platform key protection.
    pub fn join(path: &Path, state: State, sealed: &[u8]) -> Result<Self> {
        check_sealed(sealed)?;
        if state.is_sample() {
            return Err(Error::denied());
        }
        Self::install(path, state, Some(sealed))
    }

    /// Hold this exclusive lease throughout a synchronization session. Ordinary
    /// local storage calls use a separate shared lease and may continue.
    pub fn sync_lease(&self) -> Result<File> {
        sql::lease(&self.path, true, ".sync")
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

    /// Exact size of the durable overlay, including entries beyond one page.
    pub fn sync_pending(&self) -> Result<u64> {
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        sql::consistent(&tx)?;
        Ok(tx.query_row("SELECT count(*) FROM outbox", [], |r| r.get(0))?)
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

    pub fn sync_cas(&mut self, expected: u64, sealed: &[u8]) -> Result<u64> {
        if expected == 0 {
            return self.sync_apply(expected, sealed, &[], |_| Ok(()));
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
        if tx.execute(
            "UPDATE sync_record SET version=?,sealed=? WHERE id=1 AND version=?",
            params![next, sealed, expected],
        )? != 1
        {
            return Err(Error::stale());
        }
        tx.execute("UPDATE metadata SET generation=generation+1 WHERE id=1", [])?;
        sql::clean(&tx)?;
        sql::commit(tx)?;
        self.identity.floor.publish(generation + 1)?;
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
        check_sealed(sealed)?;
        self.check_file()?;
        if acked.len() > 64 {
            return Err(Error::limit());
        }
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
        for op in acked {
            if tx.execute(
                "DELETE FROM outbox WHERE op=? AND position=(SELECT min(position) FROM outbox)",
                [op],
            )? != 1
            {
                return Err(Error::stale());
            }
        }
        sql::write(&tx, &state, true)?;
        tx.execute("INSERT INTO sync_record VALUES(1,?,?) ON CONFLICT(id) DO UPDATE SET version=excluded.version,sealed=excluded.sealed",params![next,sealed])?;
        sql::clean(&tx)?;
        sql::commit(tx)?;
        self.identity.floor.publish(generation + 1)?;
        self.name = state.name().into();
        Ok(next)
    }
}
