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
    // Provider pages can carry issue text and user metadata. Retain only
    // the validated keys needed by this observation across page boundaries.
    fn pages(
        &mut self,
        route: &str,
        stop: &dyn Fn() -> bool,
        mut inspect: impl FnMut(&Value) -> Result<()>,
    ) -> Result<()> {
        let separator = if route.contains('?') { '&' } else { '?' };
        for n in 1..=60 {
            let path = self.path(&format!("{route}{separator}per_page=50&page={n}"));
            let page = self.get(&path, stop)?;
            let data = page
                .as_array()
                .filter(|a| a.len() <= 50)
                .ok_or(Error::Incomplete)?;
            for item in data {
                inspect(item)?;
            }
            if data.len() < 50 {
                return Ok(());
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
        self.pages(&path, stop, |pr| {
            let number = numeric(&pr["number"])?;
            let id = numeric(&pr["id"])?.to_string();
            if !listed.insert(number) || numbers.insert(number, id.clone()).is_some_and(|v| v != id)
            {
                return Err(Error::Ambiguous);
            }
            if numbers.len() > 64 {
                return Err(Error::Incomplete);
            }
            Ok(())
        })?;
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
            let mut merge = None;
            if !s.events.insert(last.clone()) || s.events.len() > 512 {
                return Err(Error::Incomplete);
            }
            self.pages(&format!("/issues/{n}/events"), stop, |e| {
                let event = e["event"].as_str().ok_or(Error::Incomplete)?;
                if let action @ ("reopened" | "merged" | "closed") = event {
                    last = format!("{id}:{action}:{}", numeric(&e["id"])?);
                    if action == "merged" && merge.replace(last.clone()).is_some() {
                        return Err(Error::Incomplete);
                    }
                    if !s.events.insert(last.clone()) || s.events.len() > 512 {
                        return Err(Error::Incomplete);
                    }
                }
                Ok(())
            })?;
            if (state == "closed" && !last.contains(":closed:"))
                || (state == "merged") != merge.is_some()
                || (state == "open" && (last.contains(":closed:") || last.contains(":merged:")))
            {
                return Err(Error::Incomplete);
            }
            if let Some(key) = merge {
                s.last.insert(key);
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
        // Consistent cards alone do not establish that the repository or
        // its audience stayed in scope during a multi-page observation.
        self.verify_repository(stop)?;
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
            self.verify(ws, i, stop)?;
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
            && !matches!(issue["status"].as_str(), Some("done" | "canceled"))
        {
            // Before the first observed baseline an intervening manual status
            // must survive catch-up. Missing history also requires review.
            let observed = if known.is_empty() {
                let history = ws.query(
                    "issue.history",
                    &json!({"issue":i.issue, "limit":100}),
                    stop,
                )?;
                history["items"]
                    .as_array()
                    .and_then(|a| {
                        a.iter().find(|item| {
                            item["changed"]
                                .as_array()
                                .is_some_and(|fields| fields.iter().any(|f| f == "status"))
                        })
                    })
                    .is_some_and(|last| last["source"] == "github")
            } else {
                true
            };
            if observed {
                patch["status"] = new.into()
            }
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
        if self.bot.is_some() || !refname(branch) || !sha(base_sha) {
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
            if base["ref"] != format!("refs/heads/{}", self.binding.base)
                || base["object"]["sha"] != e.local_base
            {
                return Err(Error::Stale);
            }
        }
        let route = format!(
            "/pulls?state=all&head={}%3A{}",
            self.binding.owner,
            head.replace('/', "%2F")
        );
        self.pages(&route, stop, |_| Err(Error::Ambiguous))?;
        let ref_info = self.get(&self.path(&format!("/git/ref/heads/{head}")), stop)?;
        if ref_info["ref"] != format!("refs/heads/{head}") || ref_info["object"]["sha"] != *expected
        {
            return Err(Error::Stale);
        }

        let pr = self.post(ws, ledger, i, &self.path("/pulls"), &body, stop)?;
        let n = numeric(&pr["number"]).map_err(|_| Error::Unknown)?;
        let result = self
            .get(&self.path(&format!("/pulls/{n}")), stop)
            .map_err(|_| Error::Unknown)?;
        if result["draft"] != true
            || result["number"] != n
            || result["state"] != "open"
            || result["merged"] != false
            || !result.get("body").is_some_and(|v| v.is_null() || v == "")
            || result["head"]["sha"] != *expected
            || result["head"]["ref"] != *head
            || result["head"]["repo"]["id"] != self.binding.repository
            || result["base"]["repo"]["id"] != self.binding.repository
            || result["base"]["ref"] != self.binding.base
            || result["title"] != *title
            || result["id"] != pr["id"]
            || numeric(&result["id"]).is_err()
        {
            return Err(Error::Unknown);
        }
        let receipt = json!({"draft":true,"number":n.to_string(),"sha":expected,"id":result["id"].to_string()});
        ledger.record(i, &receipt).map_err(|_| Error::Unknown)?;
        Ok(receipt)
    }
}
