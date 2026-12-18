//! Only exact, separately confirmed projections may leave the posting device.
use super::*;
use uuid::Uuid;

fn safe(s: &str) -> String {
    // Emit text nodes, even for untrusted Markdown, mentions, bidi controls or URLs.
    s.chars()
        .filter(|c| !c.is_control() && !matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
        .map(|c| {
            if c.is_alphanumeric() || c == ' ' {
                c.to_string()
            } else {
                format!("&#{};", c as u32)
            }
        })
        .collect()
}

pub fn comment(ws: &mut Workspace, issue: &Value, stop: &dyn Fn() -> bool) -> Result<String> {
    let mut name = "Unassigned".to_owned();
    if !issue["assignee"].is_null() {
        let page = ws.query("people.list", &json!({"limit":50}), stop)?;
        let person = page["items"]
            .as_array()
            .and_then(|v| v.iter().find(|p| p["person"] == issue["assignee"]))
            .ok_or(Error::Incomplete)?;
        if person["conflicts"] != json!([]) {
            return Err(Error::Stale);
        }
        name = safe(person["name"].as_str().ok_or(Error::Incomplete)?);
    }
    let get = |k: &str| issue[k].as_str().map(safe).ok_or(Error::Incomplete);
    Ok(format!(
        "{} · {}  \nStatus {} · Priority {} · Assigned to {} · Plan {}/{}",
        get("key")?,
        get("title")?,
        get("status")?,
        get("priority")?,
        name,
        issue["plan"]["done"].as_u64().ok_or(Error::Incomplete)?,
        issue["plan"]["total"].as_u64().ok_or(Error::Incomplete)?
    ))
}

fn digest(data: &Value) -> String {
    hex::encode(Sha256::digest(data.to_string().as_bytes()))
}

struct Post {
    slot: String,
    marker: String,
    remote: Option<u64>,
    prior: Option<String>,
}
impl Ledger {
    fn claim(&self, i: &Intent, slot: String) -> Result<Post> {
        let tx = self.0.unchecked_transaction()?;
        tx.execute(
            "INSERT OR IGNORE INTO posts(slot,marker) VALUES(?1,?2)",
            params![slot, Uuid::new_v4().to_string()],
        )?;
        if tx.execute(
            "UPDATE posts SET pending=?1 WHERE slot=?2 AND pending IS NULL",
            params![i.op, slot],
        )? != 1
        {
            return Err(Error::Ambiguous);
        }
        let (marker, remote, prior) = tx.query_row(
            "SELECT marker,remote,prior FROM posts WHERE slot=?1",
            [&slot],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        tx.commit()?;
        Ok(Post {
            slot,
            marker,
            remote,
            prior,
        })
    }
    fn confirm(&self, i: &Intent, post: &Post, id: u64, body: &Value) -> Result<Value> {
        let tx = self.0.unchecked_transaction()?;
        if tx.execute(
            "UPDATE posts SET pending=NULL,remote=?1,prior=?2 WHERE slot=?3 AND pending=?4",
            params![id, digest(body), post.slot, i.op],
        )? != 1
        {
            return Err(Error::Unknown);
        }
        let receipt = json!({"id":id.to_string(),"marker":post.marker});
        self.record(i, &receipt)?;
        tx.commit()?;
        Ok(receipt)
    }
}
impl<T: Transport> Client<T> {
    /// Call only from a trusted preview controller. Unknown attempts permanently
    /// block recreation until a human resolves the ledger and verifies authorship.
    pub fn publish(
        &mut self,
        ws: &mut Workspace,
        ledger: &Ledger,
        i: &Intent,
        stop: &dyn Fn() -> bool,
    ) -> Result<Value> {
        let (app, check) = self.bot.ok_or(Error::Denied)?;
        if self.binding.posting_device.as_deref() != Some(ws.device()) {
            return Err(Error::Denied);
        }
        if Instant::now() < self.next_write {
            return Err(Error::Busy);
        }
        let issue = self.validate_intent(ws, i, stop)?;
        let cards = issue["github"]["pullRequests"]
            .as_array()
            .filter(|_| {
                issue["github"]["repository"].as_str()
                    == Some(self.binding.repository.to_string().as_str())
            })
            .ok_or(Error::Denied)?;
        let (name, route, create, subject) = match &i.action {
            Action::Comment { number, approved }
                if !check
                    && cards
                        .iter()
                        .any(|p| p["number"].as_str() == Some(number.to_string().as_str())) =>
            {
                if &comment(ws, &issue, stop)? != approved {
                    return Err(Error::Stale);
                }
                (
                    format!("comment/{number}"),
                    "/issues/comments",
                    format!("/issues/{number}/comments"),
                    approved.clone(),
                )
            }
            Action::Check {
                sha: head,
                key,
                status,
            } if check
                && sha(head)
                && cards.iter().any(|p| p["sha"] == *head)
                && issue["key"] == *key
                && issue["status"] == *status =>
            {
                (
                    format!("check/{head}"),
                    "/check-runs",
                    "/check-runs".to_owned(),
                    format!("{key} · {status}"),
                )
            }
            _ => return Err(Error::Denied),
        };
        let slot = format!("{}/{}/{app}/{name}", i.generation, i.issue);
        let post = ledger.claim(i, slot)?;
        let marker = &post.marker;
        let body = if check {
            json!({"name":"Formola status","external_id":marker,"output":{"title":subject,"summary":subject},"status":"completed","conclusion":"neutral"})
        } else {
            json!({"body":format!("{subject}\n\n<!-- formola-{marker} -->")})
        };
        let remote = post.remote;
        let target = self.path(&remote.map_or(create, |id| format!("{route}/{id}")));
        let mut sent = body.clone();
        if let Action::Check { sha, .. } = &i.action
            && remote.is_none()
        {
            sent["head_sha"] = json!(sha)
        }
        let issues_url = format!("https://api.github.com{}", self.path("/issues"));
        let validate = |r: &Value, id: u64| -> Result<Value> {
            if r["id"] != id || id == 0 {
                return Err(Error::Ambiguous);
            }
            match &i.action {
                Action::Check { sha, .. }
                    if r["app"]["id"] == app
                        && r["external_id"] == *marker
                        && r["head_sha"] == *sha =>
                {
                    Ok(
                        json!({"name":r["name"],"external_id":marker,"output":{"title":r["output"]["title"],"summary":r["output"]["summary"]},"status":r["status"],"conclusion":r["conclusion"]}),
                    )
                }
                Action::Comment { number, .. }
                    if r["performed_via_github_app"]["id"] == app
                        && r["user"]["type"] == "Bot"
                        && r["issue_url"] == format!("{issues_url}/{number}") =>
                {
                    Ok(json!({"body":r["body"]}))
                }
                _ => Err(Error::Denied),
            }
        };
        let preflight = (|| {
            ledger.reserve(i, &target, &sent)?;
            let verified = self.begin(ws, i, stop)?;
            if let Some(id) = remote {
                let old = self.get(&target, stop)?;
                if post.prior != Some(digest(&validate(&old, id)?)) {
                    return Err(Error::Ambiguous);
                }
            }
            self.verify_repository(stop)?;
            self.verify(ws, i, stop)?;
            if !check && comment(ws, &verified, stop)? != subject {
                return Err(Error::Stale);
            }
            Ok(())
        })();
        if let Err(error) = preflight {
            // A rejected read is known not to have mutated the target.
            // Leave post-send failures fenced for manual reconciliation.
            ledger.0.execute(
                "UPDATE posts SET pending=NULL WHERE slot=? AND pending=?",
                params![post.slot, i.op],
            )?;
            return Err(error);
        }
        self.next_write = Instant::now() + Duration::from_secs(1);
        let method = if remote.is_none() {
            Method::Post
        } else {
            Method::Patch
        };
        let reply = self
            .send(method, &target, Some(&sent), stop)
            .map_err(|_| Error::Unknown)?;
        let id = reply["id"].as_u64().ok_or(Error::Unknown)?;
        if remote.is_some_and(|v| v != id) || validate(&reply, id).ok().as_ref() != Some(&body) {
            return Err(Error::Unknown);
        }
        ledger
            .confirm(i, &post, id, &body)
            .map_err(|_| Error::Unknown)
    }
}
