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

/// Offline controller inventory only. Never inspects a workspace, tests for
/// a listening supervisor or conveys any grant. Effective methods come from
/// access.hello on the separately authorized channel.
pub fn capabilities() -> serde_json::Value {
    let state = if cfg!(target_os = "linux") {
        "requires_grant"
    } else {
        "unqualified_platform"
    };
    serde_json::json!({
        "machine":{"state":state,"major":1,"minor":0,"schema":broker::machine_schema(),
                   "limits":broker::machine_limits()},
        "assistant":{"state":state,"protocol":mcp::VERSION,"toolsSha256":wire::hash(wire::TOOLS)},
        "session":{"state":state,"major":1},
        "plugin":{"state":state,"major":1},
        "remote":{"state":"disabled","reason":"requires_verified_device_endpoint"}
    })
}
