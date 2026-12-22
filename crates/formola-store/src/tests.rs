use super::*;
use tempfile::tempdir;

fn fork(path: &Path, w: &Workspace) -> Workspace {
    Workspace::fork(path, &w.state().unwrap(), |_| Ok::<_, Error>(())).unwrap()
}
fn create(w: &Workspace) -> Value {
    json!({"op":random(),"incarnation":w.incarnation(),"issue":random(),
           "fields":{"title":"Offline issue","labels":["rust","draft"]}})
}

#[test]
fn durable_after_lost_response() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut w = Workspace::create(&path, "Core").unwrap();
    let id = w.workspace().to_string();
    let p = create(&w);
    let receipt = w.call("issue.create", &p, &|| false).unwrap();
    assert_eq!(receipt["key"], "COR-1");
    drop(w);
    let mut w = Workspace::open(&path, &id).unwrap();
    assert_eq!(w.execute("issue.create", &p, &|| false).unwrap(), receipt);
    assert_eq!(w.receipt(p["op"].as_str().unwrap()).unwrap(), receipt);
    let mut changed = p.clone();
    changed["fields"]["title"] = json!("changed");
    assert_eq!(
        w.call("issue.create", &changed, &|| false)
            .unwrap_err()
            .code(),
        "op_reused"
    );
    let view = w.call("issue.list", &json!({}), &|| false).unwrap();
    assert_eq!(view["counts"]["open"], 1);
    assert_eq!(view["items"][0]["title"], "Offline issue");
    w.verify().unwrap();
}

#[test]
fn transfer_forks_and_preserves_keys() {
    let dir = tempdir().unwrap();
    let p = dir.path();
    let mut w = Workspace::create(&p.join("origin"), "Core").unwrap();
    let input = create(&w);
    let receipt = w.call("issue.create", &input, &|| false).unwrap();
    let backup = p.join("backup");
    let export = p.join("records.jsonl");
    w.backup(&backup).unwrap();
    w.export(&export).unwrap();
    assert!(w.backup(&backup).is_err());
    assert!(w.export(&export).is_err());
    assert!(Workspace::open(&backup, w.workspace()).is_err());
    let imported = Workspace::import(&p.join("import"), &export).unwrap();
    let restored = Workspace::restore(&p.join("restore"), &backup).unwrap();
    for mut copy in [imported, restored] {
        assert_ne!(copy.workspace(), w.workspace());
        assert_ne!(copy.person(), w.person());
        assert_ne!(copy.incarnation(), w.incarnation());
        let item = copy
            .call("issue.get", &json!({"key":"COR-1"}), &|| false)
            .unwrap();
        assert_eq!(item["issue"], input["issue"]);
        assert_ne!(item["revision"], receipt["revision"]);
        assert_eq!(
            copy.receipt(input["op"].as_str().unwrap())
                .unwrap_err()
                .code(),
            "absent"
        );
        let write = copy
            .call("issue.create", &create(&copy), &|| false)
            .unwrap();
        assert_eq!(write["key"], format!("{}-1", copy.prefix()));
        assert_eq!(copy.prefix().len(), 15);
        copy.verify().unwrap();
    }
    let mut bytes = std::fs::read(&export).unwrap();
    bytes[30] ^= 1;
    std::fs::write(&export, bytes).unwrap();
    assert!(Workspace::import(&p.join("corrupt"), &export).is_err());
    assert!(!p.join("corrupt").exists());
    w.verify().unwrap();
}

fn cancel_at(n: u32) -> impl Fn() -> bool {
    let calls = std::cell::Cell::new(0);
    move || {
        calls.set(calls.get() + 1);
        calls.get() == n
    }
}

#[test]
fn cancellation_and_disk_full_neither_consume_keys_nor_publish_receipts() {
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let mut w = Workspace::create(&p, "Core").unwrap();
    let mut request = create(&w);
    let op = request["op"].as_str().unwrap().to_owned();
    for n in 1..=3 {
        assert_eq!(
            w.call("issue.create", &request, &cancel_at(n))
                .unwrap_err()
                .code(),
            "cancelled"
        );
        assert_eq!(w.receipt(&op).unwrap_err().code(), "absent");
        w.verify().unwrap();
    }
    let pages: u64 = w
        .conn
        .pragma_query_value(None, "page_count", |r| r.get(0))
        .unwrap();
    w.conn.pragma_update(None, "max_page_count", pages).unwrap();
    request["fields"]["body"] = json!("A".repeat(8_192));
    let failed = w.execute("issue.create", &request, &|| false).unwrap_err();
    assert_eq!(failed.code(), "storage");
    assert_eq!(w.receipt(&op).unwrap_err().code(), "absent");
    let workspace = w.workspace().to_owned();
    drop(w);
    let mut w = Workspace::open(&p, &workspace).unwrap();
    let receipt = w.execute("issue.create", &request, &|| false).unwrap();
    assert_eq!(receipt["key"], "COR-1");
    assert_eq!(w.receipt(&op).unwrap(), receipt);
    w.verify().unwrap();
}

#[test]
fn competing_writers_serialize_and_revalidate() {
    use std::sync::{Arc, Barrier};
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let mut a = Workspace::create(&p, "Core").unwrap();
    let mut b = Workspace::open(&p, a.workspace()).unwrap();
    let make = create(&a);
    let lock = a
        .conn
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .unwrap();
    assert_eq!(
        b.execute("issue.create", &make, &|| false)
            .unwrap_err()
            .code(),
        "busy"
    );
    drop(lock);
    let receipt = a.execute("issue.create", &make, &|| false).unwrap();
    assert_eq!(b.receipt(make["op"].as_str().unwrap()).unwrap(), receipt);
    let id = a.workspace().to_owned();
    let gate = Arc::new(Barrier::new(2));
    let run = |mut w: Workspace, title: &str| {
        let gate = gate.clone();
        let request = json!({"issue":make["issue"],"op":random(),"expected":receipt["revision"],"incarnation":w.incarnation(),"patch":{"title":title}});
        std::thread::spawn(move || {
            gate.wait();
            let outcome = w.execute("issue.update", &request, &|| false);
            (request, outcome)
        })
    };
    let first = run(a, "writer-a");
    let second = run(b, "writer-b");
    let outcomes = [first.join().unwrap(), second.join().unwrap()];
    assert_eq!(outcomes.iter().filter(|(_, x)| x.is_ok()).count(), 1);
    let mut w = Workspace::open(&p, &id).unwrap();
    for (request, outcome) in outcomes {
        let op = request["op"].as_str().unwrap();
        match outcome {
            Ok(receipt) => assert_eq!(w.receipt(op).unwrap(), receipt),
            Err(error) => {
                // An expired lock wait precedes revision checking. Verify that
                // the losing request never committed before replaying it.
                assert!(!error.unknown());
                assert!(matches!(error.code(), "busy" | "stale"));
                assert_eq!(w.receipt(op).unwrap_err().code(), "absent");
                let retry = w.execute("issue.update", &request, &|| false).unwrap_err();
                assert_eq!(retry, Error::stale());
                assert_eq!(w.receipt(op).unwrap_err().code(), "absent");
            }
        }
    }
    w.verify().unwrap();
    assert_eq!(w.state().unwrap().head(), 2);
}

