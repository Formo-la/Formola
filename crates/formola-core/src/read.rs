//! Query semantics and scope-bound pagination.
use super::*;
use std::cmp::Reverse;

/// Local derivation only. The reducer invalidates this when an edge or its
/// eligibility changes. All authoritative values remain in the records.
#[derive(Clone, PartialEq, Default)]
pub(super) struct PlanIndex {
    detached: BTreeSet<String>,
    children: BTreeMap<String, Vec<String>>,
}

fn position(v: &Value) -> usize {
    STATUS.iter().position(|&x| v == x).unwrap_or(6)
}
fn placement(r: &Record) -> Option<&str> {
    r.value("placement")["parent"].as_str()
}
/// SY-02 keeps a live witness visible even when a competing deletion sorts first.
fn displayed_life(r: &Record) -> &'static str {
    if r.live() { "live" } else { "deleted" }
}
fn conflicts(r: &Record) -> Vec<&str> {
    r.fields
        .keys()
        .filter(|k| r.disputed(k))
        .map(String::as_str)
        .collect()
}
fn details(r: &Record, v: &mut Value) {
    v["conflicts"] = json!(conflicts(r));
    for (field, tags) in &r.fields {
        v["observed"][field] = json!(r.digest(field));
        let variants = if r.disputed(field) {
            tags.values()
                .map(Value::to_string)
                .collect::<BTreeSet<_>>()
                .len()
        } else {
            1
        };
        v["alternateCounts"][field] = json!(variants - 1);
    }
}
impl State {
    fn issue_ref(&self, p: &Value) -> Result<&Record> {
        match (p.get("issue"), p.get("key")) {
            (Some(_), None) => self.issues.get(id(p, "issue")?).ok_or(ABSENT),
            (None, Some(_)) => {
                let key = text(p, "key")?;
                self.issues.values().find(|r| r.key == key).ok_or(ABSENT)
            }
            _ => Err(INVALID),
        }
    }
    /// Recover the greatest operation edge of each cycle and detach just that
    /// edge in the projection. No write or candidate removal is performed.
    fn hidden_edges(&self) -> BTreeSet<&str> {
        let mut hidden = BTreeSet::new();
        let mut visited = BTreeSet::new();
        for r in self.issues.values().filter(|r| placement(r).is_some()) {
            if visited.contains(r.id.as_str()) {
                continue;
            }
            let mut path = Vec::<&Record>::new();
            let mut index = BTreeMap::new();
            let mut cur = r;
            while let Some(parent) = placement(cur) {
                if let Some(&start) = index.get(&cur.id) {
                    if let Some(winner) = path.iter().skip(start).max_by_key(|item| {
                        (
                            item.fields
                                .get("placement")
                                .and_then(|o| o.keys().next_back()),
                            &item.id,
                        )
                    }) {
                        hidden.insert(winner.id.as_str());
                    }
                    break;
                }
                if !visited.insert(cur.id.as_str()) {
                    break;
                }
                index.insert(&cur.id, path.len());
                path.push(cur);
                if let Some(next) = self.issues.get(parent).filter(|n| n.live()) {
                    cur = next
                } else {
                    hidden.insert(cur.id.as_str());
                    break;
                }
            }
        }
        hidden
    }
    fn plan_index(&self) -> &PlanIndex {
        self.plans.get_or_init(|| {
            let mut result = PlanIndex {
                detached: self.hidden_edges().into_iter().map(str::to_owned).collect(),
                children: BTreeMap::new(),
            };
            for child in self.issues.values() {
                if let Some(parent) = placement(child)
                    && child.live()
                    && !result.detached.contains(&child.id)
                {
                    result
                        .children
                        .entry(parent.to_owned())
                        .or_default()
                        .push(child.id.clone());
                }
            }
            result
        })
    }
    pub(super) fn detached(&self) -> &BTreeSet<String> {
        &self.plan_index().detached
    }
    fn children(&self, r: &Record) -> Vec<&Record> {
        let mut items = self
            .plan_index()
            .children
            .get(&r.id)
            .into_iter()
            .flatten()
            .filter_map(|id| self.issues.get(id))
            .collect::<Vec<_>>();
        items.sort_by_key(|i| (rank(&i.value("placement")["rank"]).unwrap_or(0), &i.id));
        items
    }
    fn summary(&self, r: &Record, hidden: bool) -> Value {
        let mut v = json!({"issue":r.id,"key":r.key,"revision":r.revision,"life":displayed_life(r),"conflicts":conflicts(r),"parent":if hidden{None}else{placement(r)},"detached":hidden,"pullRequest":null,"sequence":r.sequence.to_string()});
        for k in [
            "title", "labels", "due", "status", "priority", "assignee", "cycle",
        ] {
            v[k] = r.value(k).clone();
        }
        if let Some(pr) = r.value("github")["pullRequests"]
            .as_array()
            .and_then(|arr| arr.last())
        {
            v["pullRequest"] = pr.clone();
        }
        if self.sample && r.key == "COR-128" {
            v["pullRequest"] = json!({"number":"482","state":"open","simulated":true})
        }
        v
    }
    fn detail(&self, r: &Record) -> Value {
        let mut v = self.summary(r, self.detached().contains(r.id.as_str()));
        let children = self.children(r);
        v["github"] = r.value("github").clone();
        v["body"] = r.value("body").clone();
        v["placement"] = r.value("placement").clone();
        v["rank"] = r.value("placement")["rank"].clone();
        v["plan"] = json!({"total":children.len(),"done":children.iter().filter(|r|r.value("status")=="done").count()});
        v["discussion"] = json!(r.id);
        details(r, &mut v);
        v
    }
    /// Opaque resume position after all locally observed changes.
    pub fn cursor(&self) -> String {
        self.token("changes.list", &json!({}), self.history.len())
    }
    fn token(&self, method: &str, p: &Value, offset: usize) -> String {
        let mut p = p.clone();
        if let Some(m) = p.as_object_mut() {
            m.remove("limit");
            m.remove("cursor");
        }
        p.sort_all_objects();
        let head = if method == "changes.list" {
            0
        } else {
            self.head
        };
        let bytes = json!([
            &self.workspace,
            &self.incarnation,
            &self.device,
            &self.person,
            (method != "changes.list").then_some(&self.bindings),
            head,
            method,
            p,
            offset
        ])
        .to_string();
        format!("{offset}.{}", hex::encode(Sha256::digest(bytes.as_bytes())))
    }
    fn pagination(&self, method: &str, p: &Value) -> Result<(usize, usize)> {
        let limit = match p.get("limit") {
            Some(v) => v
                .as_u64()
                .filter(|n| (1..=100).contains(n))
                .ok_or(INVALID)? as usize,
            None => 50,
        };
        let Some(cursor) = p.get("cursor") else {
            return Ok((0, limit));
        };
        let token = cursor.as_str().filter(|s| s.len() <= 512).ok_or(RESET)?;
        let n = token
            .split_once('.')
            .ok_or(RESET)?
            .0
            .parse()
            .map_err(|_| RESET)?;
        if token != self.token(method, p, n) {
            return Err(RESET);
        }
        Ok((n, limit))
    }
    fn page(
        &self,
        method: &str,
        p: &Value,
        total: usize,
        mut render: impl FnMut(usize) -> Value,
    ) -> Result<Value> {
        let (start, limit) = self.pagination(method, p)?;
        if start > total {
            return Err(RESET);
        }
        let mut items = Vec::new();
        let mut bytes = 0;
        for i in start..total.min(start.saturating_add(limit)) {
            let row = render(i);
            let n = serde_json::to_vec(&row).map_err(|_| INVALID)?.len() + 1;
            if bytes + n > 240 * 1024 {
                if items.is_empty() {
                    return Err(LIMIT);
                }
                break;
            }
            bytes += n;
            items.push(row);
        }
        let end = start + items.len();
        let next = (end < total).then(|| self.token(method, p, end));
        Ok(json!({"items":items,"next":next,"viewSequence":self.head.to_string()}))
    }
    fn list(&self, method: &str, p: &Value) -> Result<Value> {
        closed(
            p,
            "status showDone priority assignee cycle label text view groupBy sortBy limit cursor",
        )?;
        let trash = matches!(option(p, "view", "active", &["active", "trash"])?, "trash");
        let filter = option(
            p,
            "status",
            if trash { "" } else { "open" },
            &[
                "open", "todo", "progress", "review", "done", "canceled", "backlog",
            ],
        )?;
        let by_key = option(p, "sortBy", "latestChange", &["key", "latestChange"])? == "key";
        let group = option(p, "groupBy", "status", &["status", "none"])? == "status";
        let done = p
            .get("showDone")
            .map(|v| v.as_bool().ok_or(INVALID))
            .transpose()?
            .unwrap_or(false);
        check(!done || filter == "open")?;
        let priority = option(p, "priority", "", &PRIORITY)?;
        let assignee = if p["assignee"] == "me" {
            json!(self.person)
        } else {
            p["assignee"].clone()
        };
        check(assignee.is_null() || assignee.as_str().is_some_and(valid_id))?;
        check(
            p["cycle"].is_null()
                || p["cycle"]
                    .as_u64()
                    .is_some_and(|n| (1..=i32::MAX as u64).contains(&n)),
        )?;
        if p.get("label").is_some() {
            title(text(p, "label")?, 40)?;
        }
        let search = if p.get("text").is_some() {
            let s = text(p, "text")?;
            check(s.chars().count() <= 240)?;
            s.to_lowercase()
        } else {
            String::new()
        };
        let (start, limit) = self.pagination(method, p)?;
        let mut candidates = vec![];
        for r in self.issues.values() {
            if !(if trash { r.deleted() } else { r.live() }) {
                continue;
            }
            let status = r.value("status");
            let pos = position(status);
            if pos >= 6 {
                return Err(INVALID);
            }
            if !(filter.is_empty()
                || status == filter
                || filter == "open" && (pos < 4 || (done && status == "done")))
            {
                continue;
            }
            if !priority.is_empty() && r.value("priority") != priority
                || p.get("assignee").is_some() && r.value("assignee") != &assignee
                || p.get("cycle").is_some() && r.value("cycle") != &p["cycle"]
                || p.get("label").is_some()
                    && r.value("labels")
                        .as_array()
                        .is_none_or(|a| !a.contains(&p["label"]))
            {
                continue;
            }
            candidates.push((r, if group { pos } else { 0 }, pos));
        }
        if by_key {
            candidates.sort_by_key(|(r, g, _)| {
                (
                    *g,
                    r.key
                        .split_once('-')
                        .map(|(s, n)| (s, n.parse::<u64>().unwrap_or_default())),
                    &r.id,
                )
            });
        } else {
            candidates.sort_by_key(|(r, g, _)| (*g, Reverse(r.sequence), &r.id));
        }
        // Scan by candidate offset. Once a row would overflow the frame, leave
        // that candidate unexamined for the next cursor. A page with no hits can
        // therefore still have a continuation.
        let bounded = !search.is_empty() && method == "issue.list" && candidates.len() > 100;
        let (first, end) = if bounded {
            (start, candidates.len().min(start.saturating_add(100)))
        } else {
            (0, candidates.len())
        };
        if first > end {
            return Err(RESET);
        }
        let mut counts = [0usize; 6];
        let mut items = Vec::new();
        for (index, &(r, _, pos)) in candidates.iter().enumerate().take(end).skip(first) {
            let alt = if !search.is_empty() && r.key.to_ascii_lowercase() != search {
                let matched = |v: &Value| {
                    v.as_str()
                        .is_some_and(|s| s.to_lowercase().contains(&search))
                        || v.as_array().is_some_and(|a| {
                            a.iter()
                                .filter_map(Value::as_str)
                                .any(|s| s.to_lowercase().contains(&search))
                        })
                };
                let fields = ["title", "body", "labels"];
                if fields.iter().any(|k| matched(r.value(k))) {
                    None
                } else {
                    let Some(k) = fields
                        .into_iter()
                        .find(|k| r.fields.get(*k).is_some_and(|m| m.values().any(matched)))
                    else {
                        continue;
                    };
                    Some(k)
                }
            } else {
                None
            };
            counts[pos] += 1;
            items.push((r, index, alt));
        }
        let mut v = if method == "issue.count" {
            json!({"viewSequence":self.head.to_string(),"next":null})
        } else {
            let hidden = self.detached();
            let row = |i: usize| {
                let (r, _, alt) = items[i];
                let mut v = self.summary(r, hidden.contains(r.id.as_str()));
                if let Some(field) = alt {
                    v["matchedAlternative"] = json!(field)
                }
                v
            };
            if bounded {
                let mut page = self.page(method, &json!({"limit":limit}), items.len(), row)?;
                let used = page["items"].as_array().ok_or(INVALID)?.len();
                let offset = items.get(used).map_or(end, |item| item.1);
                page["next"] =
                    json!((offset < candidates.len()).then(|| self.token(method, p, offset)));
                page["counts"] = Value::Null;
                return Ok(page);
            }
            self.page(method, p, items.len(), row)?
        };
        let by_status = STATUS.into_iter().zip(counts).collect::<BTreeMap<_, _>>();
        v["counts"] = json!({"total":items.len(),"open":counts[..4].iter().sum::<usize>(),"byStatus":by_status});
        Ok(v)
    }

