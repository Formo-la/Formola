#![forbid(unsafe_code)]
//! Trusted Rust host using real SQLite receipts. No UI or network operations.
use formola_core::{
    Context, Incarnation, IssueId, OperationId, Revision,
    draft::{Draft, Field::*, Trigger::*},
    preview::CopyMode,
};
use formola_store::{DraftJournal, Workspace};
use serde_json::{Value, json};
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn op() -> OperationId {
    OperationId::parse(&id()).unwrap()
}
fn get(db: &mut Workspace, issue: &str) -> Value {
    db.query("issue.get", &json!({"issue":issue}), &|| false)
        .unwrap()
}
fn create(db: &mut Workspace, fields: Value) -> Value {
    let p = json!({"issue":id(),"op":id(),"incarnation":db.incarnation(),"fields":fields});
    db.execute("issue.create", &p, &|| false).unwrap()
}

#[test]
fn draft_serializes_overlapping_triggers_and_reconciles_an_unknown_reply() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("draft.sqlite");
    let mut db = Workspace::create(&path, "Plan").unwrap();
    let created = create(&mut db, json!({"title":"Initial"}));
    let issue = created["issue"].as_str().unwrap();
    let incarnation = Incarnation::parse(db.incarnation()).unwrap();
    let mut draft = Draft::open(incarnation, &get(&mut db, issue)).unwrap();

    draft.input(Title, "編", true, 0).unwrap();
    for event in [Pause(5000), Enter, Blur, Close] {
        assert!(draft.submit(Title, event, &op()).unwrap().is_none());
    }
    assert!(!draft.settled());
    draft.escape(Title);
    assert!(draft.settled());
    draft.input(Title, "編集", false, 5100).unwrap();
    let first = op();
    assert!(draft.submit(Title, Pause(7099), &first).unwrap().is_none());
    let p = draft
        .submit(Title, Pause(7100), &first)
        .unwrap()
        .unwrap()
        .clone();
    assert!(draft.submit(Title, Blur, &op()).unwrap().is_none());
    db.execute("issue.update", &p, &|| false).unwrap();
    draft.input(Title, "Edited again", false, 7101).unwrap();
    assert!(draft.submit(Title, Close, &op()).unwrap().is_none());
    assert!(draft.acknowledge(&created).is_err());
    assert_eq!(draft.pending(), Some(&p));

    let mut reader = Workspace::open(&path, db.workspace()).unwrap();
    let receipt = reader.receipt(first.as_str()).unwrap();
    assert_eq!(draft.acknowledge(&receipt).unwrap().after, "編集");
    assert_eq!(draft.text(Title), "Edited again");
    let second = op();
    let p = draft.submit(Title, Enter, &second).unwrap().unwrap();
    assert_eq!(p["expected"], receipt["revision"]);
    let receipt = db.execute("issue.update", p, &|| false).unwrap();
    let group = draft.acknowledge(&receipt).unwrap();
    assert_eq!(group.before, "Initial");
    assert_eq!(group.after, "Edited again");
    assert_eq!(group.last_sequence, 3);
    assert_eq!(group.last_op.as_str(), second.as_str());
    let inverse = group.inverse(&op());
    assert!(draft.settled());
    let feed = reader.changes(&json!({}), &|| false).unwrap();
    assert_eq!(feed["items"].as_array().unwrap().len(), 3);
    assert_eq!(feed["items"][1]["op"], first.as_str());
    assert_eq!(feed["items"][2]["op"], second.as_str());

    draft.input(Body, "First\r\nSecond", false, 9000).unwrap();
    assert!(draft.submit(Body, Enter, &op()).unwrap().is_none());
    let cancelled = op();
    let p = draft.submit(Body, Blur, &cancelled).unwrap().unwrap();
    assert_eq!(p["patch"]["body"], "First\nSecond");
    assert_eq!(
        db.execute("issue.update", p, &|| true).unwrap_err().code(),
        "cancelled"
    );
    draft.rejected(&cancelled).unwrap();
    assert_eq!(draft.text(Body), "First\r\nSecond");
    assert!(!draft.settled());
    assert_eq!(
        reader.receipt(cancelled.as_str()).unwrap_err().code(),
        "absent"
    );

    reader.execute("issue.update", &inverse, &|| false).unwrap();
    let stale = op();
    let p = draft.submit(Body, Close, &stale).unwrap().unwrap();
    assert_eq!(
        db.execute("issue.update", p, &|| false).unwrap_err().code(),
        "stale"
    );
    draft.rejected(&stale).unwrap();
    assert_eq!(draft.text(Body), "First\r\nSecond");
    assert_eq!(get(&mut db, issue)["title"], "Initial");
    draft.escape(Body);
    assert!(draft.settled());
}