#[test]
fn process_loss_before_and_after_commit() {
    const PHASE: &str = "FORMOLA_STORE_FAULT_TEST_PHASE";
    if let Ok(phase) = std::env::var(PHASE) {
        let id = std::env::var("FORMOLA_STORE_FAULT_TEST_ID").unwrap();
        let mut db = Workspace::open(Path::new("db"), &id).unwrap();
        let command = serde_json::from_slice(&std::fs::read("input").unwrap()).unwrap();
        let last = cancel_at(3);
        db.execute("issue.create", &command, &|| {
            if last() && phase == "rollback" {
                std::process::exit(23)
            }
            false
        })
        .unwrap();
        // Bypass Drop before the caller receives a receipt.
        std::process::exit(24);
    }
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let w = Workspace::create(&p, "Core").unwrap();
    let request = create(&w);
    let id = w.workspace().to_owned();
    drop(w);
    std::fs::write(
        d.path().join("input"),
        serde_json::to_vec(&request).unwrap(),
    )
    .unwrap();
    for (phase, code) in [("rollback", 23), ("commit", 24)] {
        let child = std::process::Command::new(std::env::current_exe().unwrap())
            .current_dir(d.path())
            .env(PHASE, phase)
            .env("FORMOLA_STORE_FAULT_TEST_ID", &id)
            .args(["--exact", "tests::process_loss_before_and_after_commit"])
            .output()
            .unwrap();
        assert_eq!(child.status.code(), Some(code));
        let mut w = Workspace::open(&p, &id).unwrap();
        w.verify().unwrap();
        let receipt = w.receipt(request["op"].as_str().unwrap());
        if phase == "rollback" {
            assert_eq!(receipt.unwrap_err().code(), "absent");
            assert_eq!(w.state().unwrap().head(), 0);
        } else {
            let retry = w.call("issue.create", &request, &|| false).unwrap();
            assert_eq!(receipt.unwrap(), retry);
            assert_eq!(retry["key"], "COR-1");
            assert_eq!(w.state().unwrap().head(), 1);
        }
    }
}

#[test]
fn unsupported_layout_and_migration_rollback() {
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let backup = d.path().join("before");
    let s = State::new(&random(), "Core", &random(), &random(), &random()).unwrap();
    tempfile::NamedTempFile::new_in(d.path())
        .unwrap()
        .persist_noclobber(&p)
        .unwrap();
    let mut c = sql::open(&p, true).unwrap();
    sql::init(&mut c, &s, &sql::anchor(&p).unwrap(), 1, None).unwrap();
    continuity::Floor::new(
        &p,
        &sql::anchor(&p).unwrap(),
        s.workspace(),
        s.incarnation(),
    )
    .create(1)
    .unwrap();
    assert_eq!(
        Workspace::open(&p, s.workspace()).err().unwrap().code(),
        "incompatible"
    );
    let pages: u64 = c
        .pragma_query_value(None, "page_count", |r| r.get(0))
        .unwrap();
    c.pragma_update(None, "max_page_count", pages + 1).unwrap();
    assert!(sql::migrate(&mut c).is_err());
    assert_eq!(sql::inspect(&c).unwrap(), 1);
    sql::integrity(&c).unwrap();
    drop(c);
    let reader = sql::lease(&p, false, ".lease").unwrap();
    assert_eq!(
        Workspace::upgrade(&p, s.workspace(), &backup)
            .unwrap_err()
            .code(),
        "busy"
    );
    drop(reader);
    assert!(!backup.exists());
    Workspace::upgrade(&p, s.workspace(), &backup).unwrap();
    assert_eq!(
        sql::inspect(&sql::open(&backup, false).unwrap()).unwrap(),
        1
    );
    let mut w = Workspace::open(&p, s.workspace()).unwrap();
    w.verify().unwrap();
    let db = sql::open(&p, true).unwrap();
    db.pragma_update(None, "user_version", sql::VERSION + 1)
        .unwrap();
    assert_eq!(
        w.call("issue.create", &create(&w), &|| false)
            .unwrap_err()
            .code(),
        "incompatible"
    );
    assert_eq!(
        Workspace::open(&p, s.workspace()).err().unwrap().code(),
        "incompatible"
    );
}

#[test]
fn bad_row_blocks_unrelated_writes_without_confusing_disk_full() {
    let d = tempdir().unwrap();
    let path = d.path().join("latch");
    let mut w = Workspace::create(&path, "Core").unwrap();
    let p = create(&w);
    w.execute("issue.create", &p, &|| false).unwrap();
    let tx = w.conn.transaction().unwrap();
    tx.execute("UPDATE records SET payload=x'7878' WHERE kind='issue'", [])
        .unwrap();
    sql::clean(&tx).unwrap(); // model damage that didn't go through SQL
    tx.commit().unwrap();
    assert_eq!(
        w.query("issue.get", &json!({"issue":p["issue"]}), &|| false)
            .unwrap_err()
            .code(),
        "storage"
    );
    assert_eq!(
        w.execute("issue.create", &create(&w), &|| false)
            .unwrap_err()
            .code(),
        "storage"
    );
}

#[test]
fn corruption_is_distinct_from_projection_repair() {
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let mut w = Workspace::create(&p, "Core").unwrap();
    w.call("issue.create", &create(&w), &|| false).unwrap();
    w.conn.execute("DELETE FROM labels", []).unwrap();
    assert_eq!(w.verify().unwrap_err().code(), "storage");
    w.rebuild_projections().unwrap();
    w.verify().unwrap();
    w.conn
        .execute("UPDATE records SET payload=x'7878' WHERE kind='issue'", [])
        .unwrap();
    assert_eq!(w.rebuild_projections().unwrap_err().code(), "storage");
    assert_eq!(
        Workspace::open(&p, w.workspace()).err().unwrap().code(),
        "storage"
    );
    let dest = d.path().join("backup");
    assert!(w.backup(&dest).is_err());
    assert!(!dest.exists());
}

