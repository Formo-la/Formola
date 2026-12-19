#![forbid(unsafe_code)]
use formola_store::Workspace;
use serde_json::{Value, json};
use std::fs;
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn setup(db: &mut Workspace) -> (Value, Value) {
    let (issue, incarnation) = (id(), db.incarnation().to_owned());
    let receipt=db.execute("issue.create",&json!({"op":id(),"incarnation":incarnation,"issue":issue,"fields":{"title":"Original"}}),&||false).unwrap();
    let read = json!({"v":1,"issue":issue,"incarnation":incarnation,"action":"read"});
    let mut input = read.clone();
    input.as_object_mut().unwrap().extend(json!({"action":"input","generation":null,"base":receipt["revision"],
        "session":id(),"field":"title","text":"Private pending input","composing":true,"editedAt":"41"}).as_object().unwrap().clone());
    (read, input)
}
fn with(read: &Value, generation: &Value, extra: Value) -> Value {
    let mut command = read.clone();
    command["generation"] = generation.clone();
    command
        .as_object_mut()
        .unwrap()
        .extend(extra.as_object().unwrap().clone());
    command
}

#[test]
fn scoped_draft_survives_reopen_and_unknown_ack_with_newer_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut db = Workspace::create(&path, "First").unwrap();
    let (read, mut input) = setup(&mut db);
    let mut rival = Workspace::open(&path, db.workspace()).unwrap();
    let workspace = db.workspace().to_string();
    let seq = db.generation().unwrap();
    let mut wrong = read.clone();
    wrong["incarnation"] = json!(id());
    assert_eq!(db.edit_draft(&wrong).unwrap_err().code(), "stale");
    let mut view = db.edit_draft(&input).unwrap();
    drop(db);
    let mut db = Workspace::open(&path, &workspace).unwrap();
    assert_eq!(db.edit_draft(&read).unwrap(), view);
    assert_eq!(rival.edit_draft(&input).unwrap_err().code(), "stale");
    assert_eq!(view["draft"]["composing"], json!(["title"]));
    for trigger in ["pause", "enter", "close", "blur"] {
        let attempt = with(
            &read,
            &view["generation"],
            json!({"action":"submit","op":id(),"field":"title","trigger":trigger,"now":"2041"}),
        );
        view = db.edit_draft(&attempt).unwrap();
        assert_eq!(view["draft"]["pending"], Value::Null);
    }
    assert_eq!(db.generation().unwrap(), seq);
    let export = dir.path().join("plain.jsonl");
    db.export(&export).unwrap();
    assert!(
        !fs::read_to_string(export)
            .unwrap()
            .contains("Private pending input")
    );

    input["composing"] = json!(false);
    input["generation"] = view["generation"].clone();
    view = db.edit_draft(&input).unwrap();
    let mut command = with(
        &read,
        &view["generation"],
        json!({"action":"submit","field":"title","trigger":"blur","now":"42","op":id()}),
    );
    view = db.edit_draft(&command).unwrap();
    let pending = view["draft"]["pending"].clone();
    let confirm = |view: &Value, action: &str| {
        with(
            &read,
            &view["generation"],
            json!({"action":action,"op":pending["op"]}),
        )
    };
    assert_eq!(
        db.edit_draft(&confirm(&view, "acknowledge"))
            .unwrap_err()
            .code(),
        "absent"
    );
    let ack = rival.execute("issue.update", &pending, &|| false).unwrap();
    input["text"] = json!("Later");
    input["generation"] = view["generation"].clone();
    view = db.edit_draft(&input).unwrap();
    assert_eq!(
        db.edit_draft(&confirm(&view, "rejected"))
            .unwrap_err()
            .code(),
        "conflict"
    );
    drop(db);
    let mut db = Workspace::open(&path, &workspace).unwrap();
    assert_eq!(db.edit_draft(&read).unwrap(), view);
    view = db.edit_draft(&confirm(&view, "acknowledge")).unwrap();
    assert_eq!(view["draft"]["base"], ack["revision"]);
    assert_eq!(view["draft"]["title"], "Later");
    assert_eq!(view["draft"]["group"]["before"], "Original");

    command["generation"] = view["generation"].clone();
    assert_eq!(db.edit_draft(&command).unwrap_err().code(), "op_reused");
    command["op"] = json!(id());
    view = db.edit_draft(&command).unwrap();
    let pending = &view["draft"]["pending"];
    rival.execute("issue.update", pending, &|| false).unwrap();
    let confirmed = db
        .edit_draft(&with(
            &read,
            &view["generation"],
            json!({"action":"acknowledge","op":pending["op"]}),
        ))
        .unwrap();
    let group = &confirmed["draft"]["group"];
    assert_eq!(group["before"], "Original");
    assert_eq!(group["after"], "Later");
    assert_eq!(group["sequence"], "3");
    assert_eq!(confirmed["draft"]["settled"], true);
    db.edit_draft(&with(
        &read,
        &confirmed["generation"],
        json!({"action":"discard"}),
    ))
    .unwrap();
    assert!(db.edit_draft(&read).unwrap()["draft"].is_null());
    assert_eq!(rival.edit_draft(&input).unwrap_err().code(), "stale");
    drop(db);
    let mut db = Workspace::open(&path, &workspace).unwrap();
    let archive = dir.path().join(format!(
        ".drafts-{}/group-{}",
        db.incarnation(),
        read["issue"].as_str().unwrap()
    ));
    let bytes = fs::read(archive).unwrap();
    for private in ["Original", "Private pending input", "Later"] {
        assert!(!String::from_utf8_lossy(&bytes).contains(private));
    }
    let mut history = read.clone();
    history["action"] = json!("history");
    let projected = db.edit_draft(&history).unwrap();
    let shown = &projected["history"]["items"];
    assert_eq!(shown.as_array().unwrap().len(), 2);
    assert_eq!(shown[0]["sequence"], "3");
    assert_eq!(shown[0]["ordinal"], "0");
    assert_eq!(shown[0]["group"]["before"], "Original");
    assert_eq!(shown[0]["group"]["after"], "Later");
    assert_eq!(shown[0]["group"]["firstSequence"], "2");
    assert_eq!(shown[0]["group"]["op"], pending["op"]);
    let raw = db
        .query("issue.history", &json!({"issue":read["issue"]}), &|| false)
        .unwrap();
    assert_eq!(raw["items"].as_array().unwrap().len(), 3);
    input["generation"] = Value::Null;
    input["base"] = confirmed["draft"]["base"].clone();
    input["text"] = json!("New session");
    let opened = db.edit_draft(&input).unwrap();
    command["op"] = json!(id());
    command["generation"] = opened["generation"].clone();
    let armed = db.edit_draft(&command).unwrap();
    db.execute("issue.update", &armed["draft"]["pending"], &|| false)
        .unwrap();
    db.edit_draft(&with(
        &read,
        &armed["generation"],
        json!({"action":"acknowledge","op":command["op"]}),
    ))
    .unwrap();
    let projected = db.edit_draft(&history).unwrap();
    let shown = &projected["history"]["items"];
    assert_eq!(shown.as_array().unwrap().len(), 3);
    assert_eq!(shown[0]["group"]["before"], "Later");
    assert_eq!(shown[1]["group"]["before"], "Original");
    history["selected"] = pending["op"].clone();
    let selected = db.edit_draft(&history).unwrap();
    assert!(selected["history"]["items"][0]["group"]["after"].is_null());
    assert_eq!(selected["history"]["items"][1]["group"]["after"], "Later");

    let row = db
        .query("issue.get", &json!({"issue":read["issue"]}), &|| false)
        .unwrap();
    let preview = db
        .query(
            "issue.deletePreview",
            &json!({"issue":read["issue"],"action":"delete"}),
            &|| false,
        )
        .unwrap();
    db.execute("issue.delete",&json!({"issue":read["issue"],"incarnation":read["incarnation"],"op":id(),
        "expected":row["revision"],"observed":row["observed"],"viewSequence":preview["viewSequence"],
        "scopeDigest":preview["scopeDigest"]}),&||false).unwrap();
    assert_eq!(db.edit_draft(&history).unwrap_err().code(), "absent");
}

