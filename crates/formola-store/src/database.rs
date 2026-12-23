//! All statement execution and host storage policy lives on the native side.
use super::*;
use formola_core::StorageRow;
use rusqlite::{OpenFlags, limits::Limit, params};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions, TryLockError};
use std::path::PathBuf;
use std::time::Instant;

const BASE: &str = include_str!("../migrations/001.sql");
const EXTENSIONS: &str = include_str!("../migrations/002.sql");
const APPLICATION: i64 = 1179603533;
pub(crate) const VERSION: i64 = 4;
const SYNC_PAGES: &str = include_str!("../migrations/004.sql");
const PAGES: &str = include_str!("../migrations/003.sql");
pub(super) const MAX_STATE: usize = 256 * 1024 * 1024;
/// How long to wait for what other processes hold for moments at a time.
const PATIENCE: Duration = Duration::from_millis(250);

pub(crate) fn parent(path: &Path) -> &Path {
    path.parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."))
}

fn local_directory(path: &Path) -> Result<PathBuf> {
    let dir = parent(path).canonicalize()?;
    if dir.components().any(|c| {
        let name = c.as_os_str().to_string_lossy().to_lowercase();
        matches!(
            name.as_str(),
            "dropbox"
                | "onedrive"
                | "icloud drive"
                | "google drive"
                | "mobile documents"
                | "nextcloud"
                | "syncthing"
        ) || name.starts_with("onedrive - ")
    }) {
        return Err(Error::denied());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let meta = dir.metadata()?;
        if meta.mode() & 0o022 != 0 {
            return Err(Error::denied());
        }
    }
    #[cfg(target_os = "linux")]
    {
        let mounts = std::fs::read_to_string("/proc/self/mountinfo")?;
        let kind = mounts
            .lines()
            .filter_map(|line| {
                let (before, after) = line.split_once(" - ")?;
                let mount = before
                    .split_ascii_whitespace()
                    .nth(4)?
                    .replace("\\040", " ");
                dir.starts_with(&mount)
                    .then_some((mount.len(), after.split_ascii_whitespace().next()?))
            })
            .max_by_key(|x| x.0)
            .ok_or_else(Error::denied)?
            .1;
        if !matches!(
            kind,
            "ext2"
                | "ext3"
                | "ext4"
                | "xfs"
                | "btrfs"
                | "overlay"
                | "tmpfs"
                | "zfs"
                | "f2fs"
                | "bcachefs"
        ) {
            return Err(Error::denied());
        }
    }
    Ok(dir)
}

/// Release the open file description when its owner finishes. A child
/// between fork and exec may still hold a duplicate when this file closes.
#[derive(Debug)]
pub(super) struct Lease(pub(super) File);

impl Drop for Lease {
    fn drop(&mut self) {
        // Closing still runs on failure. Another owner must acquire the OS lock.
        let _ = self.0.unlock();
    }
}

pub(super) fn lease(path: &Path, exclusive: bool, purpose: &str) -> Result<Lease> {
    locked_file(path, exclusive, purpose).map(Lease)
}

/// The same for one that nobody keeps longer than a single command takes.
pub(super) fn short_lease(path: &Path, purpose: &str) -> Result<Lease> {
    let file = lock_file(path, purpose)?;
    lock_soon(&file, true)?;
    Ok(Lease(file))
}

pub(super) fn lock_soon(file: &File, exclusive: bool) -> Result<()> {
    let start = Instant::now();
    loop {
        match try_lock(file, exclusive) {
            Err(TryLockError::WouldBlock) if start.elapsed() < PATIENCE => {
                std::thread::sleep(Duration::from_millis(1))
            }
            Err(TryLockError::WouldBlock) => return Err(Error::new("busy")),
            Err(TryLockError::Error(_)) => return Err(Error::storage()),
            Ok(()) => return Ok(()),
        }
    }
}

fn try_lock(file: &File, exclusive: bool) -> std::result::Result<(), TryLockError> {
    if exclusive {
        file.try_lock()
    } else {
        file.try_lock_shared()
    }
}

