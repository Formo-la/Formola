//! Device-only management and idempotency metadata. Neither plaintext nor
//! credentials, permits or raw URLs are ever persisted in this ledger.
use super::*;
use rusqlite::{Connection, OpenFlags, OptionalExtension, params};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(super) struct Intent {
    pub scope: String,
    pub op: String,
    pub reference: String,
    pub action: Action,
    pub edition: u64,
    pub projection: String,
    pub policy: String,
    pub generation: u64,
    pub head: u64,
    pub source: Option<String>,
    pub revision: Option<String>,
    pub count: Option<u64>,
    pub cursor: String,
    pub started: u64,
    pub automatic: bool,
    pub previous_expiry: Option<u64>,
    pub ttl: Option<u8>,
    pub preserve: bool,
}

/// Private management entry. Only the public link may leave a trusted client.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct CopyRecord {
    pub reference: String,
    pub link: String,
    pub edition: u64,
    pub expires: Option<u64>,
    pub withdrawn: bool,
    pub source: Option<String>,
    pub updated: u64,
    pub count: Option<u64>,
    pub sequence: u64,
    pub automatic: bool,
    pub generation: u64,
    pub(super) cursor: String,
    pub(super) policy: String,
}
fn encode<T: Serialize>(value: &T) -> Result<String> {
    serde_json::to_string(value).map_err(|_| Error::Storage)
}
fn decode<T: serde::de::DeserializeOwned>(value: String) -> Result<T> {
    serde_json::from_str(&value).map_err(|_| Error::Storage)
}

pub(super) struct Journal(Connection);

#[cfg(unix)]
fn connect(path: &Path) -> Result<Connection> {
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
    let root = path.parent().ok_or(Error::Invalid)?;
    let meta = root.symlink_metadata()?;
    let user = rustix::process::geteuid().as_raw();
    if !path.is_absolute()
        || root.canonicalize()? != root
        || !meta.is_dir()
        || meta.mode() & 0o077 != 0
        || meta.uid() != user
    {
        return Err(Error::Denied);
    }
    if !path.try_exists()? {
        std::fs::File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)?
            .sync_all()?;
        std::fs::File::open(root)?.sync_all()?;
    }
    let f = path.symlink_metadata()?;
    if !f.is_file() || f.uid() != user || f.mode() & 0o077 != 0 || f.nlink() != 1 {
        return Err(Error::Denied);
    }
    Ok(Connection::open_with_flags(
        path,
        OpenFlags::SQLITE_OPEN_READ_WRITE
            | OpenFlags::SQLITE_OPEN_NOFOLLOW
            | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?)
}
#[cfg(not(unix))]
fn connect(_: &Path) -> Result<Connection> {
    Err(Error::Denied)
}