#[test]
fn different_durable_intent_cannot_acknowledge_or_rebase_a_stale_draft() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&dir.path().join("local.db"), "First").unwrap();
    let (read, mut input) = setup(&mut db);
    input["composing"] = json!(false);
    let mut view = db.edit_draft(&input).unwrap();
    let op = id();
    let mut command = with(
        &read,
        &view["generation"],
        json!({"action":"submit","op":op,"field":"title","trigger":"close","now":"41"}),
    );
    view = db.edit_draft(&command).unwrap();
    let mut other = view["draft"]["pending"].clone();
    other["patch"]["title"] = json!("Externally confirmed");
    db.execute("issue.update", &other, &|| false).unwrap();
    let mut reply = with(
        &read,
        &view["generation"],
        json!({"action":"acknowledge","op":op}),
    );
    assert_eq!(db.edit_draft(&reply).unwrap_err().code(), "absent");
    reply["action"] = json!("rejected");
    view = db.edit_draft(&reply).unwrap();
    assert_eq!(view["draft"]["title"], input["text"]);
    command["op"] = json!(id());
    command["generation"] = view["generation"].clone();
    view = db.edit_draft(&command).unwrap();
    assert_eq!(
        db.execute("issue.update", &view["draft"]["pending"], &|| false)
            .unwrap_err()
            .code(),
        "stale"
    );
    assert_eq!(db.edit_draft(&read).unwrap(), view);
}

#[cfg(unix)]
#[test]
fn damaged_or_linked_checkpoint_cannot_be_replaced_or_disclosed() {
    use std::os::unix::fs::{MetadataExt, symlink};
    let dir = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&dir.path().join("local.db"), "First").unwrap();
    let (read, input) = setup(&mut db);
    db.edit_draft(&input).unwrap();
    let path = dir
        .path()
        .join(format!(".drafts-{}", db.incarnation()))
        .join(read["issue"].as_str().unwrap());
    assert_eq!(path.metadata().unwrap().mode() & 0o077, 0);
    fs::write(&path, b"corrupted").unwrap();
    assert_eq!(db.edit_draft(&input).unwrap_err().code(), "storage");
    assert_eq!(fs::read(&path).unwrap(), b"corrupted");
    fs::remove_file(&path).unwrap();
    let unrelated = dir.path().join("another");
    fs::write(&unrelated, b"untouched").unwrap();
    symlink(&unrelated, &path).unwrap();
    assert_eq!(db.edit_draft(&input).unwrap_err().code(), "denied");
    assert_eq!(fs::read(&unrelated).unwrap(), b"untouched");
}
