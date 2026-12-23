#![forbid(unsafe_code)]
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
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
    call(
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
        "over":"Initial","text":"Editing","editedAt":"0"})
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

fn store(home: &Path, ws: &str) -> PathBuf {
    let manifest: Value =
        serde_json::from_slice(&fs::read(home.join("registry.json")).unwrap()).unwrap();
    home.join(format!(
        "{}.sqlite",
        manifest["stores"][ws].as_str().unwrap()
    ))
}

/// The disk gives out in the middle of a save. The text counts as on its way
/// until somebody looks again.
#[cfg(unix)]
#[test]
fn a_save_that_breaks_off_stays_open() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().canonicalize().unwrap().join("installation");
    let slot = call(&home, &["workspace", "create"], json!({"name":"Core"}));
    let workspace = slot["result"]["workspace"].as_str().unwrap();
    let incarnation = &slot["result"]["incarnation"];
    let id = || uuid::Uuid::new_v4().to_string();
    // This copy stays open, so all it writes is still in the log. The helper
    // can't make that any longer.
    let mut db = Workspace::open(&store(&home, workspace), workspace).unwrap();
    let go = || false;
    let mut issue = id();
    for _ in 0..4 {
        issue = id();
        let fields = json!({"title":"Initial","body":"x".repeat(8000)});
        let made = json!({"issue":issue,"incarnation":incarnation,"op":id(),"fields":fields});
        db.execute("issue.create", &made, &go).unwrap();
    }
    let log = fs::read_dir(&home).unwrap().map(|e| e.unwrap());
    let log = log.filter(|e| e.file_name().to_str().unwrap().ends_with("-wal"));
    assert!(log.map(|e| e.metadata().unwrap().len()).sum::<u64>() > 65_536);
    let mut draft = |action: Value| {
        let mut ask = json!({"v":1,"issue":issue,"incarnation":incarnation});
        let more = action.as_object().unwrap().clone();
        ask.as_object_mut().unwrap().extend(more);
        db.edit_draft(&ask).unwrap()
    };
    let typed = draft(
        json!({"action":"input","generation":null,"over":"Initial","field":"title",
        "text":"Mine","composing":false,"editedAt":"0"}),
    );
    let sent = draft(
        json!({"action":"submit","generation":typed["generation"],"field":"title",
        "trigger":"blur","now":"1","op":id()}),
    );
    let op = &sent["draft"]["pending"]["op"];
    assert!(op.is_string());

    let limited = "trap '' XFSZ; ulimit -f 64; exec \"$0\" serve --stdio --device-v1";
    let mut helper = Command::new("sh")
        .args(["-c", limited, env!("CARGO_BIN_EXE_formola")])
        .env("FORMOLA_HOME", &home)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let (mut to, from) = (helper.stdin.take().unwrap(), helper.stdout.take().unwrap());
    let mut from = BufReader::new(from);
    let mut say = |packet: Value| {
        writeln!(to, "{packet}").unwrap();
        let mut line = String::new();
        from.read_line(&mut line).unwrap();
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let hello = json!({"workspace":workspace,"maxMinor":0,"require":[]});
    let hello = say(json!({"v":2,"id":"1","method":"hello","params":hello}));
    assert_eq!(hello["result"]["workspace"], workspace);
    let save = json!({"issue":issue,"incarnation":incarnation,"op":op,
        "generation":sent["generation"]});
    let answer = say(json!({"device":1,"id":"2","action":"commit","input":save}));
    assert_eq!(answer["error"]["outcome"], "unknown", "{answer}");
    drop(to);
    assert!(helper.wait().unwrap().success());

    assert_eq!(draft(json!({"action":"read"})), sent);
    let settle = json!({"action":"settle","generation":sent["generation"],"op":op});
    let left = draft(settle)["draft"].take();
    assert_eq!(left["pending"], Value::Null);
    assert_eq!(left["unsaved"], json!(["title"]));
    assert_eq!(left["title"], "Mine");
    let now = db.query("issue.get", &json!({"issue":issue}), &go).unwrap();
    assert_eq!(now["title"], "Initial");
}

#[test]
fn sample_removal_checks_identity_head_exclusive_use_and_unsaved_input() {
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
    let path = store(&home, ws);
    let mut db = Workspace::open(&path, ws).unwrap();
    assert_eq!(remove(ws, confirm.clone())["error"]["code"], "busy");
    let issue = db.query("issue.list", &json!({}), &|| false).unwrap()["items"][0]["issue"].clone();
    let row = db
        .query("issue.get", &json!({"issue":issue}), &|| false)
        .unwrap();
    let pending = db
        .edit_draft(
            &json!({"v":1,"incarnation":inc,"issue":issue,"action":"input","generation":null,
        "over":row["title"],"field":"title","text":"Unsecured","composing":true,"editedAt":"0"}),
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
