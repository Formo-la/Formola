use super::*;
use std::collections::{BTreeMap, BTreeSet};

fn numeric(value: &Value) -> Result<u64> {
    value.as_u64().filter(|n| *n > 0).ok_or(Error::Incomplete)
}
#[derive(PartialEq)]
struct Snapshot {
    cards: BTreeMap<u64, Value>,
    events: BTreeSet<String>,
    last: BTreeSet<String>,
}
/// Broker testimony stays separate from local Git facts. The host must
/// derive both local commits from its authenticated worktree, never peer text.
pub struct SessionEvidence<'a> {
    pub broker: &'a Value,
    pub local_base: &'a str,
    pub local_head: &'a str,
}

impl<T: Transport> Client<T> {
    fn pages(&mut self, route: &str, stop: &dyn Fn() -> bool) -> Result<Vec<Value>> {
        let mut rows = Vec::new();
        let separator = if route.contains('?') { '&' } else { '?' };
        for n in 1..=60 {
            let path = self.path(&format!("{route}{separator}per_page=50&page={n}"));
            let page = self.get(&path, stop)?;
            let data = page
                .as_array()
                .filter(|a| a.len() <= 50)
                .ok_or(Error::Incomplete)?;
            rows.extend(data.iter().cloned());
            if data.len() < 50 {
                return Ok(rows);
            }
        }
        Err(Error::Incomplete)
    }

