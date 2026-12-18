//! Query semantics and scope-bound pagination.
use super::*;
fn number_key(r: &Record) -> Option<(&str, u64)> {
    split_key(&r.key)
}

fn split_key(key: &str) -> Option<(&str, u64)> {
    key.split_once('-')
        .map(|(s, n)| (s, n.parse().unwrap_or_default()))
}
/// A successful match optionally identifies the non-projected field.
fn hit(r: &Record, search: &str) -> Option<Option<&'static str>> {
    if search.is_empty() || r.key.eq_ignore_ascii_case(search) {
        return Some(None);
    }
    let matched = |v: &Value| {
        v.as_str()
            .into_iter()
            .chain(v.as_array().into_iter().flatten().filter_map(Value::as_str))
            .any(|s| s.to_lowercase().contains(search))
    };
    let fields = ["title", "body", "labels"];
    if fields.iter().any(|k| matched(r.value(k))) {
        return Some(None);
    }
    fields
        .into_iter()
        .find(|k| {
            r.fields
                .get(*k)
                .is_some_and(|m| m.values().rev().skip(1).any(matched))
        })
        .map(Some)
}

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
    pub(super) fn children(&self, r: &Record) -> Vec<&Record> {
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
        if r.deleted() {
            let since = r.deleted_at;
            let until = since
                .and_then(|t| t.checked_add(2_592_000))
                .filter(|_| !self.shared && !r.live());
            v["recovery"] = json!({"deletedAt":since.map(|n|n.to_string()),"eligibleAfter":until.map(|n|n.to_string()),"retentionPending":until.is_none(),
                "state":if r.live(){"conflict"}else{"restorable"}});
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
    /// Base fields for the trusted local v2 handshake. The protocol host
    /// adds versions and transport limits after matching the workspace.
    pub fn local_capabilities(&self) -> Value {
        self.capabilities_at(self.history.len())
    }

    fn capabilities_at(&self, history: usize) -> Value {
        let rights = if self.is_owner() {
            json!(["read", "write", "owner"])
        } else {
            json!(["read", "write"])
        };
        json!({
            "workspace":self.workspace,"incarnation":self.incarnation,
            "person":self.person,"device":self.device,"rights":rights,
            "operations":METHODS,"changeCursor":self.token("changes.list", &json!({}), history)
        })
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
    fn selection(&self, method: &str, p: &Value) -> Result<Selection> {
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
        let statuses = STATUS
            .into_iter()
            .enumerate()
            .filter_map(|(i, s)| {
                (filter.is_empty()
                    || s == filter
                    || filter == "open" && (i < 4 || (done && s == "done")))
                    .then_some(s)
            })
            .collect();
        Ok(Selection {
            statuses,
            trash,
            group,
            by_key,
            priority: priority.into(),
            assignee,
            search,
            start,
            limit,
        })
    }
    fn list(&self, method: &str, p: &Value) -> Result<Value> {
        let q = self.selection(method, p)?;
        let mut counts = [0usize; 6];
        let mut candidates = vec![];
        let scanning = method == "issue.count" && !q.search.is_empty();
        let mut scanned = 0;
        let mut last = String::new();
        if scanning && let Some((id, partial)) = self.count_memo.resume(p) {
            last = id;
            counts = partial;
            scanned = q.start;
        }
        let after = std::ops::Bound::Excluded(last.clone());
        for (_, r) in self.issues.range((after, std::ops::Bound::Unbounded)) {
            let Some(pos) = q.includes(p, &r.into())? else {
                continue;
            };
            if method == "issue.count" {
                if scanning {
                    if scanned == q.count_end()? {
                        let next = self.token(method, p, scanned);
                        self.count_memo.remember(&next, last, counts);
                        return Ok(
                            json!({"viewSequence":self.head.to_string(),"next":next,"counts":null}),
                        );
                    }
                    scanned += 1;
                    last.clone_from(&r.id);
                }
                if hit(r, &q.search).is_some() {
                    counts[pos] += 1;
                }
                continue;
            }
            counts[pos] += 1;
            candidates.push((r, q.group_position(pos)));
        }
        if scanning && q.start > scanned {
            return Err(RESET);
        }
        // A page needs only its ordered subrange. Counting needs neither a
        // materialized vector nor a sort. The issue UUID breaks every tie.
        let total = candidates.len();
        let scan = q.bounded(method, total);
        let known = q.search.is_empty() || method == "issue.count";
        let (start, end) = if method == "issue.count" {
            (0, 0)
        } else if known || scan {
            (
                q.start,
                total.min(q.start.saturating_add(if scan { 100 } else { q.limit })),
            )
        } else {
            (0, total)
        };
        if start > end {
            return Err(RESET);
        }
        let order = |(a, g): &(&Record, usize), (b, h): &(&Record, usize)| {
            g.cmp(h)
                .then_with(|| {
                    if q.by_key {
                        number_key(a).cmp(&number_key(b))
                    } else {
                        b.sequence.cmp(&a.sequence)
                    }
                })
                .then_with(|| a.id.cmp(&b.id))
        };
        if end < total {
            candidates.select_nth_unstable_by(end, order);
        }
        if start > 0 && start < end {
            candidates[..end].select_nth_unstable_by(start, order);
        }
        let page = &mut candidates[start..end];
        page.sort_unstable_by(order);
        self.render(
            method,
            p,
            &q,
            page.iter().map(|x| x.0).enumerate(),
            &Window {
                total,
                end,
                counts: known.then_some(counts),
                ids: vec![],
            },
        )
    }
    fn render<'a>(
        &'a self,
        method: &str,
        p: &Value,
        q: &Selection,
        records: impl Iterator<Item = (usize, &'a Record)>,
        window: &Window,
    ) -> Result<Value> {
        let search = q.search.as_str();
        let scan = q.bounded(method, window.total);
        let external = window.counts.is_some();
        let mut counts = [0usize; 6];
        let mut items = Vec::new();
        for (index, r) in records {
            let pos = position(r.value("status"));
            check(pos < 6)?;
            let Some(alt) = hit(r, search) else { continue };
            counts[pos] += 1;
            items.push((r, index, alt));
        }
        let mut v = if method == "issue.count" {
            if window.end < window.total {
                return Ok(
                    json!({"viewSequence":self.head.to_string(),"next":self.token(method,p,window.end),"counts":null}),
                );
            }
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
            if scan || external {
                let mut page = self.page(method, &json!({"limit":q.limit}), items.len(), row)?;
                let used = page["items"].as_array().ok_or(INVALID)?.len();
                let offset = items.get(used).map_or(window.end, |item| q.start + item.1);
                page["next"] =
                    json!((offset < window.total).then(|| self.token(method, p, offset)));
                if scan {
                    page["counts"] = Value::Null;
                    return Ok(page);
                }
                page
            } else {
                self.page(method, p, items.len(), row)?
            }
        };
        let counts = window.counts.unwrap_or(counts);
        let by_status = STATUS.into_iter().zip(counts).collect::<BTreeMap<_, _>>();
        v["counts"] = json!({"total":counts.iter().sum::<usize>(),"open":counts[..4].iter().sum::<usize>(),"byStatus":by_status});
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

// A count token is an address, never a caller-supplied subtotal. Each host
// may keep one prefix per handle. Rebuild the prefix if evicted or reopened.
struct Prefix {
    token: String,
    id: String,
    sums: [usize; 6],
}
#[derive(Default)]
pub struct CountMemo(std::sync::Mutex<Option<Prefix>>);
impl Clone for CountMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for CountMemo {
    fn eq(&self, _: &Self) -> bool {
        true
    } // derived scratch has no semantic weight
}
impl CountMemo {
    /// Only after selection validates this token against the current view.
    pub fn resume(&self, p: &Value) -> Option<(String, [usize; 6])> {
        let guard = self.0.lock().ok()?;
        let prefix = guard.as_ref()?;
        (p["cursor"] == prefix.token).then(|| (prefix.id.clone(), prefix.sums))
    }
    pub fn remember(&self, token: &str, id: String, sums: [usize; 6]) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = Some(Prefix {
                token: token.into(),
                id,
                sums,
            });
        }
    }
}

/// Validated domain filters and continuation for indexed hosts.
pub struct Selection {
    pub statuses: Vec<&'static str>,
    pub trash: bool,
    pub group: bool,
    pub by_key: bool,
    pub priority: String,
    pub assignee: Value,
    pub search: String,
    pub start: usize,
    pub limit: usize,
}
impl Selection {
    fn includes(&self, p: &Value, row: &ListFields<'_>) -> Result<Option<usize>> {
        if !(if self.trash { row.deleted } else { row.live }) {
            return Ok(None);
        }
        let pos = position(row.status);
        check(pos < 6)?;
        if !self.statuses.contains(&STATUS[pos])
            || !self.priority.is_empty() && row.priority != self.priority.as_str()
            || p.get("assignee").is_some() && row.assignee != &self.assignee
            || p.get("cycle").is_some() && row.cycle != &p["cycle"]
            || p.get("label").is_some()
                && row
                    .labels
                    .as_array()
                    .is_none_or(|a| !a.contains(&p["label"]))
        {
            return Ok(None);
        }
        Ok(Some(pos))
    }

    fn group_position(&self, status: usize) -> usize {
        if self.group { status } else { 0 }
    }

    pub fn count_end(&self) -> Result<usize> {
        self.start.checked_add(256).ok_or(RESET)
    }

    /// Candidate already passed the same non-text filters in the host index.
    pub fn text_match(&self, row: &StorageRow) -> Result<bool> {
        check(row.kind == "issue")?;
        let record: Record =
            serde_json::from_slice(&row.data).map_err(|_| Error::storage_error())?;
        check(record.id == row.id)?;
        Ok(hit(&record, &self.search).is_some())
    }
    pub fn bounded(&self, method: &str, total: usize) -> bool {
        !self.search.is_empty() && method == "issue.list" && total > 100
    }
    pub fn mask(&self) -> i64 {
        mask(&self.search)
    }
    pub fn position(status: &str) -> Result<usize> {
        STATUS.iter().position(|s| *s == status).ok_or(INVALID)
    }
}

// Negative filter only. Every real substring contributes all its byte trigrams.
// Collisions and short queries go through the exact same matcher as in memory.
fn mask(lowercase: &str) -> i64 {
    lowercase.as_bytes().windows(3).fold(0, |bits, w| {
        let gram = u32::from_be_bytes([0, w[0], w[1], w[2]]);
        bits | (1i64 << (gram.wrapping_mul(0x9e3779b1) >> 26))
    })
}
pub(super) fn terms(r: &Record) -> i64 {
    let mut bits = mask(&r.key.to_ascii_lowercase());
    for key in ["title", "body", "labels"] {
        for v in r
            .fields
            .get(key)
            .into_iter()
            .flat_map(|fields| fields.values())
        {
            for s in v
                .as_str()
                .into_iter()
                .chain(v.as_array().into_iter().flatten().filter_map(Value::as_str))
            {
                bits |= mask(&s.to_lowercase());
            }
        }
    }
    bits
}

struct ListFields<'a> {
    live: bool,
    deleted: bool,
    status: &'a Value,
    priority: &'a Value,
    assignee: &'a Value,
    cycle: &'a Value,
    labels: &'a Value,
}

impl<'a> From<&'a Record> for ListFields<'a> {
    fn from(row: &'a Record) -> Self {
        Self {
            live: row.live(),
            deleted: row.deleted(),
            status: row.value("status"),
            priority: row.value("priority"),
            assignee: row.value("assignee"),
            cycle: row.value("cycle"),
            labels: row.value("labels"),
        }
    }
}