impl Journal {
    pub fn open(path: &Path, identity: &str) -> Result<Self> {
        let mut db = connect(path)?;
        db.busy_timeout(std::time::Duration::from_millis(250))?;
        db.execute_batch(
            "PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL; PRAGMA secure_delete=ON;",
        )?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let app: i64 = tx.query_row("PRAGMA application_id", [], |r| r.get(0))?;
        let version: i64 = tx.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        if app == 0 && version == 0 {
            let occupied: bool =
                tx.query_row("SELECT EXISTS(SELECT 1 FROM sqlite_master)", [], |r| {
                    r.get(0)
                })?;
            if occupied {
                return Err(Error::Denied);
            }
            tx.execute_batch("PRAGMA application_id=1179669809; PRAGMA user_version=1;")?;
        } else if app != 1179669809 || version != 1 {
            return Err(Error::Denied);
        }
        tx.execute_batch("
            CREATE TABLE IF NOT EXISTS pauses(ref TEXT PRIMARY KEY);
            CREATE TABLE IF NOT EXISTS publication_identity(id INTEGER PRIMARY KEY, scope TEXT NOT NULL, policy TEXT);
            CREATE TABLE IF NOT EXISTS published(ref TEXT PRIMARY KEY, edition INTEGER NOT NULL, data TEXT NOT NULL);
            CREATE TABLE IF NOT EXISTS attempts(op TEXT PRIMARY KEY, ref TEXT NOT NULL,
                intent TEXT NOT NULL, receipt TEXT, at INTEGER NOT NULL, badge INTEGER NOT NULL);
            CREATE UNIQUE INDEX IF NOT EXISTS unresolved ON attempts(ref) WHERE receipt IS NULL;
            CREATE UNIQUE INDEX IF NOT EXISTS pending_badge ON attempts(badge) WHERE receipt IS NULL AND badge=1;
        ")?;
        tx.execute(
            "INSERT OR IGNORE INTO publication_identity VALUES(1,?,NULL)",
            [identity],
        )?;
        let prior: String = tx.query_row(
            "SELECT scope FROM publication_identity WHERE id=1",
            [],
            |r| r.get(0),
        )?;
        if prior != identity {
            return Err(Error::Denied);
        }
        tx.commit()?;
        Ok(Self(db))
    }
    pub fn accepted(&self) -> Result<Option<String>> {
        Ok(self.0.query_row(
            "SELECT policy FROM publication_identity WHERE id=1",
            [],
            |r| r.get(0),
        )?)
    }
    pub fn accept(&self, revision: &str) -> Result<()> {
        self.0.execute(
            "UPDATE publication_identity SET policy=? WHERE id=1",
            [revision],
        )?;
        Ok(())
    }
    pub fn list(&self) -> Result<Vec<CopyRecord>> {
        self.0
            .prepare("SELECT data FROM published ORDER BY ref")?
            .query_map([], |r| r.get::<_, String>(0))?
            .map(|r| decode(r?))
            .collect()
    }
    pub fn find(&self, reference: &str) -> Result<CopyRecord> {
        let row = self
            .0
            .query_row("SELECT data FROM published WHERE ref=?", [reference], |r| {
                r.get(0)
            })
            .optional()?;
        let item: CopyRecord = decode(row.ok_or(Error::Stale)?)?;
        if item.reference != reference || item.withdrawn {
            return Err(Error::Stale);
        }
        Ok(item)
    }
    pub fn outstanding(&self) -> Result<Vec<String>> {
        Ok(self
            .0
            .prepare("SELECT op FROM attempts WHERE receipt IS NULL ORDER BY op")?
            .query_map([], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn operation(&self, op: &str) -> Result<Option<(Intent, Option<Receipt>)>> {
        let row: Option<(String, Option<String>)> = self
            .0
            .query_row(
                "SELECT intent,receipt FROM attempts WHERE op=?",
                [op],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        row.map(|(p, r)| Ok((decode(p)?, r.map(decode).transpose()?)))
            .transpose()
    }
    pub fn has_badge(&self) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT EXISTS(SELECT 1 FROM published WHERE json_extract(data,'$.count') IS NOT NULL AND json_extract(data,'$.withdrawn')=0)",
            [],
            |row| row.get(0),
        )?)
    }
    pub fn budget(&self, now: u64) -> Result<()> {
        let today = now / 86400 * 86400;
        let n: u64 = self.0.query_row(
            "SELECT count(*) FROM attempts WHERE badge=1 AND at>=? AND receipt IS NOT NULL",
            [today],
            |r| r.get(0),
        )?;
        if n >= 12 {
            return Err(Error::Limit);
        }
        Ok(())
    }
    pub fn reserve(&mut self, intent: &Intent) -> Result<()> {
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let edition = tx
            .query_row(
                "SELECT edition FROM published WHERE ref=?",
                [&intent.reference],
                |r| r.get::<_, u64>(0),
            )
            .optional()?
            .unwrap_or(0);
        if edition != intent.edition {
            return Err(Error::Stale);
        }
        if intent.automatic
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM pauses WHERE ref=?)",
                [&intent.reference],
                |r| r.get::<_, bool>(0),
            )?
        {
            return Err(Error::Denied);
        }
        let inserted = tx.execute(
            "INSERT OR IGNORE INTO attempts VALUES(?,?,?,NULL,?,?)",
            params![
                intent.op,
                intent.reference,
                encode(intent)?,
                intent.started,
                intent.action == Action::Badge
            ],
        )?;
        if inserted != 1 {
            return Err(Error::Pending);
        }
        tx.commit()?;
        Ok(())
    }
    pub fn forget(&self, op: &str) -> Result<()> {
        self.0
            .execute("DELETE FROM attempts WHERE op=? AND receipt IS NULL", [op])?;
        Ok(())
    }
    pub fn finish(&mut self, i: &Intent, r: &Receipt, now: u64) -> Result<()> {
        if r.op != i.op
            || r.edition != i.edition + 1
            || !opaque(&r.link, 64)
            || r.withdrawn != (i.action == Action::Withdraw)
            || r.expires.is_some_and(|n| n > MAX_INT)
            || (r.withdrawn || i.action == Action::Badge) && r.expires.is_some()
        {
            return Err(Error::Unknown);
        }
        if i.edition != 0 && self.find(&i.reference)?.link != r.link {
            return Err(Error::Unknown);
        }
        if i.preserve {
            if i.previous_expiry != r.expires {
                return Err(Error::Unknown);
            }
        } else if let Some(days) = i.ttl {
            let lifetime = u64::from(days) * 86400;
            let expiry = r.expires.ok_or(Error::Unknown)?;
            if expiry.saturating_add(30) < i.started + lifetime
                || expiry > now.saturating_add(lifetime + 30)
            {
                return Err(Error::Unknown);
            }
        } else if r.expires.is_some() {
            return Err(Error::Unknown);
        }
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let paused: bool = tx.query_row(
            "SELECT EXISTS(SELECT 1 FROM pauses WHERE ref=?)",
            [&i.reference],
            |r| r.get(0),
        )?;
        let row = CopyRecord {
            reference: i.reference.clone(),
            link: r.link.clone(),
            expires: r.expires,
            withdrawn: r.withdrawn,
            edition: r.edition,
            source: i.source.clone(),
            cursor: i.cursor.clone(),
            sequence: i.head,
            count: i.count,
            generation: i.generation,
            automatic: i.automatic && !r.withdrawn && !paused,
            policy: i.policy.clone(),
            updated: now,
        };
        let saved=tx.execute("INSERT INTO published VALUES(?,?,?) ON CONFLICT(ref) DO UPDATE SET edition=excluded.edition,data=excluded.data WHERE published.edition=?",
           params![i.reference,r.edition,encode(&row)?,i.edition])?;
        let resolved = tx.execute(
            "UPDATE attempts SET receipt=?,at=? WHERE op=? AND receipt IS NULL AND intent=?",
            params![encode(r)?, now, i.op, encode(i)?],
        )?;
        if saved != 1 || resolved != 1 {
            return Err(Error::Unknown);
        }
        tx.execute(
            "DELETE FROM attempts WHERE receipt IS NOT NULL AND at<=?",
            [now.saturating_sub(30 * 86400)],
        )?;
        tx.commit()?;
        Ok(())
    }
    pub fn stop(&mut self, reference: &str) -> Result<()> {
        let mut row = self.find(reference)?;
        if row.count.is_none() {
            return Err(Error::Invalid);
        }
        row.automatic = false;
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute("INSERT OR IGNORE INTO pauses VALUES(?)", [reference])?;
        let updated = tx.execute(
            "UPDATE published SET data=? WHERE ref=? AND edition=?",
            params![encode(&row)?, reference, row.edition],
        )?;
        if updated != 1 {
            return Err(Error::Stale);
        }
        tx.commit()?;
        Ok(())
    }
}

impl Journal {
    /// Remove only confirmed, expired management metadata. Preserve uncertain
    /// operations and their references for manual reconciliation.
    pub fn prune(&mut self, now: u64) -> Result<usize> {
        let cut = now.saturating_sub(30 * 86400);
        let tx = self
            .0
            .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        tx.execute(
            "DELETE FROM attempts WHERE receipt IS NOT NULL AND at<=?",
            [cut],
        )?;
        let removed = tx.execute(
            "DELETE FROM published WHERE
             ((json_extract(data,'$.withdrawn')=1 AND json_extract(data,'$.updated')<=?1)
              OR json_extract(data,'$.expires')<=?1)
             AND NOT EXISTS(SELECT 1 FROM attempts WHERE ref=published.ref AND receipt IS NULL)",
            [cut],
        )?;
        if removed != 0 {
            tx.execute(
                "DELETE FROM pauses WHERE NOT EXISTS(SELECT 1 FROM published WHERE ref=pauses.ref)",
                [],
            )?;
        }
        tx.commit()?;
        Ok(removed)
    }
}
