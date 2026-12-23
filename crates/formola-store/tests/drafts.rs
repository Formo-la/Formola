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
    db.execute(
        "issue.create",
        &json!({"op":id(),"incarnation":incarnation,"issue":issue,"fields":{"title":"Original"}}),
        &|| false,
    )
    .unwrap();
    let read = json!({"v":1,"issue":issue,"incarnation":incarnation,"action":"read"});
    let mut input = read.clone();
    input.as_object_mut().unwrap().extend(json!({"action":"input","generation":null,"over":"Original",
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
    input["over"] = json!("Later");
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
    assert_eq!(view["draft"]["stale"], json!([]));
    command["op"] = json!(id());
    command["generation"] = view["generation"].clone();
    view = db.edit_draft(&command).unwrap();
    assert_eq!(view["draft"]["pending"], Value::Null);
    assert_eq!(view["draft"]["stale"], json!(["title"]));
    assert_eq!(db.edit_draft(&read).unwrap(), view);
}

/// The answer to a save got lost. A receipt says that it happened. Without one
/// it never did here, and it never will.
#[test]
fn a_lost_save_is_settled_for_good() {
    for (happened, opening) in [(true, false), (false, false), (true, true), (false, true)] {
        let dir = tempfile::tempdir().unwrap();
        let mut db = Workspace::create(&dir.path().join("local.db"), "First").unwrap();
        let (read, mut input) = setup(&mut db);
        input["composing"] = json!(false);
        let view = db.edit_draft(&input).unwrap();
        let submit =
            json!({"action":"submit","op":id(),"field":"title","trigger":"close","now":"41"});
        let sent = db
            .edit_draft(&with(&read, &view["generation"], submit))
            .unwrap();
        let pending = &sent["draft"]["pending"];
        if happened {
            db.execute("issue.update", pending, &|| false).unwrap();
        }
        let settle = |op: &Value| {
            with(
                &read,
                &sent["generation"],
                json!({"action":"settle","op":op}),
            )
        };
        assert_eq!(
            db.edit_draft(&settle(&json!(id()))).unwrap_err().code(),
            "stale"
        );
        let mut resume = read.clone();
        resume["action"] = json!("resume");
        let mut injected = resume.clone();
        injected["op"] = pending["op"].clone();
        assert_eq!(db.edit_draft(&injected).unwrap_err().code(), "invalid");
        assert_eq!(db.edit_draft(&read).unwrap(), sent);
        let view = if opening {
            db.edit_draft(&resume).unwrap()
        } else {
            db.edit_draft(&settle(&pending["op"])).unwrap()
        };
        assert_eq!(db.edit_draft(&resume).unwrap(), view);
        assert_ne!(view["generation"], sent["generation"]);
        assert_eq!(view["draft"]["title"], input["text"]);
        assert_eq!(view["draft"]["pending"], Value::Null);
        assert_eq!(view["draft"]["settled"], happened);
        let text = |v: &Value| v.as_str().unwrap().to_owned();
        let again = db.commit_pending(
            &formola_core::IssueId::parse(&text(&read["issue"])).unwrap(),
            &text(&sent["generation"]),
            &formola_core::OperationId::parse(&text(&pending["op"])).unwrap(),
            &|| false,
        );
        assert_eq!(again.unwrap_err().code(), "stale");
        let now = db
            .query("issue.get", &json!({"issue":read["issue"]}), &|| false)
            .unwrap();
        assert_eq!(now["title"] == input["text"], happened);
    }
}

/// Two running copies of Formola take turns. Neither fails because the other
/// one is just at it.
#[test]
fn another_process_is_worth_a_short_wait() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&dir.path().join("local.db"), "First").unwrap();
    let (read, input) = setup(&mut db);
    let view = db.edit_draft(&input).unwrap();
    let lock = format!(".drafts-{}.lock", db.incarnation());
    let other = fs::File::open(dir.path().join(lock)).unwrap();
    other.lock().unwrap();
    assert_eq!(db.edit_draft(&read).unwrap_err().code(), "busy");
    std::thread::scope(|threads| {
        threads.spawn(|| {
            std::thread::sleep(std::time::Duration::from_millis(30));
            other.unlock().unwrap();
        });
        assert_eq!(db.edit_draft(&read).unwrap(), view);
    });
}

