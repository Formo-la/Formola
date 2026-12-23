#![forbid(unsafe_code)]
//! Local, durable Formola workspaces. Open one handle per thread.
//!
//! Use only in a trusted local process with a private, approved data directory.
//! Inputs contain no caller identities, paths or device-supplied roles.
//! The returned receipt of a successful write follows the SQLite commit.
//!
//! ```
//! use formola_store::Workspace;
//! use serde_json::json;
//! let dir = tempfile::tempdir()?;
//! let mut db = Workspace::create(&dir.path().join("local.db"), "Core")?;
//! let result = db.query("issue.list", &json!({}), &|| false)?;
//! assert_eq!(result["items"], json!([]));
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```

mod continuity;
mod database;
mod draft;
pub use draft::DraftCommit;
mod grants;
mod pages;
mod removal;
pub use removal::Removal;
mod sync;
pub use sync::{SyncPages, SyncReader};
#[cfg(test)]
mod tests;
mod transfer;
mod view;
pub use view::ReadView;

use database as sql;
pub use formola_core::METHODS;
use formola_core::{Context, State, is_write, valid_id};
use rusqlite::{Connection, TransactionBehavior, params};
use serde_json::{Value, json};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use uuid::Uuid;

pub type Result<T> = std::result::Result<T, Error>;

/// Sanitized failure at the local boundary. No database diagnostics or paths.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    code: &'static str,
    unknown: bool,
    damaged: bool,
}
impl Error {
    pub fn code(&self) -> &'static str {
        self.code
    }
    /// When true, reconcile by operation ID before trying any further write.
    /// For file transfers, inspect the destination and registration first.
    pub fn unknown(&self) -> bool {
        self.unknown
    }
    fn new(code: &'static str) -> Self {
        Self {
            code,
            unknown: false,
            damaged: code == "storage",
        }
    }
    fn denied() -> Self {
        Self::new("denied")
    }
    fn storage() -> Self {
        Self::new("storage")
    }
    fn invalid() -> Self {
        Self::new("invalid")
    }
    fn incompatible() -> Self {
        Self::new("incompatible")
    }
    fn limit() -> Self {
        Self::new("limit")
    }
    fn stale() -> Self {
        Self::new("stale")
    }
}
impl From<formola_core::Error> for Error {
    fn from(e: formola_core::Error) -> Self {
        Self::new(e.code())
    }
}
impl From<rusqlite::Error> for Error {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        match e.sqlite_error_code() {
            Some(DatabaseBusy | DatabaseLocked) => Self::new("busy"),
            Some(ReadOnly) => Self::new("read_only"),
            Some(TooBig) => Self::limit(),
            Some(DatabaseCorrupt | NotADatabase) => Self::storage(),
            _ => Self {
                damaged: false,
                ..Self::storage()
            },
        }
    }
}
impl From<std::io::Error> for Error {
    fn from(e: std::io::Error) -> Self {
        use std::io::ErrorKind::*;
        match e.kind() {
            NotFound => Self::new("absent"),
            AlreadyExists => Self::new("conflict"),
            PermissionDenied => Self::denied(),
            _ => Self {
                damaged: false,
                ..Self::storage()
            },
        }
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code)
    }
}
impl std::error::Error for Error {}

fn random() -> String {
    Uuid::new_v4().to_string()
}
fn clock() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::new("unavailable"))?
        .as_secs())
}
fn check_cancel(cancel: &dyn Fn() -> bool) -> Result<()> {
    if cancel() {
        Err(Error::new("cancelled"))
    } else {
        Ok(())
    }
}

/// A writer and reader handle. Every call verifies
/// its transaction's durable generation, including reads after a competing write.
pub struct Workspace {
    conn: Connection,
    seek: pages::Hint,
    _lease: sql::Lease,
    identity: sql::Identity,
    path: PathBuf,
    name: String,
    prefix: String,
    suspect: std::cell::Cell<bool>,
    initial_retention_review: bool,
}

impl Workspace {
    /// Create a local workspace in a new file in a private existing directory.
    pub fn create(path: &Path, name: &str) -> Result<Self> {
        Self::install(
            path,
            State::new(&random(), name, &random(), &random(), &random())?,
            None,
        )
    }

    /// Create an isolated synthetic Core workspace only on explicit request.
    pub fn sample(path: &Path) -> Result<Self> {
        Self::install(
            path,
            State::sample(&random(), &random(), &random(), &random())?,
            None,
        )
    }

    fn install(path: &Path, state: State, sealed: Option<&[u8]>) -> Result<Self> {
        Self::stage(path, state, sealed, |_| Ok(()))
    }

    fn stage(
        path: &Path,
        state: State,
        sealed: Option<&[u8]>,
        populate: impl FnOnce(&mut Connection) -> Result<()>,
    ) -> Result<Self> {
        state.validate()?;
        let guard = sql::locked_file(path, true, ".lease")?;
        if path.try_exists()? {
            return Err(Error::new("conflict"));
        }
        // Build in the same directory, checkpoint and close before the no-clobber link.
        let staged = tempfile::NamedTempFile::new_in(sql::parent(path))?;
        let mut conn = sql::open(staged.path(), true)?;
        let location = sql::anchor_for(path, staged.path())?;
        sql::init(&mut conn, &state, &location, sql::VERSION, sealed)?;
        populate(&mut conn)?;
        sql::integrity(&conn)?;
        transfer::finish(conn)?;
        staged.as_file().sync_all()?;
        continuity::Floor::new(path, &location, state.workspace(), state.incarnation())
            .create(1)?;
        transfer::publish(staged, path, || {
            // A just-forked child can hold the old description until exec.
            // Release the exclusive lease before taking a new shared one.
            guard.unlock()?;
            drop(guard);
            Self::open(path, state.workspace())
        })
    }

    /// Open an installed workspace. Refuses copied databases and unsupported schemas.
    pub fn open(path: &Path, expected: &str) -> Result<Self> {
        if !valid_id(expected) {
            return Err(Error::invalid());
        }
        let lease = sql::lease(path, false, ".lease")?;
        let location = sql::anchor(path)?;
        let mut conn = sql::open(path, true)?;
        // Discover the candidate binding separately. Recheck all its fields
        // and the installation floor in the actual read transaction below.
        let identity = sql::Identity::read(&conn, expected, location, &path.canonicalize()?)?;
        let tx = conn.transaction()?;
        let generation = identity.check(&tx)?;
        let state = pages::header(&tx)?;
        let initial_retention_review = pages::due(&tx, clock()?)?;
        tx.commit()?;
        identity.floor.publish(generation)?;
        Ok(Self {
            conn,
            seek: Default::default(),
            _lease: lease,
            identity,
            path: path.canonicalize()?,
            name: state.name().into(),
            prefix: state.prefix().into(),
            suspect: Default::default(),
            initial_retention_review,
        })
    }

    pub fn workspace(&self) -> &str {
        &self.identity.workspace
    }
    pub fn person(&self) -> &str {
        &self.identity.person
    }
    pub fn device(&self) -> &str {
        &self.identity.device
    }
    pub fn incarnation(&self) -> &str {
        &self.identity.incarnation
    }
    /// Name at the last successful read or write. Re-query settings for the latest.
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn prefix(&self) -> &str {
        &self.prefix
    }

    /// A local invalidation hint for trusted brokers. Compare only within
    /// the same open handle. A generation is never an authorization credential.
    pub fn generation(&self) -> Result<u64> {
        self.read(|db, _| view::generation(db))
    }
    pub fn capabilities(&mut self) -> Result<Value> {
        self.read(|db,s|{
            let id=&self.identity;
            let rights=if s.owner(){json!(["read","write","owner"])}else{json!(["read","write"])};
            // The queue of unsent edits exists only where a native store keeps it.
            let operations: Vec<_> = METHODS.iter().chain(&["sync.pending"]).collect();
            Ok(json!({"workspace":id.workspace,"incarnation":id.incarnation,"changeCursor":s.cursor(pages::history_len(db)?),
                "operations":operations,"rights":rights,"person":id.person,"device":id.device}))
        })
    }

    pub fn can_delegate(&mut self) -> Result<bool> {
        self.read(|db, s| {
            Ok(s.can_delegate() && !db.prepare("SELECT 1 FROM sync_record")?.exists([])?)
        })
    }

    /// On startup, request elapsed-time proof before collecting eligible
    /// tombstones. A true value alone never authorizes a purge.
    pub fn retention_review_on_open(&self) -> bool {
        self.initial_retention_review
    }

    /// Local-only report for an explicit export, enrollment or maintenance review.
    pub fn maintenance(&mut self) -> Result<Value> {
        let mut status=self.read(|db,_|{
            let mut root=db.prepare("SELECT * FROM records WHERE kind='local'")?;
            let mut rows=root.query([])?;
            let mut scan=formola_core::rows::Maintenance::start(pages::record(rows.next()?.ok_or_else(Error::storage)?)?,clock()?)?;
            let mut stmt=db.prepare("SELECT * FROM records WHERE kind IN ('person','issue','comment','history') ORDER BY kind,id")?;
            let mut data=stmt.query([])?;
            while let Some(row)=data.next()?{scan.inspect(&pages::record(row)?).map_err(|_|Error::storage())?}
            Ok(scan.finish())
        })?;
        status["databaseBytes"] = json!(self.path.metadata()?.len().to_string());
        let mut wal = self.path.as_os_str().to_owned();
        wal.push("-wal");
        let size = match std::fs::metadata(wal) {
            Ok(meta) => meta.len(),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => 0,
            Err(e) => return Err(e.into()),
        };
        status["walBytes"] = json!(size.to_string());
        status["pending"] = json!(self.sync_pending()?.to_string());
        Ok(status)
    }

    fn check_file(&self) -> Result<()> {
        if self.suspect.get() {
            return Err(Error::storage());
        }
        self.check_anchor()
    }

    fn check_anchor(&self) -> Result<()> {
        if sql::anchor(&self.path)? != self.identity.anchor {
            return Err(Error::denied());
        }
        Ok(())
    }

    fn read<T>(
        &self,
        f: impl FnOnce(&Connection, &formola_core::Segment) -> Result<T>,
    ) -> Result<T> {
        self.check_file()?;
        let tx = self.conn.unchecked_transaction()?;
        self.identity.check(&tx)?;
        let value = pages::header(&tx)
            .and_then(|h| f(&tx, &h))
            .inspect_err(|e| {
                if e.damaged {
                    self.suspect.set(true)
                }
            })?;
        tx.commit()?;
        Ok(value)
    }
    /// Read a consistent snapshot. `cancel` must be a nonblocking cancellation
    /// and deadline check only. It must never reenter the database.
    pub fn query(&mut self, method: &str, p: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
        let (value, name) = self.query_at(method, p, cancel, None)?;
        self.name = name;
        Ok(value)
    }

    fn query_at(
        &self,
        method: &str,
        p: &Value,
        cancel: &dyn Fn() -> bool,
        generation: Option<u64>,
    ) -> Result<(Value, String)> {
        if is_write(method) {
            return Err(Error::invalid());
        }
        check_cancel(cancel)?;
        let c = Context::local("", clock()?);
        let (mut value, name) = self.read(|db, h| {
            if let Some(required) = generation
                && view::generation(db)? != required
            {
                return Err(Error::stale());
            }
            Ok((
                pages::query(db, h, &c, method, p, cancel, &self.seek)?,
                h.name().to_owned(),
            ))
        })?;
        if method == "operation.get" {
            value["durability"] = json!("local");
        }
        check_cancel(cancel)?;
        Ok((value, name))
    }

    /// Inspect a durable local receipt. A missing receipt alone does not prove
    /// that another writer has stopped.
    pub fn receipt(&mut self, op: &str) -> Result<Value> {
        self.query("operation.get", &json!({"op":op}), &|| false)
    }

    pub fn changes(&mut self, p: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
        self.query("changes.list", p, cancel)
    }

    /// Execute one trusted local-v2 request. No external effects are dispatched.
    pub fn call(&mut self, method: &str, p: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
        if is_write(method) {
            self.execute(method, p, cancel)
        } else {
            self.query(method, p, cancel)
        }
    }

    /// Perform one conditional local command. Supply a nonblocking flag or
    /// clock check, never an I/O callback. Reconcile an unknown outcome by op.
    pub fn execute(&mut self, method: &str, p: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
        self.write(method, p, cancel, Source::Local)
    }

    /// For the trusted adapter after verifying repository evidence.
    pub fn call_github(
        &mut self,
        method: &str,
        p: &Value,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.write(method, p, cancel, Source::Github)
    }

    fn write(
        &mut self,
        method: &str,
        p: &Value,
        cancel: &dyn Fn() -> bool,
        source: Source<'_>,
    ) -> Result<Value> {
        self.write_inner(method, p, cancel, source)
            .inspect_err(|e| {
                if e.damaged {
                    self.suspect.set(true)
                }
            })
    }
    fn write_inner(
        &mut self,
        method: &str,
        p: &Value,
        cancel: &dyn Fn() -> bool,
        source: Source<'_>,
    ) -> Result<Value> {
        if !is_write(method) {
            return Err(Error::invalid());
        }
        check_cancel(cancel)?;
        self.check_file()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let generation = self.identity.check(&tx)?;
        check_cancel(cancel)?;
        let (revision, now) = (random(), clock()?);
        let ctx = match source {
            Source::Local | Source::Reviewed => Context::local(&revision, now),
            Source::Github => Context::github(&revision, now),
            Source::Grant(g) if g.command => Context::command(&revision, now),
            Source::Grant(_) => Context::delegated(&revision, now),
        };
        // Approval may predate enrollment. Check permission and debit in the
        // *same* immediate transaction as the effect, including for proposals
        // which become ordinary person edits only on a separate human review.
        let delegated = if !matches!(source, Source::Local) {
            let header = pages::header(&tx)?;
            if !header.can_delegate() || tx.prepare("SELECT 1 FROM sync_record")?.exists([])? {
                return Err(Error::denied());
            }
            if let Source::Grant(g) = source {
                match g.prepare(&tx, &header, method, p)? {
                    grants::Prepared::Retry(receipt) => {
                        check_cancel(cancel)?;
                        return Ok(receipt);
                    }
                    grants::Prepared::Submit(mapped) => Some((g, header, mapped)),
                }
            } else {
                None
            }
        } else {
            // Mediated requests already checked this in pages::header.
            sql::consistent(&tx)?;
            None
        };
        let command = delegated.as_ref().map_or(p, |(_, _, args)| args);
        let (mut receipt, changed, name) = match pages::edit(&tx, &ctx, source, method, command)? {
            Some(edit) => edit,
            None => {
                // Only the legacy shared workspace without a sync record
                // requires full-state validation. It cannot accept a grant.
                if !matches!(source, Source::Local) {
                    return Err(Error::denied());
                }
                let mut state = sql::load(&tx)?;
                let head = state.head();
                let receipt = state.apply(&ctx, method, command)?;
                let changed = state.head() != head;
                if changed {
                    sql::write(&tx, &state, false)?;
                    if state
                        .event(command["op"].as_str().ok_or_else(Error::invalid)?)
                        .is_some()
                    {
                        sync::enqueue(&tx, command)?;
                    }
                }
                (receipt, changed, state.name().to_owned())
            }
        };
        receipt["durability"] = json!("local");
        if let Some((g, header, _)) = delegated {
            g.record(&tx, &header, method, p, &mut receipt)?;
            sql::clean(&tx)?;
        }
        let generation = generation
            .checked_add(u64::from(changed))
            .ok_or_else(Error::limit)?;
        check_cancel(cancel)?;
        sql::commit(tx)?;
        self.identity.floor.publish(generation)?;
        self.name = name;
        Ok(receipt)
    }

    /// Open for explicit projection repair after a dirty-index refusal. Verify
    /// all authority and the reconstructed indexes before committing anything.
    pub fn repair(path: &Path, expected: &str) -> Result<()> {
        let _lease = sql::lease(path, true, ".lease")?;
        let mut db = sql::open(path, true)?;
        let id = sql::Identity::read(&db, expected, sql::anchor(path)?, &path.canonicalize()?)?;
        let tx = db.transaction_with_behavior(TransactionBehavior::Exclusive)?;
        id.check(&tx)?;
        sql::inspect(&tx)?;
        sql::rebuild(&tx)?;
        sql::commit(tx)
    }
    /// Discard only the rebuildable issue, label and count indexes. A
    /// damaged authoritative row prevents any repair from committing.
    pub fn rebuild_projections(&mut self) -> Result<()> {
        self.check_anchor()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        self.identity.check(&tx)?;
        sql::inspect(&tx)?;
        sql::rebuild(&tx)?;
        sql::commit(tx)?;
        self.suspect.set(false);
        Ok(())
    }

    pub fn verify(&mut self) -> Result<()> {
        self.check_file()?;
        let tx = self.conn.transaction()?;
        self.identity.check(&tx)?;
        sql::inspect(&tx)?;
        if let Err(e) = sql::integrity(&tx) {
            self.suspect.set(e.damaged);
            return Err(e);
        }
        tx.commit()?;
        Ok(())
    }

    /// Run after independent continuous-clock confirmation. Never expire
    /// encrypted or unsent data on a local clock.
    pub fn purge(&mut self, trusted_now: u64) -> Result<usize> {
        if trusted_now > clock()? {
            return Err(Error::denied());
        }
        self.check_file()?;
        let tx = self
            .conn
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let generation = self.identity.check(&tx)?;
        if tx.prepare("SELECT 1 FROM sync_record")?.exists([])? {
            return Err(Error::denied());
        }
        let n = pages::purge(&tx, trusted_now)?;
        sql::commit(tx)?;
        if n > 0 {
            self.identity.floor.publish(generation + 1)?;
        }
        Ok(n)
    }

    /// Request a nonblocking WAL checkpoint. Returns (busy, total pages, checkpointed).
    pub fn checkpoint(&self) -> Result<(bool, i64, i64)> {
        self.check_file()?;
        Ok(self
            .conn
            .query_row("PRAGMA wal_checkpoint(PASSIVE)", [], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?))
            })?)
    }
}

#[derive(Clone, Copy)]
enum Source<'a> {
    Local,
    Reviewed,
    Github,
    Grant(grants::Grant<'a>),
}
