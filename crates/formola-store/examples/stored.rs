#![forbid(unsafe_code)]
//! Independent, offline consumer. Creates and removes private synthetic data
//! only. Use random UUIDs in a real host and retain commands until reconciled.
use formola_core::{Command, Incarnation, IssueId, OperationId, Query, Status};
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{fs, time::Instant};
#[path = "support/seed.rs"]
mod seed;
use seed::reference;

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn memory(key: &str) -> Option<u64> {
    fs::read_to_string("/proc/self/status")
        .ok()?
        .lines()
        .find(|s| s.starts_with(key))?
        .split_whitespace()
        .nth(1)?
        .parse()
        .ok()
}
fn descriptors() -> Option<usize> {
    Some(fs::read_dir("/proc/self/fd").ok()?.count())
}
fn times(mut samples: Vec<u128>) -> Value {
    samples.sort_unstable();
    let n = samples.len();
    let median = samples[(n - 1) / 2];
    let mut deviations = samples
        .iter()
        .map(|x| x.abs_diff(median))
        .collect::<Vec<_>>();
    deviations.sort_unstable();
    json!({"n":n,"median_us":median,"mad_us":deviations[(n-1)/2],"p95_us":samples[(95*n).div_ceil(100)-1],"max_us":samples[n-1]})
}