/// Someone else works on the same issue. Their other changes are in nobody's
/// way, and where they wrote the same text, both stay until somebody chooses.
#[test]
fn typing_goes_on_while_another_writer_changes_the_issue() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut db = Workspace::create(&path, "First").unwrap();
    let workspace = db.workspace().to_owned();
    let mut rival = Workspace::open(&path, &workspace).unwrap();
    let (read, mut input) = setup(&mut db);
    let about = json!({"issue":read["issue"]});
    let mut change = |method: &str, extra: Value| {
        let row = rival.query("issue.get", &about, &|| false).unwrap();
        let mut update = json!({"op":id(),"incarnation":read["incarnation"],"issue":read["issue"],
            "expected":row["revision"]});
        update
            .as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let receipt = rival.execute(method, &update, &|| false).unwrap();
        receipt["revision"].clone()
    };
    let submit = |view: &Value| {
        with(
            &read,
            &view["generation"],
            json!({"action":"submit","op":id(),"field":"title","trigger":"blur","now":"42"}),
        )
    };
    let commit = |db: &mut Workspace, view: &Value| {
        let sent = db.edit_draft(&submit(view)).unwrap();
        let pending = sent["draft"]["pending"].clone();
        if pending.is_null() {
            return sent;
        }
        let parse = |v: &Value| v.as_str().unwrap().to_owned();
        db.commit_pending(
            &formola_core::IssueId::parse(&parse(&pending["issue"])).unwrap(),
            &parse(&sent["generation"]),
            &formola_core::OperationId::parse(&parse(&pending["op"])).unwrap(),
            &|| false,
        )
        .unwrap()
        .recovery
        .unwrap()
    };
    // The status changed before the first letter, and again before the save.
    change("issue.update", json!({"patch":{"status":"review"}}));
    input["composing"] = json!(false);
    let view = db.edit_draft(&input).unwrap();
    assert_eq!(view["draft"]["stale"], json!([]));
    change("issue.update", json!({"patch":{"status":"done"}}));
    let view = commit(&mut db, &view);
    assert_eq!(view["draft"]["settled"], true);
    let row = db.query("issue.get", &about, &|| false).unwrap();
    assert_eq!(row["title"], "Private pending input");
    assert_eq!(row["status"], "done");

    // They name it before the next letter arrives here.
    let named = change("issue.update", json!({"patch":{"title":"Theirs"}}));
    input["generation"] = view["generation"].clone();
    input["over"] = json!("Private pending input");
    input["text"] = json!("Private pending input, longer");
    let view = db.edit_draft(&input).unwrap();
    assert_eq!(view["draft"]["stale"], json!(["title"]));
    assert_eq!(view["draft"]["base"], named);
    drop(db);
    let mut db = Workspace::open(&path, &workspace).unwrap();
    let view = commit(&mut db, &view);
    assert_eq!(view["draft"]["stale"], json!(["title"]), "Still to choose");
    assert_eq!(view["draft"]["title"], input["text"]);
    let row = db.query("issue.get", &about, &|| false).unwrap();
    assert_eq!(row["title"], "Theirs");
    // This writer has seen both now.
    input["generation"] = view["generation"].clone();
    input["over"] = json!("Theirs");
    let view = db.edit_draft(&input).unwrap();
    let view = commit(&mut db, &view);
    assert_eq!(view["draft"]["settled"], true);
    let row = db.query("issue.get", &about, &|| false).unwrap();
    assert_eq!(row["title"], input["text"]);

    // They move it to Trash. The text stays, and is saved once it is back.
    let preview = |db: &mut Workspace, action: &str| {
        let mut ask = about.clone();
        ask["action"] = json!(action);
        let seen = db.query("issue.deletePreview", &ask, &|| false).unwrap();
        json!({"viewSequence":seen["viewSequence"],"scopeDigest":seen["scopeDigest"]})
    };
    let mut watcher = Workspace::open(&path, &workspace).unwrap();
    change("issue.delete", preview(&mut watcher, "delete"));
    input["generation"] = view["generation"].clone();
    input["over"] = input["text"].clone();
    input["text"] = json!("Typed while it went to Trash");
    let view = db.edit_draft(&input).unwrap();
    assert_eq!(db.edit_draft(&submit(&view)).unwrap_err().code(), "absent");
    assert_eq!(db.edit_draft(&read).unwrap(), view);
    change("issue.restore", preview(&mut watcher, "restore"));
    let view = commit(&mut db, &view);
    assert_eq!(view["draft"]["settled"], true);
    let row = db.query("issue.get", &about, &|| false).unwrap();
    assert_eq!(row["title"], "Typed while it went to Trash");
}