/// Checked, revision-scoped issue metadata. This index discovers which
/// full rows the query needs, including the transitive placement ancestors.
#[derive(Default)]
pub struct IssueIndex(BTreeMap<String, IndexEntry>);

struct IndexEntry {
    key: String,
    parent: Option<String>,
    sequence: u64,
    live: bool,
    deleted: bool,
    status: Value,
    priority: Value,
    assignee: Value,
    cycle: Value,
    labels: Value,
    terms: i64,
}

impl<'a> From<&'a IndexEntry> for ListFields<'a> {
    fn from(row: &'a IndexEntry) -> Self {
        Self {
            live: row.live,
            deleted: row.deleted,
            status: &row.status,
            priority: &row.priority,
            assignee: &row.assignee,
            cycle: &row.cycle,
            labels: &row.labels,
        }
    }
}

impl IssueIndex {
    pub fn push(&mut self, row: StorageRow) -> Result<()> {
        check(row.kind == "issue")?;
        let record: Record =
            serde_json::from_slice(&row.data).map_err(|_| Error::storage_error())?;
        check(record.id == row.id)?;
        let fields = ListFields::from(&record);
        let entry = IndexEntry {
            key: record.key.clone(),
            parent: placement(&record).map(str::to_owned),
            sequence: record.sequence,
            live: fields.live,
            deleted: fields.deleted,
            status: fields.status.clone(),
            priority: fields.priority.clone(),
            assignee: fields.assignee.clone(),
            cycle: fields.cycle.clone(),
            labels: fields.labels.clone(),
            terms: terms(&record),
        };
        check(self.0.insert(row.id, entry).is_none())
    }

