//! DATA-09. Keep one instance per issue and editing session in a trusted
//! caller. Hosts can persist a private checkpoint. No timers, I/O or dispatch.
use super::*;
use std::borrow::Cow;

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

/// What stands in a field: a text, and where versions of it compete, the digest
/// that issue.get gives of exactly these. Otherwise false.
#[derive(Clone)]
struct Standing {
    text: String,
    disputed: Value,
}
impl Standing {
    /// Whether somebody who saw that has seen all of this.
    fn known(&self, seen: &Standing) -> bool {
        if self.disputed == false {
            self.text == seen.text
        } else {
            self.disputed == seen.disputed
        }
    }
}

struct Input {
    text: String,
    composing: bool,
    edited_at: u64,
    session: Option<String>,
    /// What its writer saw in the field, once something else stands there.
    /// Without it, this text goes on from what the draft has beneath it.
    over: Option<Standing>,
}

struct Submission {
    field: Field,
    input: Input,
    params: Value,
    escaped: bool,
}

/// Text for the discussion that isn't sent yet: a new comment, or the change of
/// an existing one by its author. Sending it is a command of the host's own.
struct Note {
    text: String,
    /// What its writer saw in the comment they change. A new one has none.
    over: Option<Standing>,
    /// What they last asked to save there. If that answer gets lost, the comment
    /// may say this already, and nobody else wrote it.
    asked: Option<String>,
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

/// Keeps every text somebody typed and a single write in flight. A text waits
/// for a choice, and is never saved, once another one stands where it was
/// written. Use a fresh session after navigation or conflict review.
pub struct Draft {
    incarnation: Incarnation,
    issue: IssueId,
    revision: Revision,
    confirmed: [Standing; 2],
    queued: [Option<Input>; 2],
    sent: Option<Submission>,
    /// By the identity of the comment, also of one that isn't sent yet. So
    /// whoever sends it a second time can't post it twice.
    notes: BTreeMap<String, Note>,
    group: Option<EditGroup>,
    ranges: Vec<Value>,
}

impl Draft {
    /// Pass verified issue.get data from this incarnation.
    pub fn open(incarnation: Incarnation, row: &Value) -> Result<Self> {
        if row["life"] != "live" {
            return Err(ABSENT);
        }
        Self::at(incarnation, row)
    }

