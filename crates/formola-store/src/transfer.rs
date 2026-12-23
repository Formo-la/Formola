//! Explicit no-clobber file operations. Backup retains local material.
//! A shareable export is still sensitive plaintext.
use super::*;
use formola_core::rows::{ArchiveReader, ArchiveWriter, MAX_ARCHIVE, MAX_LINE, MAX_TRANSFER};
use rusqlite::backup::{Backup, StepResult};
use std::{
    io::{BufRead, BufReader, BufWriter, Read, Write},
    time::Instant,
};
use tempfile::NamedTempFile;

#[cfg(test)]
thread_local! {
    static FAIL_SYNC: std::cell::RefCell<Option<PathBuf>> = const { std::cell::RefCell::new(None) };
}

pub(super) fn flush_dir(path: &Path) -> Result<()> {
    #[cfg(test)]
    if FAIL_SYNC.with_borrow(|p| p.as_deref() == Some(path)) {
        return Err(Error::storage());
    }
    #[cfg(unix)]
    File::open(sql::parent(path))?.sync_all()?;
    #[cfg(not(unix))]
    let _ = path;
    Ok(())
}

pub(super) fn finish(db: Connection) -> Result<()> {
    let busy: bool = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0))?;
    if busy {
        return Err(Error::new("busy"));
    }
    db.close().map_err(|_| Error::storage())
}

fn save(tmp: NamedTempFile, path: &Path, cancel: &dyn Fn() -> bool) -> Result<()> {
    tmp.as_file().sync_all()?;
    check_cancel(cancel)?;
    publish(tmp, path, || Ok(()))
}

// The destination is visible as soon as the link succeeds. Any subsequent
// failure needs reconciliation, even if syncing the directory itself failed.
pub(super) fn publish<T>(
    tmp: NamedTempFile,
    path: &Path,
    finish: impl FnOnce() -> Result<T>,
) -> Result<T> {
    tmp.persist_noclobber(path)
        .map_err(|e| Error::from(e.error))?;
    flush_dir(path)
        .and_then(|()| finish())
        .map_err(|e| Error { unknown: true, ..e })
}

fn read(source: &Path) -> Result<Vec<u8>> {
    if !source.symlink_metadata()?.is_file() {
        return Err(Error::invalid());
    }
    let file = File::open(source)?;
    if file.metadata()?.len() > MAX_TRANSFER as u64 {
        return Err(Error::limit());
    }
    let mut data = Vec::new();
    file.take(MAX_TRANSFER as u64 + 1).read_to_end(&mut data)?;
    if data.len() > MAX_TRANSFER {
        return Err(Error::limit());
    }
    Ok(data)
}

// The frame limit must apply before read_until allocates from an untrusted
// source. Also count bytes during the read, even if the file grows.
fn read_archive(
    source: &Path,
    limit: usize,
    fresh: State,
    mut consume: impl FnMut(formola_core::StorageRow) -> Result<()>,
) -> Result<()> {
    if !source.symlink_metadata()?.is_file() {
        return Err(Error::invalid());
    }
    let file = File::open(source)?;
    if file.metadata()?.len() > limit as u64 {
        return Err(Error::limit());
    }
    let suffix = Uuid::new_v4().simple().to_string()[..12].to_ascii_uppercase();
    let mut reader = ArchiveReader::new(fresh, &suffix, clock()?)?;
    let mut stream = BufReader::new(file);
    let mut remaining = limit;
    let mut line = Vec::new();
    loop {
        line.clear();
        let size = stream
            .by_ref()
            .take(MAX_LINE as u64 + 1)
            .read_until(b'\n', &mut line)?;
        if size == 0 {
            break;
        }
        remaining = remaining.checked_sub(size).ok_or_else(Error::limit)?;
        for row in reader.line(&line)? {
            consume(row)?;
        }
    }
    Ok(reader.finish()?)
}

fn fresh_state() -> Result<State> {
    Ok(State::new(
        &random(),
        "Import",
        &random(),
        &random(),
        &random(),
    )?)
}