/// The answer to a save got lost, and the window shows what is saved by now.
/// The writer takes back what they had typed, and starts anew on that.
#[test]
fn typing_anew_on_a_save_without_an_answer_asks_nothing() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut db = Workspace::create(&path, "First").unwrap();
    let (read, mut input) = setup(&mut db);
    input["composing"] = json!(false);
    let view = db.edit_draft(&input).unwrap();
    let op = id();
    let submit = json!({"action":"submit","op":op,"field":"title","trigger":"blur","now":"42"});
    let sent = db
        .edit_draft(&with(&read, &view["generation"], submit))
        .unwrap();
    db.execute("issue.update", &sent["draft"]["pending"], &|| false)
        .unwrap();
    let escape = json!({"action":"escape","field":"title"});
    let view = db
        .edit_draft(&with(&read, &sent["generation"], escape))
        .unwrap();
    input["generation"] = view["generation"].clone();
    input["over"] = input["text"].clone();
    input["text"] = json!("Typed anew");
    let view = db.edit_draft(&input).unwrap();
    let reconcile = json!({"action":"acknowledge","op":op});
    let view = db
        .edit_draft(&with(&read, &view["generation"], reconcile))
        .unwrap();
    assert_eq!(view["draft"]["title"], "Typed anew");
    assert_eq!(view["draft"]["stale"], json!([]));
    assert_eq!(db.edit_draft(&read).unwrap(), view);
}

/// Sixty-four issues can hold unsaved text. An issue somebody has finished with
/// takes none of these places.
#[test]
fn a_full_folder_lets_go_of_finished_drafts_only() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&dir.path().join("local.db"), "First").unwrap();
    let mut finish = None;
    let mut places = 0;
    let full = loop {
        let (read, mut input) = setup(&mut db);
        input["composing"] = json!(false);
        let view = match db.edit_draft(&input) {
            Ok(view) => view,
            Err(e) => break (e.code(), input),
        };
        places += 1;
        if places == 5 {
            finish = Some((read, view["generation"].clone()));
        }
    };
    assert_eq!((full.0, places), ("limit", 64));

    let (read, generation) = finish.unwrap();
    let submit = with(
        &read,
        &generation,
        json!({"action":"submit","field":"title","trigger":"blur","now":"42","op":id()}),
    );
    let view = db.edit_draft(&submit).unwrap();
    let (issue, op) = (&read["issue"], &view["draft"]["pending"]["op"]);
    let parse = |v: &Value| v.as_str().unwrap().to_owned();
    let sent = db
        .commit_pending(
            &formola_core::IssueId::parse(&parse(issue)).unwrap(),
            view["generation"].as_str().unwrap(),
            &formola_core::OperationId::parse(&parse(op)).unwrap(),
            &|| false,
        )
        .unwrap();
    assert_eq!(sent.recovery.unwrap()["draft"]["settled"], true);
    db.edit_draft(&full.1).unwrap();
    assert!(db.edit_draft(&read).unwrap()["draft"].is_null());
    let folder = dir.path().join(format!(".drafts-{}", db.incarnation()));
    let index = folder.join(format!("group-{}", parse(issue)));
    assert!(index.exists(), "What the history needs stays");
    let (_, one_more) = setup(&mut db);
    assert_eq!(db.edit_draft(&one_more).unwrap_err().code(), "limit");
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

