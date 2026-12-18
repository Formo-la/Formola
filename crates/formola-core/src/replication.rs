//! Shared reducer for validated local intents and authenticated replica events.
use super::*;

impl DomainEvent {
    pub fn workspace(&self) -> &str {
        &self.workspace
    }
    pub fn device(&self) -> &str {
        &self.device
    }
    pub fn actor(&self) -> &str {
        &self.actor
    }
    pub fn op(&self) -> &str {
        &self.op
    }
}

impl State {
    pub fn event(&self, op: &str) -> Option<DomainEvent> {
        self.events.get(op).cloned()
    }

    /// Install a verified owner roster transition. Serial numbers cannot be recycled.
    /// Requires the host to commit the corresponding membership and allocation cut.
    pub fn bind(&mut self, person: &str, device: &str, name: &str, writer: u64) -> Result<()> {
        check(valid_id(person) && valid_id(device) && !self.sample)?;
        check(self.people.contains_key(person) || !self.reserved(person))?;
        title(name, 80)?;
        if self.owner != self.device {
            return Err(DENIED);
        }
        if !self.shared {
            check(device == self.owner && person == self.person && writer == 0)?;
        } else {
            check(
                self.bindings.len() < 8
                    && !self.bindings.contains_key(device)
                    && self.ordinals.keys().next_back().is_none_or(|d| writer > *d),
            )?;
        }
        key_number(self.issued, writer, 0)?;
        self.shared = true;
        self.bindings.insert(device.into(), (person.into(), writer));
        self.ordinals.insert(writer, 0);
        self.people
            .entry(person.into())
            .or_insert_with(|| Self::profile(person, name, device));
        self.dirty.insert(("person".into(), person.into()));
        Ok(())
    }
    /// Remove a member after an authorized transition. Never recycle its writer.
    pub fn revoke(&mut self, device: &str) -> Result<()> {
        if self.owner != self.device || device == self.owner {
            return Err(DENIED);
        }
        self.bindings.remove(device).ok_or(ABSENT)?;
        Ok(())
    }
    /// Produce plaintext state for an independently protected group checkpoint.
    /// Never transmit this value without encryption and recipient authorization.
    pub fn checkpoint(&self) -> Value {
        self.with_checkpoint(|checkpoint| json!(checkpoint))
    }

    /// Serialize the same state without making a clone or building a JSON
    /// value tree. The caller must protect the returned plaintext.
    pub fn encode_checkpoint(&self) -> Result<Vec<u8>> {
        self.with_checkpoint(|checkpoint| serde_json::to_vec(&checkpoint).map_err(|_| INVALID))
    }

    fn with_checkpoint<T>(&self, encode: impl FnOnce(BorrowedState<'_>) -> T) -> T {
        let unbound = String::new();
        encode(BorrowedState {
            person: &unbound,
            device: &unbound,
            incarnation: &unbound,
            events: &BTreeMap::new(),
            receipts: &BTreeMap::new(),
            history: &Vec::new(),
            imported_policies: &Vec::new(),
            ..self.borrowed()
        })
    }

    /// Bind a verified private checkpoint to a local device and a fresh instance.
    pub fn join(checkpoint: &Value, device: &str, incarnation: &str) -> Result<Self> {
        let state = UncheckedState::deserialize(checkpoint).map_err(|_| INVALID)?;
        Self::join_state(state.into_inner(), device, incarnation)
    }

    /// Decode the checkpoint directly from verified plaintext without a
    /// second materialization. The same binding and validation still apply.
    pub fn join_json(checkpoint: &[u8], device: &str, incarnation: &str) -> Result<Self> {
        let state: UncheckedState = serde_json::from_slice(checkpoint).map_err(|_| INVALID)?;
        Self::join_state(state.into_inner(), device, incarnation)
    }

    pub fn matches_roster<'a>(
        &self,
        owner: &str,
        serial: u64,
        members: impl ExactSizeIterator<Item = (&'a str, &'a str, u64)>,
    ) -> bool {
        self.owner == owner
            && self.bindings.len() == members.len()
            && members.into_iter().all(|(device, person, writer)| {
                self.bindings
                    .get(device)
                    .is_some_and(|(p, w)| p == person && *w == writer)
            })
            && self.ordinals.keys().all(|&writer| writer < serial)
    }

