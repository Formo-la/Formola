//! DATA-09. Keep one instance per issue and editing session in a trusted
//! caller. Hosts can persist a private checkpoint. No timers, I/O or dispatch.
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
    session: Option<String>,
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
    session: Option<String>,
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
            session: None,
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
        let session = s.input.session.clone();
        let adjacent = self.group.take().filter(|g| {
            g.field == field
                && g.session == session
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
            session,
            issue: self.issue.clone(),
            incarnation: self.incarnation.clone(),
            revision,
        }))
    }
}

/// Bounds private recovery independently of the workspace or its history.
pub const MAX_CHECKPOINT: usize = 512 * 1024;
pub const MAX_DRAFTS: usize = 64;
const CORRUPT: Error = Error("storage");
const FIELDS: [Field; 2] = [Field::Title, Field::Body];

fn field(v: &Value) -> Result<Field> {
    match text(v, "field")? {
        "title" => Ok(Field::Title),
        "body" => Ok(Field::Body),
        _ => Err(INVALID),
    }
}

fn decimal(v: &Value, key: &str) -> Result<u64> {
    let s = text(v, key)?;
    let n = s.parse::<u64>().map_err(|_| INVALID)?;
    check(n.to_string() == s)?;
    Ok(n)
}

fn entry(input: &Input) -> Value {
    json!({"text":input.text, "composing":input.composing,
           "editedAt":input.edited_at.to_string(),"session":input.session})
}

impl Draft {
    fn enqueue(&mut self, field: Field, v: &Value) -> Result<()> {
        let session = match v.get("session") {
            None | Some(Value::Null) => None,
            _ => Some(id(v, "session")?.to_owned()),
        };
        self.input(
            field,
            text(v, "text")?,
            v["composing"].as_bool().ok_or(INVALID)?,
            decimal(v, "editedAt")?,
        )?;
        self.queued[field as usize].as_mut().ok_or(INVALID)?.session = session;
        Ok(())
    }

    fn group_value(&self) -> Option<Value> {
        self.group.as_ref().and_then(|g| g.session.as_ref().map(|session|
            json!({"field":g.field.key(),"before":g.before,"after":g.after,
                   "op":g.last_op.as_str(),"sequence":g.last_sequence.to_string(),"session":session})
        ))
    }

    // A pending command is reconstructed through submit. A file cannot inject
    // arbitrary operation parameters, an actor, or a new method into recovery.
    fn checkpoint(&self, generation: &str, owner: &Value) -> Result<Vec<u8>> {
        let queued = self.queued.each_ref().map(|v| v.as_ref().map(entry));
        let sent = self.sent.as_ref().map(|s|
            json!({"field":s.field.key(),"input":entry(&s.input),"op":s.params["op"],"escaped":s.escaped}));
        let mut out = vec![0u8; 32];
        serde_json::to_writer(
            &mut out,
            &json!({"v":1, "owner":owner,"issue":self.issue.as_str(),
             "generation":generation,"base":self.revision.as_str(),"confirmed":self.confirmed,
             "disputed":self.disputed,"queued":queued,"sent":sent,"group":self.group_value()}),
        )
        .map_err(|_| INVALID)?;
        if out.len() > MAX_CHECKPOINT {
            return Err(LIMIT);
        }
        let (checksum, data) = out.split_at_mut(32);
        checksum.copy_from_slice(&Sha256::digest(data));
        Ok(out)
    }

    fn checkpoint_row(bytes: &[u8]) -> Result<Value> {
        if bytes.len() > MAX_CHECKPOINT {
            return Err(CORRUPT);
        }
        let (checksum, data) = bytes.split_at_checked(32).ok_or(CORRUPT)?;
        if Sha256::digest(data).as_slice() != checksum {
            return Err(CORRUPT);
        }
        let row: Value = serde_json::from_slice(data).map_err(|_| CORRUPT)?;
        if row["v"] != 1 {
            return Err(Error("incompatible"));
        }
        Ok(row)
    }

    fn recover(bytes: &[u8], row: &Value, owner: &Value, issue: &str) -> Result<(Self, Value)> {
        if row["owner"] != *owner || row["issue"] != issue {
            return Err(DENIED);
        }
        let draft = Self::restore(row).map_err(|_| CORRUPT)?;
        let generation = id(row, "generation").map_err(|_| CORRUPT)?;
        if draft.checkpoint(generation, owner)? != bytes {
            return Err(CORRUPT);
        }
        Ok((draft, row["generation"].clone()))
    }

