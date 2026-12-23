//! Device-only GitHub adapter. The caller is the trusted grant and credential host.
//! It must never pass a GitHub credential or this API to a delegated client.
#![forbid(unsafe_code)]
pub mod device;
#[cfg(any(target_os = "linux", target_os = "macos"))]
pub mod editor;
#[cfg(feature = "https")]
pub mod https;
mod observe;
pub use observe::SessionEvidence;
mod publish;
use formola_store::Workspace;
pub use publish::comment;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    path::Path,
    time::{Duration, Instant},
};
use zeroize::{Zeroize, Zeroizing};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Error {
    Invalid,
    Storage,
    Denied,
    Stale,
    Busy,
    RateLimited(u64),
    Unavailable,
    Ambiguous,
    Incomplete,
    Revoked,
    Cancelled,
    Unknown,
    LocalAfterRemote,
}
pub type Result<T> = std::result::Result<T, Error>;
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Error::Storage
    }
}
impl From<formola_store::Error> for Error {
    fn from(e: formola_store::Error) -> Self {
        match e.code() {
            "stale" | "conflict" => Error::Stale,
            "denied" | "read_only" => Error::Denied,
            "cancelled" => Error::Cancelled,
            _ => Error::Storage,
        }
    }
}
pub enum Method {
    Get,
    Post,
    Patch,
}
/// All requests are relative to the fixed REST origin. Mocks receive synthetic data only.
pub trait Transport {
    fn request(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        token: &str,
        remaining: Duration,
    ) -> Result<Value>;
}
fn valid_part(s: &str) -> bool {
    (1..=100).contains(&s.len())
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"-_.".contains(&b))
        && !s.starts_with('.')
        && !s.ends_with('.')
        && !s.contains("..")
        && !s.ends_with(".lock")
}
fn refname(s: &str) -> bool {
    s.len() <= 240 && !s.starts_with('-') && s.split('/').all(valid_part)
}
fn sha(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}
fn slug(s: &str) -> String {
    s.split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|v| !v.is_empty())
        .map(str::to_ascii_lowercase)
        .collect::<Vec<_>>()
        .join("-")
}
/// Generate preview bytes. Any change requires renewed review.
pub fn branch(login: &str, key: &str, title: Option<&str>) -> Result<String> {
    let alias = slug(login);
    let key = key.to_ascii_lowercase();
    if alias.is_empty() || !valid_part(&key) || key.len() > 58 {
        return Err(Error::Invalid);
    }
    let user = alias[..alias.len().min(16).min(59 - key.len())].trim_end_matches('-');
    let mut out = format!("{user}/{key}");
    if let Some(t) = title {
        let suffix = slug(&t.split_whitespace().take(2).collect::<Vec<_>>().join(" "));
        if !suffix.is_empty() && out.len() + 1 < 60 {
            out.push('-');
            out.push_str(&suffix[..suffix.len().min(60 - out.len())]);
            out.truncate(out.trim_end_matches('-').len());
        }
    }
    if !refname(&out) {
        return Err(Error::Invalid);
    }
    Ok(out)
}

