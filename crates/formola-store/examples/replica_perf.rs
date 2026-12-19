//! Isolate the receiver's SQLite work. The child sees only a synthetic
//! workspace and event generated here. No relay, MLS or real custody.
#![forbid(unsafe_code)]
use formola_core::{Context, DomainEvent, State};
use formola_store::Workspace;
use serde_json::json;
use std::path::Path;
use std::process::Command;
use std::time::Instant;
use uuid::Uuid;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
fn id() -> String {
    Uuid::new_v4().to_string()
}
const FIXTURE: &[u8] = b"replica-storage-probe-only";
fn hwm() -> Option<u64> {
    std::fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|s| s.starts_with("VmHWM:"))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}

fn replay(dir: &Path, workspace: &str, mode: &str) -> Result<()> {
    let mut w = Workspace::open(&dir.join("synthetic.db"), workspace)?;
    let events: Vec<DomainEvent> =
        serde_json::from_slice(&std::fs::read(dir.join("events.json"))?)?;
    if w.sync_record()? != (1, FIXTURE.to_vec()) || events.len() != 1 {
        return Err("not a fixture".into());
    }
    let before = w.sync_head()?;
    let e = &events[0];
    let ctx = Context::local(&id(), 42).authenticated(e.actor(), e.device());
    let start = Instant::now();
    match mode {
        "full" => w.sync_apply(1, b"installed", &[], |s| s.replay(&ctx, e))?,
        "delta" => w.sync_replay(1, b"installed", &[], &[ctx], &events)?,
        _ => return Err("unknown mode".into()),
    };
    let us = start.elapsed().as_micros();
    let peak = hwm();
    assert_eq!(w.sync_head()?, before + 1);
    assert_eq!(w.sync_pending()?, 0);
    assert_eq!(w.sync_record()?, (2, b"installed".to_vec()));
    w.verify()?;
    println!(
        "{}",
        json!({"mode":mode,"issues":before,"us":us,"high_water_KiB":peak})
    );
    Ok(())
}
fn main() -> Result<()> {
    let args = std::env::args().skip(1).collect::<Vec<_>>();
    if let [mode, dir, workspace] = args.as_slice() {
        return replay(Path::new(dir), workspace, mode);
    }
    let n = match args.first().map(String::as_str) {
        Some("S") => 100,
        Some("M") => 10_000,
        _ => return Err("usage: replica_perf S|M".into()),
    };
    let dir = tempfile::tempdir()?;
    let (workspace, owner, device, peer) = (id(), id(), id(), id());
    let mut receiver = State::new(&workspace, "Synthetic", &owner, &device, &id())?;
    receiver.bind(&owner, &device, "Owner", 0)?;
    receiver.bind(&id(), &peer, "Remote", 1)?;
    let mut sender = State::join(&receiver.checkpoint(), &peer, &id())?;
    let op = id();
    sender.apply(&Context::local(&id(),42),"issue.create",&json!({"op":op,"issue":id(),"incarnation":sender.incarnation(),"fields":{"title":"Incoming","body":"b".repeat(512)}}))?;
    std::fs::write(
        dir.path().join("events.json"),
        serde_json::to_vec(&[sender.event(&op).unwrap()])?,
    )?;
    for i in 0..n {
        receiver.apply(&Context::local(&id(),42),"issue.create",&json!({"op":id(),"issue":id(),"incarnation":receiver.incarnation(),"fields":{"title":format!("Item {i}"),"body":"a".repeat(512)}}))?;
    }
    for (j, mode) in ["full", "delta"].into_iter().enumerate() {
        let child = dir.path().join(j.to_string());
        std::fs::create_dir(&child)?;
        std::fs::copy(dir.path().join("events.json"), child.join("events.json"))?;
        let w = Workspace::join(&child.join("synthetic.db"), receiver.clone(), FIXTURE)?;
        drop(w);
        let status = Command::new(std::env::current_exe()?)
            .arg(mode)
            .arg(&child)
            .arg(&workspace)
            .status()?;
        if !status.success() {
            return Err("child failed".into());
        }
    }
    Ok(())
}