    fn join_state(mut s: State, device: &str, incarnation: &str) -> Result<Self> {
        check(valid_id(device) && valid_id(incarnation))?;
        check(
            s.device.is_empty()
                && s.person.is_empty()
                && s.incarnation.is_empty()
                && s.imported_policies.is_empty(),
        )?;
        check(
            s.shared
                && s.history.is_empty()
                && s.receipts.is_empty()
                && s.events.is_empty()
                && !s.sample,
        )?;
        s.person = s.bindings.get(device).ok_or(DENIED)?.0.clone();
        s.device = device.into();
        s.incarnation = incarnation.into();
        for r in s
            .people
            .values_mut()
            .chain(s.issues.values_mut())
            .chain(s.comments.values_mut())
            .chain(std::iter::once(&mut s.settings))
        {
            r.revision = derive_id(incarnation, &r.id);
        }
        s.validate()?;
        Ok(s)
    }

    /// Apply after the sync host has verified encryption, continuous delivery,
    /// membership at the event position and checkpoint replay bounds.
    pub fn replay(&mut self, ctx: &Context, e: &DomainEvent) -> Result<()> {
        if ctx.read_only {
            return Err(Error("read_only"));
        }
        let (person, device) = ctx.authenticated.as_ref().ok_or(DENIED)?;
        if !self.shared
            || self.workspace != e.workspace
            || person != &e.actor
            || device != &e.device
            || self.bindings.get(device).is_none_or(|(p, _)| p != person)
        {
            return Err(DENIED);
        }
        check(e.version == 2 && valid_id(&e.op) && is_write(&e.method) && valid_id(&ctx.revision))?;
        if let Some(old) = self.events.get(&e.op) {
            if old != e {
                return Err(Error("op_reused"));
            }
            self.dirty.clear();
            return Ok(());
        }
        self.verify_event(e)?;
        self.reduce(ctx, e.clone())?;
        Ok(())
    }