    fn restore(row: &Value) -> Result<Self> {
        let mut result = Self {
            incarnation: Incarnation::parse(id(&row["owner"], "incarnation")?)?,
            issue: IssueId::parse(id(row, "issue")?)?,
            revision: Revision::parse(id(row, "base")?)?,
            confirmed: [
                row["confirmed"][0].as_str().ok_or(INVALID)?.into(),
                body(row["confirmed"][1].as_str().ok_or(INVALID)?)?,
            ],
            disputed: [
                row["disputed"][0].as_bool().ok_or(INVALID)?,
                row["disputed"][1].as_bool().ok_or(INVALID)?,
            ],
            queued: [None, None],
            sent: None,
            group: None,
        };
        title(&result.confirmed[0], 240)?;
        let s = &row["sent"];
        if !s.is_null() {
            let target = field(s)?;
            result.enqueue(target, &s["input"])?;
            result.submit(target, Trigger::Blur, &OperationId::parse(id(s, "op")?)?)?;
            if s["escaped"].as_bool().ok_or(INVALID)? {
                result.escape(target);
            }
        }
        for f in FIELDS {
            let v = &row["queued"][f as usize];
            if !v.is_null() {
                result.enqueue(f, v)?;
            }
        }
        let g = &row["group"];
        if !g.is_null() {
            let target = field(g)?;
            let before = text(g, "before")?;
            match target {
                Field::Title => title(before, 240)?,
                Field::Body => check(body(before)? == before)?,
            }
            let sequence = decimal(g, "sequence")?;
            check(sequence > 0)?;
            result.group = Some(EditGroup {
                issue: result.issue.clone(),
                incarnation: result.incarnation.clone(),
                revision: result.revision.clone(),
                field: target,
                before: before.into(),
                after: result.confirmed[target as usize].clone(),
                last_sequence: sequence,
                last_op: OperationId::parse(id(g, "op")?)?,
                session: Some(id(g, "session")?.to_owned()),
            });
        }
        Ok(result)
    }

    fn view(&self, generation: &Value) -> Result<Value> {
        let composing: Vec<_> = FIELDS
            .iter()
            .filter(|f| {
                self.queued[**f as usize]
                    .as_ref()
                    .is_some_and(|v| v.composing)
            })
            .map(|f| f.key())
            .collect();
        let mut result = json!({"generation":generation,"draft":{
            "base":self.revision.as_str(), "title":self.text(Field::Title),
            "body":self.text(Field::Body), "composing":composing,
            "pending":self.pending(), "settled":self.settled()}});
        if let Some(group) = self.group_value() {
            result["draft"]["group"] = group;
        }
        // Leave room for the command envelope and for receipt/group growth
        // on the next acknowledgement even if more input arrived meanwhile.
        let limit = if self.sent.is_some() {
            196 * 1024
        } else {
            255 * 1024
        };
        if result.to_string().len() > limit {
            return Err(LIMIT);
        }
        Ok(result)
    }
}

/// Trusted host inputs. Identity comes from the local workspace, never the
/// draft command. Supply the current issue for the first input, and the
/// checksummed receipt row (if any) for submit, acknowledge and rejected.
pub struct Evidence<'a> {
    pub owner: &'a Value,
    pub issue: &'a Value,
    pub receipt: Option<&'a [u8]>,
}

impl Evidence<'_> {
    fn confirmed(&self, draft: &Draft, op: &OperationId) -> Result<Option<Value>> {
        let pending = draft.pending().ok_or(ABSENT)?;
        if pending["op"] != op.as_str() {
            return Err(STALE);
        }
        let Some(bytes) = self.receipt else {
            return Ok(None);
        };
        let r: Receipt = serde_json::from_slice(bytes).map_err(|_| CORRUPT)?;
        let mut value = r.response();
        if value["op"] != op.as_str() {
            return Err(CORRUPT);
        }
        if r.actor != self.owner["person"]
            || r.source != "person"
            || r.fingerprint != fingerprint("issue.update", pending)?
        {
            return Ok(None);
        }
        value["durability"] = json!("local");
        Ok(Some(value))
    }
}