#[test]
fn approval_debit_replay_and_local_only_audit() {
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let mut w = Workspace::create(&p, "Core").unwrap();
    let request = create(&w);
    let created = w.call("issue.create", &request, &|| false).unwrap();
    let (grant, op) = (random(), random());
    let review = json!({"issue":request["issue"],"patch":{"status":"review"},"expected":created["revision"]});
    assert!(w.can_delegate().unwrap());
    assert_eq!(
        w.delegate(&grant, &op, "issue.update", &review, &cancel_at(3))
            .unwrap_err()
            .code(),
        "cancelled"
    );
    assert_eq!(w.delegation_log(&grant).unwrap(), json!([]));
    let first = w
        .delegate(&grant, &op, "issue.update", &review, &|| false)
        .unwrap();
    assert_eq!(first["op"], op);
    assert_eq!(w.delegated_receipt(&grant, &op).unwrap(), first);
    let id = w.workspace().to_string();
    drop(w);
    let mut w = Workspace::open(&p, &id).unwrap();
    assert_eq!(
        w.delegate(&grant, &op, "issue.update", &review, &|| false)
            .unwrap(),
        first
    );
    let mut changed = review.clone();
    changed["expected"] = first["revision"].clone();
    assert_eq!(
        w.delegate(&grant, &op, "issue.update", &changed, &|| false)
            .unwrap_err()
            .code(),
        "op_reused"
    );
    assert_eq!(
        w.delegate(&grant, &random(), "issue.update", &changed, &|| false)
            .unwrap_err()
            .code(),
        "denied"
    );
    let mut rev = first["revision"].clone();
    for i in 0..=3 {
        let c = json!({"issue":request["issue"],"expected":rev,"comment":random(),"body":"private progress"});
        let ref_op = random();
        let result = w.delegate(&grant, &ref_op, "comment.create", &c, &|| false);
        if i < 3 {
            let write = result.unwrap();
            assert_eq!(write["comment"], c["comment"]);
            assert_eq!(
                w.delegate(&grant, &ref_op, "comment.create", &c, &|| false)
                    .unwrap(),
                write
            );
            assert_eq!(
                w.delegate(&grant, &random(), "comment.create", &c, &|| false)
                    .unwrap_err()
                    .code(),
                "op_reused"
            );
            rev = write["revision"].clone();
        } else {
            assert_eq!(result.unwrap_err().code(), "denied")
        }
    }
    let audit = w.delegation_log(&grant).unwrap();
    let log = audit.as_array().unwrap();
    assert_eq!(log.len(), 4);
    for entry in log {
        assert_ne!(entry["op"], entry["internal_op"]);
        assert_eq!(entry["principal"], w.person());
        assert_eq!(entry["issue"], request["issue"]);
        assert_eq!(entry["outcome"], "committed");
    }
    assert!(!audit.to_string().contains("private progress"));
    let transfer = w.state().unwrap().export_jsonl().unwrap();
    assert!(!String::from_utf8(transfer).unwrap().contains(&grant));
    w.verify().unwrap();
}

#[test]
fn sync_cursor_base_ack_and_local_writes_are_atomic() {
    let d = tempdir().unwrap();
    let p = d.path().join("db");
    let mut w = Workspace::create(&p, "Core").unwrap();
    let mut other = Workspace::open(&p, w.workspace()).unwrap();
    let lock = w.sync_lease().unwrap();
    assert_eq!(other.sync_lease().unwrap_err().code(), "busy");
    let (person, device) = (w.person().to_owned(), w.device().to_owned());
    let race = w.sync_apply(0, b"race", &[], |s| {
        other
            .execute("issue.create", &create(&other), &|| false)
            .unwrap();
        s.bind(&person, &device, "owner", 0)
    });
    assert_eq!(race.unwrap_err().code(), "stale");
    assert_eq!(w.sync_record().unwrap(), (0, vec![]));
    assert_eq!(
        w.sync_apply(0, b"initial", &[], |s| s.bind(&person, &device, "owner", 0))
            .unwrap(),
        1
    );
    assert!(!w.can_delegate().unwrap());
    let one = create(&w);
    let two = create(&other);
    let first = w.execute("issue.create", &one, &|| false).unwrap();
    other.execute("issue.create", &two, &|| false).unwrap();
    assert_eq!(w.execute("issue.create", &one, &|| false).unwrap(), first);
    let queue = w.sync_outbox().unwrap();
    assert_eq!(queue.len(), 2);
    assert_eq!(w.sync_pending().unwrap(), 2);
    assert_eq!(queue[0].op(), one["op"]);
    assert_eq!(queue[1].op(), two["op"]);
    // The same queue, as a person can look at it: which edits wait, not what they say.
    let ask = |w: &mut Workspace, p| w.query("sync.pending", &p, &|| false);
    let status = w.query("workspace.status", &json!({}), &|| false).unwrap();
    assert_eq!(status["pending"], "2");
    let page = ask(&mut w, json!({"limit":1})).unwrap();
    let item = &page["items"][0];
    assert_eq!(item["op"], one["op"]);
    assert_eq!(
        (&item["method"], &item["kind"]),
        (&json!("issue.create"), &json!("issue"))
    );
    assert_eq!(
        (&item["issue"], &item["key"]),
        (&one["issue"], &first["key"])
    );
    assert!(
        item["changed"]
            .as_array()
            .unwrap()
            .contains(&json!("title"))
    );
    let next = json!({"limit":1,"cursor":page["next"]});
    let rest = ask(&mut w, next.clone()).unwrap();
    assert_eq!(rest["items"][0]["op"], two["op"]);
    assert_eq!(rest["next"], Value::Null);
    let wrong = ask(&mut w, json!({"limit":1,"front":"x"})).unwrap_err();
    assert_eq!(wrong.code(), "invalid");
    let op = queue[0].op().to_owned();
    let head = w.sync_head().unwrap();
    let mut reviewed = Vec::new();
    w.sync_overlay(head, std::slice::from_ref(&op), &|| false, |e| {
        reviewed.push(e.op().to_owned());
        Ok(())
    })
    .unwrap();
    assert_eq!(reviewed, [queue[1].op()]);
    assert_eq!(
        w.sync_overlay(head, &[], &|| true, |_| panic!("cancelled"))
            .unwrap_err()
            .code(),
        "cancelled"
    );
    assert_eq!(
        w.sync_overlay(head - 1, &[], &|| false, |_| panic!("stale"))
            .unwrap_err()
            .code(),
        "stale"
    );
    assert_eq!(
        w.sync_overlay(head, &[random()], &|| false, |_| panic!("prefix"))
            .unwrap_err()
            .code(),
        "stale"
    );
    assert_eq!(
        w.sync_apply(1, b"skip", &[queue[1].op().to_owned()], |_| Ok(()))
            .unwrap_err()
            .code(),
        "stale"
    );
    assert_eq!(
        w.sync_apply(1, b"unknown", &[op.clone(), random()], |_| Ok(()))
            .unwrap_err()
            .code(),
        "stale"
    );
    assert_eq!(w.sync_outbox().unwrap().len(), 2);
    assert_eq!(w.sync_record().unwrap(), (1, b"initial".to_vec()));
    let before = w.state().unwrap();
    let skipped = queue[1].op().to_owned();
    assert_eq!(
        w.sync_ack(1, b"bad", &[skipped]).unwrap_err().code(),
        "stale"
    );
    assert_eq!(
        w.sync_ack(1, b"bad", &[op.clone(), random()])
            .unwrap_err()
            .code(),
        "stale"
    );
    assert_eq!(
        w.sync_ack(1, b"bad", &vec![op.clone(); 65])
            .unwrap_err()
            .code(),
        "limit"
    );
    assert_eq!(w.sync_pending().unwrap(), 2);
    assert_eq!(other.sync_ack(1, b"next", &[op]).unwrap(), 2);
    assert!(before == w.state().unwrap());

    // The server confirmed the first one, so the old place in the list is gone.
    assert_eq!(ask(&mut w, next).unwrap_err().code(), "cursor_reset");
    assert_eq!(ask(&mut w, json!({})).unwrap()["items"][0]["op"], two["op"]);
    assert_eq!(w.sync_cas(1, b"stale").unwrap_err().code(), "stale");
    assert_eq!(w.sync_outbox().unwrap()[0].op(), two["op"]);
    assert_eq!(w.sync_record().unwrap(), (2, b"next".to_vec()));
    assert_eq!(w.purge(0).unwrap_err().code(), "denied");
    let mut fork = fork(&d.path().join("fork"), &w);
    assert_eq!(fork.sync_record().unwrap(), (0, vec![]));
    assert!(!fork.can_delegate().unwrap());
    assert!(fork.sync_outbox().unwrap().is_empty());
    w.verify().unwrap();
    drop(lock);
    other.sync_lease().unwrap();
}

