#![forbid(unsafe_code)]
//! Offline encrypted replica and deterministic relay codec. Never enroll live data.
#[cfg(unix)]
mod custody;
#[cfg(unix)]
pub use custody::ChannelProtector;
mod mls;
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
    Authentication,
    Incompatible,
    Invalid,
    Limit,
    Storage,
    Continuity,
    Conflict,
    Review,
    Offline,
    Cancelled,
    Revoked,
    Expired,
    Waiting,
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
fn check(ok: bool) -> Result<()> {
    if !ok {
        return Err(Error::Authentication);
    }
    Ok(())
}
const FRAME: usize = 128 * 1024;
const PAGE: usize = 4 * FRAME;
const ARCHIVE: usize = 32 * 1024 * 1024;
pub use pairing::{Admission, Comparison, Joiner, Mailbox, Pairing};
pub use recovery::RecoveryKit;
pub use wire::Relay;

pub mod accounts;
mod checkpoint;
mod device;
mod exchange;
mod schedule;
mod stream;
#[cfg(test)]
mod tests;
pub use checkpoint::{Change, Enrollment};
pub use device::{Binding, Device, DeviceRegistration, LocalStatus, MemoryProtector, Protector};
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
