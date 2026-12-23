//! Linux SQLite adapter. All served paths require TLS at a trusted reverse proxy.
use super::*;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::path::Path;
use std::time::Duration;

pub fn open(path: &Path) -> Result<Connection> {
    let db = Connection::open(path).map_err(|_| Storage)?;
    db.busy_timeout(Duration::from_secs(2))
        .map_err(|_| Storage)?;
    let v: u32 = db
        .pragma_query_value(None, "user_version", |r| r.get(0))
        .map_err(|_| Storage)?;
    if v > 1 {
        return Err(Version);
    }
    db.execute_batch("PRAGMA journal_mode=WAL;PRAGMA synchronous=FULL;PRAGMA trusted_schema=OFF;")
        .map_err(|_| Storage)?;
    if v == 0 {
        db.execute_batch("BEGIN IMMEDIATE; CREATE TABLE IF NOT EXISTS records(handle TEXT NOT NULL,key TEXT NOT NULL,value BLOB NOT NULL, PRIMARY KEY(handle,key)) WITHOUT ROWID; PRAGMA user_version=1; COMMIT;").map_err(|_|Storage)?;
    }
    Ok(db)
}
struct Sql<'a>(&'a Connection, &'a str);
impl Records for Sql<'_> {
    fn get(&self, k: &str) -> Result<Option<Vec<u8>>> {
        self.0
            .prepare_cached("SELECT value FROM records WHERE handle=? AND key=?")
            .map_err(|_| Storage)?
            .query_row((self.1, k), |r| r.get(0))
            .optional()
            .map_err(|_| Storage)
    }
    fn set(&self, k: &str, v: &[u8]) -> Result<()> {
        self.0.prepare_cached("INSERT INTO records VALUES(?,?,?) ON CONFLICT(handle,key) DO UPDATE SET value=excluded.value").map_err(|_|Storage)?.execute(params![self.1,k,v]).map_err(|_|Storage)?;
        Ok(())
    }
    fn delete(&self, k: &str) -> Result<()> {
        self.0
            .execute("DELETE FROM records WHERE handle=? AND key=?", (self.1, k))
            .map_err(|_| Storage)?;
        Ok(())
    }
    fn clean(&self, prefix: &str) -> Result<u32> {
        self.0.execute("DELETE FROM records WHERE handle=?1 AND key IN (SELECT key FROM records WHERE handle=?1 AND key>=?2 AND key<?3 LIMIT 128)",(self.1,prefix,format!("{prefix}~"))).map(|n|n as u32).map_err(|_|Storage)
    }
}
/// Rows that belong to no single workspace. A handle is always 64 digits.
const OPEN: &str = "invitations";

fn random() -> Result<String> {
    let mut b = [0; 32];
    getrandom::fill(&mut b).map_err(|_| Storage)?;
    Ok(hex::encode(b))
}
pub fn issue(db: &mut Connection, workspace: &str, mode: &str, now: u64) -> Result<String> {
    if !valid(workspace, 64) || !matches!(mode, "ticket" | "recovery" | "purge") {
        return Err(Invalid);
    }
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| Storage)?;
    let records = Sql(&tx, workspace);
    let state = load_state(&records)?;
    if mode == "purge" {
        if !state.is_some_and(|s| {
            s.retired || s.r#gen == 0 && s.pending.is_some_and(|p| p.start + 86400 <= now)
        }) {
            return Err(Denied);
        }
        mailbox::clear(&records, &Sql(&tx, OPEN))?;
        tx.execute("DELETE FROM records WHERE handle=?", [workspace])
            .map_err(|_| Storage)?;
        tx.commit().map_err(|_| Storage)?;
        return Ok("removed".into());
    }
    if (mode == "ticket") != state.is_none() || state.is_some_and(|s| s.retired || s.r#gen == 0) {
        return Err(Denied);
    }
    let secret = random()?;
    save(&records, mode, &(credential(&secret)?, now + 300))?;
    tx.commit().map_err(|_| Storage)?;
    Ok(secret)
}
pub fn request(
    db: &mut Connection,
    op: &str,
    body: &[u8],
    bearer: &str,
    ticket: &str,
    now: u64,
) -> Result<Vec<u8>> {
    if op == "capabilities" && body.is_empty() {
        return capabilities(false);
    }
    if op == "enroll" {
        let input = enroll::parse(body)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| Storage)?;
        let result = enroll::run(&Sql(&tx, &input.handle), &input, bearer, now)?;
        tx.commit().map_err(|_| Storage)?;
        return result.ok_or(Denied);
    }
    if matches!(op, "invite" | "pair" | "send" | "receive" | "abort") {
        let (mut h, bytes) = mailbox::parse_mail(body)?;
        let call = mailbox::Call {
            op,
            bearer,
            ticket,
            now,
        };
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|_| Storage)?;
        let open = Sql(&tx, OPEN);
        let found = mailbox::find(&open, &call, &mut h)?;
        let result = mailbox::run(&Sql(&tx, &h.handle), &open, &call, &h, bytes, found)?;
        tx.commit().map_err(|_| Storage)?;
        return Ok(result);
    }
    // Only this adapter accepts explicit team activation. The ordinary
    // operator ticket is still consumed atomically. The stored group format
    // sets the actual transition cap, including on retries and restarts.
    let team = op == "activate-team16";
    let op = if team { "activate" } else { op };
    let p = parse_limited(op, body, 16)?;
    let handle_id = p.handle().to_owned();
    let slot = p.h.slot.clone();
    let tx = db
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|_| Storage)?;
    let records = Sql(&tx, &handle_id);
    let recovery = op == "recovery";
    if op == "activate" || recovery {
        let mode = if recovery { "recovery" } else { "ticket" };
        let (expected, expiry) = load::<(String, u64)>(&records, mode)?.ok_or(Denied)?;
        if now >= expiry || !equal(&credential(ticket)?, &expected) {
            return Err(Denied);
        }
        if !recovery {
            records.delete(mode)?;
        }
    }
    let digest = if recovery {
        String::new()
    } else {
        credential(bearer)?
    };
    let result = handle_group(
        &records,
        op,
        p,
        Auth {
            digest: &digest,
            alias: &slot,
            now,
            initialize: op == "activate",
            recovery,
            admitted: &[],
        },
        team,
    )?;
    if op == "retire" {
        records.delete(enroll::KEY)?;
    }
    if matches!(op, "transition" | "retire") {
        mailbox::clear(&records, &Sql(&tx, OPEN))?;
    }
    tx.commit().map_err(|_| Storage)?;
    Ok(result)
}
