//! A durable intent is written before starting the outbound write. A permit
//! is spent once. Interrupted sends require status reconciliation.
use super::*;
use journal::{Intent, Journal};
use projection::Badge;

pub struct Client {
    binding: Binding,
    scope: String,
    journal: Journal,
}
struct Snapshot {
    generation: u64,
    state: State,
    policy: String,
    enabled: bool,
    members: bool,
}
enum Target<'a> {
    Issue {
        issue: &'a str,
        selection: &'a Selection,
        expiry: Expiry,
    },
    Badge {
        automatic: bool,
    },
    Withdraw,
}
impl Client {
    /// Use an absolute path to a dedicated local ledger in a private directory.
    pub fn open(path: &Path, ws: &Workspace, binding: Binding) -> Result<Self> {
        binding.validate()?;
        let scope = binding.identity(ws);
        Ok(Self {
            journal: Journal::open(path, &scope)?,
            binding,
            scope,
        })
    }
    pub fn copies(&self) -> Result<Vec<CopyRecord>> {
        self.journal.list()
    }
    pub fn unresolved(&self) -> Result<Vec<String>> {
        self.journal.outstanding()
    }
    pub fn stop_automatic_refresh(&mut self, reference: &str) -> Result<()> {
        self.journal.stop(reference)
    }

    fn snapshot(&self, ws: &Workspace, auth: &VerifiedSession, now: u64) -> Result<Snapshot> {
        if auth.account != self.binding.account
            || auth.slot != self.binding.slot
            || auth.handle != self.binding.handle
            || self.scope != self.binding.identity(ws)
            || now >= auth.session_deadline
            || auth.sync_generation == 0
            || auth.policy.as_deref().is_some_and(|s| !opaque(s, 32))
        {
            return Err(Error::Denied);
        }
        let generation = ws.generation()?;
        let (sync_generation, sealed) = ws.sync_record()?;
        if auth.sync_generation != sync_generation || sealed.is_empty() {
            return Err(Error::Stale);
        }
        let state = ws.state()?;
        if state.is_sample() || read(&state, "workspace.status", json!({}))?["sync"] == "off" {
            return Err(Error::Denied);
        }
        let settings = read(&state, "workspace.settings", json!({}))?;
        if settings["conflicts"].as_array().is_none_or(|c| {
            c.iter()
                .any(|f| f == "publishing" || f == "membersMayPublish")
        }) {
            return Err(Error::Conflict);
        }
        let enabled = settings["publishing"].as_bool().ok_or(Error::Denied)?;
        let members = settings["membersMayPublish"]
            .as_bool()
            .ok_or(Error::Denied)?;
        // Per-device store revisions differ. Bind the relay revision to the
        // actual observed policy tags and values common to all members.
        let policy = digest(
            &json!([
                "policy/v1",
                auth.handle,
                settings["observed"]["publishing"],
                settings["observed"]["membersMayPublish"],
                enabled,
                members
            ])
            .to_string(),
        )[..32]
            .to_owned();
        if ws.generation()? != generation {
            return Err(Error::Stale);
        }
        Ok(Snapshot {
            generation,
            state,
            enabled,
            members,
            policy,
        })
    }
    /// Explicit owner control. No issue data or workspace key is sent here.
    pub fn synchronize_policy(
        &mut self,
        ws: &Workspace,
        auth: &VerifiedSession,
        t: &mut impl Transport,
    ) -> Result<String> {
        let current = self.snapshot(ws, auth, t.now()?)?;
        if !current.state.is_owner() {
            return Err(Error::Denied);
        }
        if t.cancelled() {
            return Err(Error::Cancelled);
        }
        if auth.policy.as_ref() != Some(&current.policy) {
            let body = json!({"handle":auth.handle,"slot":auth.slot,"revision":current.policy,
                "expected":auth.policy,"enabled":current.enabled,"members":current.members});
            let result = t.post(&self.binding.relay_origin, Route::Policy, &body)?;
            exact(&result, &["revision"])?;
            if result["revision"] != current.policy {
                return Err(Error::Unknown);
            }
        }
        self.journal.accept(&current.policy)?;
        if self.snapshot(ws, auth, t.now()?)?.policy != current.policy {
            return Err(Error::Stale);
        }
        Ok(current.policy)
    }

