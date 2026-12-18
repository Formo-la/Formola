//! DATA-09. Keep one instance per issue and editing session in a trusted
//! caller. No timers, persistence, clipboard or implicit write dispatch.
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Field {
    Title,
    Body,
}
impl Field {
    fn key(self) -> &'static str {
        match self {
            Self::Title => "title",
            Self::Body => "body",
        }
    }
}

/// The host owns focus events, composition and the monotonic millisecond clock.
#[derive(Clone, Copy)]
pub enum Trigger {
    Blur,
    Enter,
    Close,
    Pause(u64),
}

struct Input {
    text: String,
    composing: bool,
    edited_at: u64,
}

struct Submission {
    field: Field,
    input: Input,
    params: Value,
    escaped: bool,
}

/// One display group. An issue.update always has one change at ordinal zero.
/// Individual durable writes remain available through changes.list.
pub struct EditGroup {
    pub field: Field,
    pub before: String,
    pub after: String,
    pub last_sequence: u64,
    pub last_op: OperationId,
    revision: Revision,
    issue: IssueId,
    incarnation: Incarnation,
}

impl EditGroup {
    /// Parameters for a new revision-checked issue.update under current rights.
    pub fn inverse(&self, op: &OperationId) -> Value {
        json!({"issue":self.issue.as_str(),"incarnation":self.incarnation.as_str(),
               "op":op.as_str(),"expected":self.revision.as_str(),
               "patch":{self.field.key():self.before}})
    }
}

/// Keeps a single write in flight. Use a fresh session after navigation,
/// external changes or conflict review. Preserve unsaved input for comparison.
pub struct Draft {
    incarnation: Incarnation,
    issue: IssueId,
    revision: Revision,
    confirmed: [String; 2],
    disputed: [bool; 2],
    queued: [Option<Input>; 2],
    sent: Option<Submission>,
    group: Option<EditGroup>,
}

impl Draft {
    /// Pass verified issue.get data from this incarnation.
    pub fn open(incarnation: Incarnation, row: &Value) -> Result<Self> {
        if row["life"] != "live" {
            return Err(ABSENT);
        }
        let conflicts = row["conflicts"].as_array().ok_or(INVALID)?;
        let name = text(row, "title")?;
        title(name, 240)?;
        Ok(Self {
            incarnation,
            issue: IssueId::parse(text(row, "issue")?)?,
            revision: Revision::parse(text(row, "revision")?)?,
            confirmed: [name.into(), body(text(row, "body")?)?],
            disputed: ["title", "body"].map(|field| conflicts.iter().any(|k| k == field)),
            queued: [None, None],
            sent: None,
            group: None,
        })
    }

    /// Retain invalid drafts too. On limit, the caller still owns the input.
    pub fn input(
        &mut self,
        field: Field,
        text: &str,
        composing: bool,
        edited_at: u64,
    ) -> Result<()> {
        if text.len() > 256 * 1024 {
            return Err(LIMIT);
        }
        self.queued[field as usize] = Some(Input {
            text: text.into(),
            composing,
            edited_at,
        });
        Ok(())
    }

    pub fn text(&self, field: Field) -> &str {
        let i = field as usize;
        self.queued[i]
            .as_ref()
            .or_else(|| {
                self.sent
                    .as_ref()
                    .filter(|s| s.field == field && !s.escaped)
                    .map(|s| &s.input)
            })
            .map_or(&self.confirmed[i], |v| &v.text)
    }

    pub fn escape(&mut self, field: Field) {
        self.queued[field as usize] = None;
        if let Some(s) = &mut self.sent
            && s.field == field
        {
            s.escaped = true;
        }
    }

    /// Block controlled close until confirmed or deliberately discarded.
    pub fn settled(&self) -> bool {
        self.sent.is_none() && self.queued.iter().all(Option::is_none)
    }

    /// Return issue.update parameters once. Keep the operation and intent
    /// together across transport loss. A simultaneous trigger sends nothing.
    pub fn submit(
        &mut self,
        field: Field,
        trigger: Trigger,
        op: &OperationId,
    ) -> Result<Option<&Value>> {
        let i = field as usize;
        let Some(draft) = &self.queued[i] else {
            return Ok(None);
        };
        if self.sent.is_some()
            || draft.composing
            || matches!(trigger, Trigger::Enter if field != Field::Title)
            || matches!(trigger, Trigger::Pause(now) if now.saturating_sub(draft.edited_at) < 2000)
        {
            return Ok(None);
        }
        if self.disputed[i] {
            return Err(CONFLICT);
        }
        let value = match field {
            Field::Title => {
                title(&draft.text, 240)?;
                draft.text.clone()
            }
            Field::Body => body(&draft.text)?,
        };
        let input = self.queued[i].take().ok_or(INVALID)?;
        if value == self.confirmed[i] {
            return Ok(None);
        }
        let params = json!({"issue":self.issue.as_str(),"incarnation":self.incarnation.as_str(),
                           "op":op.as_str(),"expected":self.revision.as_str(),"patch":{field.key():value}});
        self.sent = Some(Submission {
            field,
            input,
            params,
            escaped: false,
        });
        Ok(self.pending())
    }

    /// An unknown outcome leaves this identity pending. Reconcile with
    /// operation.get before attempting another write.
    pub fn pending(&self) -> Option<&Value> {
        self.sent.as_ref().map(|s| &s.params)
    }

    /// Only call on an unchanged outcome. A stale draft needs explicit review.
    pub fn rejected(&mut self, op: &OperationId) -> Result<()> {
        let s = self.sent.as_ref().ok_or(ABSENT)?;
        if s.params["op"] != op.as_str() {
            return Err(STALE);
        }
        let s = self.sent.take().ok_or(ABSENT)?;
        if !s.escaped {
            self.queued[s.field as usize].get_or_insert(s.input);
        }
        self.group = None;
        Ok(())
    }

    /// Supply the durable receipt obtained through the trusted host. An
    /// unrecognized or malformed reply cannot consume a pending edit.
    pub fn acknowledge(&mut self, receipt: &Value) -> Result<&EditGroup> {
        let s = self.sent.as_ref().ok_or(ABSENT)?;
        if receipt["op"] != s.params["op"] || receipt["issue"] != self.issue.as_str() {
            return Err(STALE);
        }
        let field = s.field;
        let key = field.key();
        let revision = Revision::parse(text(receipt, "revision")?)?;
        let sequence = text(receipt, "sequence")?
            .parse::<u64>()
            .map_err(|_| INVALID)?;
        check(
            receipt["durability"] == "local"
                && receipt["changed"] == json!([key])
                && sequence > 0
                && sequence.to_string() == text(receipt, "sequence")?
                && revision != self.revision,
        )?;
        let op = OperationId::parse(text(receipt, "op")?)?;
        let after = text(&s.params["patch"], key)?.to_owned();
        let before = std::mem::replace(&mut self.confirmed[field as usize], after.clone());
        let adjacent = self.group.take().filter(|g| {
            g.field == field
                && g.last_sequence.checked_add(1) == Some(sequence)
                && g.revision == self.revision
        });
        self.revision = revision.clone();
        self.sent = None;
        Ok(self.group.insert(EditGroup {
            before: adjacent.map_or(before, |g| g.before),
            after,
            field,
            last_sequence: sequence,
            last_op: op,
            issue: self.issue.clone(),
            incarnation: self.incarnation.clone(),
            revision,
        }))
    }
}