    pub fn remove(&mut self, issue: &str) {
        self.0.remove(issue);
    }

    pub fn list(&self, q: &Selection, method: &str, p: &Value) -> Result<Window> {
        check(method == "issue.list" || method == "issue.count" && q.search.is_empty())?;
        let mut counts = [0; 6];
        let mut entries = Vec::new();
        for (id, row) in &self.0 {
            let Some(status) = q.includes(p, &row.into())? else {
                continue;
            };
            counts[status] += 1;
            if method == "issue.list" {
                entries.push((id, row, q.group_position(status)));
            }
        }
        let total = counts.iter().sum::<usize>();
        let mut window = Window {
            total,
            end: total,
            counts: q.search.is_empty().then_some(counts),
            ids: vec![],
        };
        if method == "issue.count" {
            return Ok(window);
        }
        let (start, limit) = if q.search.is_empty() {
            (q.start, q.limit)
        } else if q.bounded(method, total) {
            (q.start, 100)
        } else {
            (0, total)
        };
        if start > total {
            return Err(RESET);
        }
        window.end = total.min(start.saturating_add(limit));
        let order = |(a, r, g): &(&String, &IndexEntry, usize),
                     (b, s, h): &(&String, &IndexEntry, usize)| {
            g.cmp(h)
                .then_with(|| {
                    if q.by_key {
                        split_key(&r.key).cmp(&split_key(&s.key))
                    } else {
                        s.sequence.cmp(&r.sequence)
                    }
                })
                .then_with(|| a.cmp(b))
        };
        if window.end < total {
            entries.select_nth_unstable_by(window.end, order);
        }
        entries.truncate(window.end);
        if start == entries.len() {
            return Ok(window);
        }
        if start > 0 {
            entries.select_nth_unstable_by(start, order);
        }
        entries[start..].sort_unstable_by(order);
        let mask = q.mask();
        window.ids.extend(
            entries
                .into_iter()
                .skip(start)
                .enumerate()
                .filter(|(_, (_, row, _))| row.terms & mask == mask)
                .map(|(index, (id, _, _))| (index, id.clone())),
        );
        Ok(window)
    }