/// Verified previously by the trusted installation chooser. Bind one generation to one device.
#[derive(Clone)]
pub struct Binding {
    pub generation: String,
    pub account: u64,
    pub repository: u64,
    pub owner: String,
    pub name: String,
    pub private: bool,
    pub base: String,
    pub workspace: String,
    pub device: String,
    pub posting_device: Option<String>,
    pub installation: u64,
    pub review_on_open: bool,
    pub done_on_merge: bool,
}
impl Binding {
    fn validate(&self) -> Result<()> {
        if self.account == 0
            || self.repository == 0
            || self.installation == 0
            || !valid_part(&self.name)
            || !valid_part(&self.owner)
            || !refname(&self.base)
            || ![&self.generation, &self.workspace, &self.device]
                .iter()
                .all(|s| formola_core::valid_id(s))
        {
            Err(Error::Invalid)
        } else {
            Ok(())
        }
    }
}
/// A trusted local confirmation binds a specific operation and rendered projection.
/// Never deserialize this type from agent input or a network response.
pub struct Intent {
    pub grant: String,
    pub op: String,
    pub issue: String,
    pub expected: String,
    pub generation: String,
    pub action: Action,
    pub expires: Instant,
}
#[derive(PartialEq, Eq)]
pub enum Action {
    Start {
        branch: String,
        base_sha: String,
    },
    Refresh,
    Draft {
        head: String,
        sha: String,
        title: String,
    },
    Comment {
        number: u64,
        approved: String,
    },
    Check {
        sha: String,
        key: String,
        status: String,
    },
}
/// The private SQLite ledger records intent hashes and remote evidence, never tokens.
/// An interrupted attempt is not replayed. Its record must be reconciled.
pub struct Ledger(Connection);
#[cfg(unix)]
fn private_ledger(path: &Path) -> Result<Connection> {
    use rusqlite::OpenFlags;
    use std::{
        fs::File,
        os::unix::fs::{MetadataExt, OpenOptionsExt},
    };
    let root = path.parent().ok_or(Error::Invalid)?;
    let metadata = root.symlink_metadata().map_err(|_| Error::Storage)?;
    if !path.is_absolute()
        || !metadata.is_dir()
        || metadata.uid() != rustix::process::geteuid().as_raw()
        || metadata.mode() & 0o077 != 0
        || root.canonicalize().map_err(|_| Error::Storage)? != root
    {
        return Err(Error::Denied);
    }
    if !path.try_exists().map_err(|_| Error::Storage)? {
        File::options()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(path)
            .and_then(|f| f.sync_all())
            .map_err(|_| Error::Storage)?;
        File::open(root)
            .and_then(|f| f.sync_all())
            .map_err(|_| Error::Storage)?;
    }
    let file = path.symlink_metadata().map_err(|_| Error::Storage)?;
    if !file.is_file()
        || file.mode() & 0o077 != 0
        || file.nlink() != 1
        || file.uid() != metadata.uid()
    {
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
fn private_ledger(_: &Path) -> Result<Connection> {
    Err(Error::Denied)
}

impl Ledger {
    pub fn open(path: &Path) -> Result<Self> {
        let mut db = private_ledger(path)?;
        db.busy_timeout(Duration::from_millis(250))?;
        db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA synchronous=FULL;")?;
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)?;
        let app: u32 = tx.pragma_query_value(None, "application_id", |r| r.get(0))?;
        let version: u32 = tx.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if !matches!((app, version), (0, 0) | (1179076657, 1)) {
            return Err(Error::Denied);
        }
        const TABLES: [&str; 3] = [
            "CREATE TABLE drafts(grant_id TEXT PRIMARY KEY, op TEXT UNIQUE)",
            "CREATE TABLE intents(
              op TEXT PRIMARY KEY, binding TEXT NOT NULL, issue TEXT NOT NULL, expected TEXT NOT NULL,
              grant_id TEXT NOT NULL, fingerprint TEXT NOT NULL, receipt TEXT)",
            "CREATE TABLE posts(slot TEXT PRIMARY KEY, marker TEXT NOT NULL, remote INTEGER, prior TEXT, pending TEXT)",
        ];
        // Pre-versioned files use these same definitions. Require the
        // uniqueness constraints which protect the single-use intents too.
        let tables = tx.prepare("SELECT substr(sql,1,1024) FROM sqlite_schema WHERE name NOT GLOB 'sqlite_*' ORDER BY name LIMIT 4")?
            .query_map([], |row| row.get::<_, String>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        if app == 0 && tables.is_empty() {
            for statement in TABLES {
                tx.execute(statement, [])?;
            }
        } else if tables.len() != TABLES.len()
            || !tables
                .iter()
                .zip(TABLES)
                .all(|(actual, expected)| actual.split_whitespace().eq(expected.split_whitespace()))
        {
            return Err(Error::Denied);
        }
        if app == 0 {
            tx.execute_batch("PRAGMA application_id=1179076657; PRAGMA user_version=1;")?;
        }
        tx.commit()?;
        Ok(Self(db))
    }
    fn reserve(&self, i: &Intent, path: &str, body: &Value) -> Result<()> {
        let bytes = serde_json::to_vec(&(path, body)).map_err(|_| Error::Invalid)?;
        let hash = hex::encode(Sha256::digest(bytes));
        let tx = self.0.unchecked_transaction()?;
        if matches!(i.action, Action::Draft { .. })
            && tx.execute(
                "INSERT OR IGNORE INTO drafts VALUES(?1,?2)",
                params![i.grant, i.op],
            )? != 1
        {
            return Err(Error::Ambiguous);
        }
        if tx.execute(
            "INSERT OR IGNORE INTO intents VALUES(?1,?2,?3,?4,?5,?6,NULL)",
            params![i.op, i.generation, i.issue, i.expected, i.grant, hash],
        )? != 1
        {
            return Err(Error::Ambiguous);
        }
        tx.commit()?;
        Ok(())
    }
    fn record(&self, i: &Intent, r: &Value) -> Result<()> {
        if self.0.execute(
            "UPDATE intents SET receipt=?1 WHERE op=?2 AND binding=?3 AND receipt IS NULL",
            params![r.to_string(), i.op, i.generation],
        )? != 1
        {
            return Err(Error::Unknown);
        }
        Ok(())
    }
    pub fn receipt(&self, generation: &str, op: &str) -> Result<Option<Value>> {
        let row: Option<Option<String>> = self
            .0
            .query_row(
                "SELECT receipt FROM intents WHERE op=?1 AND binding=?2",
                params![op, generation],
                |r| r.get(0),
            )
            .optional()?;
        match row {
            None => Ok(None),
            Some(None) => Err(Error::Unknown),
            Some(Some(s)) => serde_json::from_str(&s)
                .map(Some)
                .map_err(|_| Error::Storage),
        }
    }
}
pub struct Client<T> {
    transport: T,
    token: Zeroizing<String>,
    binding: Binding,
    deadline: Instant,
    next_write: Instant,
    blocked: Instant,
    remaining: u8,
    credential_expiry: Instant,
    bot: Option<(u64, bool)>,
}
impl<T: Transport> Client<T> {
    pub fn new(transport: T, token: String, expires: Instant, binding: Binding) -> Result<Self> {
        let token = Zeroizing::new(token);
        binding.validate()?;
        let now = Instant::now();
        if token.is_empty()
            || token.len() > 4096
            || !token.bytes().all(|c| c.is_ascii_graphic())
            || expires <= now
        {
            return Err(Error::Denied);
        }
        Ok(Self {
            transport,
            token,
            binding,
            deadline: now,
            remaining: 0,
            next_write: now,
            blocked: now,
            credential_expiry: expires,
            bot: None,
        })
    }
    /// Use only after independent issuer validation for a single-repository token.
    pub fn as_installation(mut self, app: u64, checks_only: bool) -> Result<Self> {
        if app == 0 || self.credential_expiry > Instant::now() + Duration::from_secs(3600) {
            return Err(Error::Denied);
        }
        self.bot = Some((app, checks_only));
        Ok(self)
    }
    pub fn disconnect(&mut self) {
        self.token.zeroize();
        self.remaining = 0;
        self.credential_expiry = Instant::now()
    }
    fn validate_intent(
        &mut self,
        ws: &mut Workspace,
        i: &Intent,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        if let Some(wait) = self.blocked.checked_duration_since(Instant::now()) {
            return Err(Error::RateLimited(wait.as_secs() + 1));
        }
        if i.generation != self.binding.generation
            || !formola_core::valid_id(&i.grant)
            || !formola_core::valid_id(&i.op)
            || !formola_core::valid_id(&i.issue)
            || ws.workspace() != self.binding.workspace
            || ws.device() != self.binding.device
        {
            return Err(Error::Denied);
        }
        self.deadline = i
            .expires
            .min(Instant::now() + Duration::from_secs(30))
            .min(self.credential_expiry);
        self.remaining = 60;
        self.verify(ws, i, stop)
    }
    fn begin(&mut self, ws: &mut Workspace, i: &Intent, stop: &dyn Fn() -> bool) -> Result<Value> {
        let issue = self.validate_intent(ws, i, stop)?;
        self.verify_repository(stop)?;
        Ok(issue)
    }
    fn verify_repository(&mut self, stop: &dyn Fn() -> bool) -> Result<()> {
        if self.bot.is_none() {
            let user = self.get("/user", stop)?;
            if user["id"].as_u64() != Some(self.binding.account) {
                return Err(Error::Denied);
            }
        }
        let r = self.get(&self.path(""), stop)?;
        if r["id"].as_u64() != Some(self.binding.repository)
            || r["private"] != self.binding.private
            || r["full_name"] != format!("{}/{}", self.binding.owner, self.binding.name)
        {
            return Err(Error::Denied);
        }
        Ok(())
    }
    fn verify(&self, ws: &mut Workspace, i: &Intent, stop: &dyn Fn() -> bool) -> Result<Value> {
        if stop() {
            return Err(Error::Cancelled);
        }
        if self.token.is_empty() || Instant::now() >= self.deadline || !ws.can_delegate()? {
            return Err(Error::Denied);
        }
        let row = ws.query("issue.get", &json!({"issue":i.issue}), stop)?;
        if row["revision"] != i.expected
            || row["life"] != "live"
            || row["conflicts"].as_array().is_none_or(|a| !a.is_empty())
        {
            return Err(Error::Stale);
        }
        Ok(row)
    }
    /// Enumerate only repositories accessible through this reviewed installation.
    pub fn repositories(&mut self, stop: &dyn Fn() -> bool) -> Result<Vec<Value>> {
        if self.bot.is_some() || Instant::now() < self.blocked {
            return Err(Error::Denied);
        }
        self.deadline = self
            .credential_expiry
            .min(Instant::now() + Duration::from_secs(30));
        self.remaining = 60;
        if self.get("/user", stop)?["id"] != self.binding.account {
            return Err(Error::Denied);
        }
        let mut seen = std::collections::BTreeSet::new();
        let mut rows = Vec::new();
        let mut total = None;
        for page in 1..=59 {
            let path = format!(
                "/user/installations/{}/repositories?per_page=50&page={page}",
                self.binding.installation
            );
            let data = self.get(&path, stop)?;
            let count = data["total_count"].as_u64().ok_or(Error::Incomplete)?;
            if count > 59 * 50 || total.replace(count).is_some_and(|prior| prior != count) {
                return Err(Error::Incomplete);
            }
            let batch = data["repositories"]
                .as_array()
                .filter(|a| a.len() <= 50)
                .ok_or(Error::Incomplete)?;
            for repo in batch {
                let id = repo["id"]
                    .as_u64()
                    .filter(|n| *n > 0)
                    .ok_or(Error::Incomplete)?;
                if !seen.insert(id) {
                    return Err(Error::Ambiguous);
                }
                // Never retain arbitrary provider subtrees across pages. A
                // displayed name still needs full binding validation on use.
                let name = repo["full_name"].as_str().ok_or(Error::Incomplete)?;
                let base = &repo["default_branch"];
                if name.len() > 201
                    || name.chars().any(char::is_control)
                    || name.split_once('/').is_none_or(|(owner, part)| {
                        owner.is_empty() || part.is_empty() || part.contains('/')
                    })
                    || !repo["private"].is_boolean()
                    || !base.is_null()
                        && base
                            .as_str()
                            .is_none_or(|s| s.len() > 240 || s.chars().any(char::is_control))
                {
                    return Err(Error::Incomplete);
                }
                rows.push(json!({"id":id.to_string(),"repository":name,"private":repo["private"],"defaultBranch":base,"canPush":repo["permissions"]["push"]==true}));
            }
            if rows.len() as u64 == count {
                return Ok(rows);
            }
            if batch.len() < 50 {
                break;
            }
        }
        Err(Error::Incomplete)
    }
    fn path(&self, suffix: &str) -> String {
        format!(
            "/repos/{}/{}{}",
            self.binding.owner, self.binding.name, suffix
        )
    }
    fn send(
        &mut self,
        verb: Method,
        path: &str,
        body: Option<&Value>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        if stop() {
            return Err(Error::Cancelled);
        }
        if self.remaining == 0 || self.token.is_empty() {
            return Err(Error::Incomplete);
        }
        let left = self
            .deadline
            .checked_duration_since(Instant::now())
            .ok_or(Error::Denied)?;
        self.remaining -= 1;
        let result = self.transport.request(verb, path, body, &self.token, left);
        if let Err(e) = &result {
            match e {
                Error::Revoked => self.disconnect(),
                Error::RateLimited(n) => {
                    self.blocked = Instant::now() + Duration::from_secs((*n).clamp(60, 86400));
                    self.remaining = 0
                }
                _ => (),
            }
        }
        result
    }
    fn get(&mut self, path: &str, stop: &dyn Fn() -> bool) -> Result<Value> {
        let result = self.send(Method::Get, path, None, stop)?;
        if stop() {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(Error::Denied);
        }
        Ok(result)
    }
    fn post(
        &mut self,
        ws: &mut Workspace,
        ledger: &Ledger,
        i: &Intent,
        path: &str,
        body: &Value,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        if Instant::now() < self.next_write {
            return Err(Error::Busy);
        }
        // A binding checked before a paginated scan can have changed.
        self.verify_repository(stop)?;
        self.verify(ws, i, stop)?;
        if ledger.receipt(&i.generation, &i.op) != Err(Error::Unknown) {
            return Err(Error::Ambiguous);
        }
        self.next_write = Instant::now() + Duration::from_secs(1);
        self.send(Method::Post, path, Some(body), stop)
            .map_err(|_| Error::Unknown)
    }
    pub fn start(
        &mut self,
        ws: &mut Workspace,
        ledger: &Ledger,
        i: &Intent,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let Action::Start { branch, base_sha } = &i.action else {
            return Err(Error::Denied);
        };
        if Instant::now() < self.next_write {
            return Err(Error::Busy);
        }
        if self.bot.is_some() || !sha(base_sha) || !refname(branch) || branch.len() > 60 {
            return Err(Error::Denied);
        }
        let issue = self.validate_intent(ws, i, stop)?;
        let key = issue["key"]
            .as_str()
            .ok_or(Error::Invalid)?
            .to_ascii_lowercase();
        let (alias, suffix) = branch.split_once('/').ok_or(Error::Invalid)?;
        if alias.len() > 16
            || slug(alias) != alias
            || (suffix != key
                && !suffix
                    .strip_prefix(&format!("{key}-"))
                    .is_some_and(|tail| !tail.is_empty() && slug(tail) == tail))
            || !issue["github"].is_null()
            || matches!(issue["status"].as_str(), Some("done" | "canceled"))
        {
            return Err(Error::Denied);
        }
        let full = format!("refs/heads/{branch}");
        let path = self.path("/git/refs");
        let body = json!({"ref":full,"sha":base_sha});
        ledger.reserve(i, &path, &body)?;
        self.begin(ws, i, stop)?;
        let base = self.get(
            &self.path(&format!("/git/ref/heads/{}", self.binding.base)),
            stop,
        )?;
        if base["ref"] != format!("refs/heads/{}", self.binding.base)
            || base["object"]["sha"] != *base_sha
        {
            return Err(Error::Stale);
        }
        let created = self.post(ws, ledger, i, &path, &body, stop)?;
        if created["ref"] != full || created["object"]["sha"] != *base_sha {
            return Err(Error::Unknown);
        }
        ledger
            .record(i, &json!({"ref":full,"sha":base_sha}))
            .map_err(|_| Error::Unknown)?;
        let state = json!({"repository":self.binding.repository.to_string(),"branch":branch,"base":self.binding.base,"sha":base_sha,"events":[],"pullRequests":[]});
        let patch = json!({"status":"progress","assignee":ws.person(),"github":state});
        self.apply(ws, i, patch, stop)
            .map_err(|_| Error::LocalAfterRemote)
    }
    fn apply(
        &self,
        ws: &mut Workspace,
        i: &Intent,
        patch: Value,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.verify(ws, i, stop)?;
        let p = json!({"issue":i.issue,"op":i.op,"expected":i.expected,"incarnation":ws.incarnation(),"patch":patch});
        Ok(ws.call_github("issue.update", &p, &|| {
            stop() || Instant::now() >= self.deadline
        })?)
    }
}

/// Copy-only POSIX command for an already verified Git remote mapping.
pub fn checkout(remote: &str, branch: &str) -> Result<String> {
    if !valid_part(remote) || remote.starts_with('-') || !refname(branch) || branch.starts_with('-')
    {
        return Err(Error::Invalid);
    }
    Ok(format!(
        "git fetch {remote} && git switch --track {remote}/{branch}"
    ))
}