// For callers that explicitly manage release (installation and public sync).
pub(super) fn locked_file(path: &Path, exclusive: bool, purpose: &str) -> Result<File> {
    let file = lock_file(path, purpose)?;
    try_lock(&file, exclusive).map_err(|_| Error::new("busy"))?;
    Ok(file)
}

fn lock_file(path: &Path, purpose: &str) -> Result<File> {
    let dir = local_directory(path)?;
    let mut name = path.file_name().ok_or_else(Error::invalid)?.to_owned();
    name.push(purpose);
    let lease = dir.join(name);
    if lease.is_symlink() {
        return Err(Error::denied());
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let f = opts.open(&lease)?;
    if !f.metadata()?.is_file() {
        return Err(Error::denied());
    }
    Ok(f)
}

pub(crate) fn anchor(path: &Path) -> Result<Vec<u8>> {
    anchor_for(path, path)
}

pub(crate) fn anchor_for(path: &Path, source: &Path) -> Result<Vec<u8>> {
    let meta = source.symlink_metadata()?;
    if !meta.file_type().is_file() {
        return Err(Error::denied());
    }
    let mut hash = Sha256::new();
    hash.update(
        parent(path)
            .canonicalize()?
            .join(path.file_name().ok_or_else(Error::invalid)?)
            .as_os_str()
            .as_encoded_bytes(),
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        if meta.mode() & 0o077 != 0 || meta.nlink() != 1 {
            return Err(Error::denied());
        }
        hash.update(meta.ino().to_be_bytes());
    }
    Ok(hash.finalize().to_vec())
}

pub(crate) fn open(path: &Path, writable: bool) -> Result<Connection> {
    let mode = if writable {
        OpenFlags::SQLITE_OPEN_READ_WRITE
    } else {
        OpenFlags::SQLITE_OPEN_READ_ONLY
    };
    let db = Connection::open_with_flags(
        path,
        mode | OpenFlags::SQLITE_OPEN_NOFOLLOW | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.busy_timeout(PATIENCE)?;
    db.set_limit(Limit::SQLITE_LIMIT_LENGTH, 129 * 1024 * 1024)?;
    db.set_limit(Limit::SQLITE_LIMIT_ATTACHED, 0)?;
    db.execute_batch(
        "PRAGMA trusted_schema=OFF;PRAGMA foreign_keys=ON;PRAGMA recursive_triggers=ON;",
    )?;
    if writable {
        // Never convert an unrelated or future database on open.
        if path.metadata()?.len() == 0 {
            db.execute_batch("PRAGMA journal_mode=WAL;")?;
        }
        db.execute_batch("PRAGMA synchronous=FULL;")?;
        let configured:bool=db.query_row("SELECT journal_mode='wal' AND synchronous=2 AND foreign_keys=1 FROM pragma_journal_mode,pragma_synchronous,pragma_foreign_keys",[],|r|r.get(0))?;
        if !configured {
            return Err(Error::incompatible());
        }
    }
    Ok(db)
}

fn shape(db: &Connection) -> Result<Vec<u8>> {
    let mut stmt =
        db.prepare("SELECT sql FROM sqlite_schema WHERE sql IS NOT NULL ORDER BY type,name")?;
    let mut rows = stmt.query([])?;
    let mut hash = Sha256::new();
    while let Some(row) = rows.next()? {
        let sql: String = row.get(0)?;
        hash.update(sql.as_bytes());
        hash.update([0]);
    }
    Ok(hash.finalize().to_vec())
}

fn schema(conn: &Connection, v: i64) -> Result<()> {
    conn.execute_batch(BASE)?;
    if v >= 2 {
        conn.execute_batch(EXTENSIONS)?;
    }
    if v >= 3 {
        conn.execute_batch(PAGES)?;
    }
    if v >= 4 {
        conn.execute_batch(SYNC_PAGES)?;
    }
    Ok(())
}

// Reviewed sqlite_schema fingerprints. Never execute the migration series
// in a second database just to open the first. Reproduce all versions using
// the pinned SQLite in the test below.
const SCHEMAS: [[u8; 32]; VERSION as usize] = [
    [
        36, 92, 57, 167, 104, 152, 78, 205, 38, 24, 93, 163, 225, 8, 246, 143, 46, 229, 181, 90,
        108, 232, 120, 138, 213, 88, 82, 66, 19, 230, 24, 183,
    ],
    [
        7, 136, 26, 79, 15, 192, 250, 32, 116, 1, 212, 87, 70, 132, 136, 147, 85, 144, 117, 167,
        199, 233, 186, 235, 193, 114, 73, 217, 151, 211, 96, 26,
    ],
    [
        203, 88, 203, 88, 66, 241, 51, 88, 195, 171, 193, 202, 82, 98, 137, 152, 162, 236, 100,
        102, 240, 66, 136, 24, 50, 26, 251, 178, 30, 192, 156, 141,
    ],
    [
        134, 106, 238, 174, 206, 177, 235, 201, 186, 183, 66, 187, 225, 190, 211, 185, 16, 202,
        148, 122, 250, 11, 58, 72, 218, 56, 199, 243, 46, 50, 169, 73,
    ],
];

#[test]
fn every_layout_has_the_reviewed_shape() {
    for version in 1..=VERSION {
        let model = Connection::open_in_memory().unwrap();
        schema(&model, version).unwrap();
        assert_eq!(shape(&model).unwrap(), SCHEMAS[(version - 1) as usize]);
    }
}
pub(crate) fn inspect(db: &Connection) -> Result<i64> {
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let app: i64 = db.pragma_query_value(None, "application_id", |r| r.get(0))?;
    if app != APPLICATION || !matches!(version, 1..=VERSION) {
        return Err(Error::incompatible());
    }
    let observed = shape(db)?;
    if observed != SCHEMAS[(version - 1) as usize] {
        return Err(Error::incompatible());
    }
    let (reader, writer, objects): (i64, i64, Vec<u8>) = db.query_row(
        "SELECT reader,writer,objects FROM metadata WHERE id=1",
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    if reader != version || writer != version || objects != observed {
        return Err(Error::incompatible());
    }
    Ok(version)
}

pub(crate) fn migrate(conn: &mut Connection) -> Result<()> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
    let version = inspect(&tx)?;
    if version >= VERSION {
        return Err(Error::incompatible());
    }
    integrity(&tx)?;
    if version == 1 {
        tx.execute_batch(EXTENSIONS)?;
    }
    if version < 3 {
        tx.execute_batch(PAGES)?;
    }
    tx.execute_batch(SYNC_PAGES)?;
    tx.execute("UPDATE metadata SET objects=? WHERE id=1", [shape(&tx)?])?;
    inspect(&tx)?;
    rebuild(&tx)?;
    commit(tx)
}

pub(crate) fn init(
    conn: &mut Connection,
    s: &State,
    location: &[u8],
    version: i64,
    sealed: Option<&[u8]>,
) -> Result<()> {
    s.validate()?;
    let tx = conn.transaction_with_behavior(TransactionBehavior::Exclusive)?;
    schema(&tx, version)?;
    tx.execute("INSERT INTO metadata(id,workspace,incarnation,person,device,anchor,reader,writer,head,generation,objects)
       VALUES(1,?1,?2,?3,?4,?5,?6,?6,?7,0,?8)",params![s.workspace(),s.incarnation(),s.person(),s.device(),location,version,s.head(),shape(&tx)?])?;
    write(&tx, s, true)?;
    if let Some(blob) = sealed {
        tx.execute("INSERT INTO sync_record VALUES(1,1,?)", [blob])?;
        if version >= 3 {
            clean(&tx)?
        }
    }
    commit(tx)
}

pub(crate) fn commit(tx: rusqlite::Transaction<'_>) -> Result<()> {
    tx.commit().map_err(uncommitted)
}

// A full disk ends a commit before its last frame is whole, and only that frame
// makes the others count. SQLite rolls back, so nothing happened. After any
// other storage failure the frame may be there, and only a new look can tell.
fn uncommitted(e: rusqlite::Error) -> Error {
    let full = e.sqlite_error_code() == Some(rusqlite::ErrorCode::DiskFull);
    let mut mapped = Error::from(e);
    mapped.unknown = mapped.code() == "storage" && !full;
    mapped
}

#[cfg(test)]
#[test]
fn only_a_full_disk_leaves_no_doubt_about_a_failed_commit() {
    use rusqlite::ffi;
    let outcome = |code| {
        let failure = rusqlite::Error::SqliteFailure(ffi::Error::new(code), None);
        let e = uncommitted(failure);
        (e.code(), e.unknown(), e.damaged)
    };
    assert_eq!(outcome(ffi::SQLITE_FULL), ("storage", false, false));
    assert_eq!(outcome(ffi::SQLITE_IOERR), ("storage", true, false));
    let sync = ffi::SQLITE_IOERR_FSYNC;
    assert_eq!(outcome(sync), ("storage", true, false));
    assert_eq!(outcome(ffi::SQLITE_CORRUPT), ("storage", true, true));
    assert_eq!(outcome(ffi::SQLITE_BUSY), ("busy", false, false));
}

pub(crate) struct Identity {
    pub(crate) layout: i64,
    pub(crate) workspace: String,
    pub(crate) incarnation: String,
    pub(crate) person: String,
    pub(crate) device: String,
    pub(crate) anchor: Vec<u8>,
    pub(crate) schema_version: i64,
    pub(crate) floor: continuity::Floor,
}

impl Identity {
    pub(crate) fn read(
        db: &Connection,
        expected: &str,
        location: Vec<u8>,
        path: &Path,
    ) -> Result<Self> {
        let layout = inspect(db)?;
        if layout < 3 {
            return Err(Error::incompatible());
        }
        let (workspace, incarnation, person, device, stored): (
            String,
            String,
            String,
            String,
            Vec<u8>,
        ) = db.query_row(
            "SELECT workspace,incarnation,person,device,anchor FROM metadata WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
        )?;
        if expected != workspace || location != stored {
            return Err(Error::denied());
        }
        let schema_version = db.pragma_query_value(None, "schema_version", |r| r.get(0))?;
        let floor = continuity::Floor::new(path, &location, &workspace, &incarnation);
        Ok(Self {
            floor,
            layout,
            workspace,
            incarnation,
            person,
            device,
            anchor: location,
            schema_version,
        })
    }

    pub(crate) fn check(&self, db: &Connection) -> Result<u64> {
        // First operation after BEGIN. In WAL mode a commit can advance the floor
        // while an earlier reader is still using its original SQLite snapshot.
        // Capture the minimum before the first SELECT, never after it. Immediate
        // transactions already exclude a writer advancing past their snapshot.
        self.check_at(db, self.floor.minimum()?)
    }

    pub(super) fn check_at(&self, db: &Connection, minimum: u64) -> Result<u64> {
        let mut stmt=db.prepare_cached("SELECT generation FROM metadata, pragma_user_version,pragma_schema_version,pragma_application_id
            WHERE metadata.id=1 AND workspace=?1 AND incarnation=?2 AND person=?3 AND device=?4
            AND anchor=?5 AND reader=?6 AND writer=?6 AND user_version=?6 AND schema_version=?7 AND application_id=?8")?;
        let generation = stmt
            .query_row(
                params![
                    self.workspace,
                    self.incarnation,
                    self.person,
                    self.device,
                    self.anchor,
                    self.layout,
                    self.schema_version,
                    APPLICATION
                ],
                |r| r.get(0),
            )
            .map_err(|e| {
                if matches!(e, rusqlite::Error::QueryReturnedNoRows) {
                    Error::incompatible()
                } else {
                    e.into()
                }
            })?;
        if generation < minimum {
            return Err(Error::denied());
        }
        Ok(generation)
    }
}

pub(super) fn checksum(kind: &str, id: &str, bytes: &[u8]) -> [u8; 32] {
    let mut hash = Sha256::new();
    hash.update(kind.as_bytes());
    hash.update([0]);
    hash.update(id.as_bytes());
    hash.update([0]);
    hash.update(bytes);
    hash.finalize().into()
}

pub(crate) fn load(db: &Connection) -> Result<State> {
    consistent(db)?;
    if db.query_row("SELECT bytes FROM metadata WHERE id=1", [], |r| {
        r.get::<_, usize>(0)
    })? > MAX_STATE
    {
        return Err(Error::limit());
    }
    let mut stmt =
        db.prepare_cached("SELECT kind,id,payload,checksum FROM records ORDER BY kind,id")?;
    let mut data = stmt.query([])?;
    let mut count = 0;
    let mut bytes = 0usize;
    let mut failure = None;
    // Keep one encoded preimage live at a time. Never turn a failed read
    // into an early EOF, even if the remaining prefix could validate.
    let stream = std::iter::from_fn(|| {
        let next = (|| -> Result<Option<StorageRow>> {
            let Some(row) = data.next()? else {
                return Ok(None);
            };
            let record = pages::record(row)?;
            count += 1;
            bytes = bytes
                .checked_add(record.data.len())
                .ok_or_else(Error::limit)?;
            if bytes > MAX_STATE || count > 2_000_000 {
                return Err(Error::limit());
            }
            Ok(Some(record))
        })();
        next.transpose().map(|item| {
            item.map_err(|error| {
                failure = Some(error);
                formola_core::Error::storage_error()
            })
        })
    });
    let s = State::hydrate_rows(stream).map_err(|_| failure.unwrap_or_else(Error::storage))?;
    let matches:bool=db.query_row("SELECT EXISTS(SELECT 1 FROM metadata WHERE id=1 AND workspace=? AND incarnation=? AND person=? AND device=? AND head=? AND records=? AND bytes=?)",
      params![s.workspace(),s.incarnation(),s.person(),s.device(),s.head(),count,bytes],|r|r.get(0))?;
    if !matches {
        return Err(Error::storage());
    }
    Ok(s)
}

pub(super) fn index(
    db: &Connection,
    issue: formola_core::rows::IndexedIssue<'_>,
    id: &str,
    v3: bool,
) -> Result<()> {
    if v3 {
        db.prepare_cached("INSERT INTO issues VALUES(?,?,?,?,?,?,?,?,?,?,?)")?
            .execute(params![
                id,
                issue.key,
                issue.sequence,
                issue.live,
                issue.status,
                issue.priority,
                issue.assignee,
                issue.cycle,
                issue.parent,
                issue.deleted,
                issue.terms
            ])?;
    } else {
        db.prepare_cached("INSERT INTO issues VALUES(?,?,?,?,?,?,?,?,?)")?
            .execute(params![
                id,
                issue.key,
                issue.sequence,
                issue.live,
                issue.status,
                issue.priority,
                issue.assignee,
                issue.cycle,
                issue.parent
            ])?;
    }
    for label in issue.labels {
        db.prepare_cached("INSERT INTO labels VALUES(?,?)")?
            .execute(params![id, label])?;
    }
    Ok(())
}

pub(crate) fn write(db: &Connection, s: &State, rebuild: bool) -> Result<()> {
    let version: i64 = db.pragma_query_value(None, "user_version", |r| r.get(0))?;
    let v3 = version >= 3;
    if !rebuild {
        return save(db, s.head(), s.delta()?, |id| Ok(s.indexed_issue(id)?), v3);
    }
    db.execute_batch("DELETE FROM records; DELETE FROM issues; DELETE FROM totals;")?;
    let mut insert =
        db.prepare_cached("INSERT INTO records(kind,id,payload,checksum) VALUES (?,?,?,?)")?;
    let mut failure = None;
    let result = s.visit_rows(|row| {
        let store = (|| -> Result<()> {
            if row.kind == "issue" {
                index(db, s.indexed_issue(&row.id)?, &row.id, v3)?;
            }
            let digest = checksum(&row.kind, &row.id, &row.data);
            insert.execute(params![row.kind, row.id, row.data, digest])?;
            Ok(())
        })();
        store.map_err(|error| {
            failure = Some(error);
            formola_core::Error::storage_error()
        })
    });
    if let Some(error) = failure {
        return Err(error);
    }
    result?;
    finish_generation(db, s.head(), v3)
}
pub(super) fn save<'a>(
    db: &Connection,
    head: u64,
    rows: Vec<StorageRow>,
    lookup: impl Fn(&str) -> Result<formola_core::rows::IndexedIssue<'a>>,
    v3: bool,
) -> Result<()> {
    let mut upsert=db.prepare_cached("INSERT INTO records(kind,id,payload,checksum) VALUES (?,?,?,?) ON CONFLICT(kind,id) DO UPDATE SET payload=excluded.payload,checksum=excluded.checksum")?;
    for row in rows {
        if row.kind == "issue" {
            db.prepare_cached("DELETE FROM issues WHERE id=?")?
                .execute([&row.id])?;
            if !row.data.is_empty() {
                index(db, lookup(&row.id)?, &row.id, v3)?;
            }
        }
        if row.data.is_empty() {
            db.prepare_cached("DELETE FROM records WHERE kind=? AND id=?")?
                .execute(params![row.kind, row.id])?;
        } else {
            let digest = checksum(&row.kind, &row.id, &row.data);
            upsert.execute(params![row.kind, row.id, row.data, digest])?;
        }
    }
    finish_generation(db, head, v3)
}

fn finish_generation(db: &Connection, head: u64, v3: bool) -> Result<()> {
    db.prepare_cached("UPDATE metadata SET head=?,generation=generation+1 WHERE id=1")?
        .execute([head])?;
    if v3 {
        clean(db)?;
    }
    Ok(())
}

pub(crate) fn rebuild(db: &Connection) -> Result<()> {
    if !db
        .prepare("SELECT 1 FROM consistency WHERE id=1 AND dirty IN (0,1)")?
        .exists([])?
    {
        return Err(Error::storage());
    }
    db.execute_batch("DELETE FROM totals; DELETE FROM labels; DELETE FROM issues;")?;
    let mut ids = db.prepare("SELECT * FROM records WHERE kind='issue' ORDER BY id")?;
    let mut rows = ids.query([])?;
    while let Some(row) = rows.next()? {
        let r = pages::record(row)?;
        r.project(|issue| index(db, issue, &r.id, true))
            .map_err(|_| Error::storage())??;
    }
    clean(db)?;
    integrity(db)
}

pub(super) fn clean(db: &Connection) -> Result<()> {
    if db
        .prepare_cached("UPDATE consistency SET dirty=0 WHERE id=1")?
        .execute([])?
        != 1
    {
        return Err(Error::storage());
    }
    Ok(())
}
pub(super) fn consistent(db: &Connection) -> Result<()> {
    if !db
        .prepare_cached("SELECT 1 FROM consistency WHERE id=1 AND dirty=0")?
        .exists([])?
    {
        return Err(Error::storage());
    }
    Ok(())
}

pub(crate) fn integrity(db: &Connection) -> Result<()> {
    integrity_cancellable(db, &|| false)
}

pub(crate) fn integrity_cancellable(db: &Connection, cancel: &dyn Fn() -> bool) -> Result<()> {
    check_cancel(cancel)?;
    let ok: String = db.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
    if ok != "ok" || db.prepare("PRAGMA foreign_key_check")?.exists([])? {
        return Err(Error::storage());
    }
    let mut roots = vec![];
    let mut initial =
        db.prepare("SELECT * FROM records WHERE kind IN ('local','person','retired')")?;
    let mut rows = initial.query([])?;
    while let Some(r) = rows.next()? {
        check_cancel(cancel)?;
        roots.push(pages::record(r)?)
    }
    let mut audit = formola_core::rows::Audit::new(roots).map_err(|_| Error::storage())?;
    let mut refs = db.prepare("SELECT * FROM records WHERE kind IN ('issue','comment')")?;
    let mut rows = refs.query([])?;
    while let Some(r) = rows.next()? {
        check_cancel(cancel)?;
        audit
            .reference(pages::record(r)?)
            .map_err(|_| Error::storage())?;
    }
    audit.references_complete().map_err(|_| Error::storage())?;
    let mut counts = std::collections::BTreeMap::new();
    let mut issue_count = 0;
    let mut label_count = 0;
    let version = db.pragma_query_value::<i64, _>(None, "user_version", |r| r.get(0))?;
    let current = version >= 3;
    if current {
        consistent(db)?;
    }
    let mut stmt = db.prepare("SELECT * FROM records ORDER BY kind,id")?;
    let mut data = stmt.query([])?;
    let (mut n, mut bytes) = (0u64, 0u64);
    let mut projection = db.prepare("SELECT * FROM issues WHERE id=?")?;
    while let Some(raw) = data.next()? {
        check_cancel(cancel)?;
        let record = pages::record(raw)?;
        n += 1;
        bytes += record.data.len() as u64;
        let Some(core) = audit.inspect(&record).map_err(|_| Error::storage())? else {
            continue;
        };
        let id = &record.id;
        issue_count += 1;
        let mut matches = projection.query([id])?;
        let row = matches.next()?.ok_or_else(Error::storage)?;
        if row.get::<_, String>(1)? != core.key
            || row.get::<_, u64>(2)? != core.sequence
            || current
                && (row.get::<_, bool>(9)? != core.deleted || row.get::<_, i64>(10)? != core.terms)
            || row.get::<_, bool>(3)? != core.live
            || row.get::<_, String>(4)? != core.status
            || row.get::<_, String>(5)? != core.priority
            || row.get::<_, Option<String>>(6)?.as_deref() != core.assignee
            || row.get::<_, Option<i64>>(7)? != core.cycle
            || row.get::<_, Option<String>>(8)?.as_deref() != core.parent
        {
            return Err(Error::storage());
        }
        if core.live {
            *counts.entry(core.status.to_owned()).or_insert(0u64) += 1;
        }
        for label in core.labels {
            label_count += 1;
            if !db
                .prepare_cached("SELECT 1 FROM labels WHERE issue=? AND label=?")?
                .exists(params![id, label])?
            {
                return Err(Error::storage());
            }
        }
    }
    let (workspace, incarnation, person, device, head) = audit.binding();
    if version >= 2 {
        sync::checked_outbox(db, (workspace, person, device), -1, drop)?;
        if version >= 4
            && !db
                .prepare(
                    "SELECT 1 FROM metadata WHERE id=1 AND pending=(SELECT count(*) FROM outbox)",
                )?
                .exists([])?
        {
            return Err(Error::storage());
        }
    }
    if !db.prepare("SELECT 1 FROM metadata WHERE id=1 AND workspace=? AND incarnation=? AND person=? AND device=? AND head=? AND records=? AND bytes=?")?.exists(params![workspace,incarnation,person,device,head,n,bytes])? {return Err(Error::storage())}
    let mismatch:bool=db.query_row("SELECT (SELECT count(*) FROM issues)!=? OR (SELECT count(*) FROM labels)!=? OR (SELECT count(*) FROM totals)!=?",params![issue_count,label_count,counts.len()],|r|r.get(0))?;
    if mismatch {
        return Err(Error::storage());
    }
    for (status, count) in counts {
        if !db
            .prepare_cached("SELECT 1 FROM totals WHERE status=? AND n=?")?
            .exists(params![status, count])?
        {
            return Err(Error::storage());
        }
    }
    Ok(())
}