#[test]
fn pending_events_must_match_checked_authority_even_after_later_edits() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut w = Workspace::create(&path, "Core").unwrap();
    let (person, device) = (w.person().to_owned(), w.device().to_owned());
    w.sync_apply(0, b"initial", &[], |s| s.bind(&person, &device, "owner", 0))
        .unwrap();
    let p = create(&w);
    let receipt = w.execute("issue.create", &p, &|| false).unwrap();
    let update = json!({"op":random(),"incarnation":w.incarnation(),"issue":p["issue"],
        "expected":receipt["revision"],"patch":{"title":"Later title"}});
    w.execute("issue.update", &update, &|| false).unwrap();
    let queue = w.sync_outbox().unwrap();
    assert_eq!(queue.len(), 2);
    w.verify().unwrap();

    // This remains a decodable event with the right operation and actor.
    let mut changed = serde_json::to_value(&queue[0]).unwrap();
    assert_eq!(changed["changes"][0]["values"]["title"], "Offline issue");
    changed["changes"][0]["values"]["title"] = json!("Wrong title");
    let forged = serde_json::to_vec(&changed).unwrap();
    let event: formola_core::DomainEvent = serde_json::from_slice(&forged).unwrap();
    assert_eq!(event.op(), queue[0].op());
    assert_eq!(
        w.conn
            .execute(
                "UPDATE outbox SET event=? WHERE op=?",
                params![forged, event.op()],
            )
            .unwrap(),
        1
    );
    // Even if the dirty marker is lost the checked event must still veto it.
    sql::clean(&w.conn).unwrap();
    assert_eq!(w.sync_outbox().err().unwrap().code(), "storage");
    let workspace = w.workspace().to_owned();
    drop(w);
    let mut w = Workspace::open(&path, &workspace).unwrap();
    assert_eq!(w.verify().unwrap_err().code(), "storage");
}

#[cfg(unix)]
#[test]
fn inherited_lease_description_cannot_outlive_the_workspace_owner() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.db");
    let w = Workspace::create(&path, "Core").unwrap();
    // Model the descriptor inherited by a child before exec.
    let inherited = w._lease.0.try_clone().unwrap();
    assert_eq!(
        sql::lease(&path, true, ".lease").unwrap_err().code(),
        "busy"
    );
    drop(w);
    let exclusive = sql::lease(&path, true, ".lease").unwrap();
    drop(inherited);
    assert_eq!(
        sql::lease(&path, true, ".lease").unwrap_err().code(),
        "busy"
    );
    drop(exclusive);
    sql::lease(&path, true, ".lease").unwrap();
}

#[test]
fn protected_rows_cannot_be_erased_or_reordered_by_repair() {
    for damage in [
        "DELETE FROM outbox",
        "UPDATE outbox SET position=position+2",
        "DELETE FROM sync_record",
    ] {
        let dir = tempdir().unwrap();
        let path = dir.path().join("local.db");
        let mut w = Workspace::create(&path, "Core").unwrap();
        let (p, d) = (w.person().to_owned(), w.device().to_owned());
        w.sync_apply(0, b"initial", &[], |s| s.bind(&p, &d, "owner", 0))
            .unwrap();
        w.execute("issue.create", &create(&w), &|| false).unwrap();
        assert_eq!(w.sync_pending().unwrap(), 1);
        w.conn.execute(damage, []).unwrap();
        assert_eq!(w.sync_pending().unwrap_err().code(), "storage");
        assert_eq!(w.sync_record().unwrap_err().code(), "storage");
        assert_eq!(w.rebuild_projections().unwrap_err().code(), "storage");
        let id = w.workspace().to_owned();
        drop(w);
        assert_eq!(Workspace::repair(&path, &id).unwrap_err().code(), "storage");
    }
}

