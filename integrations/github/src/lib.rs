//! Device-only GitHub adapter. The caller is the trusted grant and credential host.
//! It must never pass a GitHub credential or this API to a delegated client.
#![forbid(unsafe_code)]
pub mod device;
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
use zeroize::Zeroizing;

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
    s.len() <= 240 && s.split('/').all(valid_part)
}
fn sha(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_hexdigit())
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
impl Ledger {
    pub fn open(path: &Path) -> Result<Self> {
        if !path.is_absolute() || path.is_symlink() {
            return Err(Error::Invalid);
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = path
                .parent()
                .ok_or(Error::Invalid)?
                .metadata()
                .map_err(|_| Error::Storage)?
                .permissions()
                .mode();
            if mode & 0o077 != 0 {
                return Err(Error::Denied);
            }
        }
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::from_millis(250))?;
        db.execute_batch(
            "PRAGMA synchronous=FULL; CREATE TABLE IF NOT EXISTS intents(
      op TEXT PRIMARY KEY, binding TEXT NOT NULL, issue TEXT NOT NULL, expected TEXT NOT NULL,
      grant_id TEXT NOT NULL, fingerprint TEXT NOT NULL, receipt TEXT);
      CREATE TABLE IF NOT EXISTS drafts(grant_id TEXT PRIMARY KEY, op TEXT UNIQUE);
      CREATE TABLE IF NOT EXISTS posts(slot TEXT PRIMARY KEY, marker TEXT NOT NULL, remote INTEGER, prior TEXT, pending TEXT);",
        )?;
        Ok(Self(db))
    }
    fn reserve(&self, i: &Intent, path: &str, body: &Value) -> Result<()> {
        let bytes = serde_json::to_vec(&json!([path, body])).map_err(|_| Error::Invalid)?;
        let hash = Sha256::digest(bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect::<String>();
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
        self.token.clear();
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
            || !ws.can_delegate()?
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
        Ok(issue)
    }
    fn verify(&self, ws: &mut Workspace, i: &Intent, stop: &dyn Fn() -> bool) -> Result<Value> {
        if stop() {
            return Err(Error::Cancelled);
        }
        if self.token.is_empty() || Instant::now() >= self.deadline {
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
        for page in 1..=59 {
            let path = format!(
                "/user/installations/{}/repositories?per_page=50&page={page}",
                self.binding.installation
            );
            let data = self.get(&path, stop)?;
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
                rows.push(json!({"id":id.to_string(),"repository":repo["full_name"],"private":repo["private"],"defaultBranch":repo["default_branch"],"canPush":repo["permissions"]["push"]==true}));
            }
            if rows.len() as u64 == data["total_count"].as_u64().ok_or(Error::Incomplete)? {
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
        self.send(Method::Get, path, None, stop)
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
        if self.bot.is_some() || !sha(base_sha) || !refname(branch) || branch.len() > 60 {
            return Err(Error::Denied);
        }
        self.validate_intent(ws, i, stop)?;
        let full = format!("refs/heads/{branch}");
        let path = self.path("/git/refs");
        let body = json!({"ref":full,"sha":base_sha});
        ledger.reserve(i, &path, &body)?;
        let issue = self.begin(ws, i, stop)?;
        let key = issue["key"]
            .as_str()
            .ok_or(Error::Invalid)?
            .to_ascii_lowercase();
        let (_, suffix) = branch.split_once('/').ok_or(Error::Invalid)?;
        if !suffix.starts_with(&key)
            || !(suffix.len() == key.len() || suffix.as_bytes()[key.len()] == b'-')
            || !issue["github"].is_null()
        {
            return Err(Error::Denied);
        }
        let base = self.get(
            &self.path(&format!("/git/ref/heads/{}", self.binding.base)),
            stop,
        )?;
        if base["object"]["sha"] != *base_sha {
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