fn copy_database(src: &Connection, dest: &Path) -> Result<()> {
    let tmp = NamedTempFile::new_in(sql::parent(dest))?;
    let mut out = sql::open(tmp.path(), true)?;
    let started = Instant::now();
    {
        // Keep a single WAL snapshot across steps. Without this transaction a
        // racing writer can restart the copy at page one on every step.
        let snapshot = src.unchecked_transaction()?;
        snapshot.query_row("SELECT generation FROM metadata WHERE id=1", [], |row| {
            row.get::<_, u64>(0)
        })?;
        let backup = Backup::new(&snapshot, &mut out)?;
        loop {
            if started.elapsed() > Duration::from_secs(30) {
                return Err(Error::new("timeout"));
            }
            match backup.step(128)? {
                StepResult::Done => break,
                StepResult::More => {}
                StepResult::Busy | StepResult::Locked => return Err(Error::new("busy")),
                _ => return Err(Error::storage()),
            }
        }
    }
    sql::inspect(&out)?;
    sql::integrity(&out)?;
    finish(out)?;
    save(tmp, dest, &|| false)
}

impl Workspace {
    /// Make and check a consistent SQLite online backup. No overwrite.
    pub fn backup(&mut self, dest: &Path) -> Result<()> {
        self.verify()?;
        copy_database(&self.conn, dest)
    }

    /// Validate a selected backup, then fork only portable data into a fresh
    /// local workspace. Never resume credentials, sender keys or synced identity.
    pub fn restore(path: &Path, source: &Path) -> Result<Self> {
        if !source.symlink_metadata()?.is_file() {
            return Err(Error::invalid());
        }
        let mut conn = sql::open(source, false)?;
        let tx = conn.transaction()?;
        sql::inspect(&tx)?;
        sql::integrity(&tx)?;
        Self::carry(path, &tx, false)
    }

    /// Portable records of one checked snapshot under a fresh local identity.
    /// The person changes too, unless the source is this person's own.
    pub(super) fn carry(path: &Path, source: &Connection, same_person: bool) -> Result<Self> {
        let find = |kind, id: &str| pages::lookup(source, kind, id)?.ok_or_else(Error::storage);
        let local = find("local", "0")?;
        let suffix = Uuid::new_v4().simple().to_string()[..12].to_ascii_uppercase();
        let fresh = State::new(&random(), "Recovery", &random(), &random(), &random())?;
        let (mut recovery, state, me) = if same_person {
            let me = pages::header(source)?.person().to_owned();
            let row = find("person", &me)?;
            let (recovery, state) =
                formola_core::rows::Recovery::succeed(local, &row, fresh, &suffix, clock()?)?;
            (recovery, state, me)
        } else {
            let (recovery, state) =
                formola_core::rows::Recovery::start(local, fresh, &suffix, clock()?)?;
            (recovery, state, String::new())
        };
        Self::stage(path, state, None, |dest| {
            let out = dest.transaction_with_behavior(TransactionBehavior::Exclusive)?;
            let mut source=source.prepare("SELECT * FROM records WHERE kind IN ('issue','comment','person','history','retired') AND (kind!='person' OR id!=?) ORDER BY kind,id")?;
            let mut rows = source.query([me])?;
            while let Some(raw) = rows.next()? {
                let mut row = pages::record(raw)?;
                if let Some(issue) = recovery.transfer(&mut row)? {
                    sql::index(&out, issue, &row.id, true)?;
                }
                let digest = sql::checksum(&row.kind, &row.id, &row.data);
                out.prepare_cached("INSERT INTO records VALUES(?,?,?,?)")?
                    .execute(params![row.kind, row.id, row.data, digest])?;
            }
            sql::clean(&out)?;
            sql::commit(out)
        })
    }

    /// Stream a consistent portable v2 snapshot to a new file. Includes
    /// Trash. The standard 128 MiB transfer limit applies.
    pub fn export(&mut self, dest: &Path) -> Result<()> {
        self.export_cancellable(dest, &|| false)
    }

    /// Cancellation is checked before each audit and transfer step, and
    /// again after syncing the temporary file, before publication.
    pub fn export_cancellable(&mut self, dest: &Path, cancel: &dyn Fn() -> bool) -> Result<()> {
        self.write_portable(dest, MAX_TRANSFER, cancel)
    }

