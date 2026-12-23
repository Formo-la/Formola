//! Validate against the current revision before collecting observed tags.
//! The staged changes own all data. Rejected edits never mutate the state.
use super::*;

impl Change {
    fn existing(kind: &str, r: &Record) -> Self {
        Self {
            kind: kind.into(),
            id: r.id.clone(),
            key: r.key.clone(),
            issue: r.issue.clone(),
            reply_to: r.reply_to.clone(),
            values: Flat::default(),
            observed: Flat::default(),
        }
    }
    fn replace(&mut self, r: &Record, k: &str, v: Value) {
        self.observed.insert(
            k.into(),
            r.fields
                .get(k)
                .into_iter()
                .flatten()
                .filter(|(_, old)| k != "life" || old == "live" || v == "deleted" || !r.live())
                .map(|(op, _)| op.clone())
                .collect(),
        );
        self.values.insert(k.into(), v);
    }
    fn witness(&mut self, r: &Record) {
        self.replace(r, "life", json!("live"));
    }
}

impl State {
    /// Returns a provisional decision. A host may expose a durable receipt only
    /// after atomically storing the resulting state or row delta.
    pub fn apply(&mut self, ctx: &Context, method: &str, p: &Value) -> Result<Value> {
        if !is_write(method) {
            return self.query(ctx, method, p);
        }
        self.authorize(ctx)?;
        if ctx.read_only {
            return Err(Error("read_only"));
        }
        if id(p, "incarnation")? != self.incarnation {
            return Err(STALE);
        }
        let op = id(p, "op")?;
        let fp = fingerprint(method, p)?;
        if let Some(prev) = self.receipts.get(op) {
            if prev.actor != self.person || prev.source != ctx.source {
                return Err(DENIED);
            }
            if prev.fingerprint != fp {
                return Err(Error("op_reused"));
            }
            self.dirty.clear();
            return Ok(prev.response());
        }
        if self.events.contains_key(op) {
            return Err(Error("op_reused"));
        }
        check(valid_id(&ctx.revision))?;
        if let Some(obs) = p.get("observed") {
            check(obs.as_object().is_some_and(|m| {
                m.values().all(|x| {
                    x.as_str().is_some_and(|s| {
                        s.len() == 64
                            && s.bytes()
                                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                    })
                })
            }))?;
        }
        if ctx.source != "person" {
            let allowed = match method {
                "issue.update" if ctx.source == "github" => github_patch(&p["patch"]).is_ok(),
                "issue.update" => {
                    p["patch"].as_object().is_some_and(|patch| patch.len() == 1)
                        && p["patch"]["status"] == "review"
                }
                "comment.create" => {
                    ctx.source != "github"
                        && p["replyTo"].is_null()
                        && p.get("mentions").is_none_or(|m| m == &json!([]))
                        && text(p, "body")?.len() <= 512
                }
                _ => false,
            };
            if !allowed {
                return Err(DENIED);
            }
        }
        let mut event = DomainEvent {
            workspace: self.workspace.clone(),
            actor: self.person.clone(),
            device: self.device.clone(),
            source: ctx.source.clone(),
            op: op.into(),
            version: 2,
            method: method.into(),
            ordinal: None,
            changes: Box::default(),
        };
        let receipt = if method == "view.put" {
            self.put_view(ctx, p, event)?
        } else {
            let changes = match method {
                "issue.create" => vec![self.creation(p, &mut event)?],
                "workspace.update" | "person.update" => vec![self.update_settings(p, method)?],
                _ => {
                    let r = self.issues.get(id(p, "issue")?).ok_or(ABSENT)?;
                    if r.revision == ctx.revision {
                        return Err(INVALID);
                    }
                    if ctx.source != "person"
                        && (r.deleted()
                            || r.disputed("status") && p["patch"].get("status").is_some()
                            || (p["patch"].get("status").is_some()
                                && matches!(r.value("status").as_str(), Some("done" | "canceled"))))
                    {
                        return Err(DENIED);
                    }
                    if !r.live() && method != "issue.restore" {
                        return Err(ABSENT);
                    }
                    match method {
                        "issue.update" | "issue.resolve" => {
                            vec![self.update_issue(p, r, ctx.source == "github")?]
                        }
                        "issue.delete" | "issue.restore" => self.trash(p, r, method)?,
                        "plan.move" => self.move_issue(p, r)?,
                        _ => self.discuss(p, r, method)?,
                    }
                }
            };
            event.changes = changes.into_boxed_slice();
            self.reduce(ctx, event)?
        };
        self.receipts.insert(
            op.into(),
            Receipt {
                actor: self.person.clone(),
                source: ctx.source.clone(),
                fingerprint: fp,
                value: Flat::from_object(&receipt),
            },
        );
        self.dirty.insert(("receipt".into(), op.into()));
        Ok(Value::Object(receipt))
    }