#[test]
fn journal_retains_pending_identity_composition_and_base_across_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("workspace");
    let journal_path = dir.path().join("editor.draft");
    let mut db = Workspace::create(&path, "Plan").unwrap();
    let created = create(&mut db, json!({"title":"Initial"}));
    let key = created["issue"].as_str().unwrap();
    let issue = IssueId::parse(key).unwrap();
    let incarnation = Incarnation::parse(db.incarnation()).unwrap();
    let mut draft = Draft::open(incarnation.clone(), &get(&mut db, key)).unwrap();
    let journal = DraftJournal::open(&journal_path, incarnation.clone(), issue.clone()).unwrap();
    assert!(journal.load(0).unwrap().is_none());
    assert_eq!(
        DraftJournal::open(&journal_path, incarnation.clone(), issue.clone())
            .err()
            .unwrap()
            .code(),
        "busy",
    );
    draft.input(Title, "First edit", false, 20_000).unwrap();
    let operation = op();
    let pending = draft
        .submit(Title, Enter, &operation)
        .unwrap()
        .unwrap()
        .clone();
    draft.input(Body, "未確定", true, 20_100).unwrap();
    journal.save(&draft).unwrap();
    db.execute("issue.update", &pending, &|| false).unwrap();
    drop(draft);
    drop(journal);

    let journal = DraftJournal::open(&journal_path, incarnation.clone(), issue.clone()).unwrap();
    let mut recovered = journal.load(100).unwrap().unwrap();
    assert_eq!(recovered.pending(), Some(&pending));
    assert_eq!(recovered.text(Body), "未確定");
    assert!(recovered.submit(Body, Close, &op()).unwrap().is_none());
    let receipt = db.receipt(operation.as_str()).unwrap();
    assert_eq!(recovered.acknowledge(&receipt).unwrap().after, "First edit");
    assert!(recovered.submit(Body, Blur, &op()).unwrap().is_none());
    recovered.input(Body, "Second edit", false, 200).unwrap();
    journal.save(&recovered).unwrap();
    drop(journal);

    let journal = DraftJournal::open(&journal_path, incarnation, issue).unwrap();
    let mut recovered = journal.load(10).unwrap().unwrap();
    assert!(
        recovered
            .submit(Body, Pause(2009), &op())
            .unwrap()
            .is_none()
    );
    let next = recovered.submit(Body, Pause(2010), &op()).unwrap().unwrap();
    assert_eq!(next["expected"], receipt["revision"]);
    let mut bytes = std::fs::read(&journal_path).unwrap();
    bytes[35] ^= 1;
    std::fs::write(&journal_path, &bytes).unwrap();
    assert_eq!(journal.save(&recovered).unwrap_err().code(), "storage");
    assert_eq!(std::fs::read(&journal_path).unwrap(), bytes);
}

