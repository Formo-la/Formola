//! Explicit no-clobber file operations. Backup retains local material.
//! A shareable export is still sensitive plaintext.
use super::*;
use formola_core::rows::MAX_TRANSFER;
use rusqlite::backup::{Backup, StepResult};
use std::{
    io::{Read, Write},
    time::Instant,
};
use tempfile::NamedTempFile;

pub(super) fn flush_dir(path: &Path) -> Result<()> {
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

fn save(tmp: NamedTempFile, path: &Path) -> Result<()> {
    tmp.as_file().sync_all()?;
    tmp.persist_noclobber(path)
        .map_err(|e| Error::from(e.error))?;
    flush_dir(path)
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
    save(tmp, dest)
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
        let local = tx
            .prepare("SELECT * FROM records WHERE kind='local' AND id='0'")?
            .query([])?
            .next()?
            .map(pages::record)
            .transpose()?
            .ok_or_else(Error::storage)?;
        let suffix = Uuid::new_v4().simple().to_string()[..12].to_ascii_uppercase();
        let fresh = State::new(&random(), "Recovery", &random(), &random(), &random())?;
        let (mut recovery, state) =
            formola_core::rows::Recovery::start(local, fresh, &suffix, clock()?)?;
        Self::stage(path, state, None, |dest| {
            let out = dest.transaction_with_behavior(TransactionBehavior::Exclusive)?;
            let mut source=tx.prepare("SELECT * FROM records WHERE kind IN ('issue','comment','person','history','retired') ORDER BY kind,id")?;
            let mut rows = source.query([])?;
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

    /// Stream a consistent portable snapshot to a new file. Includes Trash.
    pub fn export(&mut self, dest: &Path) -> Result<()> {
        let mut tmp = NamedTempFile::new_in(sql::parent(dest))?;
        self.inspect_state(|s| {
            let mut sink = std::io::BufWriter::new(tmp.as_file_mut());
            s.write_jsonl(|line| {
                sink.write_all(line)
                    .map_err(|_| formola_core::Error::storage_error())
            })?;
            sink.flush()?;
            Ok(())
        })?;
        Self::validate_transfer(read(tmp.path())?)?;
        save(tmp, dest)
    }

    /// Consume a validated plaintext transfer in a fresh file.
    pub fn import(path: &Path, source: &Path) -> Result<Self> {
        let state = Self::validate_transfer(read(source)?)?;
        Self::install(path, state, None)
    }

    /// Recover portable records from an authenticated checkpoint as a new local workspace.
    pub fn fork(path: &Path, state: &State) -> Result<Self> {
        let state = Self::validate_transfer(state.export_jsonl()?)?;
        Self::install(path, state, None)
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