#[test]
fn draft_history_proves_a_long_group_before_counting_visible_entries() {
    use formola_core::{Context, Error, Segment, StorageRow};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("history.db");
    let mut db = Workspace::create(&path, "History").unwrap();
    let (mut history, mut input) = setup(&mut db);
    history["action"] = json!("history");
    input["composing"] = json!(false);
    let mut op = String::new();
    for i in 0..105 {
        input["text"] = json!(format!("Update {i}"));
        let view = db.edit_draft(&input).unwrap();
        op = id();
        let send = with(
            &history,
            &view["generation"],
            json!({"action":"submit","field":"title","trigger":"blur","now":"42","op":op}),
        );
        let pending = db.edit_draft(&send).unwrap();
        db.execute("issue.update", &pending["draft"]["pending"], &|| false)
            .unwrap();
        let confirmed = db
            .edit_draft(&with(
                &history,
                &pending["generation"],
                json!({"action":"acknowledge","op":op}),
            ))
            .unwrap();
        input["generation"] = confirmed["generation"].clone();
        input["over"] = input["text"].clone();
    }
    let before = db.generation().unwrap();
    let view = db.edit_draft(&history).unwrap();
    assert_eq!(db.generation().unwrap(), before);
    let items = &view["history"]["items"];
    assert_eq!(items.as_array().unwrap().len(), 2);
    assert_eq!(items[0]["group"]["before"], "Original");
    assert_eq!(items[0]["group"]["after"], "Update 104");
    assert_eq!(view["history"]["truncated"], false);
    let checkpoint = fs::read(
        dir.path()
            .join(format!(".drafts-{}", db.incarnation()))
            .join(history["issue"].as_str().unwrap()),
    )
    .unwrap();
    let state = db.state().unwrap();
    let context = Context::local("", 0);
    assert_eq!(
        state
            .draft_history(&context, &history, Some(&checkpoint))
            .unwrap(),
        view
    );
    let mut changes = Vec::new();
    let mut events = std::collections::BTreeMap::new();
    let mut rows = Vec::new();
    for r in state.snapshot().unwrap() {
        match r.kind.as_str() {
            "history" => changes.push(r),
            "event" => {
                events.insert(r.id.clone(), r);
            }
            "issue" | "local" => rows.push(r),
            _ => {}
        }
    }
    let segment = Segment::read(rows).unwrap();
    let row = |r: &StorageRow| StorageRow {
        kind: r.kind.clone(),
        id: r.id.clone(),
        data: r.data.clone(),
    };
    let previous = |before: usize| Ok(changes[..before.min(changes.len())].last().map(row));
    // A valid-looking event under the selected operation is insufficient
    // when the last value differs from the actual surviving issue tag.
    for (field, substitute) in [
        ("title", json!("Changed after acceptance")),
        ("life", json!("deleted")),
        ("priority", json!("urgent")),
    ] {
        let raw = segment
            .draft_history(&context, &history, Some(&checkpoint), previous, |tag| {
                let mut event = row(events.get(tag).unwrap());
                if tag == op {
                    let mut body: Value = serde_json::from_slice(&event.data).unwrap();
                    body["changes"][0]["values"][field] = substitute.clone();
                    event.data = serde_json::to_vec(&body).unwrap();
                }
                Ok(Some(event))
            })
            .unwrap();
        assert_eq!(raw["history"]["items"][0]["op"], op);
        assert!(raw["history"]["items"][0].get("group").is_none());
        assert_eq!(raw["history"]["truncated"], true);
    }
    let missing = &changes[50];
    let missing: Value = serde_json::from_slice(&missing.data).unwrap();
    let raw = segment
        .draft_history(&context, &history, Some(&checkpoint), previous, |tag| {
            Ok(if tag == missing["op"] {
                None
            } else {
                events.get(tag).map(row)
            })
        })
        .unwrap();
    assert_eq!(raw["history"]["items"].as_array().unwrap().len(), 100);
    assert_eq!(raw["history"]["items"][0]["op"], op);
    assert!(raw["history"]["items"][0].get("group").is_none());
    assert_eq!(raw["history"]["truncated"], true);
    assert_eq!(
        segment
            .draft_history(&context, &history, Some(&checkpoint), previous, |_| Err(
                Error::storage_error()
            ))
            .unwrap_err()
            .code(),
        "storage"
    );
    assert_eq!(
        segment
            .draft_history(
                &context,
                &history,
                Some(&checkpoint),
                |_| Ok(Some(row(&changes[105]))),
                |tag| Ok(events.get(tag).map(row))
            )
            .unwrap_err()
            .code(),
        "storage"
    );
}