fn main() -> Result<()> {
    let size = std::env::args().nth(1).unwrap_or_else(|| "S".into());
    let count = match size.as_str() {
        "S" => 100,
        "M" => 10_000,
        "archive" => 8_000,
        _ => return Err("usage: stored S|M|archive".into()),
    };
    let fds = descriptors();
    let rss = memory("VmRSS:");
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("local.db");
    let start = Instant::now();
    let mut db = Workspace::create(&path, "Core")?;
    let create = start.elapsed().as_micros();
    let workspace = db.workspace().to_owned();
    let incarnation = Incarnation::parse(db.incarnation())?;
    let fill = Instant::now();
    for i in 1..=count {
        let (issue, mut fields, edits) = seed::issue(i);
        if size == "archive" {
            // Quoted text stresses both the text and encoded file budgets.
            fields["body"] = json!("\\".repeat(8192));
        }
        let mut receipt = db.execute("issue.create",&json!({"op":reference(i,1),"incarnation":incarnation.as_str(),"issue":issue,"fields":fields}),&||false)?;
        if size != "archive" {
            for (n, patch) in edits.into_iter().enumerate() {
                receipt = db.execute("issue.update",&json!({"op":reference(i,n as u8 + 2),"incarnation":incarnation.as_str(),"issue":issue,"expected":receipt["revision"],"patch":patch}),&||false)?;
            }
        }
    }
    let fill = fill.elapsed().as_millis();
    let checkpoint = Instant::now();
    assert!(!db.checkpoint()?.0);
    let checkpoint = checkpoint.elapsed().as_micros();
    drop(db);
    let bytes = path.metadata()?.len();
    let start = Instant::now();
    let mut db = Workspace::open(&path, &workspace)?;
    let opened = start.elapsed().as_micros();
    let open_rss = memory("VmRSS:");
    let target = IssueId::parse(&reference(1, 0))?;
    let q = Query::issue(target);
    let stale = db.read_issue(&q, &|| false)?;
    let mut reads = Vec::new();
    let mut writes = Vec::new();
    for i in 0..210 {
        let started = Instant::now();
        let before = db.read_issue(&q, &|| false)?;
        let read = started.elapsed().as_micros();
        let next = if before.status() == Status::Done {
            Status::Todo
        } else {
            Status::Done
        };
        let op = OperationId::parse(&reference(i, 4))?;
        let cmd = Command::set_status(&incarnation, &op, &before, next);
        let started = Instant::now();
        let receipt = db.execute_command(&cmd, &|| false)?;
        let write = started.elapsed().as_micros();
        assert_eq!(receipt["durability"], "local");
        if i >= 10 {
            reads.push(read);
            writes.push(write);
        }
        if i == 209 {
            // Discard the live handle between commit and reconciliation.
            drop(db);
            db = Workspace::open(&path, &workspace)?;
            let generation = db.generation()?;
            assert_eq!(db.receipt(op.as_str())?, receipt);
            assert_eq!(db.execute_command(&cmd, &|| false)?, receipt);
            assert_eq!(db.generation()?, generation);
            assert_eq!(db.read_issue(&q, &|| false)?.status(), next);
        }
    }
    let cmd = Command::set_status(
        &incarnation,
        &OperationId::parse(&reference(1, 5))?,
        &stale,
        Status::Review,
    );
    assert_eq!(
        db.execute_command(&cmd, &|| true).unwrap_err().code(),
        "cancelled"
    );
    assert_eq!(
        db.execute_command(&cmd, &|| false).unwrap_err().code(),
        "stale"
    );
    let mut input = json!({"action":"input","v":1,"issue":q.issue_id().as_str(),"incarnation":incarnation.as_str(),
        "generation":null,"base":db.read_issue(&q,&||false)?.revision().as_str(),"field":"title",
        "text":"Review","composing":false,"editedAt":"1","session":reference(1,6)});
    let view = db.edit_draft(&input)?;
    let pending_id = OperationId::parse(&reference(1, 7))?;
    input = json!({"action":"submit","v":1,"issue":q.issue_id().as_str(),"incarnation":incarnation.as_str(),
        "field":"title","generation":view["generation"],"trigger":"close","now":"2","op":pending_id.as_str()});
    let submitted = db.edit_draft(&input)?;
    let receipt = db.execute("issue.update", &submitted["draft"]["pending"], &|| false)?;
    let committed = db.generation()?;
    drop(db);
    db = Workspace::open(&path, &workspace)?;
    let outcome = db.commit_pending(
        q.issue_id(),
        submitted["generation"].as_str().ok_or("generation")?,
        &pending_id,
        &|| false,
    )?;
    assert_eq!(outcome.receipt, receipt);
    assert_eq!(outcome.recovery?["draft"]["settled"], true);
    assert_eq!(db.generation()?, committed);
    let history = json!({"action":"history","v":1,"issue":q.issue_id().as_str(),"incarnation":incarnation.as_str()});
    let start = Instant::now();
    let recent = db.edit_draft(&history)?;
    let history = start.elapsed().as_micros();
    assert_eq!(recent["history"]["truncated"], true);
    assert_eq!(
        recent["history"]["items"].as_array().map(Vec::len),
        Some(100)
    );
    assert_eq!(recent["history"]["items"][0]["group"]["after"], "Review");
    let steady = memory("VmRSS:");
    let interactive_hwm = memory("VmHWM:");
    let portable = dir.path().join("portable.jsonl");
    let start = Instant::now();
    db.export_archive(&portable)?;
    let export_ms = start.elapsed().as_millis();
    let archive_bytes = portable.metadata()?.len();
    let fresh = dir.path().join("fresh.db");
    if size == "archive" {
        assert!(archive_bytes > formola_core::rows::MAX_TRANSFER as u64);
        assert_eq!(
            Workspace::import(&fresh, &portable).err().unwrap().code(),
            "limit"
        );
        assert!(!fresh.exists());
    }
    let start = Instant::now();
    let mut recovered = Workspace::import_archive(&fresh, &portable)?;
    let import_ms = start.elapsed().as_millis();
    assert_ne!(recovered.workspace(), db.workspace());
    assert_eq!(
        recovered.read_issue(&q, &|| false)?.status(),
        db.read_issue(&q, &|| false)?.status()
    );
    assert_eq!(
        recovered.receipt(&reference(209, 4)).unwrap_err().code(),
        "absent"
    );
    let mut backup_ms = None;
    let mut restore_ms = None;
    if size != "archive" {
        let backup = dir.path().join("local.backup");
        let start = Instant::now();
        db.backup(&backup)?;
        backup_ms = Some(start.elapsed().as_millis());
        let start = Instant::now();
        let mut restored = Workspace::restore(&dir.path().join("restored.db"), &backup)?;
        restore_ms = Some(start.elapsed().as_millis());
        assert_ne!(restored.workspace(), db.workspace());
        assert_eq!(restored.read_issue(&q, &|| false)?.title(), "Review");
    }
    drop((db, recovered));
    assert_eq!(descriptors(), fds);
    let retired = memory("VmRSS:");
    let start = Instant::now();
    for _ in 0..64 {
        let mut handle = Workspace::open(&path, &workspace)?;
        assert_eq!(handle.read_issue(&q, &|| false)?.title(), "Review");
    }
    let cycles = start.elapsed().as_millis();
    dir.close()?;
    assert!(!path.exists());
    let closed = descriptors();
    assert_eq!(closed, fds);
    println!(
        "{}",
        json!({"fixture":size,"issues":count,"create_us":create,"fill_ms":fill,"checkpoint_us":checkpoint,
        "db_bytes":bytes,"reopen_us":opened,"reads":times(reads),"writes":times(writes),"history_us":history,
        "backup_ms":backup_ms,"restore_ms":restore_ms,"export_ms":export_ms,"archive_bytes":archive_bytes,"import_ms":import_ms,
        "resident_kib":[rss,open_rss,steady,retired,memory("VmRSS:")],"reopen_64_ms":cycles,
        "peak_kib":[interactive_hwm,memory("VmHWM:")],"fds":[fds,closed]})
    );
    Ok(())
}
