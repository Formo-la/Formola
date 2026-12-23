#![forbid(unsafe_code)]
//! Offline encrypted replica, its relay client and hosted account client.
//! Enrollment stays closed in release builds until independent review.
#[cfg(unix)]
mod custody;
#[cfg(unix)]
pub use custody::ChannelProtector;
mod invitation;
mod request;
pub use request::{
    AccessLink, DeviceRequest, Mail, OfferStatus, PendingRequest, PrivateInvite, Submission,
};
mod mls;
mod origin;
mod pairing;
mod recovery;
mod wire;
use aws_lc_rs::{
    digest::{SHA256, digest},
    rand::fill,
};
use serde::{Deserialize, Serialize};
type Hash = [u8; 32];
type Id = [u8; 16];
pub type Result<T> = std::result::Result<T, Error>;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Crypto,
    Paused,
    /// A sign-in, a code or an authority this device does not have, or no longer.
    Authentication,
    /// Something that arrived failed a check, whoever sent it. Nothing was taken from it.
    Unverified,
    Incompatible,
    Invalid,
    Limit,
    /// One encrypted copy cannot hold this workspace. Room on a server does not help.
    Large,
    Storage,
    Continuity,
    Conflict,
    Review,
    Offline,
    /// The server answered with a certificate this computer does not trust.
    Untrusted,
    Cancelled,
    Revoked,
    Expired,
    /// Another device has to do its part first.
    Waiting,
    /// The copy that let this device in is gone, since its owner made the next
    /// one first. Only a new invitation helps.
    Missed,
    /// The account service knows nobody with that code.
    Recipient,
    /// Retry delay in seconds. Zero means no delay was supplied. Wait for a fresh trigger.
    Throttled(u64),
    Unknown,
    Domain(&'static str),
}
impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Error {}
// A single synchronous operation owns the lease until every return path
// leaves its scope. Do not expose a file that another owner could unlock.
struct SyncLease(std::fs::File);

impl SyncLease {
    fn take(workspace: &formola_store::Workspace) -> Result<Self> {
        Ok(Self(workspace.sync_lease()?))
    }
}

impl Drop for SyncLease {
    fn drop(&mut self) {
        // A concurrent spawn can retain the same open file description
        // until exec. Release this description explicitly before close so
        // prepare -> confirm does not depend on that child's scheduling.
        // If unlocking fails, close still runs and a new owner must still
        // acquire the OS lock. Never retry an already committed effect.
        let _ = self.0.unlock();
    }
}

fn hash(input: &[u8]) -> Hash {
    let mut bytes = [0; 32];
    bytes.copy_from_slice(digest(&SHA256, input).as_ref());
    bytes
}
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut b = [0; N];
    fill(&mut b).map_err(|_| Error::Crypto)?;
    Ok(b)
}
fn encode<T: Serialize>(v: &T) -> Result<Vec<u8>> {
    let mut b = vec![];
    ciborium::into_writer(v, &mut b).map_err(|_| Error::Invalid)?;
    Ok(b)
}
fn decode<T: serde::de::DeserializeOwned>(mut b: &[u8]) -> Result<T> {
    let v =
        ciborium::de::from_reader_with_recursion_limit(&mut b, 32).map_err(|_| Error::Invalid)?;
    if !b.is_empty() {
        return Err(Error::Invalid);
    }
    Ok(v)
}
/// A name one person reads on another's screen. Never a server value.
fn readable(name: &str) -> Result<()> {
    if name.trim() != name
        || !(1..=80).contains(&name.chars().count())
        || name.chars().any(char::is_control)
    {
        return Err(Error::Invalid);
    }
    Ok(())
}
fn check(ok: bool) -> Result<()> {
    if !ok {
        return Err(Error::Unverified);
    }
    Ok(())
}
const FRAME: usize = 128 * 1024;
const PAGE: usize = 4 * FRAME;
const ARCHIVE: usize = 32 * 1024 * 1024;
pub use invitation::Invitation;
pub use origin::normalize;
pub use pairing::{Admission, Comparison, Joiner, Mailbox, Pairing};
pub use recovery::RecoveryKit;
pub use wire::Relay;

pub mod accounts;
mod checkpoint;
mod clock;
mod device;
mod exchange;
mod schedule;
mod stream;
#[cfg(test)]
mod tests;
pub use checkpoint::{Change, Enrollment, Setup};
pub use device::{
    Binding, Device, DeviceRegistration, LocalStatus, MemoryProtector, Protector, RosterChange,
};
pub use exchange::{AdoptionReview, Outcome, Recovery};
pub use schedule::{Trigger, Triggers};
fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
impl From<formola_core::Error> for Error {
    fn from(value: formola_core::Error) -> Self {
        Self::Domain(value.code())
    }
}
impl From<formola_store::Error> for Error {
    fn from(value: formola_store::Error) -> Self {
        if value.unknown() {
            Self::Unknown
        } else {
            Self::Domain(value.code())
        }
    }
}
#[cfg(test)]
mod e2e;
#[cfg(test)]
mod secure;