    pub(super) fn reduce(&mut self, ctx: &Context, e: DomainEvent) -> Result<Value> {
        let sequence = self
            .head
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or(LIMIT)?;
        let main = e.changes.first().ok_or(INVALID)?;
        // Reserve headroom for authenticated framing. A group commits together.
        if e.changes.len() > 64 || serde_json::to_vec(&e).map_err(|_| INVALID)?.len() > 120 * 1024 {
            return Err(LIMIT);
        }
        let mut staged = Vec::with_capacity(e.changes.len());
        let mut targets = BTreeSet::new();
        for c in &e.changes {
            check(targets.insert((&c.kind, &c.id)))?;
            let mut r = match self.lookup(&c.kind, &c.id) {
                Some(old) => {
                    if (e.method == "issue.create" && c.kind == "issue")
                        || (e.method == "comment.create" && c.kind == "comment")
                    {
                        return Err(CONFLICT);
                    }
                    // A checkpoint can drop receipts and events while their
                    // operation IDs are still visible as candidate tags.
                    // Reusing one must not change a value under the same digest.
                    if old.fields.values().any(|tags| tags.contains_key(&e.op)) {
                        return Err(Error("op_reused"));
                    }
                    old.clone()
                }
                None => {
                    if !matches!(
                        (e.method.as_str(), c.kind.as_str()),
                        ("issue.create", "issue") | ("comment.create", "comment")
                    ) || self.reserved(&c.id)
                    {
                        return Err(ABSENT);
                    }
                    let mut row = Record::new(&c.id, &ctx.revision, sequence);
                    row.key = c.key.clone();
                    if c.kind == "comment" {
                        row.issue = c.issue.clone();
                        row.author = e.actor.clone();
                        row.source = e.source.clone();
                        row.reply_to = c.reply_to.clone();
                    }
                    row
                }
            };
            for (k, value) in &c.values {
                let tags = r.fields.entry(k.clone()).or_default();
                for tag in c.observed.get(k).into_iter().flatten() {
                    tags.remove(tag);
                }
                if k == "status"
                    && e.source == "github"
                    && tags
                        .keys()
                        .any(|tag| self.events.get(tag).is_none_or(|p| p.source != "github"))
                {
                    continue;
                }
                if k == "status" && e.source != "github" {
                    tags.retain(|tag, _| self.events.get(tag).is_none_or(|p| p.source != "github"));
                }
                if !(k.starts_with("plusOne:") && value == false) {
                    tags.insert(e.op.clone(), value.clone());
                }
                if tags.len() > 512 {
                    return Err(LIMIT);
                }
            }
            r.sequence = sequence;
            r.revision = if c.kind == "comment" || c.id != main.id {
                derive_id(&ctx.revision, &c.id)
            } else {
                ctx.revision.clone()
            };
            // Concurrent group deletions project by tag order rather than arrival.
            r.group = r.deletion_group().cloned();
            r.deleted_at = (r.group.is_some() && !self.shared && !r.live()).then_some(ctx.now);
            staged.push(r);
        }
        let changed = |c: &Change| {
            c.values
                .keys()
                .filter(|k| {
                    k.as_str() != "life" || c.values.len() == 1 || e.method.ends_with(".create")
                })
                .cloned()
                .collect::<Vec<_>>()
        };
        let mut receipt = json!({"op":e.op,"revision":ctx.revision,"changed":changed(main),"sequence":sequence.to_string()});
        if main.kind == "issue" {
            receipt["issue"] = json!(main.id);
            receipt["key"] = json!(main.key);
            // A plan or Trash group is one local commit. Return the exact
            // subordinate effects for review and revision-checked follow-up.
            if e.changes.len() > 1 && e.changes[1].kind == "issue" {
                let children = staged
                    .iter()
                    .zip(&e.changes)
                    .skip(1)
                    .map(|(row, change)| {
                        json!({"issue":row.id,"key":row.key,"revision":row.revision,
                           "changed":changed(change)})
                    })
                    .collect::<Vec<_>>();
                receipt["children"] = Value::Array(children);
            }
        }
        if let Some((i, c)) = e
            .changes
            .iter()
            .enumerate()
            .find(|(_, c)| c.kind == "comment")
        {
            receipt["comment"] = json!(c.id);
            receipt["commentRevision"] = json!(staged[i].revision);
            receipt["changed"] = json!(changed(c));
        }
        if main.kind == "person" {
            receipt["person"] = json!(main.id)
        }
        let mut next = None;
        if e.method == "issue.create" {
            if self.shared {
                let writer = self.bindings.get(&e.device).ok_or(DENIED)?.1;
                let ord = e.ordinal.ok_or(INVALID)?;
                if ord < *self.ordinals.get(&writer).ok_or(DENIED)? {
                    return Err(STALE);
                }
                let n = key_number(self.issued, writer, ord)?;
                check(main.key == format!("{}-{n}", self.prefix))?;
                next = Some((writer, ord.checked_add(1).ok_or(EXHAUSTED)?));
            } else if self.issued >= i64::MAX as u64 {
                return Err(EXHAUSTED);
            }
        }
        // All checks precede the first mutation.
        self.dirty.clear();
        self.head = sequence;
        if let Some((d, q)) = next {
            self.ordinals.insert(d, q);
        } else if e.method == "issue.create" {
            self.issued += 1;
        }
        for (ordinal, (r, c)) in staged.into_iter().zip(&e.changes).enumerate() {
            self.dirty.insert((c.kind.clone(), c.id.clone()));
            self.dirty
                .insert(("history".into(), self.history.len().to_string()));
            let issue = match c.kind.as_str() {
                "issue" => Some(&c.id),
                "comment" => Some(&c.issue),
                _ => None,
            };
            self.history.push(json!({"sequence":sequence.to_string(),"ordinal":ordinal.to_string(),"op":e.op,"target":c.id,"kind":c.kind,"changed":changed(c),"actor":e.actor,"source":e.source,"revision":r.revision,"issue":issue}));
            match c.kind.as_str() {
                "issue" => {
                    if c.values.contains_key("placement")
                        || self
                            .issues
                            .get(&c.id)
                            .is_some_and(|old| old.live() != r.live())
                    {
                        self.plans.take();
                    }
                    self.issues.insert(c.id.clone(), r);
                }
                "comment" => {
                    self.comments.insert(c.id.clone(), r);
                }
                "person" => {
                    self.people.insert(c.id.clone(), r);
                }
                _ => {
                    self.name = r.value("name").as_str().unwrap_or(&self.name).to_owned();
                    if self.sample && c.values.contains_key("name") {
                        self.sample = false
                    }
                    self.settings = r;
                }
            }
        }
        self.dirty.insert(("event".into(), e.op.clone()));
        self.events.insert(e.op.clone(), e);
        Ok(receipt)
    }
}

