#![forbid(unsafe_code)]
//! Client for chosen public copies. The optional HTTPS adapter is isolated
//! from the private journal. Live network access is disabled.
use formola_store::{ReadView, Workspace};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};
use uuid::Uuid;

mod client;
#[cfg(feature = "https")]
pub mod https;
mod journal;
mod projection;
pub use client::Client;
pub use journal::CopyRecord;
pub use projection::{Expiry, Selection};

pub type Result<T> = std::result::Result<T, Error>;

/// Never include projection bytes, op identifiers or upstream diagnostics in errors.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Invalid,
    Denied,
    Stale,
    Conflict,
    Limit,
    Storage,
    /// This operation requires an independent exact review.
    Review,
    /// No conclusion about remote commitment. Use Client::reconcile.
    Unknown,
    /// An earlier unresolved operation fences another write.
    Pending,
    /// Trusted transport verified a definitive rejection.
    Rejected,
    Cancelled,
}
impl From<formola_core::Error> for Error {
    fn from(value: formola_core::Error) -> Self {
        match value.code() {
            "denied" => Self::Denied,
            "stale" | "absent" | "cursor_reset" => Self::Stale,
            "conflict" => Self::Conflict,
            "limit" => Self::Limit,
            _ => Self::Invalid,
        }
    }
}
impl From<formola_store::Error> for Error {
    fn from(_: formola_store::Error) -> Self {
        Self::Storage
    }
}
impl From<rusqlite::Error> for Error {
    fn from(_: rusqlite::Error) -> Self {
        Self::Storage
    }
}
impl From<std::io::Error> for Error {
    fn from(_: std::io::Error) -> Self {
        Self::Storage
    }
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}

fn check(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::Invalid) }
}
fn digest(s: &str) -> String {
    hex::encode(Sha256::digest(s.as_bytes()))
}
fn opaque(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
}
fn random(now: u64, len: usize) -> Result<String> {
    // Relay operation and management references start with issuance seconds.
    check(now <= u64::from(u32::MAX))?;
    let mut bytes = format!(
        "{now:08x}{}{}",
        Uuid::new_v4().simple(),
        Uuid::new_v4().simple()
    );
    bytes.truncate(len);
    Ok(bytes)
}
const MAX_INT: u64 = (1 << 53) - 1;
fn exact(v: &Value, keys: &[&str]) -> Result<()> {
    check(
        v.as_object()
            .is_some_and(|m| m.len() == keys.len() && keys.iter().all(|k| m.contains_key(*k))),
    )
}
fn read(s: &ReadView<'_>, m: &str, p: Value) -> Result<Value> {
    s.query(m, &p, &|| false).map_err(|e| match e.code() {
        "denied" => Error::Denied,
        "stale" | "absent" | "cursor_reset" => Error::Stale,
        "conflict" => Error::Conflict,
        "limit" => Error::Limit,
        "invalid" => Error::Invalid,
        _ => Error::Storage,
    })
}

/// Distinct endpoints. The host must authenticate only the two relay calls.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Route {
    Policy,
    Permit,
    Write,
    Status,
}
impl Route {
    pub fn path(self) -> &'static str {
        match self {
            Self::Policy => "/v1/policy",
            Self::Permit => "/v1/permit",
            Self::Write => "/v1/write",
            Self::Status => "/v1/status",
        }
    }
    pub fn relay(self) -> bool {
        matches!(self, Self::Policy | Self::Permit)
    }
}
/// Trusted host adapter. Use credential-isolated HTTPS, no redirects, bounded
/// deadlines and no tracing of request bodies. Map an ambiguous write to Unknown.
pub trait Transport {
    fn now(&self) -> Result<u64>;
    fn post(&mut self, origin: &str, route: Route, request: &Value) -> Result<Value>;
    fn cancelled(&self) -> bool {
        false
    }
}

/// Pinned host configuration and enrollment. Host authentication must bind
/// these opaque references to this workspace on this particular installation.
pub struct Binding {
    pub relay_origin: String,
    pub management_origin: String,
    pub public_origin: String,
    pub handle: String,
    pub account: String,
    pub slot: String,
}
fn validate_origin(origin: &str) -> Result<()> {
    let name = origin.strip_prefix("https://").ok_or(Error::Invalid)?;
    check(
        name.len() <= 253
            && name.contains('.')
            && name.split('.').all(|label| {
                !label.is_empty()
                    && label.len() <= 63
                    && !label.starts_with('-')
                    && !label.ends_with('-')
                    && label
                        .bytes()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
            }),
    )
}
impl Binding {
    fn validate(&self) -> Result<()> {
        for origin in [
            &self.management_origin,
            &self.public_origin,
            &self.relay_origin,
        ] {
            validate_origin(origin)?;
        }
        check(
            self.relay_origin != self.management_origin
                && self.public_origin != self.management_origin
                && self.public_origin != self.relay_origin
                && opaque(&self.handle, 64)
                && opaque(&self.account, 32)
                && opaque(&self.slot, 32),
        )
    }
    fn identity(&self, ws: &Workspace) -> String {
        digest(
            &json!([
                ws.workspace(),
                ws.incarnation(),
                ws.device(),
                ws.person(),
                self.handle,
                self.account,
                self.slot,
                self.relay_origin,
                self.management_origin,
                self.public_origin
            ])
            .to_string(),
        )
    }
}

