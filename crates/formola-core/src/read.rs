//! Query semantics and scope-bound pagination.
use super::*;
use crate::query::{Grouping, Totals};
fn number_key(r: &Record) -> Option<(&str, u64)> {
    r.key
        .split_once('-')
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
    // Missing second-level payloads in a checked, read-only host projection.
    supplemental: BTreeMap<String, (usize, usize)>,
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
                ..Default::default()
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
        if !hidden && let Some(parent) = placement(r).and_then(|id| self.issues.get(id)) {
            v["parentKey"] = json!(parent.key);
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
    // Progress needs neither sibling order nor a copy of the children.
    fn progress(&self, r: &Record) -> Value {
        let index = self.plan_index();
        let (mut total, mut done) = index.supplemental.get(&r.id).copied().unwrap_or_default();
        for id in index.children.get(&r.id).into_iter().flatten() {
            total += 1;
            done += usize::from(self.issues[id].value("status") == "done");
        }
        json!({"total":total,"done":done})
    }
    fn detail(&self, r: &Record) -> Value {
        let mut v = self.summary(r, self.detached().contains(r.id.as_str()));
        v["github"] = r.value("github").clone();
        v["body"] = r.value("body").clone();
        v["placement"] = r.value("placement").clone();
        v["rank"] = r.value("placement")["rank"].clone();
        v["plan"] = self.progress(r);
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
        render: &dyn Fn(usize) -> Value,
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
        let mut page = json!({"next":next,"viewSequence":self.head.to_string()});
        page["items"] = Value::Array(items);
        Ok(page)
    }
    fn selection(&self, method: &str, p: &Value) -> Result<Selection> {
        if let Some(value) = p.get("query") {
            closed(p, "query limit cursor")?;
            let (start, limit) = self.pagination(method, p)?;
            let query::Plan {
                prefill,
                filter,
                mut order,
                group,
                trash,
                search,
            } = self.resolve_query(value, method == "issue.list" && start == 0)?;
            let by_key = order == [(query::Sort::Key, false)];
            if by_key || order == [(query::Sort::Change, true)] {
                order.clear()
            }
            let mut selection = Selection {
                prefill,
                statuses: STATUS.to_vec(),
                filter,
                order,
                group,
                trash,
                search,
                start,
                limit,
                by_key,
                priority: String::new(),
                assignee: Value::Null,
                filter_assignee: false,
                label: None,
                cycle: None,
            };
            selection.prefill.retain(|item| {
                (item["field"] != "cycle" || self.field("cycle", &item["value"], true).is_ok())
                    && (item["field"] != "assignee"
                        || self.bindings.values().any(|(id, _)| item["value"] == *id))
            });
            selection.extract_facets();
            return Ok(selection);
        }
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
        let group = if option(p, "groupBy", "status", &["status", "none"])? == "status" {
            Grouping::Status
        } else {
            Grouping::None
        };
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
        let search = search(p)?;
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
            prefill: Vec::new(),
            filter: None,
            order: Vec::new(),
            statuses,
            trash,
            group,
            by_key,
            priority: priority.into(),
            assignee,
            filter_assignee: p.get("assignee").is_some(),
            label: p.get("label").cloned(),
            cycle: p.get("cycle").cloned(),
            search,
            start,
            limit,
        })
    }
    fn list(&self, method: &str, p: &Value) -> Result<Value> {
        let q = self.selection(method, p)?;
        // A view may have many consecutive windows. Reuse only the filtered
        // order and status totals. Authorization and token checks precede
        // every lookup, then hit(), projection and byte limits run as usual.
        let scope = (method == "issue.list" && self.issues.len() <= 100_000).then(|| {
            let mut scope = p.clone();
            if let Some(fields) = scope.as_object_mut() {
                for key in ["text", "cursor", "limit"] {
                    fields.remove(key);
                }
            }
            scope
        });
        if let Some(key) = &scope
            && let Some((page, window)) = self.cached_page(&q, key)?
        {
            return self.render(method, p, &q, &mut page.into_iter(), &window);
        }
        let Selection {
            trash,
            group,
            by_key,
            ..
        } = q;
        let priority = q.priority.as_str();
        let assignee = &q.assignee;
        let mut counts = Totals::default();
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
            if !(if trash { r.deleted() } else { r.live() }) {
                continue;
            }
            let status = r.value("status");
            let pos = position(status);
            if pos >= 6 {
                return Err(INVALID);
            }
            if !q.statuses.contains(&STATUS[pos]) {
                continue;
            }
            if !priority.is_empty() && r.value("priority") != priority
                || q.filter_assignee && r.value("assignee") != assignee
                || q.cycle.as_ref().is_some_and(|v| r.value("cycle") != v)
                || q.label.as_ref().is_some_and(|label| {
                    r.value("labels")
                        .as_array()
                        .is_none_or(|a| !a.contains(label))
                })
            {
                continue;
            }
            if let Some(f) = &q.filter
                && !f.matches(&query::Facets {
                    key: &r.key,
                    status: STATUS[pos],
                    priority: r.value("priority").as_str().ok_or(INVALID)?,
                    cycle: r.value("cycle").as_i64(),
                    assignee: r.value("assignee").as_str(),
                    parent: r.value("placement")["parent"].as_str(),
                    label: &|s| {
                        r.value("labels")
                            .as_array()
                            .is_some_and(|a| a.iter().any(|v| v == s))
                    },
                })
            {
                continue;
            }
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
                    counts.record(&q, r, pos)?;
                }
                continue;
            }
            counts.record(&q, r, pos)?;
            candidates.push((r, if group == Grouping::Status { pos } else { 0 }));
        }
        if scanning && q.start > scanned {
            return Err(RESET);
        }
        let total = candidates.len();
        let std::ops::Range { start, end } = q.range(method, total)?;
        let order = |(a, g): &(&Record, usize), (b, h): &(&Record, usize)| {
            g.cmp(h)
                .then_with(|| {
                    if !q.order.is_empty() {
                        q.compare(&rank_for_sort(a), &rank_for_sort(b))
                    } else if by_key {
                        number_key(a).cmp(&number_key(b))
                    } else {
                        b.sequence.cmp(&a.sequence)
                    }
                })
                .then_with(|| a.id.cmp(&b.id))
        };
        if let Some(scope) = scope {
            candidates.sort_unstable_by(order);
            if let Ok(mut memo) = self.list_memo.0.lock() {
                let mut ids = Vec::with_capacity(total);
                for (r, _) in &candidates {
                    ids.push(Candidate {
                        id: uuid::Uuid::parse_str(&r.id).map_err(|_| INVALID)?,
                        terms: None,
                    });
                }
                *memo = Some(Ordered {
                    head: self.head,
                    scope,
                    ids,
                    counts,
                });
            }
        } else {
            // Keep one-off selection for oversized sets. Count queries
            // materialize no candidates.
            if end < total {
                candidates.select_nth_unstable_by(end, order);
            }
            if start > 0 && start < end {
                candidates[..end].select_nth_unstable_by(start, order);
            }
            candidates[start..end].sort_unstable_by(order);
        }
        self.render(
            method,
            p,
            &q,
            &mut candidates[start..end].iter().map(|x| x.0).enumerate(),
            &Window {
                total,
                end,
                counts: (q.search.is_empty() || method == "issue.count").then_some(counts),
                ids: vec![],
            },
        )
    }
    fn cached_page(&self, q: &Selection, key: &Value) -> Result<Option<CachedPage<'_>>> {
        let Ok(mut memo) = self.list_memo.0.lock() else {
            return Ok(None);
        };
        let Some(view) = memo
            .as_mut()
            .filter(|view| view.head == self.head && view.scope == *key)
        else {
            return Ok(None);
        };
        let total = view.ids.len();
        let range = q.range("issue.list", total)?;
        let window = Window {
            total,
            end: range.end,
            counts: q.search.is_empty().then_some(view.counts),
            ids: vec![],
        };
        let mut rows = Vec::with_capacity(range.len());
        // Compute the same negative filter used by row-based hosts only
        // when visiting a text window. Count skipped positions in the
        // cursor. A possible hit always reaches the authoritative matcher.
        let mask = q.mask();
        for (position, candidate) in view.ids[range].iter_mut().enumerate() {
            if candidate.terms.is_some_and(|bits| bits & mask != mask) {
                continue;
            }
            let mut buf = [0u8; 36];
            let key: &str = candidate.id.as_hyphenated().encode_lower(&mut buf);
            let row = self.issues.get(key).ok_or(INVALID)?;
            if mask == 0 || *candidate.terms.get_or_insert_with(|| terms(row)) & mask == mask {
                rows.push((position, row));
            }
        }
        Ok(Some((rows, window)))
    }
    fn render<'a>(
        &'a self,
        method: &str,
        p: &Value,
        q: &Selection,
        records: &mut dyn Iterator<Item = (usize, &'a Record)>,
        window: &Window,
    ) -> Result<Value> {
        let search = q.search.as_str();
        let scan = q.bounded(method, window.total);
        let external = window.counts.is_some();
        let mut counts = Totals::default();
        let mut items = Vec::new();
        for (index, r) in records {
            let pos = position(r.value("status"));
            check(pos < 6)?;
            let Some(alt) = hit(r, search) else { continue };
            if !external && !scan {
                counts.record(q, r, pos)?;
            }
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
            let mut page = if scan || external {
                let mut page = self.page(method, &json!({"limit":q.limit}), items.len(), &row)?;
                let used = page["items"].as_array().ok_or(INVALID)?.len();
                let offset = items.get(used).map_or(window.end, |item| q.start + item.1);
                page["next"] =
                    json!((offset < window.total).then(|| self.token(method, p, offset)));
                page
            } else {
                self.page(method, p, items.len(), &row)?
            };
            if !q.prefill.is_empty() {
                page["prefill"] = Value::Array(q.prefill.clone());
            }
            if scan {
                page["counts"] = Value::Null;
                return Ok(page);
            }
            page
        };
        let counts = window.counts.unwrap_or(counts);
        v["counts"] = counts.project(q.group)?;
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
            "view.list" => self.catalog_list(c, p)?,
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
                receipt.response()
            }
            "issue.get" => {
                closed(p, "issue key")?;
                self.detail(self.issue_ref(p)?)
            }
            "issue.count" | "issue.list" => self.list(method, p)?,
            "plan.list" => {
                closed(p, "issue key cursor limit")?;
                let children = self.children(self.issue_ref(p)?);
                let mut v = self.page(method, p, children.len(), &|i| {
                    let r = children[i];
                    let mut row = self.summary(r, false);
                    row["rank"] = r.value("placement")["rank"].clone();
                    row["plan"] = self.progress(r);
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
                self.page(method,p,people.len(),&|i|{
      let r=people[i];let mut v=json!({"person":r.id,"revision":r.revision,"name":r.value("name"),"avatar":r.value("avatar"),"active":self.bindings.values().any(|(id,_)|id==&r.id),"me":r.id==self.person});
      details(r,&mut v);v
    })?
            }
            "changes.list" => {
                closed(p, "limit cursor")?;
                let mut v =
                    self.page(method, p, self.history.len(), &|i| json!(self.history[i]))?;
                v["cursor"] = v["next"]
                    .as_str()
                    .map(|n| json!(n))
                    .unwrap_or_else(|| json!(self.cursor()));
                v
            }
            "issue.history" => {
                closed(p, "issue key limit cursor")?;
                let r = self.issue_ref(p)?;
                let changes = self.recent_changes(&r.id).take(100).collect::<Vec<_>>();
                self.page(method, p, changes.len(), &|i| json!(changes[i]))?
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
pub(super) fn search(p: &Value) -> Result<String> {
    Ok(if p.get("text").is_some() {
        let s = text(p, "text")?;
        check(s.chars().count() <= 240)?;
        s.to_lowercase()
    } else {
        String::new()
    })
}
fn rank_for_sort(r: &Record) -> query::Rank<'_> {
    query::Rank {
        status: position(r.value("status")),
        priority: query::priority(r.value("priority").as_str().unwrap_or_default()),
        cycle: r.value("cycle").as_i64(),
        sequence: r.sequence,
        key: number_key(r),
    }
}
pub(super) fn option<'a>(
    p: &'a Value,
    k: &str,
    default: &'a str,
    valid: &[&str],
) -> Result<&'a str> {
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
        let mut v=self.page("issue.deletePreview",p,rows.len(),&|i|{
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
        self.page("comment.list",p,notes.len(),&|i|{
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
        let mut out = self.page(method, p, values.len(), &|i| {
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

// At most one non-text filter, six totals and 100,000 packed UUIDs per
// in-memory state. Never serialized or carried to another state by clone.
type CachedPage<'a> = (Vec<(usize, &'a Record)>, Window);
struct Candidate {
    id: uuid::Uuid,
    terms: Option<i64>,
}
struct Ordered {
    head: u64,
    scope: Value,
    ids: Vec<Candidate>,
    counts: Totals,
}
#[derive(Default)]
pub(super) struct ListMemo(
    std::sync::Mutex<Option<Ordered>>,
    std::sync::Mutex<Timeline>,
);

// History is append-only in a live State. Store positions, never the
// projected rows or text. The index starts empty on clone or hydration.
// Checked host windows of at most 101 rows need no additional index.
#[derive(Default)]
struct Timeline {
    indexed: usize,
    positions: BTreeMap<uuid::Uuid, Vec<usize>>,
}

impl State {
    pub(super) fn previous_change(&self, issue: &str, before: usize) -> Option<usize> {
        let end = before.min(self.history.len());
        if self.history.len() > 101
            && let Ok(id) = uuid::Uuid::parse_str(issue)
            && let Ok(mut timeline) = self.list_memo.1.lock()
        {
            for (i, h) in self.history.iter().enumerate().skip(timeline.indexed) {
                if let Some(id) = h.issue.as_ref().and_then(|s| uuid::Uuid::parse_str(s).ok()) {
                    timeline.positions.entry(id).or_default().push(i);
                }
            }
            timeline.indexed = self.history.len();
            let indices = timeline.positions.get(&id)?;
            let i = indices.partition_point(|n| *n < end).checked_sub(1)?;
            return Some(indices[i]);
        }
        self.history[..end]
            .iter()
            .rposition(|h| h.issue.as_deref() == Some(issue))
    }

    pub(super) fn recent_changes<'a>(
        &'a self,
        issue: &'a str,
    ) -> impl Iterator<Item = &'a History> {
        let mut before = self.history.len();
        std::iter::from_fn(move || {
            before = self.previous_change(issue, before)?;
            Some(&self.history[before])
        })
    }
}
impl Clone for ListMemo {
    fn clone(&self) -> Self {
        Self::default()
    }
}
impl PartialEq for ListMemo {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

// A count token is an address, never a caller-supplied subtotal. Each host
// may keep one prefix per handle. Rebuild the prefix if evicted or reopened.
struct Prefix {
    token: String,
    id: String,
    sums: Totals,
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
    pub fn resume(&self, p: &Value) -> Option<(String, Totals)> {
        let guard = self.0.lock().ok()?;
        let prefix = guard.as_ref()?;
        (p["cursor"] == prefix.token).then(|| (prefix.id.clone(), prefix.sums))
    }
    pub fn remember(&self, token: &str, id: String, sums: Totals) {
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
    prefill: Vec<Value>,
    pub(super) filter: Option<query::Filter>,
    pub(super) order: query::Order,
    pub(super) statuses: Vec<&'static str>,
    pub(super) trash: bool,
    pub(super) group: Grouping,
    pub(super) by_key: bool,
    pub(super) priority: String,
    pub(super) assignee: Value,
    pub(super) filter_assignee: bool,
    pub(super) cycle: Option<Value>,
    pub(super) label: Option<Value>,
    pub(super) search: String,
    pub(super) start: usize,
    pub(super) limit: usize,
}
impl Totals {
    fn record(&mut self, q: &Selection, r: &Record, status: usize) -> Result<()> {
        let level = (q.group == Grouping::Priority)
            .then(|| query::priority(r.value("priority").as_str().unwrap_or_default()));
        self.add(status, level, 1)
    }
}

impl Selection {
    /// Residual predicate after extracting the indexed equalities.
    pub fn filter(&self) -> Option<&query::Filter> {
        self.filter.as_ref()
    }
    /// The remaining comparison terms in precedence order, with descending flags.
    pub fn order(&self) -> &[(query::Sort, bool)] {
        &self.order
    }
    pub fn grouping(&self) -> Grouping {
        self.group
    }
    pub fn statuses(&self) -> &[&'static str] {
        &self.statuses
    }
    pub fn trash(&self) -> bool {
        self.trash
    }
    pub fn by_key(&self) -> bool {
        self.by_key
    }
    pub fn priority(&self) -> &str {
        &self.priority
    }
    /// Absent and explicitly unassigned are distinct.
    pub fn assignee(&self) -> Option<&Value> {
        self.filter_assignee.then_some(&self.assignee)
    }
    pub fn cycle(&self) -> Option<&Value> {
        self.cycle.as_ref()
    }
    pub fn label(&self) -> Option<&Value> {
        self.label.as_ref()
    }
    pub fn has_text(&self) -> bool {
        !self.search.is_empty()
    }
    pub fn start(&self) -> usize {
        self.start
    }
    pub fn limit(&self) -> usize {
        self.limit
    }
    fn range(&self, method: &str, total: usize) -> Result<std::ops::Range<usize>> {
        if method == "issue.count" {
            return Ok(0..0);
        }
        let scan = self.bounded(method, total);
        if !self.search.is_empty() && !scan {
            // A small text query paginates the exact matches in render().
            return Ok(0..total);
        }
        let end = total.min(
            self.start
                .saturating_add(if scan { 100 } else { self.limit }),
        );
        if self.start > end {
            return Err(RESET);
        }
        Ok(self.start..end)
    }
    pub fn count_end(&self) -> Result<usize> {
        self.start.checked_add(256).ok_or(RESET)
    }

    /// Candidate already passed the same non-text filters in the host index.
    pub fn text_match(&self, row: &StorageRow) -> Result<bool> {
        Ok(self.text_match_with_sequence(row)?.0)
    }
    /// Compare the same decoded row with an independently sealed index,
    /// including when the text does not match.
    pub fn text_match_with_sequence(&self, row: &StorageRow) -> Result<(bool, u64)> {
        check(row.kind == "issue")?;
        let record: Record =
            serde_json::from_slice(&row.data).map_err(|_| Error::storage_error())?;
        check(record.id == row.id)?;
        Ok((hit(&record, &self.search).is_some(), record.sequence))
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

/// Offsets refer to pre-search candidates including those rejected by the mask.
pub struct Window {
    pub total: usize,
    pub end: usize,
    pub counts: Option<Totals>,
    pub ids: Vec<(usize, String)>,
}

/// A checked local storage host supplies one transaction's dependency closure.
/// A segment cannot be exported, installed, joined or converted into a State.
pub struct Segment(pub(super) State);
impl Segment {
    pub fn read(rows: Vec<StorageRow>) -> Result<Self> {
        Ok(Self(State::decode_rows(rows)?))
    }
    /// Resolve the bounded parent set before reading nested progress. Use
    /// only the validated page and the plan's own rank and detach rules.
    pub fn plan_targets(&self, root: &str, (start, limit): (usize, usize)) -> Vec<String> {
        self.0
            .issues
            .get(root)
            .into_iter()
            .flat_map(|r| self.0.children(r))
            .skip(start)
            .take(limit.min(100))
            .map(|r| r.id.clone())
            .collect()
    }

    /// Supply a live grandchild from the checked placement index once, in
    /// the same snapshot as a plan read. A cycle can only close through a
    /// loaded ancestor. Leave all such edges to the normal detach rule.
    pub fn plan_witness(&mut self, parent: &str, id: &str, status: &str) {
        if self.0.issues.contains_key(id) {
            return;
        }
        self.0.plan_index();
        let index = self.0.plans.get_mut().expect("initialized above");
        let (total, done) = index.supplemental.entry(parent.into()).or_default();
        *total += 1;
        *done += usize::from(status == "done");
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
    pub fn cursor(&self, len: usize) -> String {
        self.0.token("changes.list", &json!({}), len)
    }
    pub fn page(&self, method: &str, p: &Value) -> Result<(usize, usize)> {
        self.0.pagination(method, p)
    }
    /// Identity of a validated list across pages and page sizes. Use the
    /// same invalidation boundary as the corresponding continuation.
    pub fn list_scope(&self, p: &Value) -> String {
        self.0.token("issue.list", p, 0)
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
        let result = self.0.render(method, p, &q, &mut records.into_iter(), w)?;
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
            let mut v = self.0.page(method, p, history_len, &|i| {
                self.0
                    .history
                    .get(i - start)
                    .map(|h| json!(h))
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
    pub fn local_edit(
        &mut self,
        c: &Context,
        method: &str,
        p: &Value,
        history_len: usize,
    ) -> Result<(Value, Vec<StorageRow>)> {
        check(c.source == "person" && is_write(method))?;
        self.edit_delta(c, method, p, history_len)
    }

    /// A trusted host supplies the same checked issue and comment dependencies
    /// as for local edits. State::apply retains the source-specific field and
    /// revision checks. Only the host can verify a live grant or repository fact.
    pub fn mediated_edit(
        &mut self,
        c: &Context,
        method: &str,
        p: &Value,
        history_len: usize,
    ) -> Result<(Value, Vec<StorageRow>)> {
        match (c.source.as_str(), method) {
            ("agent" | "command", "comment.create" | "issue.update") if self.can_delegate() => {}
            ("github", "issue.update") => {}
            _ => return Err(DENIED),
        }
        self.edit_delta(c, method, p, history_len)
    }

    fn edit_delta(
        &mut self,
        c: &Context,
        method: &str,
        p: &Value,
        history_len: usize,
    ) -> Result<(Value, Vec<StorageRow>)> {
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

/// Rebuildable dependency edges for hosts with opaque physical records.
/// History positions here are relative to the supplied snapshot or segment.
impl State {
    pub fn issue_sequences(&self) -> impl ExactSizeIterator<Item = (&str, u64)> {
        self.issues
            .iter()
            .map(|(id, record)| (id.as_str(), record.sequence))
    }
    pub fn history_issue(&self, index: usize) -> Option<&str> {
        self.history.get(index)?.issue.as_deref()
    }
    pub fn comment_issue(&self, id: &str) -> Option<&str> {
        self.comments.get(id).map(|r| r.issue.as_str())
    }
    pub fn deletion_group(&self, id: &str) -> Option<&str> {
        self.issues.get(id)?.group.as_deref()
    }
}
impl Segment {
    pub fn issue_sequences(&self) -> impl ExactSizeIterator<Item = (&str, u64)> {
        self.0.issue_sequences()
    }
    pub fn history_issue(&self, index: usize) -> Option<&str> {
        self.0.history_issue(index)
    }
    pub fn comment_issue(&self, id: &str) -> Option<&str> {
        self.0.comment_issue(id)
    }
    pub fn deletion_group(&self, id: &str) -> Option<&str> {
        self.0.deletion_group(id)
    }
}

/// Review-only output for trusted hosts. Include the issue's plan, ancestry
/// and at least 101 most recent matching history rows for a 100-row AI limit.
impl Segment {
    pub fn copy_preview(
        &self,
        c: &Context,
        issue: &IssueId,
        expected: &Revision,
        view_sequence: u64,
        mode: preview::CopyMode,
    ) -> Result<preview::CopyPreview> {
        self.0.copy_preview(c, issue, expected, view_sequence, mode)
    }
}