#[test]
fn synthetic_fixture_matches_native_and_exercises_grouped_trash() {
    let s = State::sample(
        "11111111-1111-4111-8111-111111111111",
        "22222222-2222-4222-8222-222222222222",
        "33333333-3333-4333-8333-333333333333",
        "44444444-4444-4444-8444-444444444444",
    )
    .unwrap();
    let portable = s.export_jsonl().unwrap();
    assert!(
        portable == include_bytes!("../fixtures/core-v2.jsonl").as_slice(),
        "synthetic fixture changed"
    );
    let d = tempdir().unwrap();
    let mut w = Workspace::install(&d.path().join("sample"), s, None).unwrap();
    assert!(!w.can_delegate().unwrap());
    assert_eq!(w.sync_cas(0, b"forbidden").unwrap_err().code(), "denied");
    let issue = w
        .query("issue.get", &json!({"key":"COR-128"}), &|| false)
        .unwrap();
    assert_eq!(issue["plan"]["total"], 3);
    let mut revision = issue["revision"].clone();
    for action in ["delete", "restore"] {
        let preview = w
            .query(
                "issue.deletePreview",
                &json!({"issue":issue["issue"],"action":action}),
                &|| false,
            )
            .unwrap();
        let command = json!({"op":random(),"incarnation":w.incarnation(),"issue":issue["issue"],
            "expected":revision,"scopeDigest":preview["scopeDigest"],"viewSequence":preview["viewSequence"]});
        let method = format!("issue.{action}");
        let receipt = w.call(&method, &command, &|| false).unwrap();
        assert_eq!(w.call(&method, &command, &|| false).unwrap(), receipt);
        revision = receipt["revision"].clone();
        let trash = w
            .query("issue.count", &json!({"view":"trash"}), &|| false)
            .unwrap();
        assert_eq!(
            trash["counts"]["total"],
            if action == "delete" { 4 } else { 0 }
        );
        w.verify().unwrap();
    }
    let fork = fork(&d.path().join("fork"), &w);
    assert_eq!(fork.state().unwrap().imported_policies().len(), 1);
}

#[test]
fn deterministic_legacy_transform_preserves_source_and_grace() {
    let d = tempdir().unwrap();
    let p = d.path().join("old.json");
    let old = json!({"name":"Core","schema":1,"issues":[
        {"issue":"22222222-2222-4222-8222-222222222222","title":"Done","status":"done","labels":["work"]},
        {"issue":"11111111-1111-4111-8111-111111111111","title":"Trash","status":"open","deleted":true}
    ]});
    let content = serde_json::to_vec(&old).unwrap();
    std::fs::write(&p, &content).unwrap();
    let mut w = Workspace::migrate_v1(&d.path().join("new"), &p).unwrap();
    assert_eq!(std::fs::read(&p).unwrap(), content);
    assert_eq!(w.purge(clock().unwrap()).unwrap(), 0);
    let first = w
        .query("issue.get", &json!({"key":"COR-1"}), &|| false)
        .unwrap();
    assert_eq!(first["status"], "todo");
    assert_eq!(first["life"], "deleted");
    let next = w
        .query("issue.get", &json!({"key":"COR-2"}), &|| false)
        .unwrap();
    assert_eq!(next["status"], "done");
    assert_eq!(next["labels"], json!(["work"]));
    let old_state = State::from_v1(&old, &random(), &random(), &random(), &random(), 1).unwrap();
    let mut old_fork = Workspace::install(&d.path().join("past"), old_state, None).unwrap();
    assert_eq!(old_fork.purge(2_592_000).unwrap(), 0);
    assert_eq!(old_fork.purge(2_592_001).unwrap(), 1);
    let mut reserved = create(&old_fork);
    reserved["issue"] = first["issue"].clone();
    assert_eq!(
        old_fork
            .execute("issue.create", &reserved, &|| false)
            .unwrap_err()
            .code(),
        "conflict"
    );
    let receipt = old_fork
        .execute("issue.create", &create(&old_fork), &|| false)
        .unwrap();
    assert_eq!(receipt["key"], "COR-3");
    old_fork.verify().unwrap();
}

#[cfg(unix)]
#[test]
fn reject_foreign_identity_open_alias_or_public_file() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let dir = tempdir().unwrap();
    let p = dir.path().join("db");
    let mut w = Workspace::create(&p, "Core").unwrap();
    let id = w.workspace().to_owned();
    assert_eq!(
        Workspace::open(&p, &random()).err().unwrap().code(),
        "denied"
    );
    let other = dir.path().join("alias");
    symlink(&p, &other).unwrap();
    assert!(Workspace::open(&other, &id).is_err());
    let mut q = create(&w);
    q["incarnation"] = json!(random());
    assert_eq!(
        w.call("issue.create", &q, &|| false).unwrap_err().code(),
        "stale"
    );
    let original = dir.path().join("original");
    std::fs::rename(&p, &original).unwrap();
    std::fs::copy(&original, &p).unwrap();
    assert_eq!(
        w.call("issue.create", &create(&w), &|| false)
            .unwrap_err()
            .code(),
        "denied"
    );
    drop(w);
    std::fs::set_permissions(&p, std::fs::Permissions::from_mode(0o644)).unwrap();
    assert_eq!(Workspace::open(&p, &id).err().unwrap().code(), "denied");
}

#[test]
fn rolled_back_file_or_missing_floor_rejects_issuer() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("db");
    let backup = dir.path().join("old");
    let mut w = Workspace::create(&db, "Core").unwrap();
    let id = w.workspace().to_owned();
    w.backup(&backup).unwrap();
    let receipt = w.execute("issue.create", &create(&w), &|| false).unwrap();
    assert_eq!(receipt["key"], "COR-1");
    drop(w);
    // Simulate in-place overwrite with an older, internally valid image.
    let old = std::fs::read(&backup).unwrap();
    std::fs::write(&db, old).unwrap();
    assert_eq!(Workspace::open(&db, &id).err().unwrap().code(), "denied");
    let mut fork = Workspace::restore(&dir.path().join("recovered"), &backup).unwrap();
    assert_ne!(
        fork.execute("issue.create", &create(&fork), &|| false)
            .unwrap()["key"],
        "COR-1"
    );
    std::fs::rename(
        dir.path().join("recovered.floor"),
        dir.path().join("missing"),
    )
    .unwrap();
    assert_eq!(
        fork.execute("issue.create", &create(&fork), &|| false)
            .unwrap_err()
            .code(),
        "denied"
    );
}