    fn creation(&self, p: &Value, e: &mut DomainEvent) -> Result<Change> {
        closed(p, "issue op incarnation fields source")?;
        let issue = id(p, "issue")?;
        if self.reserved(issue) {
            return Err(CONFLICT);
        }
        let fields = &p["fields"];
        closed(
            fields,
            "title body labels priority assignee due cycle status parent rank",
        )?;
        if let Some(selected) = p.get("source") {
            closed(selected, "issue revision start end")?;
            let src = self
                .issues
                .get(id(selected, "issue")?)
                .filter(|i| i.live())
                .ok_or(ABSENT)?;
            src.expect(selected, "revision")?;
            let a =
                usize::try_from(selected["start"].as_u64().ok_or(INVALID)?).map_err(|_| INVALID)?;
            let b =
                usize::try_from(selected["end"].as_u64().ok_or(INVALID)?).map_err(|_| INVALID)?;
            check(
                a < b
                    && src
                        .value("body")
                        .as_str()
                        .and_then(|s| s.get(a..b))
                        .is_some(),
            )?;
        }
        let n = if self.shared {
            let d = self.bindings.get(&self.device).ok_or(DENIED)?.1;
            let ordinal = *self.ordinals.get(&d).ok_or(DENIED)?;
            e.ordinal = Some(ordinal);
            key_number(self.issued, d, ordinal)?
        } else {
            self.issued
                .checked_add(1)
                .filter(|n| *n <= i64::MAX as u64)
                .ok_or(EXHAUSTED)?
        };
        let mut c = Change::existing("issue", &Record::new(issue, "", 0));
        c.key = format!("{}-{n}", self.prefix);
        c.values = Flat::with_capacity(10);
        let defaults = json!({"title":null,"body":"","labels":[],"priority":"none","status":"todo","assignee":null,"due":null,"cycle":null});
        for k in [
            "title", "body", "labels", "priority", "status", "assignee", "due", "cycle",
        ] {
            c.values.insert(
                k.into(),
                self.field(k, fields.get(k).unwrap_or(&defaults[k]), true)?,
            );
        }
        check(fields.get("parent").is_some() == fields.get("rank").is_some())?;
        c.values
            .insert("placement".into(), self.placement(issue, fields)?);
        c.values.insert("life".into(), json!("live"));
        Ok(c)
    }

    pub(super) fn update_settings(&self, p: &Value, method: &str) -> Result<Change> {
        let is_person = method == "person.update";
        let (kind, r) = if is_person {
            closed(p, "person expected patch observed op incarnation")?;
            if id(p, "person")? != self.person {
                return Err(DENIED);
            }
            ("person", self.people.get(&self.person).ok_or(DENIED)?)
        } else {
            closed(p, "expected patch observed op incarnation")?;
            if self.owner != self.device {
                return Err(DENIED);
            }
            ("workspace", &self.settings)
        };
        r.expect(p, "expected")?;
        let mut c = Change::existing(kind, r);
        for (k, v) in p["patch"].as_object().ok_or(INVALID)? {
            if is_person {
                profile_field(k, v)?
            } else {
                self.setting(k, v, true)?
            }
            r.check_observed(p, k)?;
            if r.value(k) != v || r.disputed(k) {
                c.replace(r, k, v.clone())
            }
        }
        check(!c.values.is_empty())?;
        Ok(c)
    }