/// A pure transition. Install the optional checkpoint atomically before
/// reporting the view. Empty checkpoint means explicit removal. No method in
/// this module writes workspace records or dispatches a pending command.
pub fn transition(
    request: &Value,
    previous: Option<&[u8]>,
    fresh: &str,
    evidence: Evidence<'_>,
) -> Result<(Value, Option<Vec<u8>>)> {
    if request["v"] != 1 {
        return Err(Error("incompatible"));
    }
    let action = text(request, "action")?;
    closed(
        request,
        match action {
            "read" => "v incarnation issue action",
            "input" => {
                "v incarnation issue action generation base field text composing editedAt session"
            }
            "submit" => "v incarnation issue action generation field trigger now op",
            "escape" => "v incarnation issue action generation field",
            "discard" => "v incarnation issue action generation",
            "rejected" | "acknowledge" => "v incarnation issue action generation op",
            _ => return Err(INVALID),
        },
    )?;
    let owner = evidence.owner;
    let incarnation = id(owner, "incarnation")?;
    if id(request, "incarnation")? != incarnation {
        return Err(STALE);
    }
    let owner = json!({"workspace":id(owner,"workspace")?,"person":id(owner,"person")?,
                       "device":id(owner,"device")?,"incarnation":incarnation});
    let issue = id(request, "issue")?;
    let empty = || json!({"generation":null,"draft":null});
    let (mut draft, generation) = match previous {
        Some(data) => Draft::recover(data, &Draft::checkpoint_row(data)?, &owner, issue)?,
        None if action == "read" => return Ok((empty(), None)),
        None if action == "input" && request.get("generation") == Some(&Value::Null) => {
            if evidence.issue["issue"] != issue {
                return Err(STALE);
            }
            (
                Draft::open(Incarnation::parse(incarnation)?, evidence.issue)?,
                Value::Null,
            )
        }
        None => return Err(STALE),
    };
    if action == "read" {
        return Ok((draft.view(&generation)?, None));
    }
    if request.get("generation") != Some(&generation) {
        return Err(STALE);
    }
    check(valid_id(fresh) && generation != fresh)?;
    match action {
        "input" => {
            if id(request, "base")? != draft.revision.as_str() {
                return Err(STALE);
            }
            draft.enqueue(field(request)?, request)?;
        }
        "escape" => draft.escape(field(request)?),
        "discard" => {
            if draft.pending().is_some() {
                return Err(CONFLICT);
            }
            return Ok((empty(), Some(Vec::new())));
        }
        "submit" => {
            let now = decimal(request, "now")?;
            let trigger = match text(request, "trigger")? {
                "blur" => Trigger::Blur,
                "enter" => Trigger::Enter,
                "close" => Trigger::Close,
                "pause" => Trigger::Pause(now),
                _ => return Err(INVALID),
            };
            let op = OperationId::parse(id(request, "op")?)?;
            let target = field(request)?;
            if draft.pending().is_some() {
                return Ok((draft.view(&generation)?, None));
            }
            if evidence.receipt.is_some() {
                return Err(Error("op_reused"));
            }
            draft.submit(target, trigger, &op)?;
        }
        "acknowledge" | "rejected" => {
            let op = OperationId::parse(id(request, "op")?)?;
            let receipt = evidence.confirmed(&draft, &op)?;
            if action == "acknowledge" {
                draft.acknowledge(&receipt.ok_or(ABSENT)?)?;
            } else {
                if receipt.is_some() {
                    return Err(CONFLICT);
                }
                draft.rejected(&op)?;
            }
        }
        _ => return Err(INVALID),
    }
    Ok((
        draft.view(&json!(fresh))?,
        Some(draft.checkpoint(fresh, &owner)?),
    ))
}

/// Permit removal of a checked sample only when every attached draft is
/// settled. Do not expose any private text to the removal caller.
pub fn settled_draft(
    bytes: &[u8],
    workspace: &str,
    incarnation: &str,
    issue: &str,
) -> Result<bool> {
    let row = Draft::checkpoint_row(bytes)?;
    let owner = &row["owner"];
    closed(owner, "workspace incarnation person device")?;
    id(owner, "person")?;
    id(owner, "device")?;
    if id(owner, "workspace")? != workspace || id(owner, "incarnation")? != incarnation {
        return Err(DENIED);
    }
    Ok(Draft::recover(bytes, &row, owner, issue)?.0.settled())
}