#[test]
fn transfer_rejects_forged_history_valid_digest_and_ambiguous_json() {
    use sha2::{Digest, Sha256};
    let original = include_bytes!("../fixtures/core-v2.jsonl");
    let mut lines = original
        .split_inclusive(|b| *b == b'\n')
        .map(|l| serde_json::from_slice::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    let mut trailer = lines.pop().unwrap();
    let history = lines.iter_mut().find(|r| r["kind"] == "history").unwrap();
    history["value"]["changed"] = json!(["arbitrary issue payload"]);
    let mut forged = Vec::new();
    for mut line in lines {
        line.sort_all_objects();
        serde_json::to_writer(&mut forged, &line).unwrap();
        forged.push(b'\n');
    }
    let mut hex = String::new();
    for b in Sha256::digest(&forged) {
        use std::fmt::Write;
        write!(hex, "{b:02x}").unwrap();
    }
    trailer["sha256"] = json!(hex);
    trailer.sort_all_objects();
    serde_json::to_writer(&mut forged, &trailer).unwrap();
    forged.push(b'\n');
    for input in [
        forged,
        b"{\"format\":\"formola\",\"format\":\"formola\"}\n".to_vec(),
        original[..original.len() - 1].to_vec(),
    ] {
        assert!(Workspace::validate_transfer(input).is_err());
    }
}

#[test]
fn migrated_alternatives_and_provenance_survive_full_portable_fork() {
    let d = tempdir().unwrap();
    let path = d.path().join("legacy.json");
    let (actor, target, tag_a, tag_b) = (random(), random(), random(), random());
    let mut legacy = json!({"schema":1,"name":"Team","people":{},"issues":[{
       "issue":target,"title":"Alternative status","status":"open","candidates":{"status":{}}}],
       "history":[{"op":tag_a,"issue":target,"actor":actor,"status":"open"}]});
    legacy["people"][&actor] = json!("Inactive");
    let tags = &mut legacy["issues"][0]["candidates"]["status"];
    tags[&tag_a] = json!("open");
    tags[&tag_b] = json!("done");
    std::fs::write(&path, serde_json::to_vec(&legacy).unwrap()).unwrap();
    let mut migrated = Workspace::migrate_v1(&d.path().join("migrated"), &path).unwrap();
    let transfer = d.path().join("records");
    migrated.export(&transfer).unwrap();
    let mut fork = Workspace::import(&d.path().join("fork"), &transfer).unwrap();
    for w in [&mut migrated, &mut fork] {
        let meta = w.maintenance().unwrap();
        assert_eq!(meta["conflictedRecords"], "1");
        let detail = w
            .query("issue.get", &json!({"issue":target}), &|| false)
            .unwrap();
        assert_eq!(detail["conflicts"], json!(["status"]));
        let events = w
            .query("issue.history", &json!({"issue":target}), &|| false)
            .unwrap();
        assert!(
            events["items"]
                .as_array()
                .unwrap()
                .iter()
                .any(|e| e["op"] == tag_a && e["actor"] == actor && e["status"] == "todo")
        );
        w.verify().unwrap();
    }
}

#[test]
fn bounded_eight_writer_trace_reconstructs_receipts() {
    use std::sync::{Arc, Barrier};
    const CLIENTS: usize = 8;
    let dir = tempdir().unwrap();
    let p = dir.path().join("mixed");
    let mut check = Workspace::create(&p, "Core").unwrap();
    let handles = (0..CLIENTS)
        .map(|_| Workspace::open(&p, check.workspace()).unwrap())
        .collect::<Vec<_>>();
    let barrier = Arc::new(Barrier::new(CLIENTS));
    let workers=handles.into_iter().enumerate().map(|(n,mut w)|{
        let barrier=barrier.clone();
        std::thread::spawn(move || {
            let mut request=create(&w);
            request["fields"]["title"]=json!(format!("Worker {n}"));
            barrier.wait();
            let mut results=Vec::new();
            for step in 0..3 {
                let method=if step==0{"issue.create"}else{"issue.update"};
                let mut retries=0;
                let submit=|w:&mut Workspace| w.execute(method,&request,&||false);
                let receipt=loop {
                    match submit(&mut w) {
                        Ok(r)=>break r,
                        Err(e) if !e.unknown()&&e.code()=="busy"&&retries<16=>{retries+=1;std::thread::yield_now()},
                        Err(e)=>panic!("writer {n} step {step} failed {e}")
                    }
                };
                let patch=if step==0{json!({"body":"offline"})}else{json!({"status":"done"})};
                request=json!({"op":random(),"incarnation":w.incarnation(),"issue":receipt["issue"],"expected":receipt["revision"],"patch":patch});
                results.push(receipt);
            }
            results
        })
    }).collect::<Vec<_>>();
    let receipts = workers
        .into_iter()
        .flat_map(|t| t.join().unwrap())
        .collect::<Vec<_>>();
    assert_eq!(receipts.len(), CLIENTS * 3);
    for r in receipts {
        assert_eq!(check.receipt(r["op"].as_str().unwrap()).unwrap(), r);
    }
    let view = check
        .query("issue.count", &json!({"showDone":true}), &|| false)
        .unwrap();
    assert_eq!(view["counts"]["total"], CLIENTS);
    assert_eq!(view["counts"]["open"], 0);
    check.verify().unwrap();
}

#[test]
fn concurrent_publication_does_not_invalidate_a_pinned_wal_read() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut writer = Workspace::create(&path, "Core").unwrap();
    let mut reader = Workspace::open(&path, writer.workspace()).unwrap();
    let tx = reader.conn.transaction().unwrap();
    let minimum = reader.identity.floor.minimum().unwrap();
    let before = reader.identity.check_at(&tx, minimum).unwrap();
    let op = create(&writer);
    writer.call("issue.create", &op, &|| false).unwrap();
    let after = reader.identity.floor.minimum().unwrap();
    assert_eq!(after, before + 1);
    // A comparison with the *later* floor would wrongly reject this reader.
    assert_eq!(
        reader.identity.check_at(&tx, after).unwrap_err().code(),
        "denied"
    );
    assert_eq!(reader.identity.check_at(&tx, minimum).unwrap(), before);
    tx.commit().unwrap();
    assert_eq!(
        reader.call("issue.count", &json!({}), &|| false).unwrap()["counts"]["open"],
        1
    );
}

// Check the SQLite linked by the application workspace. Downstream hosts
// choose their own compatible SQLite build when embedding the store.