    pub(super) fn update_issue(&self, p: &Value, r: &Record, github: bool) -> Result<Change> {
        closed(p, "issue expected patch observed op incarnation")?;
        r.expect(p, "expected")?;
        let fields = &p["patch"];
        if github {
            if fields.get("assignee").is_some_and(|p| p != &self.person) {
                return Err(DENIED);
            }
            let new = &fields["github"];
            let next = new["events"].as_array().ok_or(INVALID)?;
            let prs = new["pullRequests"].as_array().ok_or(INVALID)?;
            let mut seen = BTreeSet::new();
            for old in r
                .fields
                .get("github")
                .into_iter()
                .flat_map(|tags| tags.values())
            {
                for k in ["repository", "base", "branch"] {
                    if old[k] != new[k] {
                        return Err(CONFLICT);
                    }
                }
                for event in old["events"].as_array().ok_or(INVALID)? {
                    if !next.contains(event) {
                        return Err(STALE);
                    }
                    seen.insert(event.as_str().ok_or(INVALID)?);
                }
                for pr in old["pullRequests"].as_array().ok_or(INVALID)? {
                    if !prs.iter().any(|p| {
                        p["id"] == pr["id"]
                            && p["number"] == pr["number"]
                            && (pr["state"] != "merged" || p["state"] == "merged")
                    }) {
                        return Err(STALE);
                    }
                }
            }
            if fields.get("status").is_some()
                && r.fields.contains_key("github")
                && next.len() <= seen.len()
            {
                return Err(STALE);
            }
        } else {
            closed(
                fields,
                "title body priority assignee labels due cycle status",
            )?;
        }
        let mut c = Change::existing("issue", r);
        for (k, v) in fields.as_object().ok_or(INVALID)? {
            let v = self.field(k, v, true)?;
            if k != "github" {
                r.check_observed(p, k)?;
            }
            if r.value(k) != &v || r.disputed(k) {
                c.replace(r, k, v);
            }
        }
        check(!c.values.is_empty())?;
        c.witness(r);
        Ok(c)
    }

    fn placement(&self, issue: &str, v: &Value) -> Result<Value> {
        let placement = self.field(
            "placement",
            &json!({"parent":v["parent"],"rank":v["rank"]}),
            true,
        )?;
        let mut parent = placement["parent"].as_str();
        let mut seen = BTreeSet::new();
        while let Some(id) = parent {
            if id == issue {
                return Err(CONFLICT);
            }
            let Some(r) = self.issues.get(id).filter(|r| r.live()) else {
                // A missing destination is invalid. A hidden ancestor ends
                // the displayed chain without disabling its live descendants.
                if seen.is_empty() {
                    return Err(ABSENT);
                }
                break;
            };
            if !seen.insert(id) {
                // An existing concurrent cycle is already suppressed. This
                // move did not create it, since the child was never reached.
                break;
            }
            parent = r.value("placement")["parent"].as_str();
        }
        Ok(placement)
    }
    fn move_issue(&self, p: &Value, r: &Record) -> Result<Vec<Change>> {
        closed(
            p,
            "op incarnation issue expected parent rank viewSequence observed rewrite",
        )?;
        check(p.get("rank").is_some() && p.get("parent").is_some())?;
        r.expect(p, "expected")?;
        self.check_view(p)?;
        r.check_observed(p, "placement")?;
        let placement = self.placement(&r.id, p)?;
        check(r.value("placement") != &placement || r.disputed("placement"))?;
        let mut c = Change::existing("issue", r);
        c.replace(r, "placement", placement);
        c.witness(r);
        let mut out = vec![c];
        let mut seen = BTreeSet::from([r.id.as_str()]);
        if let Some(rewrite) = p.get("rewrite") {
            for v in rewrite.as_array().ok_or(INVALID)? {
                closed(v, "issue rank expected")?;
                let target = id(v, "issue")?;
                check(seen.insert(target) && !p["parent"].is_null())?;
                let row = self.issues.get(target).filter(|r| r.live()).ok_or(ABSENT)?;
                row.expect(v, "expected")?;
                rank(&v["rank"])?;
                if row.value("placement")["parent"] != p["parent"] || row.disputed("placement") {
                    return Err(CONFLICT);
                }
                let mut c = Change::existing("issue", row);
                c.replace(
                    row,
                    "placement",
                    json!({"parent":p["parent"],"rank":v["rank"]}),
                );
                c.witness(row);
                out.push(c);
            }
        }
        Ok(out)
    }
    fn check_view(&self, p: &Value) -> Result<()> {
        if text(p, "viewSequence")? != self.head.to_string() {
            return Err(STALE);
        }
        Ok(())
    }
}