    fn scan(&mut self, link: &Value, stop: &dyn Fn() -> bool) -> Result<Snapshot> {
        let branch = link["branch"]
            .as_str()
            .filter(|s| refname(s))
            .ok_or(Error::Denied)?;
        if link["repository"].as_str() != Some(self.binding.repository.to_string().as_str())
            || link["base"] != self.binding.base
        {
            return Err(Error::Denied);
        }
        let mut numbers = BTreeMap::new();
        for card in link["pullRequests"].as_array().ok_or(Error::Incomplete)? {
            let number = card["number"]
                .as_str()
                .ok_or(Error::Invalid)?
                .parse::<u64>()
                .map_err(|_| Error::Invalid)?;
            numbers.insert(
                number,
                card["id"].as_str().ok_or(Error::Invalid)?.to_owned(),
            );
        }
        let path = format!(
            "/pulls?state=all&head={}%3A{}&base={}",
            self.binding.owner,
            branch.replace('/', "%2F"),
            self.binding.base.replace('/', "%2F")
        );
        let mut listed = BTreeSet::new();
        for pr in self.pages(&path, stop)? {
            let number = numeric(&pr["number"])?;
            let id = numeric(&pr["id"])?.to_string();
            if !listed.insert(number) || numbers.insert(number, id.clone()).is_some_and(|v| v != id)
            {
                return Err(Error::Ambiguous);
            }
        }
        let mut s = Snapshot {
            cards: BTreeMap::new(),
            events: BTreeSet::new(),
            last: BTreeSet::new(),
        };
        for (n, id) in numbers {
            let pr = self.get(&self.path(&format!("/pulls/{n}")), stop)?;
            let head = pr["head"]["sha"]
                .as_str()
                .filter(|s| sha(s))
                .ok_or(Error::Incomplete)?;
            if numeric(&pr["id"])?.to_string() != id
                || numeric(&pr["number"])? != n
                || pr["head"]["repo"]["id"] != self.binding.repository
                || pr["base"]["repo"]["id"] != self.binding.repository
                || pr["head"]["ref"] != branch
                || pr["base"]["ref"] != self.binding.base
            {
                return Err(Error::Ambiguous);
            }
            let state = match (pr["state"].as_str(), pr["merged"].as_bool()) {
                (Some("open"), Some(false)) => "open",
                (Some("closed"), Some(true)) => "merged",
                (Some("closed"), Some(false)) => "closed",
                _ => return Err(Error::Incomplete),
            };
            let mut last = format!("{id}:opened");
            s.events.insert(last.clone());
            for e in self.pages(&format!("/issues/{n}/events"), stop)? {
                if let Some(action @ ("reopened" | "merged" | "closed")) = e["event"].as_str() {
                    last = format!("{id}:{action}:{}", numeric(&e["id"])?);
                    if !s.events.insert(last.clone()) {
                        return Err(Error::Incomplete);
                    }
                }
            }
            if (state == "merged"
                && !s
                    .events
                    .iter()
                    .any(|v| v.starts_with(&format!("{id}:merged:"))))
                || (state == "open" && (last.contains(":closed:") || last.contains(":merged:")))
            {
                return Err(Error::Incomplete);
            }
            if state == "merged" {
                let record = s
                    .events
                    .iter()
                    .find(|v| v.starts_with(&format!("{id}:merged:")))
                    .ok_or(Error::Incomplete)?;
                s.last.insert(record.clone());
            } else if state == "open" {
                s.last.insert(last);
            }
            let draft = pr["draft"].as_bool().ok_or(Error::Incomplete)?;
            let additions = pr["additions"].as_u64().ok_or(Error::Incomplete)?;
            let deletions = pr["deletions"].as_u64().ok_or(Error::Incomplete)?;
            let checks = self.get(
                &self.path(&format!("/commits/{head}/check-runs?per_page=50")),
                stop,
            )?;
            let runs = checks["check_runs"].as_array().ok_or(Error::Incomplete)?;
            if checks["total_count"].as_u64() != Some(runs.len() as u64)
                || runs.len() > 50
                || runs.iter().any(|r| r["head_sha"] != head)
            {
                return Err(Error::Incomplete);
            }
            let passed = runs.iter().filter(|v| v["conclusion"] == "success").count();
            let failed = runs
                .iter()
                .filter(|v| {
                    matches!(
                        v["conclusion"].as_str(),
                        Some("failure" | "timed_out" | "action_required" | "startup_failure")
                    )
                })
                .count();
            s.cards.insert(n,json!({"checks":{"total":runs.len(),"passed":passed,"failed":failed},"id":id,"number":n.to_string(),"state":state,"sha":head,"draft":draft,"additions":additions,"deletions":deletions}));
        }
        Ok(s)
    }
    /// Compare two bounded observations. A missing page never implies a merge.
    pub fn refresh(
        &mut self,
        ws: &mut Workspace,
        i: &Intent,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        if i.action != Action::Refresh || self.bot.is_some() {
            return Err(Error::Denied);
        }
        let issue = self.begin(ws, i, stop)?;
        let mut link = issue["github"].clone();
        let first = self.scan(&link, stop)?;
        if first != self.scan(&link, stop)? {
            return Err(Error::Incomplete);
        }
        let known = link["events"]
            .as_array()
            .ok_or(Error::Invalid)?
            .iter()
            .map(|e| e.as_str().map(String::from).ok_or(Error::Invalid))
            .collect::<Result<BTreeSet<_>>>()?;
        if !first.events.is_superset(&known) {
            return Err(Error::Incomplete);
        }
        let transitions: Vec<_> = first.last.difference(&known).collect();
        let open = first.cards.values().any(|r| r["state"] == "open");
        let status = match transitions.as_slice() {
            [key]
                if self.binding.review_on_open
                    && (key.ends_with(":opened") || key.contains(":reopened:")) =>
            {
                Some("review")
            }
            [key]
                if self.binding.done_on_merge
                    && !open
                    && key.contains(":merged:")
                    && first
                        .events
                        .difference(&known)
                        .all(|k| k.split(':').next() == key.split(':').next()) =>
            {
                Some("done")
            }
            _ => None,
        };
        link["events"] = json!(first.events);
        link["pullRequests"] = json!(first.cards.into_values().collect::<Vec<_>>());
        if link == issue["github"] {
            return Ok(json!({"unchanged":true}));
        }
        link["checked"] = json!(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_err(|_| Error::Unavailable)?
                .as_secs()
        );
        let mut patch = json!({"github":link});
        if let Some(new) = status
            && issue["status"] != new
        {
            patch["status"] = new.into()
        }
        self.apply(ws, i, patch, stop)
    }

    /// Reconcile an uncertain create without repeating it or claiming authorship.
    pub fn inspect_branch(
        &mut self,
        ws: &mut Workspace,
        i: &Intent,
        stop: &dyn Fn() -> bool,
    ) -> Result<bool> {
        let Action::Start { branch, base_sha } = &i.action else {
            return Err(Error::Denied);
        };
        if !refname(branch) || !sha(base_sha) {
            return Err(Error::Invalid);
        }
        self.begin(ws, i, stop)?;
        let r = self.get(&self.path(&format!("/git/ref/heads/{branch}")), stop)?;
        Ok(r["ref"] == format!("refs/heads/{branch}") && r["object"]["sha"] == *base_sha)
    }