#[test]
fn only_reviewed_fields_and_recent_activity_reach_a_copy_preview() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("preview.sqlite");
    let mut db = Workspace::create(&path, "Local").unwrap();
    let root = create(
        &mut db,
        json!({"title":"# [Content]","body":"<tag> *literal*",
                                      "labels":["unselected-label"]}),
    );
    let issue = IssueId::parse(root["issue"].as_str().unwrap()).unwrap();
    let child = create(
        &mut db,
        json!({"title":"Task","body":"private-child","parent":issue.as_str(),"rank":"0"}),
    );
    let p = json!({"incarnation":db.incarnation(),"op":id(),"issue":issue.as_str(),
                   "expected":root["revision"],"comment":id(),"body":"private-reply"});
    let receipt = db.execute("comment.create", &p, &|| false).unwrap();
    let p = json!({"incarnation":db.incarnation(),"op":id(),"issue":issue.as_str(),
                   "expected":receipt["revision"],"patch":{"github":{
                       "events":["internal-event"],"branch":"feature/test","base":"private-base",
                       "repository":"123","sha":"a".repeat(40),"pullRequests":[{"id":"8","number":"14",
                           "sha":"b".repeat(40),"state":"open","draft":false,"additions":0,"deletions":0}]}}});
    let observed = db.call_github("issue.update", &p, &|| false).unwrap();
    let revision = Revision::parse(observed["revision"].as_str().unwrap()).unwrap();
    let state = db.state().unwrap();
    let at = state.head();
    let c = Context::local("", 0);
    let plain = state
        .copy_preview(&c, &issue, &revision, at, CopyMode::Markdown)
        .unwrap();
    assert_eq!(
        plain.text,
        "# \\# \\[Content\\]\n\n\\<tag\\> \\*literal\\*\n\n## Plan\n- LOC-2 todo Task\n"
    );
    let mode = CopyMode::ForAi { history_limit: 2 };
    let ai = state.copy_preview(&c, &issue, &revision, at, mode).unwrap();
    assert!(ai.text.starts_with(&plain.text));
    assert!(ai.text.contains("feature\\/test") && ai.text.contains("PR 14 open"));
    assert!(ai.history_truncated && ai.text.contains("Earlier changes omitted."));
    for excluded in [
        "private-",
        "internal-event",
        "unselected-label",
        db.person(),
        db.device(),
        issue.as_str(),
    ] {
        assert!(!ai.text.contains(excluded));
    }
    assert!(
        state
            .copy_preview(&Context::delegated("", 0), &issue, &revision, at, mode)
            .is_err()
    );
    let change = json!({"issue":child["issue"],"expected":child["revision"],"incarnation":db.incarnation(),
                        "op":id(),"patch":{"title":"Changed child"}});
    db.execute("issue.update", &change, &|| false).unwrap();
    let result = db
        .state()
        .unwrap()
        .copy_preview(&c, &issue, &revision, at, mode);
    assert_eq!(result.err().unwrap().code(), "stale");
}

#[test]
fn a_late_provisional_match_survives_empty_and_short_pages() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("search.sqlite");
    let source = dir.path().join("v1.json");
    let uid = |n: u32| format!("00000000-0000-4000-8000-{n:012x}");
    let rows: Vec<_> = (1..=128)
        .rev()
        .map(|n| {
            // Legacy migration allocates keys in ascending UUID order, regardless
            // of file order. Selected and alternate titles have different matches.
            let mut row = json!({"issue":uid(n),"title":"Issue","status":"open"});
            match n {
                101 | 113 | 128 => row["body"] = json!("Rare İ ✨"),
                102 | 110 => row["labels"] = json!(["RARE İ ✨"]),
                117 => {
                    row["candidates"] = json!({"title":{uid(901):"Rare İ ✨", uid(902):"Shown"}})
                }
                _ => {}
            }
            row
        })
        .collect();
    let prior = json!({"schema":1,"name":"Core","issues":rows});
    std::fs::write(&source, serde_json::to_vec(&prior).unwrap()).unwrap();
    let mut db = Workspace::migrate_v1(&path, &source).unwrap();
    let mut p = json!({"sortBy":"key","text":"rare i\u{307} ✨","limit":2});
    let count = db.query("issue.count", &p, &|| false).unwrap();
    assert_eq!(count["counts"]["total"], 6);
    let state = db.state().unwrap();
    for n in [vec![], vec![101, 102], vec![110, 113], vec![117, 128]] {
        let page = db.query("issue.list", &p, &|| false).unwrap();
        assert_eq!(
            page,
            state
                .query(&Context::local("", 0), "issue.list", &p)
                .unwrap()
        );
        let items = page["items"].as_array().unwrap();
        assert_eq!(items.len(), n.len());
        for (row, number) in items.iter().zip(n) {
            assert_eq!(row["key"], format!("COR-{number}"));
            if number == 117 {
                assert_eq!(row["matchedAlternative"], "title");
                assert_eq!(row["title"], "Shown");
            }
        }
        p["cursor"] = page["next"].clone();
    }
    assert!(p["cursor"].is_null());
    let row = get(&mut db, &uid(117));
    let preview = state
        .copy_preview(
            &Context::local("", 0),
            &IssueId::parse(&uid(117)).unwrap(),
            &Revision::parse(row["revision"].as_str().unwrap()).unwrap(),
            state.head(),
            CopyMode::Markdown,
        )
        .unwrap();
    assert!(
        preview.provisional && preview.text.contains("Shown") && !preview.text.contains("Rare")
    );
    let mut draft = Draft::open(Incarnation::parse(db.incarnation()).unwrap(), &row).unwrap();
    draft.input(Title, "Choice needed", false, 0).unwrap();
    assert_eq!(
        draft.submit(Title, Enter, &op()).unwrap_err().code(),
        "conflict"
    );
    assert_eq!(draft.text(Title), "Choice needed");
}

