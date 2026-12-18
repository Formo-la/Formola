#![forbid(unsafe_code)]
//! Explicitly granted, one-channel access. The caller is the trusted controller.
//! Never construct a preview from peer-supplied scope or treat a proposal as consent.
mod broker;
mod error;
mod mcp;
#[cfg(unix)]
pub mod process;
#[cfg(all(unix, feature = "remote"))]
pub mod remote;
#[cfg(unix)]
pub mod sessions;
#[cfg(unix)]
mod terminal;
mod transport;
mod wire;

pub use broker::{Broker, Disclosure, Preview, Profile, Proposal, Stop};
pub use error::{Error, Result};
#[cfg(unix)]
pub use terminal::run;
pub use transport::Channel;
#[cfg(unix)]
pub use transport::serve;
#[cfg(not(unix))]
pub fn run(_: &[String], _: impl Fn(&str) -> Option<std::path::PathBuf>) -> i32 {
    2
}

#[cfg(all(test, unix))]
mod scenarios;
