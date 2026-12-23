use super::*;

impl State {
    /// Verify local or imported material before exposing it to clients.
    pub fn validate(&self) -> Result<()> {
        self.validate_with_prior(None)
    }

    // Validate both parts against the replacement, before consuming a single
    // local receipt or history entry. The ordering cursor spans the join.
    pub(super) fn validate_with_prior(&self, prior: Option<&Self>) -> Result<()> {
        self.validate_structure(None)?;
        let mut previous = None;
        if let Some(local) = prior {
            self.validate_history(&local.history, &mut previous, None)?;
            self.validate_receipts(&local.receipts)?;
        }
        self.validate_history(&self.history, &mut previous, None)?;
        self.validate_ops()
    }
    // A retired issue still reserves its key. A retired comment never has one.
    pub(super) fn retired_issue(&self, id: &str) -> bool {
        self.retired
            .get(id)
            .is_some_and(|marker| !marker.key().is_empty())
    }
    fn has_issue(&self, id: &str, audited: Option<&BTreeMap<String, String>>) -> bool {
        match audited {
            Some(keys) => keys.contains_key(id),
            None => self.issues.contains_key(id),
        }
    }
    pub(super) fn validate_structure(
        &self,
        audited: Option<&BTreeMap<String, String>>,
    ) -> Result<()> {
        // A streaming audit checks issues in a second pass. Never mix indexes.
        check(audited.is_none() || self.issues.is_empty())?;
        check(
            [
                &self.workspace,
                &self.incarnation,
                &self.person,
                &self.device,
                &self.owner,
            ]
            .iter()
            .all(|v| valid_id(v))
                && self.bindings.contains_key(&self.owner)
                && self.people.contains_key(&self.person)
                && self.bindings.len() <= TEAM_DEVICES
                && self.issued <= i64::MAX as u64
                && self.head <= i64::MAX as u64,
        )?;
        check(
            self.settings.id == self.workspace && self.settings.value("name") == self.name.as_str(),
        )?;
        check(
            self.prefix.is_ascii()
                && matches!(self.prefix.len(), 3 | 15)
                && self.prefix[..3].bytes().all(|c| c.is_ascii_uppercase())
                && self.prefix[3..]
                    .bytes()
                    .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase()),
        )?;
        let mut serials = BTreeSet::new();
        for (device, (person, serial)) in &self.bindings {
            check(
                valid_id(device)
                    && self.people.contains_key(person)
                    && serials.insert(serial)
                    && (!self.shared || self.ordinals.contains_key(serial)),
            )?;
        }
        if self.shared {
            check(
                self.bindings
                    .get(&self.owner)
                    .is_some_and(|(_, serial)| *serial == 0)
                    && self.ordinals.iter().all(|(&writer, &next)| {
                        key_number(self.issued, writer, next.saturating_sub(1)).is_ok()
                    }),
            )?;
        } else {
            check(self.ordinals.is_empty())?;
        }
        self.authorize(&Context::local("", 0))?;
        self.check_personal()?;
        self.check_kept()?;
        self.validate_record(&self.settings, "workspace", audited)?;
        check(self.retired.values().all(|r| r.valid_at(self.head)))?;
        let mut keys = BTreeSet::new();
        for (id, key) in self
            .issues
            .iter()
            .map(|(i, r)| (i, &r.key))
            .chain(audited.into_iter().flatten())
            .chain(self.retired.iter().map(|(id, v)| (id, v.key())))
        {
            check(valid_id(id))?;
            if key.is_empty() && self.retired.contains_key(id) {
                continue;
            }
            check(keys.insert(key.as_str()))?;
            let (prefix, n) = key.split_once('-').ok_or(INVALID)?;
            let num = n.parse::<u64>().map_err(|_| INVALID)?;
            check(
                prefix.is_ascii()
                    && matches!(prefix.len(), 3 | 15)
                    && prefix[..3].bytes().all(|c| c.is_ascii_uppercase())
                    && prefix[3..]
                        .bytes()
                        .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_lowercase())
                    && n == num.to_string()
                    && num > 0
                    && num <= i64::MAX as u64
                    && (prefix != self.prefix || self.key_reserved(num)),
            )?;
        }
        for (kind, records) in [
            ("issue", &self.issues),
            ("comment", &self.comments),
            ("person", &self.people),
        ] {
            let mut legacy_threads = BTreeMap::new();
            for (id, r) in records {
                check(id == &r.id && !self.retired.contains_key(id))?;
                if audited.is_none() || kind == "person" {
                    self.validate_record(r, kind, audited)?;
                }
                if kind == "comment" && r.created_sequence == 0 && r.reply_to.is_some() {
                    // Legacy rows without creation positions cannot prove order.
                    // Walk each edge at most once and reject revisiting this path.
                    let mut row = r;
                    while let Some(target) = &row.reply_to {
                        if let Some(path) = legacy_threads.insert(&row.id, id) {
                            check(path != id)?;
                            break;
                        }
                        row = self.comments.get(target).ok_or(INVALID)?;
                    }
                }
            }
        }
        if let Some(keys) = audited {
            check(keys.keys().all(|id| !self.retired.contains_key(id)))?;
        }
        for id in self
            .issues
            .keys()
            .chain(audited.into_iter().flat_map(BTreeMap::keys))
            .chain(self.comments.keys())
            .chain(self.retired.keys())
        {
            check(id != &self.workspace && !self.people.contains_key(id))?;
        }
        check(
            !self.people.contains_key(&self.workspace)
                && self.comments.keys().all(|id| !self.has_issue(id, audited)),
        )?;
        Ok(())
    }
    pub(super) fn validate_ops(&self) -> Result<()> {
        for (k, v) in &self.events {
            check(
                valid_id(k)
                    && k == &v.op
                    && v.workspace == self.workspace
                    && v.version == 2
                    && is_write(&v.method),
            )?;
        }
        self.validate_receipts(&self.receipts)
    }

    fn validate_receipts(&self, receipts: &BTreeMap<String, Receipt>) -> Result<()> {
        for (op, r) in receipts {
            check(
                valid_id(op)
                    && r.value.get("op").is_some_and(|value| value == op)
                    && self.people.contains_key(&r.actor)
                    && r.fingerprint.len() == 64,
            )?;
        }
        Ok(())
    }

    // DATA-06 partitions all numbers above the frozen high-water into
    // triangular blocks. Invert one block to verify the writer and its
    // watermark, including for a revoked writer or a retired issue.
    fn key_reserved(&self, number: u64) -> bool {
        if number <= self.issued {
            return true;
        }
        if !self.shared {
            return false;
        }
        // Input is at most i64::MAX. Dividing by 100 before multiplying
        // keeps the discriminant, triangular product and ordinal in u64.
        let offset = number - self.issued - 1;
        let block = offset / 100;
        let t = ((8 * block + 1).isqrt() - 1) / 2;
        let writer = block - t * (t + 1) / 2;
        let ordinal = (t - writer) * 100 + offset % 100;
        self.ordinals
            .get(&writer)
            .is_some_and(|next| ordinal < *next)
    }

    pub(super) fn validate_history(
        &self,
        history: &[History],
        previous: &mut Option<(u64, u64)>,
        audited: Option<&BTreeMap<String, String>>,
    ) -> Result<()> {
        for h in history {
            let sequence = h.sequence.parse::<u64>().map_err(|_| INVALID)?;
            let ordinal = h.ordinal.parse::<u64>().map_err(|_| INVALID)?;
            check(
                sequence > 0
                    && sequence <= self.head
                    && ordinal < 64
                    && sequence.to_string() == h.sequence
                    && ordinal.to_string() == h.ordinal
                    && previous.is_none_or(|last| last < (sequence, ordinal)),
            )?;
            *previous = Some((sequence, ordinal));
            check(valid_id(&h.op) && valid_id(&h.revision) && valid_id(&h.target))?;
            check(
                valid_id(&h.actor)
                    && self.people.contains_key(&h.actor)
                    && matches!(h.source.as_str(), "person" | "github" | "command" | "agent"),
            )?;
            let kind = h.kind.as_str();
            if let Some(status) = &h.status {
                check(
                    kind == "issue"
                        && h.changed.as_ref() == ["status"]
                        && (status == "todo" || status == "done"),
                )?;
            }
            let target = h.target.as_str();
            let fields = match kind {
                "workspace" => {
                    check(h.issue.is_none())?;
                    "name cycles palette membersMayPublish publishing views checkpoint"
                }
                "person" => {
                    check(self.people.contains_key(target) && h.issue.is_none())?;
                    "name avatar"
                }
                "issue" => {
                    check(
                        h.issue.as_deref() == Some(target)
                            && (self.has_issue(target, audited) || self.retired_issue(target)),
                    )?;
                    "title body priority status due cycle labels assignee placement life github"
                }
                "comment" => {
                    let parent = h
                        .issue
                        .as_deref()
                        .filter(|id| valid_id(id))
                        .ok_or(INVALID)?;
                    // A comment that was never sent leaves no marker behind
                    // when its issue goes, because nobody else ever knew it.
                    check(
                        self.retired_issue(parent)
                            || self.has_issue(parent, audited)
                                && (self.comments.get(target).is_some_and(|r| r.issue == parent)
                                    || self
                                        .retired
                                        .get(target)
                                        .is_some_and(|marker| marker.key().is_empty())),
                    )?;
                    "content life"
                }
                _ => return Err(INVALID),
            };
            let changed = &h.changed;
            check(!changed.is_empty() && changed.len() <= 16)?;
            for name in changed {
                check(
                    fields.split_ascii_whitespace().any(|f| f == name)
                        || kind == "comment"
                            && name
                                .strip_prefix("plusOne:")
                                .is_some_and(|p| self.people.contains_key(p)),
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn validate_record(
        &self,
        r: &Record,
        kind: &str,
        audited: Option<&BTreeMap<String, String>>,
    ) -> Result<()> {
        check(
            valid_id(&r.id)
                && valid_id(&r.revision)
                && r.created_sequence <= r.sequence
                && r.sequence <= self.head,
        )?;
        let required = match kind {
            "issue" => "title body labels due priority assignee status cycle life placement",
            "comment" => "life",
            "person" => "name avatar",
            _ => "name cycles palette publishing membersMayPublish",
        };
        check(
            required
                .split_ascii_whitespace()
                .all(|f| r.fields.get(f).is_some_and(|m| !m.is_empty())),
        )?;
        if kind == "comment" {
            check(
                self.has_issue(&r.issue, audited)
                    && self.people.contains_key(&r.author)
                    && matches!(r.source.as_str(), "person" | "command" | "agent")
                    && (!r.live() || r.fields.contains_key("content")),
            )?;
            if let Some(target) = &r.reply_to {
                check(self.comments.get(target).is_some_and(|c| {
                    c.issue == r.issue
                        && c.id != r.id
                        && (c.created_sequence < r.created_sequence
                            || c.created_sequence == 0 && r.created_sequence == 0)
                }))?;
            }
        } else {
            check(
                r.issue.is_empty()
                    && r.author.is_empty()
                    && r.reply_to.is_none()
                    && r.source.is_empty(),
            )?
        }
        if kind != "issue" {
            check(r.key.is_empty())?
        }
        check(
            r.group.as_ref() == r.deletion_group()
                && r.deleted_at.is_none_or(|_| r.deleted() && !r.live()),
        )?;
        for (field, tags) in &r.fields {
            check(tags.len() <= 512 && (!tags.is_empty() || field.starts_with("plusOne:")))?;
            if let Some(person) = field.strip_prefix("plusOne:") {
                check(kind == "comment" && self.people.contains_key(person))?;
            }
            for (tag, v) in tags {
                check(valid_id(tag))?;
                match kind {
                    "issue" => {
                        check(&self.field(field, v, false)? == v)?;
                        if field == "placement"
                            && let Some(parent) = v["parent"].as_str()
                        {
                            check(
                                parent != r.id
                                    && (self.has_issue(parent, audited)
                                        || self.retired_issue(parent)),
                            )?;
                        }
                    }
                    "comment" => match field.as_str() {
                        "content" => check(&self.content(v)? == v)?,
                        "life" => check(v == "live" || v == "deleted")?,
                        _ => check(field.starts_with("plusOne:") && v == true)?,
                    },
                    "person" => profile_field(field, v)?,
                    _ => self.setting(field, v, false)?,
                }
            }
        }
        Ok(())
    }

    /// Retire eligible local content. Only call with trusted elapsed-time evidence.
    /// Shared data needs a separately verified owner checkpoint.
    pub fn purge(&mut self, now_secs: u64) -> Result<usize> {
        if self.shared {
            return Err(DENIED);
        }
        let ready = |r: &Record| {
            r.deleted()
                && !r.live()
                && r.deleted_at
                    .is_some_and(|start| now_secs.saturating_sub(start) >= 2_592_000)
        };
        self.retire_if(ready)
    }
    /// Only callable by the designated owner. The surrounding verified checkpoint
    /// supplies deletion operation IDs eligible after its authenticated grace
    /// period. Unresolved deletions and subsequently restored content survive.
    pub fn purge_checkpoint(&mut self, eligible_ops: &[String]) -> Result<usize> {
        if !self.shared || self.owner != self.device {
            return Err(DENIED);
        }
        let ops: BTreeSet<_> = eligible_ops.iter().collect();
        check(ops.len() == eligible_ops.len() && ops.iter().all(|op| valid_id(op)))?;
        self.retire_if(|r| r.expired(&ops))
    }
    /// Would a cut with these eligible deletions remove anything at all?
    pub fn expires(&self, eligible_ops: &[String]) -> bool {
        let ops: BTreeSet<_> = eligible_ops.iter().collect();
        self.issues.values().any(|r| r.expired(&ops))
            || self
                .comments
                .values()
                .any(|r| r.fields.contains_key("content") && r.expired(&ops))
    }
    /// A finished cut replaces the log that led to it. Everyone who adopts it
    /// starts without those events, so its owner has to judge without them too.
    pub fn forget_events(&mut self) {
        self.events.clear();
    }
    fn retire_if(&mut self, ready: impl Fn(&Record) -> bool) -> Result<usize> {
        let next = self
            .head
            .checked_add(1)
            .filter(|n| *n <= i64::MAX as u64)
            .ok_or(LIMIT)?;
        let expired: BTreeSet<String> = self
            .issues
            .values()
            .filter(|r| ready(r))
            .map(|r| r.id.clone())
            .collect();
        let mut affected = expired.clone();
        let mut count = expired.len();
        for i in &expired {
            if let Some(r) = self.issues.remove(i) {
                self.retired.insert(i.clone(), Retirement::marker(&r, next));
            }
        }
        self.comments.retain(|id, c| {
            if expired.contains(&c.issue) {
                self.retired.insert(id.clone(), Retirement::marker(c, next));
                affected.insert(id.clone());
                return false;
            }
            if ready(c) && c.fields.remove("content").is_some() {
                c.deleted_at = None;
                affected.insert(id.clone());
                count += 1;
            }
            true
        });
        self.events
            .retain(|_, e| !e.changes.iter().any(|c| affected.contains(&c.id)));
        if count > 0 {
            self.plans.take();
            self.head = next;
        }
        Ok(count)
    }

    /// Migrate a checked legacy export deterministically in UUID order.
    pub fn from_v1(
        source: &Value,
        workspace: &str,
        person: &str,
        device: &str,
        incarnation: &str,
        now_secs: u64,
    ) -> Result<Self> {
        fn legacy_status(status: &Value) -> Result<Value> {
            match status.as_str() {
                Some("open") => Ok(json!("todo")),
                Some("done") => Ok(json!("done")),
                _ => Err(INVALID),
            }
        }
        closed(source, "name issues schema people history")?;
        check(source.get("schema").is_none_or(|n| n == 1))?;
        let mut out = Self::new(
            workspace,
            text(source, "name")?,
            person,
            device,
            incarnation,
        )?;
        // Historical actors are inert. A label can never create a person.
        if let Some(people) = source.get("people") {
            for (actor, name) in people.as_object().ok_or(INVALID)? {
                let name = name.as_str().ok_or(INVALID)?;
                title(name, 80)?;
                check(valid_id(actor) && actor != person)?;
                out.people
                    .insert(actor.clone(), Self::profile(actor, name, incarnation));
            }
        }
        let mut rows = BTreeMap::new();
        for r in source["issues"].as_array().ok_or(INVALID)? {
            closed(r, "issue op title body status labels deleted candidates")?;
            check(rows.insert(id(r, "issue")?, r).is_none())?;
        }
        if let Some(history) = source.get("history") {
            let mut known = BTreeSet::new();
            for event in history.as_array().ok_or(INVALID)? {
                closed(event, "op issue actor status")?;
                let issue = id(event, "issue")?;
                let actor = id(event, "actor")?;
                let op = id(event, "op")?;
                check(
                    known.insert(op) && rows.contains_key(issue) && out.people.contains_key(actor),
                )?;
                out.head = out.head.checked_add(1).ok_or(LIMIT)?;
                out.history.push(
                    serde_json::from_value(json!({
                        "sequence":out.head.to_string(),"ordinal":"0","op":op,
                        "actor":actor,"source":"person","target":issue,"issue":issue,
                        "revision":derive_id(incarnation,op),"kind":"issue",
                        "changed":["status"],"status":legacy_status(&event["status"])?
                    }))
                    .map_err(|_| INVALID)?,
                );
            }
        }
        for (issue, r) in rows {
            let op = if r.get("op").is_some() {
                id(r, "op")?.to_owned()
            } else {
                derive_id(incarnation, issue)
            };
            let rev = derive_id(&op, "legacy");
            let status = legacy_status(&r["status"])?;
            let mut fields = json!({"title":r["title"],"status":status});
            for k in ["body", "labels"] {
                if let Some(v) = r.get(k) {
                    fields[k] = v.clone();
                }
            }
            out.apply(
                &Context::local(&rev, now_secs),
                "issue.create",
                &json!({"op":op,"incarnation":incarnation,"issue":issue,"fields":fields}),
            )?;
            if r.get("deleted").is_some() {
                check(r["deleted"].is_boolean())?;
                if r["deleted"] == true {
                    let row = out.issues.get_mut(issue).ok_or(INVALID)?;
                    row.set("life", &op, json!("deleted"));
                    row.deleted_at = Some(now_secs);
                    row.group = Some(op);
                }
            }
            if let Some(raw) = r.get("candidates") {
                closed(raw, "status body labels title life")?;
                for (field, values) in raw.as_object().ok_or(INVALID)? {
                    let entries = values.as_object().ok_or(INVALID)?;
                    check((1..=512).contains(&entries.len()))?;
                    let mut candidates = Flat::with_capacity(entries.len());
                    for (tag, candidate) in entries {
                        check(valid_id(tag))?;
                        let value = if field == "status" {
                            legacy_status(candidate)?
                        } else {
                            out.field(field, candidate, false)?
                        };
                        candidates.insert(tag.clone(), value);
                    }
                    let row = out.issues.get_mut(issue).ok_or(INVALID)?;
                    row.fields.insert(field.clone(), candidates);
                    if field == "life" {
                        row.group = row.deletion_group().cloned();
                        row.deleted_at = (row.deleted() && !row.live()).then_some(now_secs);
                    }
                }
            }
        }
        // Imported v1 operations cannot be used as v2 retry receipts.
        out.receipts.clear();
        out.events.clear();
        out.dirty.clear();
        out.validate()?;
        Ok(out)
    }

    /// Create the inert Core workspace from the shared synthetic scenario.
    pub fn sample(workspace: &str, person: &str, device: &str, incarnation: &str) -> Result<Self> {
        let mut s = Self::new(workspace, "Core", person, device, incarnation)?;
        let uid = |key: &str| derive_id(workspace, key);
        let at = |n: u64| uid(&n.to_string());
        let qa = uid("QA");
        let qa_device = uid("QA device");
        for (n, name) in ["QA", "DX", "UI", "OP"].into_iter().enumerate() {
            let id = uid(name);
            s.people
                .insert(id.clone(), Self::profile(&id, name, incarnation));
            s.bindings.insert(
                if n == 0 {
                    qa_device.clone()
                } else {
                    uid(&format!("{name} device"))
                },
                (id, n as u64 + 1),
            );
        }
        s.issued = 120;
        let records = [
            (
                "Review terminal color fallback",
                "backlog",
                "none",
                "",
                None,
            ),
            (
                "Check the relay quota warning",
                "backlog",
                "none",
                "OP",
                None,
            ),
            (
                "Restore focus after capture",
                "progress",
                "medium",
                "UI",
                None,
            ),
            (
                "Add a keyboard route to compare edits",
                "todo",
                "low",
                "DX",
                None,
            ),
            (
                "Keep both versions after reconnect",
                "todo",
                "high",
                "ME",
                Some("2026-12-16"),
            ),
            (
                "Record two disconnected edits",
                "done",
                "medium",
                "QA",
                None,
            ),
            (
                "Show who last changed the title",
                "review",
                "high",
                "UI",
                Some("2026-12-19"),
            ),
            (
                "Sync conflicts when editing offline on two devices",
                "progress",
                "urgent",
                "ME",
                Some("2026-12-18"),
            ),
        ];
        for (n, (title, status, priority, who, due)) in (121..).zip(records) {
            let assignee = match who {
                "" => None,
                "ME" => Some(person.to_owned()),
                _ => Some(uid(who)),
            };
            let mut fields = json!({"title":title,"status":status,"priority":priority,"assignee":assignee,"due":due});
            if n == 128 {
                fields["body"] =
                    json!("Edit the title on both devices. Reconnect in reverse order.");
                fields["labels"] = json!(["Sync"]);
            }
            s.apply(&Context::local(&uid(&format!("revision {n}")),0),"issue.create",&json!({"issue":at(n),"fields":fields,"incarnation":incarnation,"op":uid(&format!("create {n}"))}))?;
        }
        for (i, n) in [126, 125, 124].into_iter().enumerate() {
            let r = s.issues.get(&at(n)).ok_or(INVALID)?;
            let p = json!({"issue":r.id,"expected":r.revision,"op":uid(&format!("move {n}")),"incarnation":incarnation,"viewSequence":s.head.to_string(),"parent":at(128),"rank":(i*1024).to_string()});
            s.apply(
                &Context::local(&uid(&format!("shape {n}")), 0),
                "plan.move",
                &p,
            )?;
        }
        let root = at(128);
        let comment = uid("comment");
        let reply = uid("reply");
        for (name, mut p) in [
            (
                "first",
                json!({"comment":comment,"body":"Both edits are ready."}),
            ),
            (
                "second",
                json!({"comment":reply,"body":"Check the recovered title.","replyTo":comment}),
            ),
            ("reaction", json!({"comment":reply,"plusOne":true})),
        ] {
            if name == "second" {
                s.person = person.into();
                s.device = device.into()
            } else {
                s.person = qa.clone();
                s.device = qa_device.clone()
            }
            p["incarnation"] = json!(incarnation);
            p["issue"] = json!(root);
            p["op"] = json!(uid(name));
            let rev = &s.issues.get(&root).ok_or(INVALID)?.revision;
            let method = if name == "reaction" {
                p["issueRevision"] = json!(rev);
                p["expected"] = json!(s.comments.get(&reply).ok_or(INVALID)?.revision);
                "comment.react"
            } else {
                p["expected"] = json!(rev);
                "comment.create"
            };
            s.apply(
                &Context::local(&uid(&format!("{name} revision")), 0),
                method,
                &p,
            )?;
        }
        s.person = person.into();
        s.device = device.into();
        s.bindings.retain(|d, _| d == device);
        s.sample = true;
        s.validate()?;
        Ok(s)
    }
}

impl State {
    /// Active deletion tags for the authenticated host's owner-grace ledger.
    /// A surviving live witness suspends retirement. If the owner resolves
    /// the conflict to delete, a new operation starts a new grace period.
    pub fn deleted_ops(&self) -> Vec<String> {
        self.issues
            .values()
            .chain(
                self.comments
                    .values()
                    .filter(|r| r.fields.contains_key("content")),
            )
            .filter(|r| r.deleted() && !r.live())
            .flat_map(|r| {
                r.fields
                    .get("life")
                    .into_iter()
                    .flat_map(|tags| tags.keys().cloned())
            })
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }
}