    /// Count in UUID order. Offsets include candidates rejected by the
    /// text mask so the same cursor can resume on every storage host.
    pub fn text_count(
        &self,
        q: &Selection,
        p: &Value,
        memo: &CountMemo,
    ) -> Result<(Window, String)> {
        check(!q.search.is_empty())?;
        let (mut last, counts, mut scanned) = memo
            .resume(p)
            .map_or((String::new(), [0; 6], 0), |(id, sums)| (id, sums, q.start));
        let from = last.clone();
        let end = q.count_end()?;
        let mask = q.mask();
        let mut more = false;
        let mut ids = vec![];
        for (id, entry) in self
            .0
            .range((std::ops::Bound::Excluded(from), std::ops::Bound::Unbounded))
        {
            let Some(pos) = q.includes(p, &entry.into())? else {
                continue;
            };
            if scanned == end {
                more = true;
                break;
            }
            scanned += 1;
            last.clone_from(id);
            if entry.terms & mask == mask {
                ids.push((pos, id.clone()));
            }
        }
        if q.start > scanned {
            return Err(RESET);
        }
        Ok((
            Window {
                total: scanned + usize::from(more),
                end: scanned,
                counts: Some(counts),
                ids,
            },
            last,
        ))
    }

    pub fn detail(&self, p: &Value, children: bool) -> Vec<String> {
        let issue = match (p["issue"].as_str(), p["key"].as_str()) {
            (Some(id), None) => self.0.get_key_value(id).map(|(id, _)| id),
            (None, Some(key)) => self
                .0
                .iter()
                .find(|(_, row)| row.key == key)
                .map(|(id, _)| id),
            _ => None,
        };
        let Some(issue) = issue else {
            return Vec::new();
        };
        let mut selected = vec![issue.clone()];
        if children {
            selected.extend(
                self.0
                    .iter()
                    .filter(|(_, r)| r.parent.as_ref() == Some(issue))
                    .map(|(id, _)| id.clone()),
            );
        }
        selected
    }

