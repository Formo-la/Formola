//! Typed, synchronous Rust embedding. These operations lower to the same
//! command and query surface used by a durable host.
use super::*;

macro_rules! identifier {
 ($($name:ident),+) => { $(
  #[derive(Clone,PartialEq,Eq,PartialOrd,Ord,Hash)]
  pub struct $name(String);
  impl $name {
   pub fn parse(value:&str)->Result<Self>{
     check(valid_id(value))?;
     Ok(Self(value.to_owned()))
   }
   pub fn as_str(&self)->&str{&self.0}
  }
 )+ };
}
identifier!(IssueId, OperationId, Revision, Incarnation);

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Backlog,
    Todo,
    Progress,
    Review,
    Done,
    Canceled,
}
impl Status {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Backlog => "backlog",
            Self::Todo => "todo",
            Self::Progress => "progress",
            Self::Review => "review",
            Self::Done => "done",
            Self::Canceled => "canceled",
        }
    }
    fn parse(s: &str) -> Result<Self> {
        [
            Self::Backlog,
            Self::Todo,
            Self::Progress,
            Self::Review,
            Self::Done,
            Self::Canceled,
        ]
        .into_iter()
        .find(|value| value.as_str() == s)
        .ok_or(INVALID)
    }
}

/// An immutable view of one validated issue at a single local revision.
pub struct Issue {
    id: IssueId,
    revision: Revision,
    status: Status,
    title: String,
    key: String,
    provisional: bool,
    live: bool,
    deleted: bool,
}
impl Issue {
    pub fn id(&self) -> &IssueId {
        &self.id
    }
    pub fn revision(&self) -> &Revision {
        &self.revision
    }
    pub fn status(&self) -> Status {
        self.status
    }
    pub fn title(&self) -> &str {
        &self.title
    }
    pub fn key(&self) -> &str {
        &self.key
    }
    /// True if the displayed title, status or life has competing values.
    /// Compare alternatives through local v2 before resolving a conflict.
    pub fn provisional(&self) -> bool {
        self.provisional
    }
    /// Live and deleted can both be true for a disputed deletion.
    pub fn live(&self) -> bool {
        self.live
    }
    pub fn deleted(&self) -> bool {
        self.deleted
    }
}

/// A typed issue lookup by immutable ID.
pub struct Query(IssueId);
impl Query {
    pub fn issue(id: IssueId) -> Self {
        Self(id)
    }
    /// Address of the issue in the host's snapshot.
    pub fn issue_id(&self) -> &IssueId {
        &self.0
    }
    pub fn method(&self) -> &'static str {
        "issue.get"
    }
    pub fn parameters(&self) -> Value {
        json!({"issue":self.0.as_str()})
    }
}

/// Use `State::apply` for the full local v2 JSON vocabulary.
pub struct Command {
    method: &'static str,
    params: Value,
}
impl Command {
    /// Returns `invalid` for an invalid title. Existence and current authority
    /// are checked again when applying the decision.
    pub fn create(
        incarnation: &Incarnation,
        op: &OperationId,
        issue: &IssueId,
        name: &str,
    ) -> Result<Self> {
        title(name, 240)?;
        Ok(Self {
            method: "issue.create",
            params: json!({"incarnation":incarnation.as_str(),"op":op.as_str(),"issue":issue.as_str(),"fields":{"title":name}}),
        })
    }
    /// Preserve the exact revision read by the caller. A stale revision or
    /// disputed status requires an explicit comparison through local v2.
    pub fn set_status(
        incarnation: &Incarnation,
        op: &OperationId,
        issue: &Issue,
        status: Status,
    ) -> Self {
        Self {
            method: "issue.update",
            params: json!({"incarnation":incarnation.as_str(),"op":op.as_str(),"issue":issue.id().as_str(),"expected":issue.revision().as_str(),"patch":{"status":status.as_str()}}),
        }
    }
    pub fn method(&self) -> &'static str {
        self.method
    }
    pub fn parameters(&self) -> &Value {
        &self.params
    }
}

/// A provisional result with no durability or delivery claim.
pub struct Decision(Value);
impl Decision {
    pub fn result(&self) -> &Value {
        &self.0
    }
}
impl Segment {
    /// Typed lookup against a checked snapshot of the local metadata and
    /// target issue. No plan, discussion, or history projection is requested.
    pub fn read_issue(&self, ctx: &Context, q: &Query) -> Result<Issue> {
        self.0.read(ctx, q)
    }

    /// Consume one transaction's complete local dependency set. The host
    /// must include identity, reservations, observed values, operation and
    /// receipt dependencies, and check the row set against the authoritative
    /// generation. Commit the whole delta and derived indexes together before
    /// reporting success. Use State::decide for an unsegmented in-memory host.
    pub fn decide(
        mut self,
        ctx: &Context,
        command: &Command,
        history_len: usize,
    ) -> Result<(Decision, Vec<StorageRow>)> {
        let (value, rows) =
            self.local_edit(ctx, command.method(), command.parameters(), history_len)?;
        Ok((Decision(value), rows))
    }
}

impl State {
    /// Read the current projection after checking the supplied local binding.
    pub fn read(&self, ctx: &Context, q: &Query) -> Result<Issue> {
        self.authorize(ctx)?;
        if ctx.source != "person" {
            return Err(DENIED);
        }
        let row = self.issues.get(q.issue_id().as_str()).ok_or(ABSENT)?;
        if row.id != q.issue_id().as_str() || row.sequence > self.head {
            return Err(Error::storage_error());
        }
        // Use the same candidate projection as the v2 summary. No body,
        // plan or JSON tree is needed for these five typed fields.
        Ok(Issue {
            id: q.issue_id().clone(),
            revision: Revision::parse(&row.revision)?,
            status: Status::parse(row.value("status").as_str().ok_or(INVALID)?)?,
            title: row.value("title").as_str().ok_or(INVALID)?.to_owned(),
            key: row.key.clone(),
            provisional: ["title", "status", "life"].iter().any(|k| row.disputed(k)),
            live: row.live(),
            deleted: row.deleted(),
        })
    }
    /// Apply atomically to this in-memory state. Errors leave it unchanged.
    pub fn decide(&mut self, ctx: &Context, command: &Command) -> Result<Decision> {
        self.apply(ctx, command.method(), command.parameters())
            .map(Decision)
    }
}

/// Exhaustive matching by consumers would prevent adding new error codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum DomainError {
    Invalid,
    Absent,
    Denied,
    Stale,
    Conflict,
    CursorReset,
    Limit,
    KeyExhausted,
    ReadOnly,
    OperationReused,
    Unsupported,
    Storage,
    Other,
}
impl Error {
    pub fn kind(self) -> DomainError {
        match self.code() {
            "invalid" => DomainError::Invalid,
            "absent" => DomainError::Absent,
            "denied" => DomainError::Denied,
            "stale" => DomainError::Stale,
            "conflict" => DomainError::Conflict,
            "cursor_reset" => DomainError::CursorReset,
            "limit" => DomainError::Limit,
            "key_exhausted" => DomainError::KeyExhausted,
            "read_only" => DomainError::ReadOnly,
            "op_reused" => DomainError::OperationReused,
            "unsupported" => DomainError::Unsupported,
            "storage" => DomainError::Storage,
            _ => DomainError::Other,
        }
    }
}