    /// Someone may have moved the issue to Trash. What is typed meanwhile stays.
    fn at(incarnation: Incarnation, row: &Value) -> Result<Self> {
        let conflicts = row["conflicts"].as_array().ok_or(INVALID)?;
        let name = text(row, "title")?;
        title(name, 240)?;
        let stands = |field: &str, text: String| {
            let disputed = conflicts.iter().any(|k| k == field);
            let disputed = if disputed {
                json!(super::text(&row["observed"], field)?)
            } else {
                json!(false)
            };
            Ok(Standing { text, disputed })
        };
        Ok(Self {
            incarnation,
            issue: IssueId::parse(text(row, "issue")?)?,
            revision: Revision::parse(text(row, "revision")?)?,
            confirmed: [
                stands("title", name.into())?,
                stands("body", body(text(row, "body")?)?)?,
            ],
            queued: [None, None],
            sent: None,
            notes: BTreeMap::new(),
            group: None,
            ranges: Vec::new(),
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
        let queued = &mut self.queued[field as usize];
        let over = queued.take().and_then(|input| input.over);
        *queued = Some(Input {
            text: text.into(),
            composing,
            edited_at,
            session: None,
            over,
        });
        Ok(())
    }

    /// Go on from the issue as it is now, except while a save is open. Other
    /// changes to it don't matter. A text that waits here keeps in mind what
    /// its writer saw, so it never replaces anything else by itself.
    fn follow(&mut self, row: &Value) -> Result<()> {
        if self.sent.is_some() || row.is_null() {
            return Ok(());
        }
        if row["issue"] != self.issue.as_str() {
            return Err(STALE);
        }
        let now = Self::at(self.incarnation.clone(), row)?;
        for (i, input) in self.queued.iter_mut().enumerate() {
            if let Some(input) = input {
                let saw = input.over.take();
                let saw = saw.unwrap_or_else(|| self.confirmed[i].clone());
                input.over = (!now.confirmed[i].known(&saw)).then_some(saw);
            }
        }
        if now.revision != self.revision {
            self.group = None;
        }
        self.revision = now.revision;
        self.confirmed = now.confirmed;
        Ok(())
    }

    /// The save of a field that is still open. Later text goes on from it.
    fn open_save(&self, field: Field) -> Option<&Input> {
        let sent = self.sent.as_ref();
        sent.filter(|s| s.field == field && !s.escaped)
            .map(|s| &s.input)
    }

    fn waits(&self, field: Field) -> bool {
        self.queued[field as usize].is_some() || self.open_save(field).is_some()
    }

    /// Something else stands where the text that waits here was written.
    pub fn stale(&self, field: Field) -> bool {
        self.queued[field as usize]
            .as_ref()
            .is_some_and(|input| input.over.is_some())
    }

    pub fn text(&self, field: Field) -> &str {
        let i = field as usize;
        self.queued[i]
            .as_ref()
            .or_else(|| self.open_save(field))
            .map_or(&self.confirmed[i].text, |v| &v.text)
    }

    pub fn escape(&mut self, field: Field) {
        self.queued[field as usize] = None;
        if let Some(s) = &mut self.sent
            && s.field == field
        {
            s.escaped = true;
        }
    }

    /// Whether a text of the issue itself waits, or a save of it is open.
    fn unsaved(&self) -> bool {
        self.sent.is_some() || self.queued.iter().any(Option::is_some)
    }

    /// Block controlled close until confirmed or deliberately discarded.
    pub fn settled(&self) -> bool {
        !self.unsaved() && self.notes.is_empty()
    }

    /// Return issue.update parameters once. Keep the operation and intent
    /// together across transport loss. A simultaneous trigger sends nothing,
    /// and neither does a text that needs a choice first.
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
        let value = match field {
            Field::Title => {
                title(&draft.text, 240)?;
                draft.text.clone()
            }
            Field::Body => body(&draft.text)?,
        };
        // Whoever typed what is there already has nothing to choose either.
        if value == self.confirmed[i].text {
            self.queued[i] = None;
            return Ok(None);
        }
        if self.stale(field) {
            return Ok(None);
        }
        if self.confirmed[i].disputed != false {
            return Err(CONFLICT);
        }
        let input = self.queued[i].take().ok_or(INVALID)?;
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
        let stands = &mut self.confirmed[field as usize];
        let before = std::mem::replace(&mut stands.text, after.clone());
        let session = s.input.session.clone();
        let adjacent = self.group.take().filter(|g| {
            g.field == field
                && g.session == session
                && g.last_sequence.checked_add(1) == Some(sequence)
                && g.revision == self.revision
        });
        if let Some(session) = &session {
            let mut range = json!({"field":key,"session":session,"sequence":sequence.to_string(),
                "op":op.as_str(),"firstOp":op.as_str(),"firstSequence":sequence.to_string()});
            if let Some(previous) = &adjacent
                && self
                    .ranges
                    .last()
                    .is_some_and(|v| v["op"] == previous.last_op.as_str())
            {
                let old = self.ranges.pop().ok_or(CORRUPT)?;
                range["firstOp"] = old["firstOp"].clone();
                range["firstSequence"] = old["firstSequence"].clone();
            }
            if self.ranges.len() == 100 {
                self.ranges.remove(0);
            }
            self.ranges.push(range);
        }
        self.revision = revision.clone();
        self.sent = None;
        if let Some(input) = &mut self.queued[field as usize] {
            let stands = &self.confirmed[field as usize];
            input.over.take_if(|over| stands.known(over));
        }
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

/// Which versions compete, as a digest, or false. Earlier builds noted only that
/// some do. That equals no digest, so whoever wrote over them gets to choose.
fn known(disputed: Value) -> Result<Value> {
    check(disputed.is_boolean() || disputed.is_string())?;
    Ok(disputed)
}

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

/// Add what a writer saw, if anything stood there, to the text they wrote.
fn seen(mut entry: Value, over: Option<&Standing>) -> Value {
    if let Some(over) = over {
        entry["over"] = json!(over.text);
        if over.disputed != false {
            entry["observed"] = over.disputed.clone();
        }
    }
    entry
}

fn entry(input: &Input) -> Value {
    let entry = json!({"text":input.text, "composing":input.composing,
           "editedAt":input.edited_at.to_string(),"session":input.session});
    seen(entry, input.over.as_ref())
}

impl Draft {
    /// Keep the text of one comment. The same as what stands there is none.
    fn note(&mut self, v: &Value) -> Result<()> {
        let comment = id(v, "comment")?;
        let written = text(v, "text")?;
        // Either is something the comment has said, or may say by now.
        let said = |key| {
            let said = v.get(key).map(|_| text(v, key)).transpose()?;
            check(said.is_none_or(|said| body(said).is_ok_and(|b| b == said)))?;
            Ok(said)
        };
        let (over, asked) = (said("over")?, said("asked")?);
        let observed = v.get("observed");
        check(observed.is_none_or(Value::is_string))?;
        check(over.is_some() || asked.is_none() && observed.is_none())?;
        if asked.is_none() && written == over.unwrap_or_default() {
            self.notes.remove(comment);
        } else {
            let note = Note {
                text: written.into(),
                over: over.map(|over| Standing {
                    text: over.into(),
                    disputed: observed.cloned().unwrap_or(json!(false)),
                }),
                asked: asked.map(Into::into),
            };
            self.notes.insert(comment.into(), note);
        }
        Ok(())
    }

    fn note_values(&self) -> Vec<Value> {
        let value = |(id, note): (&String, &Note)| {
            let mut v = seen(json!({"comment":id,"text":note.text}), note.over.as_ref());
            if let Some(asked) = &note.asked {
                v["asked"] = json!(asked);
            }
            v
        };
        self.notes.iter().map(value).collect()
    }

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
        let saving = self.open_save(field).is_some();
        let i = field as usize;
        let input = self.queued[i].as_mut().ok_or(INVALID)?;
        input.session = session;
        if !saving && v.get("over").is_some() {
            let disputed = v.get("observed").cloned().unwrap_or(json!(false));
            let saw = Standing {
                text: text(v, "over")?.into(),
                disputed: known(disputed)?,
            };
            input.over = (!self.confirmed[i].known(&saw)).then_some(saw);
        }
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
        let mut record = json!({"v":1, "owner":owner,"issue":self.issue.as_str(),
             "generation":generation,"base":self.revision.as_str(),
             "confirmed":self.confirmed.each_ref().map(|v| &v.text),
             "disputed":self.confirmed.each_ref().map(|v| &v.disputed),
             "queued":queued,"sent":sent,"group":self.group_value()});
        if !self.ranges.is_empty() {
            record["ranges"] = json!(self.ranges);
        }
        if !self.notes.is_empty() {
            record["notes"] = json!(self.note_values());
        }
        Self::seal(&record)
    }

    /// What the history still needs once the text is gone. It can be empty.
    fn index(&self, owner: &Value) -> Result<Vec<u8>> {
        if self.ranges.is_empty() {
            return Ok(Vec::new());
        }
        Self::seal(&json!({"v":1,"owner":owner,"issue":self.issue.as_str(),"ranges":self.ranges}))
    }

    fn seal(record: &Value) -> Result<Vec<u8>> {
        let mut out = vec![0u8; 32];
        serde_json::to_writer(&mut out, record).map_err(|_| INVALID)?;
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
        let stands = |i: usize| {
            let disputed = known(row["disputed"][i].clone())?;
            let text = row["confirmed"][i].as_str().ok_or(INVALID)?.to_owned();
            Ok(Standing { text, disputed })
        };
        let mut result = Self {
            incarnation: Incarnation::parse(id(&row["owner"], "incarnation")?)?,
            issue: IssueId::parse(id(row, "issue")?)?,
            revision: Revision::parse(id(row, "base")?)?,
            confirmed: [stands(0)?, stands(1)?],
            queued: [None, None],
            sent: None,
            notes: BTreeMap::new(),
            group: None,
            ranges: Vec::new(),
        };
        title(&result.confirmed[0].text, 240)?;
        body(&result.confirmed[1].text)?;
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
                after: result.confirmed[target as usize].text.clone(),
                last_sequence: sequence,
                last_op: OperationId::parse(id(g, "op")?)?,
                session: Some(id(g, "session")?.to_owned()),
            });
        }
        result.ranges = Self::ranges(row)?;
        if let Some(notes) = row.get("notes") {
            for v in notes.as_array().ok_or(INVALID)? {
                closed(v, "comment text over observed asked")?;
                result.note(v)?;
            }
        }
        Ok(result)
    }

