//! A selected snapshot, never an account connection or a merge. Keep provider
//! interpretation here. The normal store owns IDs, validation and export.
use super::*;
use formola_store::Workspace;
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, BTreeSet};

const LIMIT: usize = 2 * 1024 * 1024;

fn exact(value: &Value, names: &[&str]) -> Result<()> {
    if value
        .as_object()
        .is_some_and(|o| o.len() == names.len() && names.iter().all(|k| o.contains_key(*k)))
    {
        Ok(())
    } else {
        Err(invalid())
    }
}

fn segment(s: &str) -> bool {
    !matches!(s, "" | "." | "..")
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
}

struct Source<'a> {
    scope: String,
    key: String,
    status: &'static str,
    text: &'a Value,
    url: &'a str,
}

fn source<'a>(provider: &str, row: &'a Value) -> Result<Source<'a>> {
    let url = row["url"]
        .as_str()
        .filter(|s| s.len() <= 1024)
        .ok_or_else(invalid)?;
    let parts = url
        .strip_prefix("https://")
        .ok_or_else(invalid)?
        .split('/')
        .collect::<Vec<_>>();
    if !parts.iter().all(|s| segment(s)) {
        return Err(invalid());
    }
    match (provider, parts.as_slice()) {
        ("github", ["github.com", org, repo, "issues", number]) => {
            exact(
                row,
                &["number", "title", "body", "state", "stateReason", "url"],
            )?;
            let id = row["number"]
                .as_u64()
                .filter(|n| *n > 0)
                .ok_or_else(invalid)?;
            if *number != id.to_string() {
                return Err(invalid());
            }
            let reason = &row["stateReason"];
            let status = match (row["state"].as_str(), reason.as_str()) {
                (Some("OPEN"), Some("" | "REOPENED")) => "todo",
                (Some("OPEN"), None) if reason.is_null() => "todo",
                (Some("CLOSED"), Some("COMPLETED")) => "done",
                (Some("CLOSED"), Some("NOT_PLANNED")) => "canceled",
                _ => return Err(invalid()),
            };
            Ok(Source {
                scope: format!("{org}/{repo}").to_ascii_lowercase(),
                key: id.to_string(),
                status,
                text: &row["body"],
                url,
            })
        }
        ("linear", ["linear.app", org, "issue", key, ..]) if parts.len() <= 5 => {
            exact(row, &["identifier", "title", "description", "state", "url"])?;
            exact(&row["state"], &["type"])?;
            let (prefix, number) = key.rsplit_once('-').ok_or_else(invalid)?;
            if row["identifier"] != *key
                || prefix.is_empty()
                || number.starts_with('0')
                || number.is_empty()
                || !number.bytes().all(|c| c.is_ascii_digit())
            {
                return Err(invalid());
            }
            let status = match row["state"]["type"].as_str() {
                Some("backlog") => "backlog",
                Some("unstarted") => "todo",
                Some("started") => "progress",
                Some("completed") => "done",
                Some("canceled") => "canceled",
                _ => return Err(invalid()),
            };
            Ok(Source {
                scope: org.to_ascii_lowercase(),
                key: key.to_ascii_uppercase(),
                status,
                text: &row["description"],
                url,
            })
        }
        _ => Err(invalid()),
    }
}

pub fn run(args: &[&str], cancel: &AtomicBool) -> Result<Value> {
    evaluate(args, io::stdin(), cancel)
}

fn evaluate(args: &[&str], input: impl Read, cancel: &AtomicBool) -> Result<Value> {
    let (provider, output) = match args {
        [provider] => (*provider, None),
        [provider, "--confirm", proof, "--archive", path] if Path::new(path).is_absolute() => {
            (*provider, Some((*proof, Path::new(path))))
        }
        _ => return Err(invalid()),
    };
    if !matches!(provider, "github" | "linear") {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    input.take((LIMIT + 1) as u64).read_to_end(&mut bytes)?;
    let doc = wire::document(&bytes, LIMIT)?;
    exact(&doc, &["issues"])?;
    let rows = doc["issues"]
        .as_array()
        .filter(|a| !a.is_empty())
        .ok_or_else(invalid)?;
    if rows.len() > 100 {
        return Err(Fault::new("limit"));
    }
    let digest = hex::encode(
        Sha256::new()
            .chain_update(b"formola-selected-issues-v1\0")
            .chain_update(provider)
            .chain_update(b"\0")
            .chain_update(&bytes)
            .finalize(),
    );
    if output.is_some_and(|(proof, _)| proof != digest) {
        return Err(Fault::new("stale"));
    }

    let mut builder = tempfile::Builder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        builder.permissions(std::fs::Permissions::from_mode(0o700));
    }
    let temp = builder.prefix("formola-evaluation-").tempdir()?;
    let mut ws = Workspace::create(
        &temp.path().canonicalize()?.join("selection.db"),
        "Evaluation",
    )?;
    let mut seen = BTreeSet::new();
    let mut scope = None;
    let mut counts = BTreeMap::new();
    let cancelled = || cancel.load(Ordering::Acquire);
    for row in rows {
        if cancelled() {
            return Err(Fault::new("cancelled"));
        }
        let item = source(provider, row)?;
        if scope.get_or_insert(item.scope.clone()) != &item.scope || !seen.insert(item.key) {
            return Err(invalid());
        }
        let content = match item.text {
            Value::Null => "",
            Value::String(s) => s,
            _ => return Err(invalid()),
        };
        let body = format!("Source — {}\n\n{content}", item.url);
        let fields = json!({"title":row["title"],"body":body,"status":item.status});
        ws.call(
            "issue.create",
            &json!({"incarnation":ws.incarnation(),"issue":new_id(),"op":new_id(),"fields":fields}),
            &cancelled,
        )?;
        *counts.entry(item.status).or_insert(0usize) += 1;
    }
    ws.verify()?;
    if cancelled() {
        return Err(Fault::new("cancelled"));
    }
    if let Some((_, path)) = output {
        ws.export_archive_cancellable(path, &cancelled)?;
    }
    Ok(
        json!({"provider":provider,"count":rows.len(),"statuses":counts,"review":digest,
        "archived":output.is_some(),"mapping":if provider=="github"{
            "Open to todo, completed to done, not planned to canceled"
        } else {"Backlog, unstarted, started, completed and canceled to backlog, todo, progress, done and canceled"},
        "preserved":"Title, plain source URL and body with normalized line endings",
        "omitted":"Other issues, original keys as local IDs, authors, assignees, comments, history, dates, labels, attachments, relations, permissions and live connections",
        "storage":"Private temporary workspace. Export is plaintext. Import creates a separate local workspace."}),
    )
}

#[test]
fn cancelled_confirmation_never_publishes() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("selected.archive");
    let input = br#"{"issues":[{"identifier":"DEV-1","title":"One","description":null,"state":{"type":"completed"},"url":"https://linear.app/example/issue/DEV-1"}]}"#;
    let review = evaluate(&["linear"], input.as_slice(), &AtomicBool::new(false)).unwrap();
    let args = [
        "linear",
        "--confirm",
        review["review"].as_str().unwrap(),
        "--archive",
        file.to_str().unwrap(),
    ];
    let fault = evaluate(&args, input.as_slice(), &AtomicBool::new(true)).unwrap_err();
    assert_eq!(fault.code, "cancelled");
    assert!(!file.exists());
}