    /// Read only after verifying the selected workspace and active principal.
    pub fn query(&self, c: &Context, method: &str, p: &Value) -> Result<Value> {
        self.authorize(c)?;
        // Narrow reads are projected by the host broker. Do not give a
        // source-limited context the ordinary workspace read surface.
        if c.source != "person" && method != "operation.get" {
            return Err(DENIED);
        }
        let v = match method {
            "workspace.status" => {
                closed(p, "")?;
                json!({"workspace":self.workspace,"head":self.head.to_string(),"incarnation":self.incarnation,"changeCursor":self.cursor(),"mode":if c.read_only{"readOnly"}else{"writable"},"sync":if self.shared{"unknown"}else{"off"},"pending":if self.shared{None}else{Some("0")}})
            }
            "workspace.settings" => {
                closed(p, "")?;
                let mut v = json!({"workspace":self.workspace,"prefix":self.prefix,"sample":self.sample,"revision":self.settings.revision,"owner":self.owner==self.device});
                for k in self.settings.fields.keys() {
                    v[k] = self.settings.value(k).clone();
                }
                details(&self.settings, &mut v);
                v
            }
            "operation.get" => {
                closed(p, "op incarnation")?;
                if p.get("incarnation").is_some() && id(p, "incarnation")? != self.incarnation {
                    return Err(STALE);
                }
                let receipt = self.receipts.get(id(p, "op")?).ok_or(ABSENT)?;
                if self.person != receipt.actor
                    || (c.source != "person" && c.source != receipt.source)
                {
                    return Err(DENIED);
                }
                receipt.value.clone()
            }
            "issue.get" => {
                closed(p, "issue key")?;
                self.detail(self.issue_ref(p)?)
            }
            "issue.count" | "issue.list" => self.list(method, p)?,
            "plan.list" => {
                closed(p, "issue key cursor limit")?;
                let children = self.children(self.issue_ref(p)?);
                let mut v = self.page(method, p, children.len(), |i| {
                    let r = children[i];
                    let mut row = self.summary(r, false);
                    row["rank"] = r.value("placement")["rank"].clone();
                    row
                })?;
                v["total"] = json!(children.len());
                v["done"] = json!(
                    children
                        .iter()
                        .filter(|r| r.value("status") == "done")
                        .count()
                );
                v
            }
            "people.list" => {
                closed(p, "cursor limit")?;
                let people = self.people.values().collect::<Vec<_>>();
                self.page(method,p,people.len(),|i|{
      let r=people[i];let mut v=json!({"person":r.id,"revision":r.revision,"name":r.value("name"),"avatar":r.value("avatar"),"active":self.bindings.values().any(|(id,_)|id==&r.id),"me":r.id==self.person});
      details(r,&mut v);v
    })?
            }
            "changes.list" => {
                closed(p, "limit cursor")?;
                let mut v =
                    self.page(method, p, self.history.len(), |i| self.history[i].clone())?;
                v["cursor"] = v["next"]
                    .as_str()
                    .map(|n| json!(n))
                    .unwrap_or_else(|| json!(self.cursor()));
                v
            }
            "issue.history" => {
                closed(p, "issue key limit cursor")?;
                let r = self.issue_ref(p)?;
                let changes = self
                    .history
                    .iter()
                    .rev()
                    .filter(|h| h["issue"] == r.id)
                    .take(100)
                    .collect::<Vec<_>>();
                self.page(method, p, changes.len(), |i| changes[i].clone())?
            }
            "comment.list" => self.discussion(p)?,
            "issue.deletePreview" => self.preview(p)?,
            "issue.alternatives" | "comment.alternatives" | "person.alternatives" => {
                self.alternatives(method, p)?
            }
            _ => return Err(Error("unsupported")),
        };
        if serde_json::to_vec(&v).map_err(|_| INVALID)?.len() > 255 * 1024 {
            return Err(LIMIT);
        }
        Ok(v)
    }
}
fn option<'a>(p: &'a Value, k: &str, default: &'a str, valid: &[&str]) -> Result<&'a str> {
    if p.get(k).is_none() {
        return Ok(default);
    }
    let v = text(p, k)?;
    check(valid.contains(&v))?;
    Ok(v)
}