impl State {
    fn discuss(&self, p: &Value, r: &Record, method: &str) -> Result<Vec<Change>> {
        let comment = id(p, "comment")?;
        let mut main = Change::existing("issue", r);
        main.witness(r);
        let c = if method == "comment.create" {
            closed(
                p,
                "issue op incarnation expected comment body mentions replyTo",
            )?;
            r.expect(p, "expected")?;
            if self.reserved(comment) {
                return Err(CONFLICT);
            }
            let mut c = Change::existing("comment", &Record::new(comment, "", 0));
            c.issue = r.id.clone();
            if !p["replyTo"].is_null() {
                let to = id(p, "replyTo")?;
                check(self.comments.get(to).is_some_and(|prev| prev.issue == r.id))?;
                c.reply_to = Some(to.into());
            }
            c.values.insert("content".into(),self.content(&json!({"body":p["body"],"mentions":p.get("mentions").cloned().unwrap_or_else(||json!([]))}))?);
            c.values.insert("life".into(), json!("live"));
            c
        } else {
            r.expect(p, "issueRevision")?;
            let row = self
                .comments
                .get(comment)
                .filter(|x| x.issue == r.id)
                .ok_or(ABSENT)?;
            if method != "comment.react" && row.author != self.person {
                return Err(DENIED);
            }
            row.expect(p, "expected")?;
            if !row.live() && method != "comment.restore" {
                return Err(ABSENT);
            }
            let mut c = Change::existing("comment", row);
            match method {
                "comment.update" => {
                    closed(
                        p,
                        "issue op incarnation expected issueRevision comment body mentions observed",
                    )?;
                    let value=self.content(&json!({"body":p["body"],"mentions":p.get("mentions").cloned().unwrap_or_else(||json!([]))}))?;
                    row.check_observed(p, "content")?;
                    check(row.value("content") != &value || row.disputed("content"))?;
                    c.replace(row, "content", value);
                    c.witness(row);
                }
                "comment.react" => {
                    closed(
                        p,
                        "issue op incarnation expected issueRevision comment plusOne",
                    )?;
                    let name = format!("plusOne:{}", self.person);
                    let on = p["plusOne"].as_bool().ok_or(INVALID)?;
                    check((row.value(&name) == true) != on)?;
                    c.replace(row, &name, json!(on));
                    c.witness(row);
                }
                "comment.delete" | "comment.restore" => {
                    closed(
                        p,
                        "issue op incarnation expected issueRevision comment observed",
                    )?;
                    let restore = method == "comment.restore";
                    if restore && (!row.deleted() || !row.fields.contains_key("content")) {
                        return Err(ABSENT);
                    }
                    row.check_observed(p, "life")?;
                    c.replace(
                        row,
                        "life",
                        if restore {
                            json!("live")
                        } else {
                            json!("deleted")
                        },
                    );
                    c.observed.insert(
                        "life".into(),
                        row.fields
                            .get("life")
                            .ok_or(INVALID)?
                            .keys()
                            .cloned()
                            .collect(),
                    );
                }
                _ => return Err(INVALID),
            }
            c
        };
        Ok(vec![main, c])
    }