#[test]
fn backup_rebuilds_data_and_leaves_identity_receipts_and_authority_behind() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("original.sqlite");
    let backup = dir.path().join("backup");
    let mut db = Workspace::create(&path, "Core").unwrap();
    let mut other = Workspace::open(&path, db.workspace()).unwrap();
    let settings = other
        .query("workspace.settings", &json!({}), &|| false)
        .unwrap();
    let change = json!({"op":id(),"incarnation":other.incarnation(),"expected":settings["revision"],
                        "patch":{"name":"Renamed", "publishing":true,"membersMayPublish":true}});
    other
        .execute("workspace.update", &change, &|| false)
        .unwrap();
    let fields = json!({"title":"Retained", "assignee":db.person()});
    let created = create(&mut db, fields);
    assert_eq!(db.name(), "Renamed");
    let issue = created["issue"].as_str().unwrap();
    let note = json!({"issue":issue,"comment":id(),"expected":created["revision"],
                      "op":id(),"incarnation":db.incarnation(),"body":"Discussion"});
    db.execute("comment.create", &note, &|| false).unwrap();
    let before = get(&mut db, issue);
    db.backup(&backup).unwrap();
    let mut recovered = Workspace::restore(&dir.path().join("restored.sqlite"), &backup).unwrap();
    recovered.verify().unwrap();
    assert_ne!(recovered.workspace(), db.workspace());
    assert_ne!(recovered.incarnation(), db.incarnation());
    assert_ne!(recovered.person(), db.person());
    assert_eq!(recovered.name(), "Renamed");
    assert_eq!(recovered.prefix().len(), 15);
    assert!(recovered.prefix().starts_with("COR"));
    let row = get(&mut recovered, issue);
    assert_ne!(row["revision"], before["revision"]);
    for field in ["title", "assignee", "key", "observed"] {
        assert_eq!(row[field], before[field]);
    }
    let settings = recovered
        .query("workspace.settings", &json!({}), &|| false)
        .unwrap();
    assert_eq!(settings["publishing"], false);
    assert_eq!(settings["membersMayPublish"], false);
    let notes = recovered
        .query("comment.list", &json!({"issue":issue}), &|| false)
        .unwrap();
    assert_eq!(notes["items"][0]["author"], db.person());
    assert_eq!(notes["items"][0]["body"], "Discussion");
    assert_eq!(
        recovered
            .receipt(note["op"].as_str().unwrap())
            .unwrap_err()
            .code(),
        "absent"
    );
    assert_eq!(
        recovered
            .execute("comment.create", &note, &|| false)
            .unwrap_err()
            .code(),
        "stale"
    );
    let next = create(&mut recovered, json!({"title":"Next"}));
    assert_eq!(next["key"], format!("{}-1", recovered.prefix()));
    assert_eq!(get(&mut db, issue), before);
}