    fn authorize(
        &self,
        ws: &Workspace,
        auth: &VerifiedSession,
        now: u64,
        action: Action,
    ) -> Result<Snapshot> {
        let mut current = self.snapshot(ws, auth, now)?;
        if action == Action::Withdraw {
            // Disable takes local effect immediately. An acknowledged older
            // relay policy can still authorize removal during reconciliation.
            current.policy = auth.policy.clone().ok_or(Error::Denied)?;
            return Ok(current);
        }
        if !current.enabled
            || auth.policy.as_ref() != Some(&current.policy)
            || !current.state.is_owner() && (!current.members || action == Action::Badge)
        {
            return Err(Error::Denied);
        }
        if current.state.is_owner() && self.journal.accepted()?.as_ref() != Some(&current.policy) {
            return Err(Error::Denied);
        }
        if action == Action::Badge
            && (ws.sync_pending()? != 0 || auth.synchronized_head != current.state.head())
        {
            return Err(Error::Stale);
        }
        Ok(current)
    }
    fn prepare(
        &self,
        ws: &Workspace,
        auth: &VerifiedSession,
        now: u64,
        reference: Option<&str>,
        target: Target<'_>,
    ) -> Result<Preview> {
        let prior = reference.map(|r| self.journal.find(r)).transpose()?;
        let action = match target {
            Target::Issue { .. } if prior.is_some() => Action::Update,
            Target::Issue { .. } => Action::Create,
            Target::Badge { .. } => Action::Badge,
            Target::Withdraw => Action::Withdraw,
        };
        let Snapshot { state, policy, .. } = self.authorize(ws, auth, now, action)?;
        if prior
            .as_ref()
            .is_some_and(|r| r.expires.is_some_and(|n| n <= now))
        {
            return Err(Error::Stale);
        }
        let edition = prior.as_ref().map_or(0, |p| p.edition);
        if edition >= MAX_INT {
            return Err(Error::Limit);
        }
        let mut intent = Intent {
            scope: self.scope.clone(),
            op: random(now, 32)?,
            reference: match reference {
                Some(r) => r.to_owned(),
                None => random(now, 64)?,
            },
            action,
            edition,
            projection: String::new(),
            policy,
            generation: auth.sync_generation,
            head: state.head(),
            source: None,
            revision: None,
            count: None,
            cursor: state.cursor(),
            started: now,
            automatic: false,
            previous_expiry: prior.as_ref().and_then(|r| r.expires),
            ttl: None,
            preserve: false,
        };
        let copy = match target {
            Target::Issue {
                issue,
                selection,
                expiry,
            } => {
                if prior
                    .as_ref()
                    .is_some_and(|r| r.source.as_deref() != Some(issue))
                {
                    return Err(Error::Denied);
                }
                let ttl = expiry.days(prior.is_some())?;
                intent.ttl = ttl.flatten();
                intent.preserve = ttl.is_none();
                let (copy, revision) = selection.page(&state, issue, ttl)?;
                intent.source = Some(issue.into());
                intent.revision = Some(revision);
                copy
            }
            Target::Withdraw => {
                let old = prior.ok_or(Error::Invalid)?;
                intent.source = old.source;
                intent.count = old.count;
                "{}".to_owned()
            }
            Target::Badge { automatic } => {
                if prior.is_none() && self.journal.has_badge()? {
                    return Err(Error::Denied);
                }
                let count =
                    read(&state, "issue.count", json!({"status":"open"}))?["counts"]["open"]
                        .as_u64()
                        .ok_or(Error::Stale)?;
                if count > MAX_INT || state.head() > MAX_INT {
                    return Err(Error::Limit);
                }
                if let Some(old) = prior {
                    if old.count.is_none() {
                        return Err(Error::Denied);
                    }
                    if old.sequence >= state.head() || old.count == Some(count) {
                        return Err(Error::Stale);
                    }
                    if old.updated.saturating_add(3600) > now {
                        return Err(Error::Limit);
                    }
                }
                self.journal.budget(now)?;
                intent.automatic = automatic;
                intent.count = Some(count);
                serde_json::to_string(&Badge {
                    count,
                    observed: now,
                    seq: state.head(),
                })
                .map_err(|_| Error::Invalid)?
            }
        };
        intent.projection = digest(&copy);
        Ok(self.wrap(intent, copy))
    }
    fn wrap(&self, intent: Intent, copy: String) -> Preview {
        let consent = digest(
            &json!([
                "confirmation/v1",
                intent,
                self.binding.management_origin,
                self.binding.public_origin
            ])
            .to_string(),
        );
        Preview {
            pending: intent,
            copy,
            destination: self.binding.management_origin.clone(),
            public_origin: self.binding.public_origin.clone(),
            consent,
        }
    }
    /// Use None to create a new address. Updates require a private reference
    /// from this installation's list and preserve absolute expiry on request.
    pub fn preview(
        &self,
        ws: &Workspace,
        auth: &VerifiedSession,
        now: u64,
        request: IssueCopy<'_>,
    ) -> Result<Preview> {
        let IssueCopy {
            reference,
            issue,
            selection,
            expiry,
        } = request;
        self.prepare(
            ws,
            auth,
            now,
            reference,
            Target::Issue {
                issue,
                selection,
                expiry,
            },
        )
    }
    pub fn badge(
        &self,
        ws: &Workspace,
        auth: &VerifiedSession,
        now: u64,
        reference: Option<&str>,
        automatic: bool,
    ) -> Result<Preview> {
        self.prepare(ws, auth, now, reference, Target::Badge { automatic })
    }
    pub fn withdrawal(
        &self,
        ws: &Workspace,
        auth: &VerifiedSession,
        now: u64,
        reference: &str,
    ) -> Result<Preview> {
        self.prepare(ws, auth, now, Some(reference), Target::Withdraw)
    }
    fn current(&self, ws: &Workspace, auth: &VerifiedSession, i: &Intent, now: u64) -> Result<u64> {
        if i.scope != self.scope
            || now < i.started
            || now - i.started >= 86400
            || auth.sync_generation != i.generation
        {
            return Err(Error::Stale);
        }
        let current = self.authorize(ws, auth, now, i.action)?;
        if current.policy != i.policy
            || (i.action != Action::Withdraw && current.state.head() != i.head)
        {
            return Err(Error::Stale);
        }
        if let (Some(id), Some(revision)) = (&i.source, &i.revision)
            && read(&current.state, "issue.get", json!({"issue":id}))?["revision"] != *revision
        {
            return Err(Error::Stale);
        }
        self.check_journal(i, now)?;
        Ok(current.generation)
    }
    fn check_journal(&self, i: &Intent, now: u64) -> Result<()> {
        if i.edition != 0 {
            let old = self.journal.find(&i.reference)?;
            if i.automatic && !old.automatic {
                return Err(Error::Denied);
            }
            if old.edition != i.edition || old.expires.is_some_and(|t| t <= now) {
                return Err(Error::Stale);
            }
        }
        if i.action == Action::Badge {
            if i.edition == 0 && self.journal.has_badge()? {
                return Err(Error::Stale);
            }
            self.journal.budget(now)?;
        }
        Ok(())
    }
    /// Compare the exact reviewed digest and require the matching decision.
    /// Dropping a preview prior to this call performs no send.
    pub fn confirm(
        &mut self,
        ws: &Workspace,
        auth: &VerifiedSession,
        p: &Preview,
        reviewed: &str,
        choice: Decision,
        t: &mut impl Transport,
    ) -> Result<Receipt> {
        let required = if p.pending.action == Action::Withdraw {
            Decision::Withdraw
        } else if p.pending.automatic {
            Decision::EnableCountRefresh
        } else {
            Decision::PublishOnce
        };
        if required != choice || reviewed != p.consent || p.pending.scope != self.scope {
            return Err(Error::Review);
        }
        self.dispatch(ws, auth, p, t)
    }
    fn dispatch(
        &mut self,
        ws: &Workspace,
        auth: &VerifiedSession,
        p: &Preview,
        t: &mut impl Transport,
    ) -> Result<Receipt> {
        let i = &p.pending;
        let existing = self.journal.operation(&i.op)?;
        let retry = existing.is_some();
        if let Some((known, receipt)) = existing {
            if known != *i {
                return Err(Error::Stale);
            }
            if let Some(r) = receipt {
                return Ok(r);
            }
            if let Some(r) = self.reconcile(&i.op, t)? {
                return Ok(r);
            }
        }
        let generation = self.current(ws, auth, i, t.now()?)?;
        let claim = json!({"handle":self.binding.handle,"ref":i.reference,"op":i.op,"action":i.action,
            "edition":i.edition,"projection":i.projection});
        let mut metadata = claim.clone();
        metadata["slot"] = json!(auth.slot);
        metadata["policy"] = json!(i.policy);
        if t.cancelled() {
            return Err(Error::Cancelled);
        }
        let token = t.post(&self.binding.relay_origin, Route::Permit, &metadata)?;
        exact(&token, &["permit", "expires"])?;
        let now = t.now()?;
        let deadline = token["expires"].as_u64().ok_or(Error::Invalid)?;
        if deadline <= now
            || deadline > now.saturating_add(30)
            || token["permit"].as_str().is_none_or(|s| !opaque(s, 64))
        {
            return Err(Error::Denied);
        }
        if t.cancelled() {
            return Err(Error::Cancelled);
        }
        if t.now()? >= deadline {
            return Err(Error::Stale);
        }
        let mut message = claim;
        message["permit"] = token["permit"].clone();
        message["copy"] = json!(p.copy);
        if !retry {
            self.journal.reserve(i)?;
        }
        // The permit can overlap a local edit or policy change. The store
        // generation fences all writes, including sync and membership. The
        // separate publication journal and clock still require fresh checks.
        let ready = (|| {
            self.check_journal(i, t.now()?)?;
            if ws.generation()? != generation {
                self.current(ws, auth, i, t.now()?)?;
                return Err(Error::Stale);
            }
            if t.cancelled() {
                return Err(Error::Cancelled);
            }
            let now = t.now()?;
            if now >= auth.session_deadline {
                return Err(Error::Denied);
            }
            if now >= deadline || now < i.started || now - i.started >= 86400 {
                return Err(Error::Stale);
            }
            Ok(())
        })();
        if let Err(e) = ready {
            if !retry {
                self.journal.forget(&i.op)?;
            }
            return Err(e);
        }
        let reply = match t.post(&self.binding.management_origin, Route::Write, &message) {
            Ok(v) => v,
            Err(Error::Rejected) => {
                if retry {
                    return Err(Error::Unknown);
                }
                self.journal.forget(&i.op)?;
                return Err(Error::Rejected);
            }
            Err(_) => return Err(Error::Unknown),
        };
        self.accept(i, reply, t.now().map_err(|_| Error::Unknown)?)
    }
    fn accept(&mut self, i: &Intent, value: Value, now: u64) -> Result<Receipt> {
        exact(&value, &["op", "edition", "link", "expires", "withdrawn"])
            .map_err(|_| Error::Unknown)?;
        let r: Receipt = serde_json::from_value(value).map_err(|_| Error::Unknown)?;
        self.journal
            .finish(i, &r, now)
            .map_err(|_| Error::Unknown)?;
        Ok(r)
    }
    /// A null status does not prove absence while a previous request can
    /// still commit. Preserve the original intent until it is reconciled.
    pub fn reconcile(&mut self, op: &str, t: &mut impl Transport) -> Result<Option<Receipt>> {
        let (i, known) = self.journal.operation(op)?.ok_or(Error::Stale)?;
        if known.is_some() {
            return Ok(known);
        }
        if i.scope != self.scope {
            return Err(Error::Denied);
        }
        if t.cancelled() {
            return Err(Error::Cancelled);
        }
        let result = t.post(
            &self.binding.management_origin,
            Route::Status,
            &json!({"op":i.op,"ref":i.reference}),
        )?;
        exact(&result, &["receipt"])?;
        if result["receipt"].is_null() {
            return Ok(None);
        }
        Ok(Some(self.accept(
            &i,
            result["receipt"].clone(),
            t.now()?,
        )?))
    }
}