impl State {
    /// Authenticate first, then validate actual changed fields and observations.
    fn verify_event(&self, e: &DomainEvent) -> Result<()> {
        e.verify_shape()?;
        check(matches!(
            e.source.as_str(),
            "person" | "command" | "agent" | "github"
        ))?;
        let first = e.changes.first().ok_or(INVALID)?;
        if e.source != "person" && !matches!(e.method.as_str(), "issue.update" | "comment.create") {
            return Err(DENIED);
        }
        for (i, c) in e.changes.iter().enumerate() {
            check(valid_id(&c.id) && !c.values.is_empty())?;
            let r = self.lookup(&c.kind, &c.id);
            let create = matches!(
                (e.method.as_str(), c.kind.as_str()),
                ("issue.create", "issue") | ("comment.create", "comment")
            );
            if create {
                check(r.is_none() && c.observed.is_empty())?;
            } else {
                let r = r.ok_or(ABSENT)?;
                check(c.key == r.key && c.issue == r.issue && c.reply_to == r.reply_to)?;
                check(c.observed.keys().eq(c.values.keys()))?;
                for (k, tags) in &c.observed {
                    // Explicit life choices alone can remove known tombstones. A
                    // witness must observe a live value rather than revive an issue.
                    let choice = matches!(e.method.as_str(), "issue.restore" | "issue.delete")
                        || c.kind == "comment"
                            && matches!(e.method.as_str(), "comment.restore" | "comment.delete");
                    if k == "life" && !choice {
                        check(
                            !tags.is_empty()
                                && tags.iter().all(|op| {
                                    r.fields
                                        .get("life")
                                        .and_then(|tags| tags.get(op))
                                        .is_none_or(|v| v == "live")
                                }),
                        )?;
                    }
                    check(tags.windows(2).all(|pair| pair[0] < pair[1]))?;
                    check(tags.len()<=512&&tags.iter().all(|tag|valid_id(tag)&&(
         r.fields.get(k).is_some_and(|v|v.contains_key(tag))
         // A concurrent local event may already have consumed a seed
         // candidate. Its exact validated field observation is evidence
         // even when the creating event predates the current cut.
         || self.events.values().any(|ev|ev.changes.iter().any(|ch|ch.kind==c.kind&&ch.id==c.id&&ch.observed.get(k).is_some_and(|tags|tags.contains(tag))))
         || self.events.get(tag).is_some_and(|ev|ev.changes.iter().any(|ch|ch.kind==c.kind&&ch.id==c.id&&ch.values.contains_key(k)))
       )))?;
                }
            }
            match c.kind.as_str() {
                "person" => {
                    if e.actor != c.id || e.method != "person.update" {
                        return Err(DENIED);
                    }
                    for (k, v) in &c.values {
                        profile_field(k, v)?
                    }
                }
                "workspace" => {
                    if e.device != self.owner || e.method != "workspace.update" {
                        return Err(DENIED);
                    }
                    for (k, v) in &c.values {
                        self.setting(k, v, true)?
                    }
                }
                "issue" => {
                    check(c.issue.is_empty() && c.reply_to.is_none())?;
                    if create {
                        check(c.values.len() == 10 && e.changes.len() == 1)?;
                    }
                    let deleted = e.method == "issue.delete";
                    check(
                        c.values
                            .get("life")
                            .is_some_and(|v| v == if deleted { "deleted" } else { "live" }),
                    )?;
                    if matches!(e.method.as_str(), "issue.delete" | "issue.restore")
                        || e.method.starts_with("comment.")
                    {
                        check(c.values.len() == 1)?;
                    }
                    for (k, v) in &c.values {
                        if k == "placement" {
                            check(
                                (create || e.method == "plan.move")
                                    && v["parent"].as_str().is_none_or(|p| {
                                        p != c.id
                                            && (self.issues.contains_key(p)
                                                || self.retired_issue(p))
                                    }),
                            )?;
                        }
                        if k == "github" && e.source != "github" {
                            return Err(DENIED);
                        }
                        if matches!(e.source.as_str(), "command" | "agent")
                            && k != "life"
                            && (k != "status" || v != "review")
                        {
                            return Err(DENIED);
                        }
                        check(&self.field(k, v, false)? == v)?;
                    }
                }
                "comment" => {
                    check(
                        i == 1
                            && c.key.is_empty()
                            && first.kind == "issue"
                            && first.id == c.issue
                            && e.changes.len() == 2
                            && e.method.starts_with("comment."),
                    )?;
                    if let Some(id) = &c.reply_to {
                        check(self.comments.get(id).is_some_and(|n| n.issue == c.issue))?
                    }
                    if let Some(comment) = r {
                        if e.method != "comment.react" && comment.author != e.actor {
                            return Err(DENIED);
                        }
                        // Retirement retains the reply target and life tags,
                        // never a restorable comment or a target for late work.
                        if !comment.fields.contains_key("content") {
                            return Err(ABSENT);
                        }
                    }
                    for (k, v) in &c.values {
                        match k.as_str() {
                            "life" => check(
                                v == if e.method == "comment.delete" {
                                    "deleted"
                                } else {
                                    "live"
                                },
                            )?,
                            "content" => check(
                                matches!(e.method.as_str(), "comment.create" | "comment.update")
                                    && &self.content(v)? == v,
                            )?,
                            _ => check(
                                e.method == "comment.react"
                                    && k == &format!("plusOne:{}", e.actor)
                                    && v.is_boolean(),
                            )?,
                        }
                    }
                }
                _ => return Err(INVALID),
            }
        }
        Ok(())
    }
}