    pub fn with_ancestors(&self, ids: impl IntoIterator<Item = String>) -> Vec<String> {
        let mut found = BTreeSet::new();
        for id in ids {
            let mut next = Some(&id);
            while let Some((id, row)) = next.and_then(|key| self.0.get_key_value(key)) {
                if !found.insert(id) {
                    break;
                }
                next = row.parent.as_ref();
            }
        }
        found.into_iter().cloned().collect()
    }
}

/// Offsets refer to pre-search candidates including those rejected by the mask.
pub struct Window {
    pub total: usize,
    pub end: usize,
    pub counts: Option<[usize; 6]>,
    pub ids: Vec<(usize, String)>,
}

/// A checked local storage host supplies one transaction's dependency closure.
/// A segment cannot be exported, installed, joined or converted into a State.
pub struct Segment(State);
impl Segment {
    pub fn read(rows: Vec<StorageRow>) -> Result<Self> {
        Ok(Self(State::decode_rows(rows)?))
    }
    pub fn matches(
        &self,
        workspace: &str,
        incarnation: &str,
        person: &str,
        device: &str,
        head: u64,
    ) -> bool {
        let s = &self.0;
        s.workspace == workspace
            && s.incarnation == incarnation
            && s.person == person
            && s.device == device
            && s.head == head
            && s.authorize(&Context::local("", 0)).is_ok()
    }
    pub fn name(&self) -> &str {
        self.0.name()
    }
    pub fn prefix(&self) -> &str {
        self.0.prefix()
    }
    pub fn owner(&self) -> bool {
        self.0.is_owner()
    }
    pub fn can_delegate(&self) -> bool {
        self.0.can_delegate()
    }
    pub fn head(&self) -> u64 {
        self.0.head()
    }
    pub fn indexed_issue(&self, id: &str) -> Result<rows::IndexedIssue<'_>> {
        self.0.indexed_issue(id)
    }
    pub fn retention_cutoff(now: u64) -> Option<u64> {
        now.checked_sub(2_592_000)
    }
    pub fn retention_due(&self, now: u64) -> bool {
        self.0.maintenance_summary(now)["retentionDue"] != "0"
    }
    pub fn local_capabilities(&self, history_len: usize) -> Value {
        self.0.capabilities_at(history_len)
    }
    pub fn cursor(&self, len: usize) -> String {
        self.0.token("changes.list", &json!({}), len)
    }
    pub fn page(&self, method: &str, p: &Value) -> Result<(usize, usize)> {
        self.0.pagination(method, p)
    }
    pub fn selection(&self, c: &Context, method: &str, p: &Value) -> Result<Selection> {
        self.0.authorize(c)?;
        if c.source != "person" {
            return Err(DENIED);
        }
        self.0.selection(method, p)
    }
    pub fn list(&self, c: &Context, method: &str, p: &Value, w: &Window) -> Result<Value> {
        let q = self.selection(c, method, p)?;
        if method == "issue.list" && q.start > w.total {
            return Err(RESET);
        }
        let records = w
            .ids
            .iter()
            .map(|(i, id)| self.0.issues.get(id).map(|r| (*i, r)).ok_or(INVALID))
            .collect::<Result<Vec<_>>>()?;
        let result = self.0.render(method, p, &q, records.into_iter(), w)?;
        check_size(result)
    }
    pub fn query(&self, c: &Context, method: &str, p: &Value, history_len: usize) -> Result<Value> {
        if method == "changes.list" {
            self.0.authorize(c)?;
            if c.source != "person" {
                return Err(DENIED);
            }
            closed(p, "cursor limit")?;
            let (start, _) = self.page(method, p)?;
            let mut v = self.0.page(method, p, history_len, |i| {
                self.0
                    .history
                    .get(i - start)
                    .cloned()
                    .unwrap_or(Value::Null)
            })?;
            if v["items"]
                .as_array()
                .ok_or(INVALID)?
                .iter()
                .any(Value::is_null)
            {
                return Err(Error::storage_error());
            }
            v["cursor"] = if v["next"].is_null() {
                json!(self.cursor(history_len))
            } else {
                v["next"].clone()
            };
            return check_size(v);
        }
        let mut v = self.0.query(c, method, p)?;
        if method == "workspace.status" {
            v["changeCursor"] = json!(self.cursor(history_len))
        }
        check_size(v)
    }
    /// Append one checked local change for a projected changes.list read.
    /// The host supplies the contiguous slice starting at the requested cursor.
    pub fn append_change(&mut self, checked: &[u8]) -> Result<()> {
        let value = serde_json::from_slice(checked).map_err(|_| Error::storage_error())?;
        self.0.history.push(value);
        Ok(())
    }

    pub fn local_edit(
        &mut self,
        c: &Context,
        method: &str,
        p: &Value,
        history_len: usize,
    ) -> Result<(Value, Vec<StorageRow>)> {
        check(c.source == "person" && is_write(method))?;
        let value = self.0.apply(c, method, p)?;
        let mut rows = self.0.delta()?;
        for row in &mut rows {
            if row.kind == "history" {
                let index = history_len
                    .checked_add(row.id.parse::<usize>().map_err(|_| INVALID)?)
                    .ok_or(LIMIT)?;
                row.id = format!("{index:020}");
            }
        }
        Ok((value, rows))
    }
    pub fn shared(&self) -> bool {
        self.0.shared
    }
}
fn check_size(v: Value) -> Result<Value> {
    if serde_json::to_vec(&v).map_err(|_| INVALID)?.len() > 255 * 1024 {
        return Err(LIMIT);
    }
    Ok(v)
}

/// Identity of the checked local rows for read-only browser projections.
impl Segment {
    pub fn workspace(&self) -> &str {
        self.0.workspace()
    }
    pub fn incarnation(&self) -> &str {
        self.0.incarnation()
    }
    pub fn person(&self) -> &str {
        self.0.person()
    }
    pub fn device(&self) -> &str {
        self.0.device()
    }
    pub fn is_sample(&self) -> bool {
        self.0.is_sample()
    }
}