impl Client {
    /// Regenerate an interrupted operation from another in-memory review.
    /// This cannot change the body, grant, target or local dependencies.
    pub fn resume(&self, op: &str, review: &Preview) -> Result<Preview> {
        let (saved, receipt) = self.journal.operation(op)?.ok_or(Error::Stale)?;
        if receipt.is_some() || saved.scope != self.scope {
            return Err(Error::Stale);
        }
        let mut rebuilt = review.pending.clone();
        let mut copy = review.copy.clone();
        rebuilt.started = saved.started;
        rebuilt.op.clone_from(&saved.op);
        if saved.edition == 0 {
            rebuilt.reference.clone_from(&saved.reference);
        }
        if saved.action == Action::Badge {
            copy = serde_json::to_string(&Badge {
                count: rebuilt.count.ok_or(Error::Invalid)?,
                observed: saved.started,
                seq: rebuilt.head,
            })
            .map_err(|_| Error::Invalid)?;
            rebuilt.projection = digest(&copy);
        }
        if saved != rebuilt {
            return Err(Error::Stale);
        }
        Ok(self.wrap(saved, copy))
    }

    /// Call only on verified sync completion. No polling, idle timer or
    /// catch-up queue is used. A later event always recounts from W1.
    pub fn refresh(
        &mut self,
        ws: &Workspace,
        auth: &VerifiedSession,
        reference: &str,
        t: &mut impl Transport,
    ) -> Result<Refresh> {
        let old = self.journal.find(reference)?;
        if !old.automatic || old.count.is_none() {
            return Err(Error::Denied);
        }
        let now = t.now()?;
        let snapshot = self.authorize(ws, auth, now, Action::Badge)?;
        if old.policy != snapshot.policy
            || auth.sync_generation <= old.generation
            || snapshot.state.head() < old.sequence
        {
            return Err(Error::Stale);
        }
        let s = &snapshot.state;
        let count = read(s, "issue.count", json!({"status":"open"}))?["counts"]["open"]
            .as_u64()
            .ok_or(Error::Review)?;
        if old.count == Some(count) {
            return Ok(Refresh::Unchanged);
        }
        if now < old.updated {
            return Err(Error::Stale);
        }
        if now - old.updated < 3600 {
            return Ok(Refresh::Deferred);
        }
        let mut cursor = old.cursor.clone();
        let mut position = old.sequence;
        let mut finished = false;
        for _ in 0..64 {
            let page = read(s, "changes.list", json!({"limit":100,"cursor":cursor}))
                .map_err(|_| Error::Review)?;
            for row in page["items"].as_array().ok_or(Error::Review)? {
                let seq = row["sequence"]
                    .as_str()
                    .and_then(|n| n.parse::<u64>().ok())
                    .ok_or(Error::Review)?;
                if seq < position
                    || seq > position + 1
                    || !matches!(row["source"].as_str(), Some("person" | "github"))
                    || row["changed"]
                        .as_array()
                        .is_none_or(|a| a.iter().any(|f| f == "checkpoint"))
                {
                    return Err(Error::Review);
                }
                position = seq;
            }
            if page["next"].is_null() {
                finished = true;
                break;
            }
            cursor = page["next"].as_str().ok_or(Error::Review)?.to_owned();
        }
        if !finished || position != s.head() {
            return Err(Error::Review);
        }
        let p = match self.badge(ws, auth, now, Some(reference), true) {
            Err(Error::Limit) => return Ok(Refresh::Deferred),
            other => other?,
        };
        if p.pending.head != position || p.pending.count != Some(count) {
            return Err(Error::Stale);
        }
        // The durable grant covers only proven nondelegated changed counts.
        self.dispatch(ws, auth, &p, t).map(Refresh::Published)
    }
}

impl Client {
    /// Remove old final local receipts and ended copies using trusted server
    /// time. This has no effect on any server record, origin or cached image.
    pub fn prune_local(&mut self, verified_now: u64) -> Result<usize> {
        self.journal.prune(verified_now)
    }

    /// Release a missing operation only after all legal submissions have
    /// expired, and while a committed receipt must still be available.
    /// The relay permits first use for 300 seconds and renewal for one day.
    pub fn close_missing(&mut self, op: &str, t: &mut impl Transport) -> Result<()> {
        let (i, known) = self.journal.operation(op)?.ok_or(Error::Stale)?;
        if known.is_some() {
            return Err(Error::Stale);
        }
        let elapsed = t.now()?.checked_sub(i.started).ok_or(Error::Stale)?;
        if !(86400 + 360..29 * 86400).contains(&elapsed) {
            return Err(Error::Pending);
        }
        if self.reconcile(op, t)?.is_some() {
            return Err(Error::Stale);
        }
        self.journal.forget(op)
    }
}