/// Facts from the verified hosted sync and account adapters. Never decode
/// these from an external caller. A self-hosted relay cannot supply this proof.
pub struct VerifiedSession {
    pub account: String,
    pub handle: String,
    pub slot: String,
    pub sync_generation: u64,
    pub synchronized_head: u64,
    pub session_deadline: u64,
    /// Latest authenticated policy acknowledgement from the hosted relay.
    pub policy: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Action {
    Create,
    Update,
    Withdraw,
    Badge,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    PublishOnce,
    EnableCountRefresh,
    Withdraw,
}
/// A preview contains selected plaintext only in memory. It cannot be
/// deserialized, modified by the caller or accidentally debug-printed.
pub struct Preview {
    pending: journal::Intent,
    copy: String,
    destination: String,
    public_origin: String,
    consent: String,
}
impl Preview {
    pub fn plaintext(&self) -> &str {
        &self.copy
    }
    pub fn recipient(&self) -> &str {
        &self.destination
    }
    pub fn public_origin(&self) -> &str {
        &self.public_origin
    }
    pub fn op(&self) -> &str {
        &self.pending.op
    }
    pub fn action(&self) -> Action {
        self.pending.action
    }
    pub fn edition(&self) -> u64 {
        self.pending.edition
    }
    pub fn previous_expiry(&self) -> Option<u64> {
        self.pending.previous_expiry
    }
    pub fn requests_automatic_refresh(&self) -> bool {
        self.pending.automatic
    }
    pub fn confirmation_digest(&self) -> &str {
        &self.consent
    }
    /// Show this alongside the exact plaintext and recipient. The host
    /// supplies the decision only after an independent person confirms.
    pub fn disclosure(&self) -> &'static str {
        match self.action() {
            Action::Withdraw => {
                "Unpublish this copy. Other people may keep copies they already saved."
            }
            Action::Badge => {
                "Anyone can read the open issue count and when it was updated. The service stores it in plain text outside encrypted sync. Separate approval permits changed counts after verified sync, up to once an hour and 12 times daily. Cached counts can outlive removal. Recovery copies can persist for up to 30 days after deletion."
            }
            _ => {
                "Anyone with the link can read this copy. The publishing service stores it in plain text, outside encrypted sync. Check the selected text for secrets. Editing or deleting the private issue leaves the copy online. After expiry the service must remove active data within 24 hours. Recovery copies may persist for up to 30 days after deletion. Other people can keep copies indefinitely."
            }
        }
    }
}
/// Service acceptance, independent of any private workspace commit.
#[derive(Serialize, Deserialize, Clone)]
#[serde(deny_unknown_fields)]
pub struct Receipt {
    pub op: String,
    pub edition: u64,
    pub link: String,
    #[serde(deserialize_with = "Option::deserialize")]
    pub expires: Option<u64>,
    pub withdrawn: bool,
}
pub enum Refresh {
    Unchanged,
    Deferred,
    Published(Receipt),
}

/// One issue and the exact sender-selected publication settings.
pub struct IssueCopy<'a> {
    pub reference: Option<&'a str>,
    pub issue: &'a str,
    pub selection: &'a Selection,
    pub expiry: Expiry,
}

/// Account-only emergency path. A reauthenticated account adapter supplies
/// the trusted W12 origin, the fresh session header and service error mapping.
/// Neither enrollment credentials nor private workspace access are required.
pub trait RecoveryAccount {
    fn remove(&mut self, path: &str, request: &Value) -> Result<Value>;
}

/// Restricted removal after device loss. Only the owner or originating
/// account can authorize this operation at the account service.
pub struct Removal {
    request: Value,
    review: String,
}
impl Removal {
    pub fn new(handle: &str, private_reference: &str) -> Result<Self> {
        check(opaque(handle, 64) && opaque(private_reference, 64))?;
        let request = json!({"handle":handle,"ref":private_reference});
        let review = digest(&json!(["remove/v1", request]).to_string());
        Ok(Self { request, review })
    }
    pub fn confirmation_digest(&self) -> &str {
        &self.review
    }
    pub fn confirm(self, reviewed: &str, account: &mut impl RecoveryAccount) -> Result<()> {
        if reviewed != self.review {
            return Err(Error::Review);
        }
        let response = account.remove("/v1/remove", &self.request)?;
        if response == json!({"removed":true}) {
            Ok(())
        } else {
            Err(Error::Unknown)
        }
    }
}