impl DomainEvent {
    /// Verify each operation's shape independently of the claimed method. A
    /// member cannot gain an owner's write scope by combining two commands.
    fn verify_shape(&self) -> Result<()> {
        let first = self.changes.first().ok_or(INVALID)?;
        let count = self.changes.len();
        let issue = first.kind == "issue";
        let has = |c: &Change, keys: &str| {
            c.values.len() == keys.split_ascii_whitespace().count()
                && keys
                    .split_ascii_whitespace()
                    .all(|k| c.values.contains_key(k))
        };
        check(count <= 64 && self.ordinal.is_some() == (self.method == "issue.create"))?;
        match self.method.as_str() {
            "person.update" => check(count == 1 && first.kind == "person")?,
            "workspace.update" => check(count == 1 && first.kind == "workspace")?,
            "issue.create" => check(
                count == 1
                    && issue
                    && has(
                        first,
                        "title body priority labels status placement assignee due cycle life",
                    ),
            )?,
            "issue.update" | "issue.resolve" => {
                check(
                    count == 1
                        && issue
                        && first.values.len() > 1
                        && !first.values.contains_key("placement"),
                )?;
                if self.source == "github" {
                    let allowed = ["life", "status", "assignee", "github"];
                    check(first.values.keys().all(|k| allowed.contains(&k.as_str())))?;
                    check(first.values.contains_key("github"))?;
                    if let Some(status) = first.values.get("status") {
                        check(matches!(
                            status.as_str(),
                            Some("progress" | "review" | "done")
                        ))?;
                    }
                    if let Some(person) = first.values.get("assignee") {
                        check(
                            person == &self.actor
                                && first.values.get("status").is_none_or(|v| v == "progress"),
                        )?;
                    }
                }
            }
            "issue.delete" | "issue.restore" => check(
                self.changes
                    .iter()
                    .all(|c| c.kind == "issue" && has(c, "life")),
            )?,
            "plan.move" => check(
                self.changes
                    .iter()
                    .all(|c| c.kind == "issue" && has(c, "placement life")),
            )?,
            method if method.starts_with("comment.") => {
                check(count == 2 && issue && has(first, "life") && self.source != "github")?;
                let comment = &self.changes[1];
                check(comment.kind == "comment" && comment.issue == first.id)?;
                match method {
                    "comment.create" | "comment.update" => check(has(comment, "content life"))?,
                    "comment.delete" | "comment.restore" => check(has(comment, "life"))?,
                    "comment.react" => {
                        check(has(comment, &format!("life plusOne:{}", self.actor)))?
                    }
                    _ => return Err(INVALID),
                }
                if self.source != "person" {
                    let v = comment.values.get("content").ok_or(DENIED)?;
                    check(
                        text(v, "body")?.len() <= 512
                            && v["mentions"] == json!([])
                            && comment.reply_to.is_none(),
                    )?;
                }
            }
            _ => return Err(INVALID),
        }
        Ok(())
    }
}