    fn ranges(row: &Value) -> Result<Vec<Value>> {
        let Some(ranges) = row.get("ranges") else {
            return Ok(Vec::new());
        };
        let values = ranges.as_array().ok_or(CORRUPT)?;
        check((1..=100).contains(&values.len()))?;
        let mut last = 0;
        for v in values {
            closed(v, "session field op sequence firstOp firstSequence")?;
            field(v)?;
            id(v, "session")?;
            let first = decimal(v, "firstSequence")?;
            let end = decimal(v, "sequence")?;
            check(
                first > last
                    && end >= first
                    && (first == end) == (id(v, "op")? == id(v, "firstOp")?),
            )?;
            last = end;
        }
        Ok(values.clone())
    }

    fn retained(data: &[u8], row: &Value, owner: &Value, issue: &str) -> Result<Vec<Value>> {
        closed(row, "v owner issue ranges")?;
        if row["owner"] != *owner || row["issue"] != issue {
            return Err(DENIED);
        }
        let ranges = Self::ranges(row)?;
        if ranges.is_empty() || Self::seal(row)? != data {
            return Err(CORRUPT);
        }
        Ok(ranges)
    }

    fn view(&self, generation: &Value) -> Result<Value> {
        let fields = |which: &dyn Fn(Field) -> bool| -> Vec<_> {
            let fields = FIELDS.into_iter().filter(|f| which(*f));
            fields.map(Field::key).collect()
        };
        let composing = |f| {
            let input: &Option<Input> = &self.queued[f as usize];
            input.as_ref().is_some_and(|v| v.composing)
        };
        let mut result = json!({"generation":generation,"draft":{
            "base":self.revision.as_str(), "title":self.text(Field::Title),
            "body":self.text(Field::Body), "unsaved":fields(&|f| self.waits(f)),
            "stale":fields(&|f| self.stale(f)), "composing":fields(&composing),
            "notes":self.note_values(), "pending":self.pending(), "settled":self.settled()}});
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
/// draft command. Supply the current issue when [`needs_issue`] says so, and the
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

/// Whether a command needs the issue as it is now: the first text, one that
/// says what it replaces in the issue, a save, and a read. Only a read goes on
/// without it, since typed text must be readable whatever happened to the rest.
pub fn needs_issue(request: &Value) -> bool {
    match request["action"].as_str() {
        Some("read" | "submit") => true,
        Some("input") => {
            request["generation"].is_null()
                || (request["field"] != "comment" && request.get("over").is_some())
        }
        _ => false,
    }
}

/// Supply this for the first text in an issue that is gone for good. Whoever
/// was typing there when it went still has that text, and it is kept as well.
pub fn remains(marker: &StorageRow) -> Result<Value> {
    Ok(
        json!({"issue":marker.id,"revision":marker.id,"title":marker.reservation_key()?,
              "body":"","life":"gone","conflicts":[]}),
    )
}

/// Whose text a checkpoint holds, from whatever a host knows about its copy.
fn identity(host: &Value) -> Result<Value> {
    Ok(
        json!({"workspace":id(host,"workspace")?,"person":id(host,"person")?,
              "device":id(host,"device")?,"incarnation":id(host,"incarnation")?}),
    )
}

/// A pure transition. Install the optional checkpoint atomically before
/// reporting the view. On discard, save only the returned nonempty range
/// index before removing the active checkpoint. No method in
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
    let comment = request["field"] == "comment";
    closed(
        request,
        match action {
            "read" => "v incarnation issue action",
            "input" if comment => {
                "v incarnation issue action generation over observed asked field comment text"
            }
            "input" => {
                "v incarnation issue action generation over observed field text composing editedAt session"
            }
            "submit" => "v incarnation issue action generation field trigger now op",
            "escape" if comment => "v incarnation issue action generation field comment",
            "escape" => "v incarnation issue action generation field",
            "discard" => "v incarnation issue action generation",
            "rejected" | "acknowledge" => "v incarnation issue action generation op",
            _ => return Err(INVALID),
        },
    )?;
    let owner = identity(evidence.owner)?;
    let incarnation = id(&owner, "incarnation")?;
    if id(request, "incarnation")? != incarnation {
        return Err(STALE);
    }
    let issue = id(request, "issue")?;
    let empty = || json!({"generation":null,"draft":null});
    let row = previous.map(Draft::checkpoint_row).transpose()?;
    let mut retained = Vec::new();
    let active = match (previous, row.as_ref()) {
        (Some(data), Some(row)) if row.get("generation").is_none() => {
            retained = Draft::retained(data, row, &owner, issue)?;
            None
        }
        (Some(data), Some(row)) => Some(Draft::recover(data, row, &owner, issue)?),
        _ => None,
    };
    let (mut draft, generation) = match active {
        Some(active) => active,
        None if action == "read" => return Ok((empty(), None)),
        None if action == "input" && request.get("generation") == Some(&Value::Null) => {
            if evidence.issue.is_null() {
                return Err(ABSENT);
            }
            if evidence.issue["issue"] != issue {
                return Err(STALE);
            }
            (
                Draft::at(Incarnation::parse(incarnation)?, evidence.issue)?,
                Value::Null,
            )
        }
        None => return Err(STALE),
    };
    if !retained.is_empty() {
        draft.ranges = retained;
    }
    if action == "read" {
        draft.follow(evidence.issue)?;
        return Ok((draft.view(&generation)?, None));
    }
    if request.get("generation") != Some(&generation) {
        return Err(STALE);
    }
    check(valid_id(fresh) && generation != fresh)?;
    match action {
        "input" if comment => draft.note(request)?,
        "input" => {
            let target = field(request)?;
            // Whoever starts to type in a field says what they saw there, and
            // which versions of it if some compete.
            check(request.get("over").is_some() || draft.waits(target))?;
            check(request.get("observed").is_none_or(Value::is_string))?;
            draft.follow(evidence.issue)?;
            draft.enqueue(target, request)?;
        }
        "escape" if comment => {
            draft.notes.remove(id(request, "comment")?);
        }
        "escape" => draft.escape(field(request)?),
        "discard" => {
            if draft.pending().is_some() {
                return Err(CONFLICT);
            }
            return Ok((empty(), Some(draft.index(&owner)?)));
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
            if evidence.issue["life"] != "live" {
                return Err(ABSENT);
            }
            draft.follow(evidence.issue)?;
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
    let next = draft.checkpoint(fresh, &owner)?;
    // Nobody installs an entry over the last good one that can't be read again.
    Draft::recover(&next, &Draft::checkpoint_row(&next)?, &owner, issue)?;
    Ok((draft.view(&json!(fresh))?, Some(next)))
}

/// The index to keep of an entry with nothing left to save, or None while there
/// is something. A host whose places are full lets go of these entries first.
pub fn finished(bytes: &[u8], owner: &Value, issue: &str) -> Result<Option<Vec<u8>>> {
    let row = Draft::checkpoint_row(bytes)?;
    let owner = identity(owner)?;
    let (draft, _) = Draft::recover(bytes, &row, &owner, issue)?;
    draft.settled().then(|| draft.index(&owner)).transpose()
}

/// What still waits in the entry of an issue that is gone for good, in the form
/// of other text that lost its place. The marker of the issue has its key.
pub fn stranded(bytes: &[u8], owner: &Value, marker: &StorageRow) -> Result<Vec<Value>> {
    let row = Draft::checkpoint_row(bytes)?;
    let (draft, _) = Draft::recover(bytes, &row, &identity(owner)?, &marker.id)?;
    let key = marker.reservation_key()?;
    let mut title = draft.text(Field::Title);
    if title.trim().is_empty() {
        title = &draft.confirmed[0].text;
    }
    let left = |body| json!({"issue":marker.id,"key":key,"title":title,"body":body});
    let own = draft.unsaved().then(|| left(draft.text(Field::Body)));
    let notes = draft.notes.iter().map(|(id, note)| {
        let mut row = left(&note.text);
        row["comment"] = json!(id);
        row
    });
    Ok(own.into_iter().chain(notes).collect())
}

/// The entry of a store the caller has checked. None when it holds only what
/// its history still needs.
pub fn attached(
    bytes: &[u8],
    workspace: &str,
    incarnation: &str,
    issue: &str,
) -> Result<Option<Draft>> {
    let row = Draft::checkpoint_row(bytes)?;
    let owner = &row["owner"];
    closed(owner, "workspace incarnation person device")?;
    id(owner, "person")?;
    id(owner, "device")?;
    if id(owner, "workspace")? != workspace || id(owner, "incarnation")? != incarnation {
        return Err(DENIED);
    }
    if row.get("generation").is_none() {
        Draft::retained(bytes, &row, owner, issue)?;
        return Ok(None);
    }
    Ok(Some(Draft::recover(bytes, &row, owner, issue)?.0))
}

/// Permit removal of a checked sample only when every attached draft is
/// settled. Do not expose any private text to the removal caller.
pub fn settled_draft(
    bytes: &[u8],
    workspace: &str,
    incarnation: &str,
    issue: &str,
) -> Result<bool> {
    let draft = attached(bytes, workspace, incarnation, issue)?;
    Ok(draft.is_none_or(|draft| draft.settled()))
}

impl Draft {
    /// Clear up a save whose answer was lost, from the receipt its operation has
    /// or doesn't have. Only for a host where a save keeps everyone else out
    /// until its receipt is there. One without a receipt never happened then,
    /// and its text waits again.
    pub fn settle(&mut self, owner: &Value, receipt: Option<&[u8]>) -> Result<()> {
        let Some(pending) = self.pending() else {
            return Ok(());
        };
        let op = OperationId::parse(id(pending, "op")?)?;
        let issue = &Value::Null;
        let evidence = Evidence {
            owner,
            issue,
            receipt,
        };
        match evidence.confirmed(self, &op)? {
            Some(receipt) => self.acknowledge(&receipt).map(drop),
            None => self.rejected(&op),
        }
    }

    /// The same waiting text for this person's next copy of the workspace, once
    /// nothing is unclear about it here. The events that say which edits belong
    /// together stay behind.
    pub fn carry(mut self, next: &Value, fresh: &str) -> Result<Vec<u8>> {
        if self.pending().is_some() {
            return Err(CONFLICT);
        }
        let next = identity(next)?;
        self.incarnation = Incarnation::parse(id(&next, "incarnation")?)?;
        self.ranges.clear();
        self.checkpoint(fresh, &next)
    }
}

// Both hosts use the same reverse cursor. Use absolute append positions so
// filtering by issue cannot stitch together nonadjacent transactions. A
// failed witness can resume immediately before the proposed end of a group.
type Previous<'a> = dyn FnMut(&str, usize) -> Result<Option<(usize, Cow<'a, History>)>> + 'a;
type Event<'a> = dyn FnMut(&str) -> Result<Option<Cow<'a, DomainEvent>>> + 'a;
struct Journal<'a> {
    previous: &'a mut Previous<'a>,
    event: &'a mut Event<'a>,
}

impl Segment {
    /// Review draft history from a single checked snapshot. Supply metadata
    /// and the issue in this segment. Return the last history row of this
    /// issue strictly before the supplied *absolute* row number (initially
    /// usize::MAX), or None at the start. Return original events by op.
    /// Check row digests before returning data. Do not convert I/O failures
    /// to absent witnesses. Neither callback may change the snapshot.
    pub fn draft_history(
        &self,
        context: &Context,
        command: &Value,
        checkpoint: Option<&[u8]>,
        mut previous: impl FnMut(usize) -> Result<Option<StorageRow>>,
        mut event: impl FnMut(&str) -> Result<Option<StorageRow>>,
    ) -> Result<Value> {
        let corrupt = Error::storage_error();
        self.0.review(
            context,
            command,
            checkpoint,
            Journal {
                previous: &mut |issue, before| {
                    let Some(r) = previous(before)? else {
                        return Ok(None);
                    };
                    let i: usize = r.id.parse().map_err(|_| corrupt)?;
                    let h: History = serde_json::from_slice(&r.data).map_err(|_| corrupt)?;
                    if r.kind != "history"
                        || i >= before
                        || r.id != format!("{i:020}")
                        || h.issue.as_deref() != Some(issue)
                        || !valid_id(&h.op)
                        || !valid_id(&h.revision)
                        || !h
                            .sequence
                            .parse::<u64>()
                            .is_ok_and(|n| (1..=self.0.head).contains(&n))
                    {
                        return Err(corrupt);
                    }
                    Ok(Some((i, Cow::Owned(h))))
                },
                event: &mut |op| {
                    let Some(r) = event(op)? else { return Ok(None) };
                    let e: DomainEvent = serde_json::from_slice(&r.data).map_err(|_| corrupt)?;
                    if r.kind != "event"
                        || r.id != op
                        || e.op != op
                        || e.workspace != self.0.workspace
                        || e.version != 2
                        || !is_write(&e.method)
                    {
                        return Err(corrupt);
                    }
                    Ok(Some(Cow::Owned(e)))
                },
            },
        )
    }
}

impl State {
    // A private range is a hint about editing intent only. Recheck every
    // position against local history and the original device's events. Hold
    // one entry at a time, even for a long run of adjacent edits.
    fn witnessed_group<'a>(
        &self,
        record: &Record,
        last: usize,
        range: &Value,
        journal: &mut Journal<'a>,
        mut h: Cow<'a, History>,
    ) -> Result<Option<(usize, Value)>> {
        let issue = record.id.as_str();
        let key = text(range, "field")?;
        let first = decimal(range, "firstSequence")?;
        let end = decimal(range, "sequence")?;
        let mut position = last;
        let mut group = range.clone();
        for sequence in (first..=end).rev() {
            if h.kind != "issue"
                || h.target != issue
                || h.issue.as_deref() != Some(issue)
                || h.actor != self.person
                || h.source != "person"
                || h.ordinal != "0"
                || h.changed.as_ref() != [key]
                || h.sequence != sequence.to_string()
                || (sequence == first && h.op != range["firstOp"])
            {
                return Ok(None);
            }
            let Some(e) = (journal.event)(&h.op)? else {
                return Ok(None);
            };
            if e.actor != self.person
                || e.device != self.device
                || e.source != "person"
                || e.method != "issue.update"
                || e.changes.len() != 1
                || e.changes[0].id != issue
                || e.changes[0].kind != "issue"
            {
                return Ok(None);
            }
            let change = &e.changes[0];
            let Some(value) = change.values.get(key).and_then(Value::as_str) else {
                return Ok(None);
            };
            // Only a single text update can belong to this range. Old
            // candidates can have been superseded. If the tag survives,
            // its value must still agree with the stored event.
            let survivor = record.fields.get(key).and_then(|tags| tags.get(&h.op));
            if change.key != record.key
                || change.values.len() != 2
                || change.values.get("life").and_then(Value::as_str) != Some("live")
                || survivor.is_some_and(|v| v != value)
                || (h.revision == record.revision
                    && (record.sequence != sequence || survivor.is_none()))
            {
                return Ok(None);
            }
            if sequence == end {
                group["after"] = json!(value);
            }
            if sequence == first {
                let Some(tags) = change.observed.get(key) else {
                    return Ok(None);
                };
                let mut before = None;
                for tag in tags {
                    let Some(source) = (journal.event)(tag)? else {
                        return Ok(None);
                    };
                    let Some(stored) = source
                        .changes
                        .iter()
                        .find(|c| c.kind == "issue" && c.id == issue && c.key == record.key)
                        .and_then(|c| c.values.get(key))
                        .and_then(Value::as_str)
                    else {
                        return Ok(None);
                    };
                    if before.as_deref().is_some_and(|v| v != stored) {
                        return Ok(None);
                    }
                    before.get_or_insert_with(|| stored.to_owned());
                }
                let Some(before) = before else {
                    return Ok(None);
                };
                group["before"] = Value::String(before);
                return Ok(Some((position, group)));
            }
            let Some((prev, entry)) = (journal.previous)(issue, position)? else {
                return Ok(None);
            };
            if prev + 1 != position {
                return Ok(None);
            }
            if !change
                .observed
                .get(key)
                .is_some_and(|tags| tags.as_ref() == [entry.op.as_str()])
            {
                return Ok(None);
            }
            (position, h) = (prev, entry);
        }
        Ok(None)
    }