impl State {
    fn preview(&self, p: &Value) -> Result<Value> {
        closed(p, "issue key action limit cursor")?;
        let (rows, digest) = self.scope(self.issue_ref(p)?, text(p, "action")?)?;
        let mut v=self.page("issue.deletePreview",p,rows.len(),|i|{
    let (kind,row)=rows[i];
    json!({"kind":kind,"target":row.id,"key":row.key,"revision":row.revision,"conflicts":conflicts(row)})
  })?;
        v["scopeDigest"] = json!(digest);
        v["total"] = json!(rows.len());
        v["action"] = p["action"].clone();
        Ok(v)
    }
    fn discussion(&self, p: &Value) -> Result<Value> {
        closed(p, "issue key limit cursor")?;
        let r = self.issue_ref(p)?;
        if !r.live() {
            return Err(ABSENT);
        }
        let mut notes = self
            .comments
            .values()
            .filter(|c| c.issue == r.id)
            .collect::<Vec<_>>();
        notes.sort_by_key(|n| (n.created_sequence, &n.id));
        self.page("comment.list",p,notes.len(),|i|{
   let n=notes[i];
   let mut v=json!({"comment":n.id,"issue":r.id,"author":n.author,"source":n.source,"replyTo":n.reply_to,"revision":n.revision,"life":displayed_life(n)});
   if n.live(){
     v["body"]=n.value("content")["body"].clone(); v["mentions"]=n.value("content")["mentions"].clone();
     v["plusOne"]=json!(n.fields.iter().filter(|(_,tags)|!tags.is_empty()).filter_map(|(f,_)|f.strip_prefix("plusOne:")).collect::<Vec<_>>());
   }
   details(n,&mut v);v
  })
    }
    fn alternatives(&self, method: &str, p: &Value) -> Result<Value> {
        let r = match method {
            "issue.alternatives" => {
                closed(p, "issue key revision field limit cursor")?;
                self.issue_ref(p)?
            }
            "comment.alternatives" => {
                closed(p, "comment issue revision field limit cursor")?;
                let c = self.comments.get(id(p, "comment")?).ok_or(ABSENT)?;
                if !self.issues.get(&c.issue).is_some_and(Record::live)
                    || p.get("issue").is_some_and(|i| i != &c.issue)
                {
                    return Err(ABSENT);
                }
                c
            }
            _ => {
                closed(p, "person revision field limit cursor")?;
                self.people.get(id(p, "person")?).ok_or(ABSENT)?
            }
        };
        r.expect(p, "revision")?;
        let k = text(p, "field")?;
        if !r.live() && r.fields.contains_key("life") && k != "life" {
            return Err(ABSENT);
        }
        let tags = r.fields.get(k).ok_or(ABSENT)?;
        let mut values = Vec::<(&Value, Vec<&str>)>::new();
        for (op, v) in tags.iter().rev() {
            if let Some((_, ids)) = values.iter_mut().find(|(item, _)| *item == v) {
                ids.push(op);
            } else {
                values.push((v, vec![op]));
            }
        }
        let mut out = self.page(method, p, values.len(), |i| {
            let displayed = if k == "life" {
                values[i].0 == displayed_life(r)
            } else {
                i == 0
            };
            json!({"value":values[i].0,"tags":values[i].1,"displayed":displayed})
        })?;
        out["observed"] = json!(r.digest(k));
        Ok(out)
    }
}
