use serde_json::Value;

/// A redacted failure. See the receipt before retrying an unknown outcome.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    Invalid,
    Denied,
    Limit,
    Stale,
    Incompatible,
    Cancelled,
    Timeout,
    Absent,
    OpReused,
    Conflict,
    CursorReset,
    Unavailable,
    Uncertain,
}
pub type Result<T> = std::result::Result<T, Error>;

impl Error {
    pub fn code(self) -> &'static str {
        match self {
            Self::Invalid => "invalid",
            Self::Denied => "denied",
            Self::Limit => "limit",
            Self::Stale => "stale",
            Self::Incompatible => "incompatible",
            Self::Cancelled => "cancelled",
            Self::Timeout => "timeout",
            Self::Absent => "absent",
            Self::OpReused => "op_reused",
            Self::Conflict => "conflict",
            Self::CursorReset => "cursor_reset",
            Self::Unavailable => "unavailable",
            Self::Uncertain => "storage",
        }
    }
    pub fn json(self) -> Value {
        formola_protocol::failure(Value::Null, self.code(), self == Self::Uncertain)["error"].take()
    }
}
impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Unavailable
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.code())
    }
}
impl std::error::Error for Error {}