    /// Explicit large-file profile of the same sensitive plaintext format.
    /// The maximum file size is 1 GiB. No overwrite or partial publication.
    pub fn export_archive(&mut self, dest: &Path) -> Result<()> {
        self.export_archive_cancellable(dest, &|| false)
    }

    /// See [Self::export_cancellable] for the cancellation boundary.
    pub fn export_archive_cancellable(
        &mut self,
        dest: &Path,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        self.write_portable(dest, MAX_ARCHIVE, cancel)
    }

    fn write_portable(
        &mut self,
        dest: &Path,
        limit: usize,
        cancel: &dyn Fn() -> bool,
    ) -> Result<()> {
        check_cancel(cancel)?;
        let mut tmp = NamedTempFile::new_in(sql::parent(dest))?;
        self.name = self.read(|db, header| {
            sql::integrity_cancellable(db, cancel)?;
            let local = pages::lookup(db, "local", "0")?.ok_or_else(Error::storage)?;
            let start = match pages::lookup(db, "history", "00000000000000000000")? {
                Some(r) => r.history_sequence()?,
                None => "0".into(),
            };
            let mut writer = ArchiveWriter::new(&local, &start)?;
            if header.shared() {
                let mut keys =
                    db.prepare("SELECT * FROM records WHERE kind IN ('issue','retired')")?;
                let mut cursor = keys.query([])?;
                while let Some(raw) = cursor.next()? {
                    check_cancel(cancel)?;
                    writer.reserve(&pages::record(raw)?.reservation_key()?)?;
                }
            }
            let mut sink = BufWriter::new(tmp.as_file_mut());
            let mut remaining = limit;
            let mut write = |bytes: Vec<u8>| -> Result<()> {
                check_cancel(cancel)?;
                remaining = remaining
                    .checked_sub(bytes.len())
                    .ok_or_else(Error::limit)?;
                sink.write_all(&bytes)?;
                Ok(())
            };
            write(writer.header()?)?;
            let mut statement = db.prepare("SELECT * FROM records WHERE kind=? ORDER BY id")?;
            for kind in ["person", "issue", "comment", "retired", "history"] {
                let mut rows = statement.query([kind])?;
                while let Some(raw) = rows.next()? {
                    write(writer.row(&pages::record(raw)?)?)?;
                }
            }
            write(writer.finish()?)?;
            sink.flush()?;
            Ok(header.name().to_owned())
        })?;
        // A successful sink write alone does not validate the file.
        read_archive(tmp.path(), limit, fresh_state()?, |_| check_cancel(cancel))?;
        save(tmp, dest, cancel)
    }

    /// Consume a validated plaintext transfer in a fresh file.
    pub fn import(path: &Path, source: &Path) -> Result<Self> {
        Self::read_portable(path, source, MAX_TRANSFER)
    }

    /// Consume a large portable v2 file under a fresh local identity.
    /// A file within the archive limit may still exceed a database limit.
    pub fn import_archive(path: &Path, source: &Path) -> Result<Self> {
        Self::read_portable(path, source, MAX_ARCHIVE)
    }