#[test]
fn bundled_sqlite_options() -> rusqlite::Result<()> {
    let db = rusqlite::Connection::open_in_memory()?;
    let enabled = |name: &str| {
        db.query_row("SELECT sqlite_compileoption_used(?1)", [name], |row| {
            row.get::<_, bool>(0)
        })
    };
    for name in [
        "DEFAULT_FOREIGN_KEYS",
        "ENABLE_API_ARMOR",
        "ENABLE_DBSTAT_VTAB",
        "ENABLE_STAT4",
        "THREADSAFE=1",
    ] {
        assert!(enabled(name)?, "Missing bundled option {name}");
    }
    for name in [
        "ENABLE_FTS3",
        "ENABLE_FTS3_PARENTHESIS",
        "ENABLE_FTS5",
        "ENABLE_RTREE",
        "SOUNDEX",
    ] {
        assert!(!enabled(name)?, "Unexpected bundled option {name}");
    }
    Ok(())
}

/// A long-running schedule still offers today's cycle, so reads carry the trusted clock.
#[test]
fn settings_offer_the_cycle_of_the_trusted_clock() {
    let dir = tempdir().unwrap();
    let mut w = Workspace::create(&dir.path().join("cycles"), "Core").unwrap();
    let cycles = json!({"enabled":true,"anchor":"2020-01-06","length":7});
    let revision = w
        .query("workspace.settings", &json!({}), &|| false)
        .unwrap()["revision"]
        .clone();
    w.execute(
        "workspace.update",
        &json!({"op":random(),"incarnation":w.incarnation(),"expected":revision,
            "patch":{"cycles":cycles}}),
        &|| false,
    )
    .unwrap();
    let expected = || formola_core::cycle_windows(&cycles, clock().unwrap()).unwrap();
    let before = expected();
    let settings = w
        .query("workspace.settings", &json!({}), &|| false)
        .unwrap();
    let windows = settings["cycleWindows"].as_array().unwrap();
    // Midnight may pass between the calls.
    assert!(windows == &before || windows == &expected());
    assert!(windows[0]["cycle"].as_u64().unwrap() > 300);
}

#[test]
fn sqlite_matches_domain_across_windows_and_external_writes() {
    let dir = tempdir().unwrap();
    let db = dir.path().join("pages");
    let mut w = Workspace::create(&db, "Core").unwrap();
    let settings = w
        .query("workspace.settings", &json!({}), &|| false)
        .unwrap();
    w.execute("workspace.update", &json!({"op":random(),"incarnation":w.incarnation(),
        "expected":settings["revision"],"patch":{"cycles":{"enabled":true,"anchor":"2028-02-18","length":14}}}), &||false).unwrap();
    let mut ids: Vec<Value> = vec![];
    for i in 0..330 {
        let mut p = create(&w);
        p["fields"] = json!({"title":format!("Row {i}"),
            "body":if i%17==0{"İstanbul اَلْعَرَبِيَّةُ Straße"}else{"équipe"},
            "labels":[if i%3==0 {"north"}else{"south"}],
            "status":(["todo","done","progress","review","backlog","canceled"][i%6]),
            "assignee":if i%3==0{Some(w.person())}else{None},
            "priority":if i%4==0{"high"}else{"none"}});
        if i % 5 == 0 {
            p["fields"]["cycle"] = json!(1 + i % 2);
        }
        if i % 11 == 1 {
            p["fields"]["parent"] = ids[0].clone();
            p["fields"]["rank"] = json!(i.to_string());
        }
        ids.push(p["issue"].clone());
        w.execute("issue.create", &p, &|| false).unwrap();
    }
    let s = w.state().unwrap();
    let c = Context::local(&random(), clock().unwrap());
    let compare = |w: &mut Workspace, method: &str, mut p: Value| {
        for _ in 0..=ids.len() {
            let expected = s.query(&c, method, &p).unwrap();
            let actual = w.query(method, &p, &|| false).unwrap();
            assert_eq!(actual, expected, "{method} {p}");
            if !actual["next"].is_string() {
                return;
            }
            p["cursor"] = actual["next"].clone();
        }
        panic!("nonterminating continuation");
    };
    for p in [
        json!({"limit":9,"showDone":true}),
        json!({"assignee":"me","label":"north","cycle":null,"limit":7}),
        json!({"assignee":null,"priority":"high","groupBy":"none"}),
        json!({"sortBy":"key","limit":13,"groupBy":"none"}),
        json!({"sortBy":"key","status":"done","limit":3}),
        json!({"text":"i\u{307}st","limit":2,"showDone":true}),
        json!({"text":"Row","limit":1,"showDone":true}),
        json!({"text":"no match anywhere","limit":3,"showDone":true}),
        json!({"text":"éQ","sortBy":"key","limit":8}),
        json!({"text":"Cor-12","showDone":true}),
        json!({"text":"south","limit":7,"label":"south","showDone":true}),
        json!({"view":"trash"}),
    ] {
        compare(&mut w, "issue.list", p.clone());
        compare(&mut w, "issue.count", p);
    }
    for params in serde_json::from_str::<Vec<Value>>(include_str!(
        "../../../contracts/local/v2/view-pages.json"
    ))
    .unwrap()
    {
        compare(&mut w, "issue.list", params.clone());
        compare(&mut w, "issue.count", params);
    }
    compare(&mut w, "issue.get", json!({"key":"COR-8"}));
    compare(&mut w, "issue.history", json!({"issue":ids[0]}));
    compare(&mut w, "changes.list", json!({"limit":8}));
    compare(&mut w, "workspace.status", json!({}));
    let mut count = json!({"text":"Row","showDone":true});
    let first = w.query("issue.count", &count, &|| false).unwrap();
    assert!(first["counts"].is_null() && first["next"].is_string());
    count["cursor"] = first["next"].clone();
    let mut other = Workspace::open(&db, w.workspace()).unwrap();
    assert_eq!(
        other.query("issue.count", &count, &|| false).unwrap()["counts"]["total"],
        275
    );
    let page = w.query("issue.list", &json!({}), &|| false).unwrap();
    let p = create(&other);
    other.execute("issue.create", &p, &|| false).unwrap();
    assert_eq!(
        w.query("issue.count", &count, &|| false)
            .unwrap_err()
            .code(),
        "cursor_reset"
    );
    assert_eq!(
        w.query("issue.list", &json!({"cursor":page["next"]}), &|| false)
            .unwrap_err()
            .code(),
        "cursor_reset"
    );
    assert_eq!(
        w.query("issue.count", &json!({"showDone":true}), &|| false)
            .unwrap()["counts"]["total"],
        276
    );
    w.verify().unwrap();
}