#[test]
fn dispatch_from_recovery_preserves_unknown_identity_across_close_and_new_text() {
    use formola_core::{IssueId, OperationId};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("resume.db");
    let mut db = Workspace::create(&path, "Resume").unwrap();
    let workspace = db.workspace().to_owned();
    let (read, mut input) = setup(&mut db);
    let target = IssueId::parse(read["issue"].as_str().unwrap()).unwrap();
    input["composing"] = json!(false);
    let first = db.edit_draft(&input).unwrap();
    let op = OperationId::parse(&id()).unwrap();
    let submitted=db.edit_draft(&with(&read,&first["generation"],json!({"action":"submit","op":op.as_str(),"field":"title","trigger":"close","now":"42"}))).unwrap();
    let active = submitted["generation"].as_str().unwrap();
    assert_eq!(
        db.commit_pending(&target, active, &op, &|| true)
            .unwrap_err()
            .code(),
        "cancelled"
    );
    assert_eq!(
        db.commit_pending(
            &target,
            active,
            &OperationId::parse(&id()).unwrap(),
            &|| false
        )
        .unwrap_err()
        .code(),
        "stale"
    );
    assert_eq!(db.edit_draft(&read).unwrap(), submitted);
    // A helper can end between the authority commit and private acknowledgment.
    let receipt = db
        .execute("issue.update", &submitted["draft"]["pending"], &|| false)
        .unwrap();
    let committed = db.generation().unwrap();
    drop(db);
    let mut db = Workspace::open(&path, &workspace).unwrap();
    input["generation"] = json!(active);
    input["text"] = json!("Later input");
    let newer = db.edit_draft(&input).unwrap();
    assert_eq!(
        db.commit_pending(&target, active, &op, &|| false)
            .unwrap_err()
            .code(),
        "stale"
    );
    let confirmed = db
        .commit_pending(&target, newer["generation"].as_str().unwrap(), &op, &|| {
            false
        })
        .unwrap();
    assert_eq!(db.generation().unwrap(), committed);
    assert_eq!(confirmed.receipt, receipt);
    let diagnostic = format!("{confirmed:?}");
    assert!(!diagnostic.contains("Later input") && !diagnostic.contains(op.as_str()));
    let view = confirmed.recovery.unwrap();
    assert_eq!(view["draft"]["title"], "Later input");
    assert_eq!(view["draft"]["base"], receipt["revision"]);
    assert!(view["draft"]["pending"].is_null());
    let op = OperationId::parse(&id()).unwrap();
    let next=db.edit_draft(&with(&read,&view["generation"],json!({"action":"submit","op":op.as_str(),"field":"title","trigger":"close","now":"43"}))).unwrap();
    let outcome = db
        .commit_pending(&target, next["generation"].as_str().unwrap(), &op, &|| {
            false
        })
        .unwrap();
    assert_eq!(outcome.receipt["durability"], "local");
    assert_eq!(outcome.recovery.unwrap()["draft"]["settled"], true);
    assert_eq!(db.generation().unwrap(), committed + 1);
}