    pub(super) fn scope<'a>(
        &'a self,
        r: &'a Record,
        action: &str,
    ) -> Result<(Vec<(&'static str, &'a Record)>, String)> {
        let mut ids = BTreeSet::from([r.id.as_str()]);
        match action {
            "restore" => {
                if !r.deleted() {
                    return Err(CONFLICT);
                }
                for peer in self.issues.values() {
                    if r.group.is_some() && peer.group == r.group && peer.deleted() {
                        ids.insert(&peer.id);
                    }
                }
            }
            "delete" => {
                if !r.live() {
                    return Err(ABSENT);
                }
                let hidden = self.detached();
                let mut children: BTreeMap<&str, Vec<&Record>> = BTreeMap::new();
                for child in self
                    .issues
                    .values()
                    .filter(|i| i.live() && !hidden.contains(i.id.as_str()))
                {
                    if let Some(parent) = child.value("placement")["parent"].as_str() {
                        children.entry(parent).or_default().push(child)
                    }
                }
                let mut open = vec![r.id.as_str()];
                while let Some(head) = open.pop() {
                    if let Some(kids) = children.get(head) {
                        for child in kids {
                            if ids.insert(&child.id) {
                                open.push(&child.id);
                            }
                        }
                    }
                }
            }
            _ => return Err(INVALID),
        }
        // The digest covers comments, then issues. Both already run in ID order.
        let mut rows = Vec::new();
        for row in self.comments.values() {
            if ids.contains(row.issue.as_str()) {
                rows.push(("comment", row));
            }
        }
        for id in ids {
            rows.push(("issue", self.issues.get(id).ok_or(ABSENT)?));
        }
        let mut h = Sha256::new();
        for v in [
            action,
            &self.workspace,
            &self.incarnation,
            &self.person,
            &self.head.to_string(),
            &r.id,
        ] {
            feed(&mut h, v.as_bytes())?;
        }
        for (kind, row) in &rows {
            for v in [*kind, &row.id, &row.revision] {
                feed(&mut h, v.as_bytes())?;
            }
        }
        Ok((rows, hex::encode(h.finalize())))
    }
    pub(super) fn trash(&self, p: &Value, r: &Record, method: &str) -> Result<Vec<Change>> {
        closed(
            p,
            "op incarnation issue expected viewSequence scopeDigest action observed",
        )?;
        r.expect(p, "expected")?;
        self.check_view(p)?;
        let restore = method == "issue.restore";
        let action = if restore { "restore" } else { "delete" };
        check(p.get("action").is_none_or(|v| v == action))?;
        let (members, digest) = self.scope(r, action)?;
        if text(p, "scopeDigest")? != digest {
            return Err(STALE);
        }
        let mut out = Vec::new();
        for (k, item) in members {
            if k == "comment" {
                continue;
            }
            if item.id == r.id {
                item.check_observed(p, "life")?
            } else if item.disputed("life") {
                return Err(CONFLICT);
            }
            let mut c = Change::existing("issue", item);
            c.replace(
                item,
                "life",
                if restore {
                    json!("live")
                } else {
                    json!("deleted")
                },
            );
            c.observed.insert(
                "life".into(),
                item.fields
                    .get("life")
                    .ok_or(INVALID)?
                    .keys()
                    .cloned()
                    .collect(),
            );
            // The reviewed issue leads its own cascade.
            if item.id == r.id {
                out.insert(0, c);
            } else {
                out.push(c);
            }
        }
        Ok(out)
    }
}