    fn read_portable(path: &Path, source: &Path, limit: usize) -> Result<Self> {
        let fresh = fresh_state()?;
        // Only the empty bootstrap identity is cloned. Rows go directly to
        // the hidden staging database. stage audits all references, records,
        // counters and indexes before committing the no-clobber install.
        Self::stage(path, fresh.clone(), None, |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Exclusive)?;
            tx.execute("DELETE FROM records", [])?;
            let mut bytes = 0usize;
            let mut count = 0usize;
            {
                let mut insert = tx.prepare("INSERT INTO records VALUES(?,?,?,?)")?;
                read_archive(source, limit, fresh, |row| {
                    count += 1;
                    bytes += row.data.len();
                    if count > 2_000_000 || bytes > 1 << 30 || row.data.len() > 1 << 22 {
                        return Err(Error::limit());
                    }
                    if row.kind == "issue" {
                        row.project(|issue| sql::index(&tx, issue, &row.id, true))??;
                    }
                    let digest = sql::checksum(&row.kind, &row.id, &row.data);
                    insert.execute(params![row.kind, row.id, row.data, digest])?;
                    if row.kind == "local" {
                        let head = formola_core::Segment::read(vec![row])?.head();
                        tx.execute("UPDATE metadata SET head=? WHERE id=1", [head])?;
                    }
                    Ok(())
                })?;
            }
            sql::clean(&tx)?;
            sql::commit(tx)
        })
    }

    /// Recover portable records from an authenticated checkpoint as a new local
    /// workspace. Its person, who holds the recovery key, stays who they were.
    /// `named` learns the new identity before anything is written, and can stop.
    pub fn fork<E: From<Error>>(
        path: &Path,
        state: &State,
        named: impl FnOnce(&State) -> std::result::Result<(), E>,
    ) -> std::result::Result<Self, E> {
        let mut next = Self::validate_transfer(state.export_jsonl().map_err(Error::from)?)?;
        next.continue_as(state.person()).map_err(Error::from)?;
        named(&next)?;
        Ok(Self::install(path, next, None)?)
    }

    pub(super) fn validate_transfer(bytes: Vec<u8>) -> Result<State> {
        let suffix = Uuid::new_v4().simple().to_string()[..12].to_ascii_uppercase();
        let mut state =
            State::import_jsonl(&bytes, &random(), &random(), &random(), &random(), &suffix)?;
        state.start_import_grace(clock()?)?;
        Ok(state)
    }

    /// Convert a legacy local JSON fixture. Never modify the original.
    pub fn migrate_v1(path: &Path, source: &Path) -> Result<Self> {
        let legacy = serde_json::from_slice(&read(source)?).map_err(|_| Error::invalid())?;
        let state = State::from_v1(
            &legacy,
            &random(),
            &random(),
            &random(),
            &random(),
            clock()?,
        )?;
        Self::install(path, state, None)
    }

    /// Upgrade internal SQLite layouts one through three to four under the exclusive maintenance
    /// lease. A verified copy must have been published first. Never auto-upgrade.
    pub fn upgrade(path: &Path, expected: &str, backup: &Path) -> Result<()> {
        let _exclusive = sql::lease(path, true, ".lease")?;
        let anchor = sql::anchor(path)?;
        let mut db = sql::open(path, true)?;
        if sql::inspect(&db)? >= sql::VERSION {
            return Err(Error::incompatible());
        }
        if !db
            .prepare("SELECT 1 FROM metadata WHERE workspace=? AND anchor=?")?
            .exists(params![expected, anchor])?
        {
            return Err(Error::denied());
        }
        let (incarnation, generation): (String, u64) = db.query_row(
            "SELECT incarnation,generation FROM metadata WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )?;
        if continuity::Floor::new(path, &anchor, expected, &incarnation).minimum()? > generation {
            return Err(Error::denied());
        }
        copy_database(&db, backup)?;
        sql::migrate(&mut db)
    }
}

#[cfg(test)]
#[test]
fn lost_directory_sync_is_unknown_only_after_publication() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("origin");
    let mut w = Workspace::create(&path, "Core").unwrap();
    let export = dir.path().join("archive");
    FAIL_SYNC.set(Some(export.clone()));
    let error = w.export_archive(&export).unwrap_err();
    assert!(export.is_file());
    assert_eq!(error.code(), "storage");
    assert!(error.unknown());
    let retry = w.export_archive(&export).unwrap_err();
    assert_eq!(retry.code(), "conflict");
    assert!(!retry.unknown());

    let copy = dir.path().join("copy");
    FAIL_SYNC.set(Some(copy.clone()));
    let error = Workspace::import_archive(&copy, &export).err().unwrap();
    assert!(copy.is_file());
    assert_eq!(error.code(), "storage");
    assert!(error.unknown());
    FAIL_SYNC.set(None);

    let db = sql::open(&copy, false).unwrap();
    let id: String = db
        .query_row("SELECT workspace FROM metadata", [], |r| r.get(0))
        .unwrap();
    drop(db);
    assert_ne!(id, w.workspace());
    Workspace::open(&copy, &id).unwrap().verify().unwrap();
}
