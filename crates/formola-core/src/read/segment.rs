//! Trusted host boundary for a transaction's partial state. Keep scope,
//! authorization and projection here. The ordinary decoder and reducer
//! remain the authorities on records and commands.
use super::*;

/// A checked local storage host supplies one transaction's dependency closure.
/// A segment cannot be exported, installed, joined or converted into a State.
pub struct Segment(pub(crate) State);
impl Segment {
    pub fn read(rows: Vec<StorageRow>) -> Result<Self> {
        Ok(Self(State::decode_rows(rows)?))
    }
    /// Resolve the bounded parent set before reading nested progress. Use
    /// only the validated page and the plan's own rank and detach rules.
    pub fn plan_targets(&mut self, root: &str, (start, limit): (usize, usize)) -> Vec<String> {
        let children = self.0.plan_index().children_of(&self.0.issues, root);
        let index = self.0.plans.get_mut().expect("initialized above");
        let Some(ids) = index.children.get_mut(root) else {
            return Vec::new();
        };
        for (id, child) in ids.iter_mut().zip(children) {
            id.clone_from(&child.id);
        }
        index.ranked = Some(root.into());
        ids.iter()
            .skip(start)
            .take(limit.min(100))
            .cloned()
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
    /// Edits accepted here that no server has confirmed yet, oldest first. The host owns
    /// that queue and supplies one page of it with its length and its front. A cursor
    /// ends as soon as the front is confirmed. `key` finds the key of an issue.
    pub fn waiting(
        &self,
        c: &Context,
        p: &Value,
        queue: (usize, &str),
        read: &dyn Fn(usize, usize) -> Result<Vec<DomainEvent>>,
        key: &dyn Fn(&str) -> Option<String>,
    ) -> Result<Value> {
        self.0.authorize(c)?;
        if c.source != "person" {
            return Err(DENIED);
        }
        closed(p, "cursor limit")?;
        let mut p = p.clone();
        p["front"] = json!(queue.1);
        let (start, limit) = self.page("sync.pending", &p)?;
        let rows = read(start, limit)?
            .iter()
            .map(|e| e.outline(key))
            .collect::<Result<Vec<_>>>()?;
        check(rows.len() == queue.0.saturating_sub(start).min(limit))?;
        check_size(
            self.0
                .page("sync.pending", &p, queue.0, &|i| rows[i - start].clone())?,
        )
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
