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
    let home = dir.path().canonicalize().unwrap().join("installation");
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

fn query(home: &Path, ws: &str, method: &str, params: Value) -> Value {
    call(
        home,
        &["request", "--workspace", ws],
        json!({"v":2,"id":"lookup","method":method,"params":params}),
    )["result"]
        .clone()
}

#[test]
fn sample_removal_checks_identity_head_exclusive_use_and_unsaved_input() {
    use std::fs;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap().join("installation");
    let ordinary = call(&home, &["workspace", "create"], json!({"name":"Keep"}));
    let normal = ordinary["result"]["workspace"].as_str().unwrap();
    let remove = |id: &str, body: Value| {
        call(
            &home,
            &["workspace", "remove-sample", "--workspace", id],
            body,
        )
    };
    let normal_input = json!({"incarnation":ordinary["result"]["incarnation"],"head":"0"});
    assert_eq!(remove(normal, normal_input)["error"]["code"], "denied");

    let slot = call(&home, &["workspace", "sample", "--synthetic"], json!({}));
    let ws = slot["result"]["workspace"].as_str().unwrap();
    let inc = slot["result"]["incarnation"].as_str().unwrap();
    let head = query(&home, ws, "workspace.status", json!({}))["head"].clone();
    let confirm = json!({"incarnation":inc,"head":head});
    call(&home, &["workspace", "select", ws], json!({}));
    assert_eq!(
        call(&home, &["workspace", "remove-sample"], confirm.clone())["error"]["code"],
        "invalid"
    );
    assert_eq!(
        remove(ws, json!({"incarnation":inc,"head":"000"}))["error"]["code"],
        "invalid"
    );
    assert_eq!(
        remove(ws, json!({"incarnation":inc,"head":"0"}))["error"]["code"],
        "stale"
    );
    assert_eq!(
        remove(
            ws,
            json!({"incarnation":uuid::Uuid::new_v4().to_string(),"head":head})
        )["error"]["code"],
        "stale"
    );
    let manifest: Value =
        serde_json::from_slice(&fs::read(home.join("registry.json")).unwrap()).unwrap();
    let path = home.join(format!(
        "{}.sqlite",
        manifest["stores"][ws].as_str().unwrap()
    ));
    let mut db = formola_store::Workspace::open(&path, ws).unwrap();
    assert_eq!(remove(ws, confirm.clone())["error"]["code"], "busy");
    let issue = db.query("issue.list", &json!({}), &|| false).unwrap()["items"][0]["issue"].clone();
    let row = db
        .query("issue.get", &json!({"issue":issue}), &|| false)
        .unwrap();
    let pending = db
        .edit_draft(
            &json!({"v":1,"incarnation":inc,"issue":issue,"action":"input","generation":null,
        "base":row["revision"],"field":"title","text":"Unsecured","composing":true,"editedAt":"0"}),
        )
        .unwrap();
    drop(db);
    assert_eq!(remove(ws, confirm.clone())["error"]["code"], "conflict");
    let result = call(
        &home,
        &["draft", "--workspace", ws],
        json!({"v":1,"incarnation":inc,"issue":issue,"action":"escape",
       "generation":pending["generation"],"field":"title"}),
    );
    assert_eq!(result["result"]["draft"]["settled"], true);
    assert_eq!(
        remove(ws, confirm)["result"],
        json!({"workspace":ws,"completed":true})
    );
    let list = call(&home, &["workspace", "list"], json!({}));
    assert_eq!(list["result"]["selected"], Value::Null);
    assert_eq!(list["result"]["items"].as_array().unwrap().len(), 1);
    assert_eq!(list["result"]["items"][0]["workspace"], normal);
    assert!(!path.exists());
    assert!(!home.join(format!(".drafts-{inc}")).exists());
}

#[test]
fn renamed_sample_is_protected_even_with_the_current_head() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap().join("installation");
    let slot = call(&home, &["workspace", "sample", "--synthetic"], json!({}));
    let ws = slot["result"]["workspace"].as_str().unwrap();
    let inc = &slot["result"]["incarnation"];
    let before = query(&home, ws, "workspace.settings", json!({}));
    assert_eq!(before["sample"], true);
    let updated = query(
        &home,
        ws,
        "workspace.update",
        json!({"op":uuid::Uuid::new_v4().to_string(),"incarnation":inc,
      "expected":before["revision"],"patch":{"name":"Real"}}),
    );
    assert!(updated["revision"].is_string());
    let head = query(&home, ws, "workspace.status", json!({}))["head"].clone();
    let denied = call(
        &home,
        &["workspace", "remove-sample", "--workspace", ws],
        json!({"incarnation":inc,"head":head}),
    );
    assert_eq!(denied["error"]["code"], "denied");
    assert_eq!(
        query(&home, ws, "workspace.settings", json!({}))["sample"],
        false
    );
}

#[cfg(unix)]
#[test]
fn an_existing_shared_home_is_refused_before_setup() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap().join("shared");
    std::fs::create_dir(&home).unwrap();
    std::fs::set_permissions(&home, std::fs::Permissions::from_mode(0o755)).unwrap();
    let result = call(&home, &["workspace", "create"], json!({"name":"Private"}));
    assert_eq!(result["error"]["code"], "denied");
    assert!(home.read_dir().unwrap().next().is_none());
}
