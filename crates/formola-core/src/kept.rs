//! Text that lost its place. An owner's cut can remove an issue for good while
//! this device holds an edit of it that was never sent. Nothing can bring the
//! identity back, so the text stays here for the person who wrote it. Private
//! to this device like its personal views, and never part of a checkpoint.
use super::*;

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct Kept {
    pub(super) issue: String,
    key: String,
    title: String,
    /// Set for the text of a comment. Otherwise this is the issue's own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comment: Option<String>,
    body: String,
}

impl State {
    fn lacks(&self, c: &Change) -> bool {
        if c.kind == "issue" {
            return self.retired_issue(&c.id);
        }
        c.kind == "comment"
            && (self.retired_issue(&c.issue)
                || self.retired.contains_key(&c.id)
                || self
                    .comments
                    .get(&c.id)
                    .is_some_and(|r| !r.fields.contains_key("content")))
    }

    /// A cut already took what this edit is about. It can never be sent.
    pub fn vanished(&self, e: &DomainEvent) -> bool {
        e.changes.first().is_some_and(|main| self.lacks(main))
            || e.changes
                .iter()
                .any(|c| c.kind == "comment" && self.lacks(c))
    }

    /// Call on the local state before it adopts `cut`, with every edit that was
    /// never sent, in order. Whatever text the cut has no place for is kept.
    pub fn salvage(&mut self, cut: &State, unsent: &[String]) -> Result<()> {
        let mut lost = Vec::<(&str, &str)>::new();
        for op in unsent {
            let e = self.events.get(op).ok_or(INVALID)?;
            check(e.device == self.device)?;
            // Taking something away or reacting to it leaves no text behind.
            if matches!(
                e.method.as_str(),
                "issue.delete" | "comment.delete" | "comment.react"
            ) {
                continue;
            }
            // The other issues of a move only make room for the one that moves.
            let own = match e.method.as_str() {
                "plan.move" => 1,
                _ => e.changes.len(),
            };
            for c in e.changes[..own].iter().filter(|c| cut.lacks(c)) {
                let target = (c.kind.as_str(), c.id.as_str());
                if !lost.contains(&target) {
                    lost.push(target);
                }
            }
        }
        // Where versions compete, this person's own is the one that got lost.
        let own = unsent.iter().collect::<BTreeSet<_>>();
        let version = |r: &'_ Record, field: &str| {
            let tags = r.fields.get(field);
            tags.and_then(|tags| tags.iter().find(|(op, _)| own.contains(op)))
                .map_or_else(|| r.value(field).clone(), |(_, v)| v.clone())
        };
        let mut kept = Vec::new();
        for (kind, id) in lost {
            // What this person deleted themselves is not missed.
            let Some(r) = self.lookup(kind, id).filter(|r| r.live()) else {
                continue;
            };
            let parent = if kind == "issue" { id } else { &r.issue };
            let Some(issue) = self.issues.get(parent).filter(|r| r.live()) else {
                continue;
            };
            let body = match kind {
                "issue" => version(r, "body"),
                _ => version(r, "content")["body"].take(),
            };
            kept.push(Kept {
                issue: issue.id.clone(),
                key: issue.key.clone(),
                title: version(issue, "title").as_str().ok_or(INVALID)?.into(),
                comment: (kind == "comment").then(|| id.into()),
                body: body.as_str().ok_or(INVALID)?.into(),
            });
        }
        self.kept.append(&mut kept);
        Ok(())
    }

    /// The kept texts from one position on, and after them `more` that a host
    /// holds elsewhere. As many as fit one reply, and at least one.
    fn kept_page(&self, from: usize, more: &[Value]) -> Result<Value> {
        let count = self.kept.len() + more.len();
        if from > count {
            return Err(RESET);
        }
        let own = self.kept.iter().map(|item| json!(item));
        let mut items = Vec::new();
        let mut bytes = 0;
        for row in own.chain(more.iter().cloned()).skip(from) {
            bytes += row.to_string().len() + 1;
            if bytes > 240 * 1024 && !items.is_empty() {
                break;
            }
            items.push(row);
        }
        let end = from + items.len();
        Ok(json!({"items":items,"next":(end < count).then_some(end)}))
    }

    /// The person copied the text of one issue elsewhere, or doesn't want it.
    pub(super) fn discard_kept(&mut self, issue: &str) -> Result<()> {
        let before = self.kept.len();
        self.kept.retain(|k| k.issue != issue);
        if self.kept.len() == before {
            return Err(ABSENT);
        }
        Ok(())
    }

    pub(super) fn check_kept(&self) -> Result<()> {
        check(
            self.kept
                .iter()
                .all(|k| valid_id(&k.issue) && k.comment.as_deref().is_none_or(valid_id)),
        )
    }
}

impl Segment {
    pub fn kept(&self, from: usize, more: &[Value]) -> Result<Value> {
        self.0.kept_page(from, more)
    }
    /// The one row to store. Nothing a cursor or a receipt refers to changes.
    pub fn discard_kept(&mut self, issue: &str) -> Result<StorageRow> {
        self.0.discard_kept(issue)?;
        self.0.metadata()
    }
}
