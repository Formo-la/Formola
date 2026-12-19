use crate::{Error, Result, mcp::Mcp, wire};
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    collections::{BTreeMap, VecDeque},
    ops::Range,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use uuid::Uuid;

const FRAME: usize = 32 * 1024;
const MAX_BYTES: usize = 512 * 1024;
pub(crate) fn machine_limits() -> Value {
    json!({"frame":FRAME,"total":MAX_BYTES,"perMinute":30,"requests":100,"timeoutMs":5000})
}
pub(crate) fn machine_schema() -> Value {
    json!({"id":"urn:formola:machine:v1","sha256":wire::hash(wire::SCHEMA)})
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Profile {
    Machine,
    Assistant,
    Command,
    Plugin,
}

/// Empty options disclose a title and its identifiers. An explicit UTF-8 range
/// substitutes that selection from the description for the title.
#[derive(Default, Clone)]
pub struct Disclosure {
    pub selection: Option<Range<usize>>,
    pub body: bool,
    pub priority: bool,
    pub status: bool,
    /// Include child IDs, revisions, keys and titles in supervised commands only.
    pub plan: bool,
    pub progress: bool,
    pub review: bool,
}

#[derive(PartialEq, Eq)]
struct Binding {
    workspace: String,
    incarnation: String,
    person: String,
    device: String,
}
impl Binding {
    fn from(work: &Workspace) -> Self {
        Self {
            workspace: work.workspace().into(),
            incarnation: work.incarnation().into(),
            person: work.person().into(),
            device: work.device().into(),
        }
    }
}

impl From<formola_store::Error> for Error {
    fn from(e: formola_store::Error) -> Self {
        if e.unknown() {
            return Self::Uncertain;
        }
        match e.code() {
            "stale" => Self::Stale,
            "invalid" => Self::Invalid,
            "limit" => Self::Limit,
            "conflict" => Self::Conflict,
            "cancelled" => Self::Cancelled,
            "absent" => Self::Absent,
            "timeout" => Self::Timeout,
            "op_reused" => Self::OpReused,
            "denied" | "read_only" => Self::Denied,
            _ => Self::Unavailable,
        }
    }
}

fn check_store(binding: &Binding, work: &mut Workspace) -> Result<()> {
    if binding != &Binding::from(work) || !work.can_delegate()? {
        return Err(Error::Denied);
    }
    Ok(())
}

fn target(work: &mut Workspace, issue: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
    let v = work.call("issue.get", &json!({"issue":issue}), cancel)?;
    if v["issue"] != *issue
        || v["life"] != "live"
        || !v["conflicts"].as_array().is_some_and(Vec::is_empty)
    {
        return Err(Error::Denied);
    }
    Ok(v)
}

fn plan_projection(w: &mut Workspace, issue: &Value, cancel: &dyn Fn() -> bool) -> Result<Value> {
    let page = w.call("plan.list", &json!({"issue":issue,"limit":100}), cancel)?;
    if !page["next"].is_null() {
        return Err(Error::Limit);
    }
    let mut result = vec![];
    for row in page["items"].as_array().ok_or(Error::Denied)? {
        if row["life"] != "live" || row["conflicts"] != json!([]) {
            return Err(Error::Denied);
        }
        result.push(json!({"issue":row["issue"],"key":row["key"],"revision":row["revision"],"title":row["title"]}));
    }
    Ok(Value::Array(result))
}

pub struct Preview {
    profile: Profile,
    peer: String,
    binding: Binding,
    selection: Option<Range<usize>>,
    snapshot: Value,
    progress: bool,
    review: bool,
}

impl Preview {
    /// Load exactly one live, undisputed issue in the trusted workspace.
    /// The host must obtain the peer identity independently from the channel.
    pub fn prepare(
        work: &mut Workspace,
        profile: Profile,
        peer: &str,
        issue: &str,
        scope: Disclosure,
    ) -> Result<Self> {
        if peer.trim().is_empty()
            || peer.chars().any(char::is_control)
            || peer.len() > 256
            || (scope.plan && (profile != Profile::Command || scope.selection.is_some()))
            || (scope.review && !scope.status)
            || (matches!(profile, Profile::Assistant | Profile::Plugin)
                && (scope.review || scope.progress))
            || (scope.selection.is_some()
                && (scope.body || scope.priority || scope.status || scope.review || scope.progress))
        {
            return Err(Error::Denied);
        }
        let binding = Binding::from(work);
        check_store(&binding, work)?;
        let id = json!(issue);
        wire::uuid(&id)?;
        let row = target(work, &id, &|| false)?;
        wire::uuid(&row["revision"])?;
        let mut snapshot = json!({"issue":issue,"key":row["key"],"revision":row["revision"]});
        if let Some(range) = scope.selection.clone() {
            let text = row["body"]
                .as_str()
                .and_then(|body| body.get(range))
                .filter(|s| !s.trim().is_empty())
                .ok_or(Error::Invalid)?;
            snapshot["selection"] = json!(text);
        } else {
            snapshot["title"] = row["title"].clone();
            for (accepted, k) in [
                (scope.status, "status"),
                (scope.body, "body"),
                (scope.priority, "priority"),
            ] {
                if accepted {
                    snapshot[k] = row[k].clone()
                }
            }
        }
        if scope.review
            && !matches!(
                snapshot["status"].as_str(),
                Some("progress" | "todo" | "backlog")
            )
        {
            return Err(Error::Denied);
        }
        if scope.plan {
            snapshot["plan"] = plan_projection(work, &id, &|| false)?;
        }
        let encoded = snapshot.to_string();
        let cap = if matches!(profile, Profile::Command | Profile::Plugin) {
            262144
        } else {
            FRAME
        };
        if json!({"content":encoded}).to_string().len() + 1024 >= cap {
            return Err(Error::Limit);
        }
        Ok(Self {
            profile,
            peer: peer.into(),
            binding,
            snapshot,
            selection: scope.selection,
            progress: scope.progress,
            review: scope.review,
        })
    }
    /// Only for display to the grantor, never send this control record to a client.
    pub fn disclosure(&self) -> Value {
        json!({"workspace":self.binding.workspace,"peer":self.peer,"snapshot":self.snapshot,
            "reviewMoves":u8::from(self.review),"progressComments":if self.progress{3}else{0},
            "proposals":self.profile!=Profile::Machine,
            "profile":format!("{:?}",self.profile),"principal":self.binding.person,"device":self.binding.device,"incarnation":self.binding.incarnation,
            "maxSeconds":if self.profile==Profile::Command{1800}else{900},
            "limits":{"requests":100,"perMinute":30,"secondsPerRequest":5,"bytes":if self.profile==Profile::Command{2097152}else{524288}},
            "warning":"The recipient can retain this text or send it elsewhere. Local tools can use your OS permissions. Members can see approved changes after sync. Public and GitHub updates need separate review."})
    }

    /// Only after an affirmative decision on the exact disclosure. Consumes this preview.
    pub fn approve(self, ttl: Duration) -> Result<Broker> {
        let max = if self.profile == Profile::Command {
            1800
        } else {
            900
        };
        if ttl < Duration::from_secs(1) || ttl > Duration::from_secs(max) {
            return Err(Error::Invalid);
        }
        let start = now();
        let stop = Stop::default();
        let wall_start = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_err(|_| Error::Denied)?
            .as_secs();
        let until = wall_start
            .checked_add(ttl.as_secs())
            .ok_or(Error::Invalid)?;
        let expected = self.snapshot["revision"].clone();
        Ok(Broker {
            grant: Uuid::new_v4().to_string(),
            preview: self,
            until,
            wall_start,
            deadline: start + ttl,
            start,
            expected,
            stop,
            hello: false,
            journal: Vec::new(),
            pending: None,
            receipts: BTreeMap::new(),
            proposal: None,
            draft_allowed: false,
            worktree: None,
            draft: None,
        })
    }
}

#[cfg(target_os = "linux")]
pub(crate) fn now() -> Duration {
    let t = rustix::time::clock_gettime(rustix::time::ClockId::Boottime);
    Duration::new(t.tv_sec as u64, t.tv_nsec as u32)
}
#[cfg(not(target_os = "linux"))]
pub(crate) fn now() -> Duration {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
}

/// A control signal available even when input, grant or quota checks fail.
#[derive(Clone, Default)]
pub struct Stop(Arc<Signal>);
#[derive(Default)]
struct Signal {
    revoked: AtomicBool,
    #[cfg(unix)]
    channel: std::sync::Mutex<Option<std::os::unix::net::UnixStream>>,
}
impl Stop {
    #[cfg(unix)]
    pub(crate) fn attach(&self, stream: &std::os::unix::net::UnixStream) -> Result<()> {
        let mut channel = self.0.channel.lock().map_err(|_| Error::Denied)?;
        if channel.is_some() || self.stopped() {
            return Err(Error::Denied);
        }
        *channel = Some(stream.try_clone()?);
        Ok(())
    }
    pub fn revoke(&self) {
        self.0.revoked.store(true, Ordering::Release);
        // Interrupt blocked reads and writes independently of client progress.
        #[cfg(unix)]
        if let Ok(mut channel) = self.0.channel.lock()
            && let Some(socket) = channel.take()
        {
            let _ = socket.shutdown(std::net::Shutdown::Both);
        }
    }
    pub fn stopped(&self) -> bool {
        self.0.revoked.load(Ordering::Acquire)
    }
}

pub(crate) struct Budget {
    calls: u32,
    bytes: usize,
    history: VecDeque<Duration>,
    command: bool,
}
impl Budget {
    pub(crate) fn new(profile: Profile) -> Self {
        Self {
            calls: 0,
            bytes: 0,
            history: VecDeque::new(),
            command: profile == Profile::Command,
        }
    }
    pub(crate) fn debit(&mut self, n: usize, incoming: bool) -> Result<()> {
        let multiplier = if self.command { 4 } else { 1 };
        if n > FRAME * if self.command { 8 } else { 1 }
            || self.bytes.saturating_add(n) > MAX_BYTES * multiplier
        {
            return Err(Error::Limit);
        }
        self.bytes += n;
        if incoming {
            let t = now();
            self.history
                .retain(|a| t.saturating_sub(*a) < Duration::from_secs(60));
            if self.calls >= 100 || self.history.len() >= 30 {
                return Err(Error::Limit);
            }
            self.history.push_back(t);
            self.calls += 1;
        }
        Ok(())
    }
}

/// A suggestion remains inert until a separate trusted action.
pub struct Proposal {
    id: String,
    issue: Value,
    params: Value,
}
impl Proposal {
    pub fn review(&self) -> Value {
        json!({"id":self.id,"issue":self.issue,"suggestion":self.params})
    }
}

/// The writer is serialized. An absent receipt can only authorize one
/// identical retry after the original transaction has returned. Keep the
/// digest, never a second copy of the peer's progress text.
struct Pending {
    op: String,
    digest: String,
    absent: bool,
    retried: bool,
}
impl Pending {
    fn retry(&mut self, op: &str, digest: &str) -> Result<()> {
        if self.op != op {
            return Err(Error::Uncertain);
        }
        if self.digest != digest {
            return Err(Error::OpReused);
        }
        if !self.absent {
            return Err(Error::Uncertain);
        }
        if self.retried {
            return Err(Error::Denied);
        }
        self.retried = true;
        self.absent = false;
        Ok(())
    }
}

pub struct Broker {
    grant: String,
    preview: Preview,
    until: u64,
    wall_start: u64,
    deadline: Duration,
    start: Duration,
    expected: Value,
    stop: Stop,
    hello: bool,
    journal: Vec<Value>,
    pending: Option<Pending>,
    receipts: BTreeMap<String, Value>,
    proposal: Option<Proposal>,
    draft_allowed: bool,
    worktree: Option<(String, String)>,
    draft: Option<(Value, Result<Value>)>,
}
impl Drop for Broker {
    fn drop(&mut self) {
        self.stop.revoke()
    }
}
impl Broker {
    /// Enables a single draft request following explicit approval of the
    /// repository and all draft fields, bound by the privileged controller.
    /// The request remains unavailable without a new supervised worktree.
    pub fn permit_draft(&mut self) -> Result<()> {
        if self.profile() != Profile::Command
            || !self.active()
            || self.snapshot().get("selection").is_some()
            || self.draft_allowed
        {
            return Err(Error::Denied);
        }
        self.draft_allowed = true;
        Ok(())
    }
    pub(crate) fn bind_worktree(&mut self, branch: &str, base: &str) {
        self.worktree = Some((branch.into(), base.into()))
    }
    pub fn grant_id(&self) -> &str {
        &self.grant
    }
    pub fn expires_at(&self) -> u64 {
        self.until
    }
    pub fn stop_handle(&self) -> Stop {
        self.stop.clone()
    }
    pub fn profile(&self) -> Profile {
        self.preview.profile
    }
    pub(crate) fn peer(&self) -> &str {
        &self.preview.peer
    }
    pub(crate) fn deadline(&self) -> Duration {
        self.deadline
    }
    pub(crate) fn snapshot(&self) -> &Value {
        &self.preview.snapshot
    }
    pub(crate) fn discard_proposal(&mut self) {
        self.proposal = None;
    }
    pub fn proposal(&self) -> Option<&Proposal> {
        self.proposal.as_ref()
    }
    pub fn events(&self) -> &[Value] {
        &self.journal
    }
    pub fn active(&self) -> bool {
        let n = now();
        !self.stop.stopped()
            && n >= self.start
            && n < self.deadline
            && SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .is_ok_and(|t| (self.wall_start..=self.until).contains(&t.as_secs()))
    }
    pub(crate) fn check(&self, w: &mut Workspace) -> Result<()> {
        if !self.active() {
            return Err(Error::Denied);
        }
        check_store(&self.preview.binding, w).inspect_err(|_| self.stop.revoke())?;
        if !self.active() {
            return Err(Error::Denied);
        }
        Ok(())
    }
    pub(crate) fn unchanged(&self, w: &mut Workspace, cancel: &dyn Fn() -> bool) -> Result<()> {
        self.check(w)?;
        let row = target(w, &self.preview.snapshot["issue"], cancel)?;
        if self.snapshot().get("plan").is_some()
            && plan_projection(w, &self.snapshot()["issue"], cancel)? != self.snapshot()["plan"]
        {
            return Err(Error::Stale);
        }
        if row["revision"] != self.preview.snapshot["revision"] {
            return Err(Error::Stale);
        }
        Ok(())
    }
    /// An explicit, separate local approval of exactly the current proposal.
    /// Reject stale suggestions even when another change was the same peer's.
    pub fn approve_proposal(&mut self, w: &mut Workspace, id: &str) -> Result<Value> {
        self.unchanged(w, &|| !self.active())?;
        if self.proposal.as_ref().is_none_or(|p| p.id != id) {
            return Err(Error::Denied);
        }
        let proposal = self.proposal.take().ok_or(Error::Denied)?;
        let patch = if let Some(range) = &self.preview.selection {
            let row = target(w, &proposal.issue, &|| !self.active())?;
            let mut body = row["body"].as_str().ok_or(Error::Stale)?.to_owned();
            if row["revision"] != proposal.params["expected"]
                || body.get(range.clone()) != self.snapshot()["selection"].as_str()
            {
                return Err(Error::Stale);
            }
            body.replace_range(
                range.clone(),
                proposal.params["patch"]["selection"]
                    .as_str()
                    .ok_or(Error::Denied)?,
            );
            json!({"body":body})
        } else {
            proposal.params["patch"].clone()
        };
        let args = json!({"issue":proposal.issue,"op":proposal.id,"incarnation":self.preview.binding.incarnation,
            "expected":proposal.params["expected"],"patch":patch});
        let answer = w.apply_reviewed(&args, &|| !self.active())?;
        self.journal
            .push(json!({"op":proposal.id,"phase":"approved","revision":answer["revision"]}));
        Ok(answer)
    }

    pub(crate) fn suggest(
        &mut self,
        w: &mut Workspace,
        params: &Value,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let snapshot = &self.preview.snapshot;
        wire::patch(params)?;
        if self.proposal.is_some()
            || snapshot.get("selection").is_some() != params["patch"].get("selection").is_some()
        {
            return Err(Error::Denied);
        }
        if snapshot["revision"] != params["expected"] {
            return Err(Error::Stale);
        }
        if params["patch"].get("body").is_some() && snapshot.get("body").is_none() {
            return Err(Error::Denied);
        }
        self.unchanged(w, cancel)?;
        if cancel() || !self.active() {
            return Err(Error::Cancelled);
        }
        self.proposal = Some(Proposal {
            id: Uuid::new_v4().to_string(),
            issue: snapshot["issue"].clone(),
            params: params.clone(),
        });
        Ok(json!({"outcome":"proposal_only"}))
    }

    fn hello(&mut self, p: &Value) -> Result<Value> {
        if self.hello {
            return Err(Error::Invalid);
        }
        let mut methods = vec![
            "access.read",
            "access.observe",
            "access.receipt",
            "access.cancel",
        ];
        if self.preview.review {
            methods.push("access.review")
        }
        if self.preview.progress {
            methods.push("access.progress")
        }
        if p["required"].as_array().is_none_or(|a| {
            a.iter()
                .any(|x| !methods.contains(&x.as_str().unwrap_or("")))
        }) {
            self.stop.revoke();
            return Err(Error::Incompatible);
        }
        self.hello = true;
        let s = &self.preview.snapshot;
        Ok(json!({"minor":0,"schema":machine_schema(),
            "methods":methods,"limits":machine_limits(),
            "expiresAt":self.until.to_string(),"issue":s["issue"],"key":s["key"],"revision":s["revision"]}))
    }

    fn observe(&self, p: &Value) -> Result<Value> {
        let offset = p["after"]
            .as_str()
            .and_then(|s| s.parse::<usize>().ok())
            .ok_or(Error::CursorReset)?;
        if offset > self.journal.len() {
            return Err(Error::CursorReset);
        }
        let end = (offset + 10).min(self.journal.len());
        Ok(
            json!({"events":self.journal[offset..end],"after":end.to_string(),"more":end<self.journal.len()}),
        )
    }

    fn record(&mut self, op: &str, receipt: &Value) -> Result<Value> {
        if receipt["op"] != op || receipt["durability"] != "local" {
            return Err(Error::Uncertain);
        }
        let revision = &receipt["revision"];
        wire::uuid(revision).map_err(|_| Error::Uncertain)?;
        let sanitized = json!({"op":op,"revision":revision,"durability":"local"});
        if !self.receipts.contains_key(op) {
            self.expected = revision.clone();
            self.journal.push(
                json!({"op":op,"phase":"committed","revision":revision,"durability":"local"}),
            );
            self.receipts.insert(op.into(), sanitized.clone());
        }
        if self
            .pending
            .as_ref()
            .is_some_and(|pending| pending.op == op)
        {
            self.pending = None
        }
        Ok(sanitized)
    }
    fn write(
        &mut self,
        w: &mut Workspace,
        m: &str,
        p: &Value,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let op = wire::uuid(&p["op"])?;
        let issue = &self.preview.snapshot["issue"];
        if self.draft.as_ref().is_some_and(|(a, _)| a["op"] == op) {
            return Err(Error::OpReused);
        }
        let command = self.profile() == Profile::Command;
        let (method, args) = match m {
            "review" if self.preview.review => (
                if command {
                    "session.review"
                } else {
                    "issue.update"
                },
                json!({"issue":issue,"expected":p["expected"],"patch":{"status":"review"}}),
            ),
            "progress" if self.preview.progress => (
                if command {
                    "session.progress"
                } else {
                    "comment.create"
                },
                json!({"issue":issue,"expected":p["expected"],"comment":p["comment"],"body":p["body"]}),
            ),
            _ => return Err(Error::Denied),
        };
        let digest = wire::hash(json!([method, args]).to_string().as_bytes());
        if let Some(pending) = self.pending.as_mut() {
            pending.retry(op, &digest)?;
        } else if !self.receipts.contains_key(op) && self.expected != p["expected"] {
            return Err(Error::Stale);
        }
        match w.delegate(&self.grant, op, method, &args, &|| {
            !self.active() || cancel()
        }) {
            Ok(r) => self.record(op, &r),
            Err(e) => {
                if e.unknown() && self.pending.is_none() {
                    self.pending = Some(Pending {
                        op: op.into(),
                        digest,
                        absent: false,
                        retried: false,
                    })
                }
                Err(e.into())
            }
        }
    }
    fn draft(
        &mut self,
        w: &mut Workspace,
        p: &Value,
        controller: &mut dyn crate::Channel,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let op = wire::uuid(&p["op"])?;
        if !self.draft_allowed || self.pending.is_some() {
            return Err(Error::Denied);
        }
        if self.receipts.contains_key(op) {
            return Err(Error::OpReused);
        }
        if let Some((a, receipt)) = &self.draft {
            if a == p {
                return receipt.clone();
            }
            return Err(if a["op"] == p["op"] {
                Error::OpReused
            } else {
                Error::Denied
            });
        }
        let (branch, base) = self.worktree.as_ref().ok_or(Error::Denied)?;
        let issue = &self.snapshot()["issue"];
        if self.expected != p["expected"] || target(w, issue, cancel)?["revision"] != self.expected
        {
            return Err(Error::Stale);
        }
        let approved = json!({"grant":self.grant,"op":op,"workspace":self.preview.binding.workspace,
            "issue":issue,"expected":self.expected,"branch":branch,"base":base});
        let cancelled = || !self.active() || cancel();
        if cancelled() {
            return Err(Error::Cancelled);
        }
        let result = controller
            .draft_pr(&approved, &cancelled)
            .map(|()| json!({"op":op,"phase":"verified"}));
        self.journal.push(json!({"op":op,"phase":match result{Ok(_)=>"verified",Err(Error::Uncertain)=>"unknown",Err(_)=>"denied"}}));
        self.draft = Some((p.clone(), result.clone()));
        result
    }

    fn machine(
        &mut self,
        w: &mut Workspace,
        msg: &Value,
        controller: &mut dyn crate::Channel,
        cancel: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.check(w)?;
        if cancel() {
            return Err(Error::Cancelled);
        }
        let command = self.profile() == Profile::Command;
        let method = wire::request(msg, command)?;
        let p = &msg["params"];
        if !command && !self.hello && method != "hello" {
            return Err(Error::Denied);
        }
        match method {
            "hello" => {
                // The hello reply itself discloses the issue identifiers.
                self.unchanged(w, cancel)?;
                self.hello(p)
            }
            "read" => {
                self.unchanged(w, cancel)?;
                Ok(self.preview.snapshot.clone())
            }
            "observe" => self.observe(p),
            "receipt" => {
                let op = wire::uuid(&p["op"])?;
                if let Some((a, r)) = &self.draft
                    && a["op"] == op
                {
                    return r.clone();
                }
                match w.delegated_receipt(&self.grant, op) {
                    Ok(r) => self.record(op, &r),
                    Err(e) => {
                        if e.code() == "absent"
                            && let Some(pending) = self.pending.as_mut()
                            && pending.op == op
                        {
                            pending.absent = true;
                        }
                        Err(e.into())
                    }
                }
            }
            "draftPr" if command => self.draft(w, p, controller, cancel),
            "propose" if command => self.suggest(w, p, cancel),
            "progress" | "review" => self.write(w, method, p, cancel),
            _ => Err(Error::Denied),
        }
    }
}

pub(crate) fn dispatch(
    broker: Option<(&mut Broker, &mut Workspace)>,
    mcp: &mut Mcp,
    msg: &Value,
    controller: &mut dyn crate::Channel,
    cancel: &dyn Fn() -> bool,
) -> Result<Option<Value>> {
    match broker {
        None => mcp.dispatch(msg, |_, _| Err(Error::Denied)),
        Some((b, w)) if b.profile() == Profile::Assistant => mcp.dispatch(msg, |name, p| {
            b.check(w)?;
            if cancel() {
                return Err(Error::Cancelled);
            }
            if name == "issue.propose" {
                return b.suggest(w, p, cancel);
            }
            b.unchanged(w, cancel)?;
            if !controller.confirm_read(&b.preview.disclosure(), cancel) || cancel() {
                return Err(Error::Denied);
            }
            b.unchanged(w, cancel)?;
            Ok(b.preview.snapshot.clone())
        }),
        Some((b, w)) => {
            let id = &msg["id"];
            wire::id(id)?;
            Ok(Some(wire::response(
                id,
                b.machine(w, msg, controller, cancel),
            )))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unknown_requires_same_intent_and_confirmed_absence_before_one_retry() {
        let mut p = Pending {
            op: "a".into(),
            digest: "intent".into(),
            absent: false,
            retried: false,
        };
        assert_eq!(p.retry("a", "intent"), Err(Error::Uncertain));
        assert_eq!(p.retry("b", "intent"), Err(Error::Uncertain));
        assert_eq!(p.retry("a", "changed"), Err(Error::OpReused));
        p.absent = true;
        assert_eq!(p.retry("a", "changed"), Err(Error::OpReused));
        assert_eq!(p.retry("a", "intent"), Ok(()));
        assert_eq!(p.retry("a", "intent"), Err(Error::Uncertain));
        p.absent = true;
        assert_eq!(p.retry("a", "intent"), Err(Error::Denied));
    }
}