#[test]
fn populated_layout_two_requires_backup_then_preserves_identity_and_history() {
    let d = tempdir().unwrap();
    let p = d.path().join("v2");
    let backup = d.path().join("kept");
    let s = State::sample(&random(), &random(), &random(), &random()).unwrap();
    tempfile::NamedTempFile::new_in(d.path())
        .unwrap()
        .persist_noclobber(&p)
        .unwrap();
    let mut c = sql::open(&p, true).unwrap();
    let location = sql::anchor(&p).unwrap();
    sql::init(&mut c, &s, &location, 2, None).unwrap();
    continuity::Floor::new(&p, &location, s.workspace(), s.incarnation())
        .create(1)
        .unwrap();
    drop(c);
    assert!(Workspace::open(&p, s.workspace()).is_err());
    Workspace::upgrade(&p, s.workspace(), &backup).unwrap();
    assert_eq!(
        sql::inspect(&sql::open(&backup, false).unwrap()).unwrap(),
        2
    );
    let mut w = Workspace::open(&p, s.workspace()).unwrap();
    w.verify().unwrap();
    assert_eq!(
        w.state().unwrap().export_jsonl().unwrap(),
        s.export_jsonl().unwrap()
    );
}

#[test]
fn explicit_offline_repair_is_exclusive_and_verifies_authority() {
    let dir = tempdir().unwrap();
    let p = dir.path().join("repair");
    let mut w = Workspace::sample(&p).unwrap();
    let id = w.workspace().to_owned();
    let expected = w.state().unwrap().maintenance_summary(clock().unwrap());
    let report = w.maintenance().unwrap();
    for (key, v) in expected.as_object().unwrap() {
        assert_eq!(&report[key], v);
    }
    let page = w.call("issue.list", &json!({}), &|| false).unwrap();
    w.conn.execute("UPDATE issues SET terms=0", []).unwrap();
    assert_eq!(
        w.query("issue.list", &json!({}), &|| false)
            .unwrap_err()
            .code(),
        "storage"
    );
    assert_eq!(Workspace::repair(&p, &id).unwrap_err().code(), "busy");
    drop(w);
    assert!(Workspace::open(&p, &id).is_err());
    assert!(Workspace::repair(&p, &random()).is_err());
    Workspace::repair(&p, &id).unwrap();
    let mut w = Workspace::open(&p, &id).unwrap();
    assert_eq!(w.call("issue.list", &json!({}), &|| false).unwrap(), page);
    w.conn
        .execute(
            "UPDATE records SET checksum=zeroblob(32) WHERE kind='person'",
            [],
        )
        .unwrap();
    drop(w);
    assert_eq!(Workspace::repair(&p, &id).unwrap_err().code(), "storage");
    assert!(Workspace::open(&p, &id).is_err());
}

#[test]
fn enrolled_three_upgrades_only_with_backup_and_preserves_queue() {
    let d = tempdir().unwrap();
    let p = d.path().join("v3");
    let backup = d.path().join("kept");
    let mut state = State::new(&random(), "Workspace", &random(), &random(), &random()).unwrap();
    let (person, device) = (state.person().to_owned(), state.device().to_owned());
    state.bind(&person, &device, "Owner", 0).unwrap();
    tempfile::NamedTempFile::new_in(d.path())
        .unwrap()
        .persist_noclobber(&p)
        .unwrap();
    let mut c = sql::open(&p, true).unwrap();
    let anchor = sql::anchor(&p).unwrap();
    sql::init(&mut c, &state, &anchor, 3, Some(b"embedded")).unwrap();
    continuity::Floor::new(&p, &anchor, state.workspace(), state.incarnation())
        .create(1)
        .unwrap();
    drop(c);
    let mut w = Workspace::open(&p, state.workspace()).unwrap();
    assert!(!w.sync_paged());
    let issue = create(&w);
    w.execute("issue.create", &issue, &|| false).unwrap();
    let queue = w.sync_outbox().unwrap();
    assert_eq!(w.sync_pending().unwrap(), 1);
    assert!(Workspace::upgrade(&p, state.workspace(), &backup).is_err());
    drop(w);
    Workspace::upgrade(&p, state.workspace(), &backup).unwrap();
    assert_eq!(
        sql::inspect(&sql::open(&backup, false).unwrap()).unwrap(),
        3
    );
    let mut w = Workspace::open(&p, state.workspace()).unwrap();
    assert!(w.sync_paged());
    assert_eq!(w.sync_record().unwrap(), (1, b"embedded".to_vec()));
    assert_eq!(w.sync_pending().unwrap(), 1);
    assert!(w.sync_outbox().unwrap() == queue);
    let digest = [7; 32];
    let mut pages = SyncPages {
        replace: true,
        inserted: vec![(digest, vec![3; 40])],
        ..Default::default()
    };
    w.sync_ack_pages(1, b"root", &[], &pages).unwrap();
    let prefix = [queue[0].op().to_owned()];
    pages.replace = false;
    pages.removed.push(digest);
    pages.inserted = vec![([5; 32], vec![5; 40]), ([6; 32], vec![])];
    // Failure after deleting the previous page and prefix, and inserting
    // the first new page, must leave every earlier fact intact.
    assert!(w.sync_ack_pages(2, b"broken", &prefix, &pages).is_err());
    assert_eq!(w.sync_record().unwrap(), (2, b"root".to_vec()));
    assert_eq!(w.sync_page(&digest).unwrap(), vec![3; 40]);
    assert!(w.sync_page(&[5; 32]).is_err());
    assert_eq!(w.sync_pending().unwrap(), 1);
    assert!(w.sync_outbox().unwrap() == queue);
    pages.inserted.pop();
    assert_eq!(
        w.sync_ack_pages(1, b"stale", &prefix, &pages)
            .unwrap_err()
            .code(),
        "stale"
    );
    w.sync_ack_pages(2, b"updated", &prefix, &pages).unwrap();
    assert!(w.sync_page(&digest).is_err());
    assert_eq!(w.sync_page(&[5; 32]).unwrap(), vec![5; 40]);
    assert_eq!(w.sync_pending().unwrap(), 0);
    w.verify().unwrap();
    w.conn.execute("DELETE FROM sync_pages", []).unwrap();
    assert_eq!(w.sync_record().unwrap_err().code(), "storage");
    drop(w);
    assert!(Workspace::repair(&p, state.workspace()).is_err());
}