    /// Local person-only display projection. No cursor, receipt or append
    /// position changes. Return the last 100 displayed entries. A selected
    /// last op requests its text even when the default byte budget is full.
    pub fn draft_history(
        &self,
        context: &Context,
        command: &Value,
        checkpoint: Option<&[u8]>,
    ) -> Result<Value> {
        self.review(
            context,
            command,
            checkpoint,
            Journal {
                previous: &mut |issue, before| {
                    Ok(self
                        .previous_change(issue, before)
                        .map(|i| (i, Cow::Borrowed(&self.history[i]))))
                },
                event: &mut |op| Ok(self.events.get(op).map(Cow::Borrowed)),
            },
        )
    }

    fn review(
        &self,
        context: &Context,
        command: &Value,
        checkpoint: Option<&[u8]>,
        mut journal: Journal<'_>,
    ) -> Result<Value> {
        self.authorize(context)?;
        if context.source != "person" {
            return Err(DENIED);
        }
        closed(command, "v action issue incarnation selected")?;
        check(command["action"] == "history" && command["v"] == 1)?;
        if id(command, "incarnation")? != self.incarnation {
            return Err(STALE);
        }
        let issue = id(command, "issue")?;
        let record = self.issues.get(issue).ok_or(ABSENT)?;
        if record.id != issue || record.sequence > self.head || !valid_id(&record.revision) {
            return Err(Error::storage_error());
        }
        if !record.live() || record.deleted() {
            return Err(ABSENT);
        }
        let selected = command
            .get("selected")
            .map(|_| id(command, "selected"))
            .transpose()?;
        let ranges = if let Some(data) = checkpoint {
            let row = Draft::checkpoint_row(data)?;
            let owner = json!({"workspace":self.workspace,"device":self.device,"person":self.person,"incarnation":self.incarnation});
            if row.get("generation").is_none() {
                Draft::retained(data, &row, &owner, issue)?
            } else {
                Draft::recover(data, &row, &owner, issue)?.0.ranges
            }
        } else {
            Vec::new()
        };
        let mut items = Vec::new();
        let mut truncated = false;
        let mut position = usize::MAX;
        let mut text_bytes = 0;
        while let Some((last, h)) = (journal.previous)(issue, position)? {
            if items.len() == 100 {
                truncated = true;
                break;
            }
            let mut item = json!(h.as_ref());
            position = last;
            if let Some(range) = ranges.iter().find(|v| v["op"] == h.op)
                && let Some((first, group)) =
                    self.witnessed_group(record, last, range, &mut journal, h)?
            {
                position = first;
                let len = group.to_string().len();
                item["group"] =
                    if selected.map_or(text_bytes + len <= 128 * 1024, |op| op == item["op"]) {
                        text_bytes += len;
                        group
                    } else {
                        range.clone()
                    };
            }
            items.push(item);
        }
        let result =
            json!({"generation":null,"draft":null,"history":{"items":items,"truncated":truncated}});
        if result.to_string().len() > 255 * 1024 {
            return Err(LIMIT);
        }
        Ok(result)
    }
}

/// Conservative hints for asynchronous storage. These only schedule reads.
/// Segment::draft_history independently validates ownership and every witness.
#[derive(Default)]
pub struct ReviewRanges(Vec<(u64, u64)>);

impl ReviewRanges {
    pub fn from_checkpoint(data: &[u8]) -> Result<Self> {
        let row = Draft::checkpoint_row(data)?;
        let mut ranges = Vec::new();
        for r in Draft::ranges(&row)? {
            ranges.push((decimal(&r, "firstSequence")?, decimal(&r, "sequence")?));
        }
        Ok(Self(ranges))
    }

    pub fn select(&self, row: &StorageRow, issue: &str) -> Result<(bool, Option<String>)> {
        check(row.kind == "history")?;
        let h: History = serde_json::from_slice(&row.data).map_err(|_| CORRUPT)?;
        if h.issue.as_deref() != Some(issue) {
            return Ok((false, None));
        }
        let n = h.sequence.parse::<u64>().map_err(|_| CORRUPT)?;
        let i = self.0.partition_point(|(_, last)| *last < n);
        let fetch = self.0.get(i).is_some_and(|(first, _)| *first <= n) && h.ordinal == "0";
        Ok((true, fetch.then_some(h.op)))
    }
}