    pub fn draft(
        &mut self,
        ws: &mut Workspace,
        ledger: &Ledger,
        i: &Intent,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.dispatch_draft(ws, ledger, i, None, stop)
    }

    /// A broker can request one new draft against a separately approved worktree.
    /// Never map a broker op directly to the durable device op.
    pub fn session_draft(
        &mut self,
        ws: &mut Workspace,
        ledger: &Ledger,
        i: &Intent,
        evidence: SessionEvidence<'_>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        self.dispatch_draft(ws, ledger, i, Some(evidence), stop)
    }
    fn dispatch_draft(
        &mut self,
        ws: &mut Workspace,
        ledger: &Ledger,
        i: &Intent,
        evidence: Option<SessionEvidence<'_>>,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let Action::Draft {
            head,
            sha: expected,
            title,
        } = &i.action
        else {
            return Err(Error::Denied);
        };
        if self.bot.is_some()
            || !refname(head)
            || !sha(expected)
            || title.trim().is_empty()
            || title.chars().any(char::is_control)
            || title.chars().count() > 240
        {
            return Err(Error::Invalid);
        }
        let issue = self.validate_intent(ws, i, stop)?;
        if let Some(e) = &evidence {
            let b = e.broker;
            if b.as_object().is_none_or(|v| v.len() != 7)
                || !b["op"].as_str().is_some_and(formola_core::valid_id)
                || b["op"] == i.op
                || b["workspace"] != ws.workspace()
                || b["issue"] != i.issue
                || b["grant"] != i.grant
                || b["expected"] != i.expected
                || b["branch"] != *head
                || b["base"] != e.local_base
                || !sha(e.local_base)
                || e.local_head != expected
            {
                return Err(Error::Denied);
            }
        } else if issue["github"]["branch"] != *head
            || issue["github"]["repository"].as_str()
                != Some(self.binding.repository.to_string().as_str())
            || issue["github"]["base"] != self.binding.base
        {
            return Err(Error::Denied);
        }
        let body =
            json!({"head":head,"base":self.binding.base,"title":title,"body":"","draft":true});
        ledger.reserve(i, &self.path("/pulls"), &body)?;
        self.begin(ws, i, stop)?;
        if let Some(e) = evidence {
            let base = self.get(
                &self.path(&format!("/git/ref/heads/{}", self.binding.base)),
                stop,
            )?;
            if base["object"]["sha"] != e.local_base {
                return Err(Error::Stale);
            }
        }
        let route = format!(
            "/pulls?state=all&head={}%3A{}",
            self.binding.owner,
            head.replace('/', "%2F")
        );
        if !self.pages(&route, stop)?.is_empty() {
            return Err(Error::Ambiguous);
        }
        let ref_info = self.get(&self.path(&format!("/git/ref/heads/{head}")), stop)?;
        if ref_info["object"]["sha"] != *expected {
            return Err(Error::Stale);
        }

        let pr = self.post(ws, ledger, i, &self.path("/pulls"), &body, stop)?;
        let n = numeric(&pr["number"]).map_err(|_| Error::Unknown)?;
        let result = self
            .get(&self.path(&format!("/pulls/{n}")), stop)
            .map_err(|_| Error::Unknown)?;
        if result["draft"] != true
            || result["head"]["sha"] != *expected
            || result["head"]["ref"] != *head
            || result["head"]["repo"]["id"] != self.binding.repository
            || result["base"]["repo"]["id"] != self.binding.repository
            || result["base"]["ref"] != self.binding.base
            || result["title"] != *title
            || result["id"] != pr["id"]
            || !result["id"].is_u64()
        {
            return Err(Error::Unknown);
        }
        let receipt = json!({"draft":true,"number":n.to_string(),"sha":expected,"id":result["id"].to_string()});
        ledger.record(i, &receipt).map_err(|_| Error::Unknown)?;
        Ok(receipt)
    }
}
