#![forbid(unsafe_code)]
use serde_json::{Value, json};
use std::{
    io::Write,
    path::Path,
    process::{Command, Stdio},
};

fn call(home: &Path, args: &[&str], input: Value) -> Value {
    let mut child = Command::new(env!("CARGO_BIN_EXE_formola"))
        .env("FORMOLA_HOME", home)
        .args(args)
        .arg("--json")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let _ = writeln!(child.stdin.take().unwrap(), "{input}");
    let out = child.wait_with_output().unwrap();
    assert!(out.stderr.is_empty());
    let frame: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(frame.get("result").is_some(), out.status.success());
    frame
}

#[test]
fn draft_requires_explicit_trusted_local_workspace_and_never_routes_as_a_request() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap();
    let slot = call(&home, &["workspace", "create"], json!({"name":"Recovery"}));
    let workspace = slot["result"]["workspace"].as_str().unwrap();
    let incarnation = &slot["result"]["incarnation"];
    let issue = uuid::Uuid::new_v4().to_string();
    let create = call(
        &home,
        &["request", "--workspace", workspace],
        json!({"v":2,"method":"issue.create","id":"create",
       "params":{"issue":issue,"incarnation":incarnation,"op":uuid::Uuid::new_v4().to_string(),"fields":{"title":"Initial"}}}),
    );
    call(&home, &["workspace", "select", workspace], json!({}));
    let read = json!({"v":1,"issue":issue,"incarnation":incarnation,"action":"read"});
    assert_eq!(
        call(&home, &["draft"], read.clone())["error"]["code"],
        "invalid"
    );
    let args = ["draft", "--workspace", workspace];
    let mut wrong = read.clone();
    wrong["incarnation"] = json!(uuid::Uuid::new_v4().to_string());
    assert_eq!(call(&home, &args, wrong)["error"]["code"], "stale");
    let mut draft = read.clone();
    draft.as_object_mut().unwrap().extend(
        json!({"action":"input","generation":null,"field":"title","composing":true,
        "base":create["result"]["revision"],"text":"Editing","editedAt":"0"})
        .as_object()
        .unwrap()
        .clone(),
    );
    let saved = call(&home, &args, draft);
    assert_eq!(saved["result"]["draft"]["title"], "Editing");
    assert_eq!(call(&home, &args, read.clone())["result"], saved["result"]);
    let denied = call(
        &home,
        &["request", "--workspace", workspace],
        json!({"v":2,"id":"test","method":"draft","params":read}),
    );
    assert!(denied.get("error").is_some());
    assert!(!denied.to_string().contains("Editing"));
}