impl State {
    /// Adopt a verified new cut for an existing, still-authorized member.
    /// Reconcile local work first. Supply a fresh independent revision seed
    /// for each adoption. Persist a complete replacement with the protected
    /// sync cursor, after checking the previous local generation under lock.
    pub fn adopt(&mut self, mut incoming: State, fresh_revision_seed: &str) -> Result<()> {
        if !self.shared
            || !incoming.shared
            || self.workspace != incoming.workspace
            || self.device != incoming.device
            || self.person != incoming.person
            || self.owner != incoming.owner
            || self.prefix != incoming.prefix
            || self.issued != incoming.issued
            || self.bindings.get(&self.device) != incoming.bindings.get(&self.device)
        {
            return Err(DENIED);
        }
        check(valid_id(fresh_revision_seed) && fresh_revision_seed != self.incarnation)?;
        // A later authenticated snapshot cannot discard an existing cut or
        // reintroduce an identity which the local owner already retired.
        if self
            .retired
            .iter()
            .any(|(id, r)| incoming.retired.get(id) != Some(r))
        {
            return Err(STALE);
        }
        // An independently expired comment remains a reply target until
        // its parent expires. Neither transition can bring back its body.
        for (id, old) in &self.comments {
            if old.fields.contains_key("content") {
                continue;
            }
            let preserved = incoming.comments.get(id).is_some_and(|r| {
                old.fields == r.fields
                    && old.issue == r.issue
                    && old.author == r.author
                    && old.source == r.source
                    && old.reply_to == r.reply_to
            });
            let retired = incoming.retired.get(&old.issue).is_some_and(|marker| {
                self.issues
                    .get(&old.issue)
                    .is_some_and(|parent| marker.key() == &parent.key)
            }) && incoming.retired.get(id).is_some_and(|r| r.key().is_empty());
            if !preserved && !retired {
                return Err(STALE);
            }
        }
        let marker = derive_id(fresh_revision_seed, "checkpoint adoption");
        let known = self
            .history
            .iter()
            .filter_map(|h| h["op"].as_str())
            .collect::<BTreeSet<_>>();
        if known.contains(marker.as_str()) {
            return Err(STALE);
        }
        for (serial, ordinal) in &self.ordinals {
            let next = incoming.ordinals.get_mut(serial).ok_or(STALE)?;
            *next = (*next).max(*ordinal);
        }
        for (op, receipt) in &self.receipts {
            if incoming
                .receipts
                .insert(op.clone(), receipt.clone())
                .is_some_and(|r| r != *receipt)
            {
                return Err(Error("op_reused"));
            }
        }
        incoming.incarnation.clone_from(&self.incarnation);
        incoming
            .imported_policies
            .clone_from(&self.imported_policies);
        let mut next = self.head.max(incoming.head);
        let mut history = self.history.clone();
        for mut h in std::mem::take(&mut incoming.history) {
            if known.contains(text(&h, "op")?) {
                continue;
            }
            if h["ordinal"] == "0" {
                next = next.checked_add(1).ok_or(LIMIT)?;
            }
            h["sequence"] = json!(next.to_string());
            history.push(h);
        }
        next = next
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or(LIMIT)?;
        for record in incoming
            .people
            .values_mut()
            .chain(incoming.issues.values_mut())
            .chain(incoming.comments.values_mut())
            .chain(std::iter::once(&mut incoming.settings))
        {
            record.revision = derive_id(fresh_revision_seed, &record.id);
        }
        incoming.settings.sequence = next;
        history.push(json!({
            "sequence":next.to_string(),"ordinal":"0","op":marker,
            "actor":self.person,"source":"person","target":self.workspace,
            "issue":null,"revision":incoming.settings.revision,
            "kind":"workspace","changed":["checkpoint"]
        }));
        incoming.head = next;
        incoming.history = history;
        incoming.dirty.clear();
        incoming.validate()?;
        *self = incoming;
        Ok(())
    }
}
