#![forbid(unsafe_code)]
use formola_core::{
    Context, DomainEvent, Error, State, cycle_bounds, cycle_windows, key_number, valid_id,
};
use serde_json::{Value, json};
use std::collections::BTreeSet;

fn id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
fn fresh() -> State {
    State::new(&id(1), "Core", &id(2), &id(3), &id(4)).unwrap()
}
fn ctx(n: usize) -> Context {
    Context::local(&id(n + 1000), 100)
}
fn query(s: &State, m: &str, p: Value) -> Value {
    s.query(&ctx(0), m, &p).unwrap()
}
fn issue(s: &State, i: usize) -> Value {
    query(s, "issue.get", json!({"issue":id(i)}))
}
fn apply(s: &mut State, m: &str, op: usize, mut p: Value) -> Result<Value, Error> {
    p["incarnation"] = json!(s.incarnation());
    p["op"] = json!(id(op));
    s.apply(&ctx(op), m, &p)
}
fn create(s: &mut State, n: usize) -> Value {
    apply(
        s,
        "issue.create",
        n + 100,
        json!({"issue":id(n),"fields":{"title":format!("Issue {n}")}}),
    )
    .unwrap()
}
fn update(s: &mut State, n: usize, op: usize, patch: Value) -> Result<Value, Error> {
    let r = issue(s, n);
    apply(
        s,
        "issue.update",
        op,
        json!({"issue":id(n),"expected":r["revision"],"patch":patch}),
    )
}
fn place(s: &mut State, n: usize, op: usize, parent: usize, rank: &str) -> Result<Value, Error> {
    let rev = issue(s, n)["revision"].clone();
    apply(
        s,
        "plan.move",
        op,
        json!({"issue":id(n),"expected":rev,"viewSequence":s.head().to_string(),"parent":id(parent),"rank":rank}),
    )
}
fn scope(s: &State, n: usize, action: &str) -> Value {
    let preview = query(
        s,
        "issue.deletePreview",
        json!({"issue":id(n),"action":action}),
    );
    let r = issue(s, n);
    json!({"issue":id(n),"expected":r["revision"],"viewSequence":preview["viewSequence"],"scopeDigest":preview["scopeDigest"],"observed":r["observed"]})
}
fn remote_event(s: &State, op: usize) -> DomainEvent {
    s.event(&id(op)).unwrap()
}
fn deliver(s: &mut State, e: &DomainEvent, rev: usize) -> Result<(), Error> {
    s.replay(&ctx(rev).authenticated(e.actor(), e.device()), e)
}
fn pair() -> (State, State) {
    let mut a = fresh();
    create(&mut a, 10);
    create(&mut a, 11);
    a.bind(&id(2), &id(3), "Me", 0).unwrap();
    a.bind(&id(5), &id(6), "QA", 1).unwrap();
    let cut = a.checkpoint();
    assert_eq!(cut["history"], json!([]));
    assert_eq!(cut["events"], json!({}));
    assert!(!cut.to_string().contains(&id(4)));
    let b = State::join(&cut, &id(6), &id(7)).unwrap();
    (a, b)
}

#[test]
fn ids_and_disjoint_keys() {
    assert!(valid_id(&id(1)));
    assert!(!valid_id(&id(255).to_uppercase()));
    assert!(!valid_id("00000000-0000-0000-0000-000000000000"));
    assert_eq!(
        State::new(&id(1), "", &id(2), &id(3), &id(4))
            .err()
            .unwrap()
            .code(),
        "invalid"
    );
    assert_eq!(
        State::new(&id(1), "π1", &id(2), &id(3), &id(4))
            .unwrap()
            .prefix(),
        "ISS"
    );
    assert_eq!(
        State::new(&id(1), "Ai", &id(2), &id(3), &id(4))
            .unwrap()
            .prefix(),
        "AIX"
    );
    assert_eq!(key_number(128, 0, 99).unwrap(), 228);
    assert_eq!(key_number(128, 0, 100).unwrap(), 229);
    assert_eq!(key_number(128, 1, 0).unwrap(), 329);
    let mut used = BTreeSet::new();
    for writer in 0..8 {
        for n in 0..1024 {
            assert!(used.insert(key_number(1234, writer, n).unwrap()));
        }
    }
    assert_eq!(
        key_number(i64::MAX as u64, 0, 0).unwrap_err().code(),
        "key_exhausted"
    );
    assert!(key_number(0, u64::MAX, u64::MAX).is_err());
}
#[test]
fn immutable_retries_stale_edits_and_scope() {
    let mut s = fresh();
    let c = create(&mut s, 10);
    assert_eq!(c["key"], "COR-1");
    let before = s.cursor();
    assert_eq!(create(&mut s, 10), c);
    assert_eq!(s.cursor(), before);
    let changed = apply(
        &mut s,
        "issue.create",
        110,
        json!({"issue":id(11),"fields":{"title":"Another"}}),
    );
    assert_eq!(changed.unwrap_err().code(), "op_reused");
    assert_eq!(query(&s, "operation.get", json!({"op":id(110)})), c);
    let p = json!({"op":id(25),"issue":id(10),"expected":c["revision"],"incarnation":id(4),"patch":{"status":"done"}});
    assert_eq!(
        s.apply(&ctx(25).read_only(), "issue.update", &p)
            .unwrap_err()
            .code(),
        "read_only"
    );
    assert_eq!(
        s.apply(&ctx(25).authenticated(&id(2), &id(9)), "issue.update", &p)
            .unwrap_err()
            .code(),
        "denied"
    );
    let result = s.apply(&ctx(25), "issue.update", &p).unwrap();
    assert_eq!(result["changed"], json!(["status"]));
    assert_eq!(s.apply(&ctx(30), "issue.update", &p).unwrap(), result);
    let mut stale = p;
    stale["op"] = json!(id(27));
    assert_eq!(
        s.apply(&ctx(27), "issue.update", &stale)
            .unwrap_err()
            .code(),
        "stale"
    );
    let changes = query(&s, "changes.list", json!({"cursor":before}));
    assert_eq!(changes["items"].as_array().unwrap().len(), 1);
    assert_eq!(changes["cursor"], s.cursor());
    assert_eq!(s.head(), 2);
    assert!(s.validate().is_ok());
}
#[test]
fn validation_atomicity_and_calendar() {
    let mut s = fresh();
    create(&mut s, 10);
    let before = s.export_jsonl().unwrap();
    for v in [
        json!({"title":" \t"}),
        json!({"title":"ab\nc"}),
        json!({"title":"ü".repeat(241)}),
        json!({"body":"ü".repeat(4097)}),
        json!({"body":"before\u{0}after"}),
        json!({"priority":"highest"}),
        json!({"assignee":id(999)}),
        json!({"cycle":1}),
        json!({"labels":["one","one"]}),
        json!({"labels":["one",2]}),
        json!({"title":"changed","due":"2028-02-30"}),
        json!({"due":"2027-02-29"}),
        json!({"status":"open"}),
        json!({"placement":null}),
        json!({"github":null}),
        json!({"title":"changed","person":id(5)}),
    ] {
        assert!(update(&mut s, 10, 45, v).is_err());
    }
    assert_eq!(before, s.export_jsonl().unwrap());
    update(
        &mut s,
        10,
        45,
        json!({"due":"2028-02-29","labels":["Z","A"],"body":"a\r\nb\rc"}),
    )
    .unwrap();
    let r = issue(&s, 10);
    assert_eq!(r["labels"], json!(["A", "Z"]));
    assert_eq!(r["body"], "a\nb\nc");
    let settings = query(&s, "workspace.settings", json!({}));
    let cycles = json!({"enabled":true,"anchor":"2028-02-18","length":14});
    apply(
        &mut s,
        "workspace.update",
        46,
        json!({"expected":settings["revision"],"patch":{"cycles":cycles,"palette":{"UI":"teal"}}}),
    )
    .unwrap();
    update(&mut s, 10, 47, json!({"cycle":1})).unwrap();
    let settings = query(&s, "workspace.settings", json!({}));
    assert_eq!(apply(&mut s,"workspace.update",48,json!({"expected":settings["revision"],"patch":{"cycles":{"enabled":true,"anchor":"2028-02-19","length":14}}})).unwrap_err().code(),"conflict");
    assert_eq!(
        cycle_bounds("2028-02-18", 14, 1).unwrap().1.to_string(),
        "2028-03-02"
    );
    assert!(cycle_bounds("9999-12-31", 2, 1).is_err());
    // Windows start at the cycle holding the day before the trusted time, in UTC.
    let on = json!({"enabled":true,"anchor":"2028-02-18","length":14});
    let windows = cycle_windows(&on, 1_835_481_600).unwrap(); // 2028-03-01, day 13 of cycle 1
    assert_eq!(windows.len(), 6);
    assert_eq!(
        windows[0],
        json!({"cycle":1,"start":"2028-02-18","end":"2028-03-02"})
    );
    assert_eq!(windows[1]["start"], "2028-03-03");
    let early = cycle_windows(&on, 1_830_000_000).unwrap(); // before the anchor
    assert_eq!(early[0]["cycle"], 1);
    assert!(
        cycle_windows(
            &json!({"enabled":false,"anchor":null,"length":14}),
            1_835_481_600
        )
        .unwrap()
        .is_empty()
    );
    assert_eq!(
        query(&s, "workspace.settings", json!({}))["cycleWindows"]
            .as_array()
            .map(Vec::len),
        Some(6)
    );
    assert!(cycle_bounds("2028-02-18", 14, u32::MAX).is_err());
    // A schedule stops at the last supported date instead of failing the read.
    let last = json!({"enabled":true,"anchor":"9999-12-20","length":7});
    assert_eq!(cycle_windows(&last, 1_835_481_600).unwrap().len(), 1);
}
#[test]
fn inert_sample_and_read_views() {
    let mut s = State::sample(&id(1), &id(2), &id(3), &id(4)).unwrap();
    s.validate().unwrap();
    assert!(s.is_sample());
    assert!(s.bind(&id(2), &id(3), "Me", 0).is_err());
    let open = query(&s, "issue.list", json!({}));
    assert_eq!(open["counts"]["total"], 7);
    assert_eq!(open["items"][0]["key"], "COR-128");
    assert_eq!(
        query(&s, "issue.count", json!({"priority":"urgent"}))["counts"]["total"],
        1
    );
    assert_eq!(
        query(&s, "issue.count", json!({"assignee":"me"}))["counts"]["total"],
        2
    );
    assert_eq!(
        query(&s, "issue.count", json!({"showDone":true}))["counts"]["total"],
        8
    );
    let root = query(&s, "issue.get", json!({"key":"COR-128"}));
    assert_eq!(root["plan"], json!({"done":1,"total":3}));
    assert_eq!(root["pullRequest"]["number"], "482");
    let plan = query(&s, "plan.list", json!({"issue":root["issue"]}));
    assert_eq!(
        plan["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["key"].as_str().unwrap())
            .collect::<Vec<_>>(),
        ["COR-126", "COR-125", "COR-124"]
    );
    let notes = query(&s, "comment.list", json!({"issue":root["issue"]}));
    assert_eq!(notes["items"][1]["replyTo"], notes["items"][0]["comment"]);
    assert_eq!(notes["items"][1]["plusOne"][0], notes["items"][0]["author"]);
    assert_eq!(
        query(&s, "issue.list", json!({"text":"offline"}))["counts"]["total"],
        1
    );
    let copy = State::hydrate(s.snapshot().unwrap()).unwrap();
    assert_eq!(query(&copy, "issue.list", json!({})), open);
}
#[test]
fn pagination_scope_and_view_reset() {
    let mut s = fresh();
    for n in 10..16 {
        create(&mut s, n);
    }
    let first = query(&s, "issue.list", json!({"limit":2,"sortBy":"key"}));
    let cursor = &first["next"];
    let next = query(
        &s,
        "issue.list",
        json!({"limit":1,"sortBy":"key","cursor":cursor}),
    );
    assert_eq!(next["items"][0]["key"], "COR-3");
    let bad = json!({"limit":2,"cursor":cursor});
    assert_eq!(
        s.query(&ctx(0), "issue.list", &bad).unwrap_err().code(),
        "cursor_reset"
    );
    update(&mut s, 10, 31, json!({"priority":"low"})).unwrap();
    assert_eq!(
        s.query(
            &ctx(0),
            "issue.list",
            &json!({"sortBy":"key","cursor":cursor})
        )
        .unwrap_err()
        .code(),
        "cursor_reset"
    );
}
#[test]
fn plan_cycle_delete_scope_undo_and_purge() {
    let mut s = fresh();
    for n in 10..13 {
        create(&mut s, n);
    }
    place(&mut s, 11, 51, 10, "0").unwrap();
    place(&mut s, 12, 52, 11, "-1").unwrap();
    assert_eq!(
        place(&mut s, 10, 53, 12, "0").unwrap_err().code(),
        "conflict"
    );
    let progress = |s: &State| {
        query(s, "plan.list", json!({"issue":id(10),"limit":1}))["items"][0]["plan"].clone()
    };
    assert_eq!(progress(&s), json!({"total":1,"done":0}));
    update(&mut s, 12, 53, json!({"status":"done"})).unwrap();
    assert_eq!(progress(&s), json!({"total":1,"done":1}));
    let preview = scope(&s, 10, "delete");
    update(&mut s, 12, 54, json!({"priority":"low"})).unwrap();
    assert_eq!(
        apply(&mut s, "issue.delete", 55, preview)
            .unwrap_err()
            .code(),
        "stale"
    );
    let p = scope(&s, 10, "delete");
    apply(&mut s, "issue.delete", 56, p).unwrap();
    assert_eq!(
        query(&s, "issue.count", json!({"view":"trash"}))["counts"]["total"],
        3
    );
    let item = query(&s, "issue.list", json!({"view":"trash"}))["items"][0].clone();
    assert_eq!(
        item["recovery"],
        json!({"deletedAt":"100","eligibleAfter":"2592100","retentionPending":false,"state":"restorable"})
    );
    assert_eq!(s.purge(2_592_099).unwrap(), 0);
    let p = scope(&s, 10, "restore");
    apply(&mut s, "issue.restore", 57, p).unwrap();
    assert_eq!(issue(&s, 11)["parent"], id(10));
    assert_eq!(issue(&s, 12)["key"], "COR-3");
    let p = scope(&s, 10, "delete");
    apply(&mut s, "issue.delete", 58, p).unwrap();
    assert_eq!(s.purge(2_592_100).unwrap(), 3);
    assert_eq!(
        apply(
            &mut s,
            "issue.create",
            59,
            json!({"issue":id(11),"fields":{"title":"Reuse"}})
        )
        .unwrap_err()
        .code(),
        "conflict"
    );
    assert_eq!(create(&mut s, 13)["key"], "COR-4");
    s.validate().unwrap();
}

#[test]
fn replay_conflicts_partial_resolution_and_replay_protection() {
    let (mut a, mut b) = pair();
    update(&mut a, 10, 201, json!({"title":"A only","priority":"high"})).unwrap();
    update(&mut b, 10, 202, json!({"title":"B","due":"2027-01-01"})).unwrap();
    let ea = remote_event(&a, 201);
    let eb = remote_event(&b, 202);
    deliver(&mut a, &eb, 210).unwrap();
    deliver(&mut b, &ea, 211).unwrap();
    let left = issue(&a, 10);
    let right = issue(&b, 10);
    for k in ["title", "priority", "due", "conflicts", "observed"] {
        assert_eq!(left[k], right[k]);
    }
    assert_eq!(left["title"], "B");
    assert_eq!(left["priority"], "high");
    assert_eq!(left["due"], "2027-01-01");
    assert_eq!(left["conflicts"], json!(["title"]));
    let q = formola_core::Query::issue(formola_core::IssueId::parse(&id(10)).unwrap());
    let narrow = a.read(&ctx(0), &q).unwrap();
    assert_eq!(narrow.title(), left["title"]);
    assert_eq!(narrow.revision().as_str(), left["revision"]);
    assert!(narrow.provisional() && narrow.live() && !narrow.deleted());
    assert_eq!(
        a.read(&Context::delegated("", 0), &q).err().unwrap().code(),
        "denied"
    );
    let alt = query(
        &a,
        "issue.alternatives",
        json!({"issue":id(10),"revision":left["revision"],"field":"title"}),
    );
    assert_eq!(alt["items"][0]["value"], "B");
    assert_eq!(alt["items"][1]["value"], "A only");
    assert_eq!(
        query(&a, "issue.list", json!({"text":"a ONLY"}))["items"][0]["matchedAlternative"],
        "title"
    );
    assert_eq!(
        update(&mut a, 10, 203, json!({"title":"keep"}))
            .unwrap_err()
            .code(),
        "conflict"
    );
    update(&mut a, 10, 204, json!({"priority":"medium"})).unwrap();
    let r = issue(&a, 10);
    let p = json!({"issue":id(10),"expected":r["revision"],"observed":{"title":r["observed"]["title"]},"patch":{"title":"B"}});
    apply(&mut a, "issue.resolve", 205, p).unwrap();
    assert_eq!(issue(&a, 10)["conflicts"], json!([]));
    let before = a.head();
    deliver(&mut a, &eb, 212).unwrap();
    assert_eq!(a.head(), before);
    deliver(&mut b, &remote_event(&a, 204), 213).unwrap();
    deliver(&mut b, &remote_event(&a, 205), 214).unwrap();
    assert_eq!(issue(&a, 10)["observed"], issue(&b, 10)["observed"]);
    a.validate().unwrap();
    b.validate().unwrap();
}
#[test]
fn same_value_keeps_tags_and_distinct_children_can_form_a_cycle() {
    let (mut a, mut b) = pair();
    update(&mut a, 10, 250, json!({"title":"Both"})).unwrap();
    update(&mut b, 10, 251, json!({"title":"Both"})).unwrap();
    deliver(&mut b, &remote_event(&a, 250), 260).unwrap();
    deliver(&mut a, &remote_event(&b, 251), 261).unwrap();
    let r = issue(&a, 10);
    assert_eq!(r["conflicts"], json!([]));
    assert_eq!(r["alternateCounts"]["title"], 0);
    let alt = query(
        &a,
        "issue.alternatives",
        json!({"issue":id(10),"revision":r["revision"],"field":"title"}),
    );
    assert_eq!(alt["items"][0]["tags"], json!([id(251), id(250)]));
    place(&mut a, 10, 252, 11, "0").unwrap();
    place(&mut b, 11, 253, 10, "0").unwrap();
    deliver(&mut b, &remote_event(&a, 252), 262).unwrap();
    deliver(&mut a, &remote_event(&b, 253), 263).unwrap();
    for s in [a, b] {
        assert_eq!(issue(&s, 10)["parent"], id(11));
        assert_eq!(issue(&s, 11)["parent"], Value::Null);
        assert_eq!(issue(&s, 11)["detached"], true);
        assert_eq!(issue(&s, 11)["placement"]["parent"], id(10));
    }
}
#[test]
fn concurrent_edit_survives_delete_and_expiry_deferred() {
    let (mut a, mut b) = pair();
    let p = scope(&a, 10, "delete");
    apply(&mut a, "issue.delete", 250, p).unwrap();
    update(&mut b, 10, 251, json!({"body":"Unsynced edit"})).unwrap();
    deliver(&mut a, &remote_event(&b, 251), 260).unwrap();
    deliver(&mut b, &remote_event(&a, 250), 261).unwrap();
    update(&mut a, 10, 252, json!({"priority":"high"})).unwrap();
    let r = issue(&a, 10);
    assert_eq!(r["body"], "Unsynced edit");
    let recovery = &query(&a, "issue.list", json!({"view":"trash"}))["items"][0]["recovery"];
    assert_eq!(recovery["state"], "conflict");
    assert_eq!(recovery["retentionPending"], true);
    assert_eq!(recovery["eligibleAfter"], Value::Null);
    assert_eq!(r["life"], "live");
    assert_eq!(r["conflicts"], json!(["life"]));
    let q = formola_core::Query::issue(formola_core::IssueId::parse(&id(10)).unwrap());
    let narrow = a.read(&ctx(0), &q).unwrap();
    assert!(narrow.provisional() && narrow.live() && narrow.deleted());
    assert!(a.purge(u64::MAX).is_err());
    assert!(b.purge_checkpoint(&[id(250)]).is_err());
    assert_eq!(a.purge_checkpoint(&[id(250)]).unwrap(), 0);
    let p = scope(&a, 10, "restore");
    apply(&mut a, "issue.restore", 253, p).unwrap();
    assert_eq!(issue(&a, 10)["conflicts"], json!([]));
    let p = scope(&a, 10, "delete");
    apply(&mut a, "issue.delete", 254, p).unwrap();
    assert_eq!(a.purge_checkpoint(&[id(250)]).unwrap(), 0);
    assert_eq!(a.purge_checkpoint(&[id(254)]).unwrap(), 1);
    assert!(
        a.query(&ctx(0), "issue.get", &json!({"issue":id(10)}))
            .is_err()
    );
    a.validate().unwrap();
}
#[test]
fn issuer_binding_owner_and_malformed_event_rejection() {
    let (mut a, mut b) = pair();
    let p = query(&b, "workspace.settings", json!({}));
    assert_eq!(
        apply(
            &mut b,
            "workspace.update",
            300,
            json!({"expected":p["revision"],"patch":{"name":"Member change"}})
        )
        .unwrap_err()
        .code(),
        "denied"
    );
    assert_eq!(create(&mut b, 12)["key"], "COR-203");
    let event = remote_event(&b, 112);
    assert!(
        a.replay(&ctx(312).authenticated(&id(2), &id(3)), &event)
            .is_err()
    );
    for (pointer, value) in [
        ("/changes/0/key", json!("COR-4")),
        ("/changes/0/values/status", json!("open")),
        (
            "/changes/0/values/placement",
            json!({"parent":id(12),"rank":"0"}),
        ),
        ("/source", json!("agent")),
        ("/version", json!(3)),
        ("/ordinal", json!(1)),
        ("/workspace", json!(id(5))),
    ] {
        let mut bad = serde_json::to_value(&event).unwrap();
        *bad.pointer_mut(pointer).unwrap() = value;
        let bad = serde_json::from_value::<DomainEvent>(bad).unwrap();
        assert!(deliver(&mut a, &bad, 340).is_err());
    }
    deliver(&mut a, &event, 341).unwrap();
    a.revoke(&id(6)).unwrap();
    update(&mut b, 12, 342, json!({"priority":"high"})).unwrap();
    assert!(deliver(&mut a, &remote_event(&b, 342), 343).is_err());
    assert!(a.bind(&id(5), &id(8), "QA", 1).is_err());
    assert!(State::join(&a.checkpoint(), &id(6), &id(20)).is_err());
}
#[test]
fn comments_mentions_reactions_and_deleted_placeholders() {
    let (mut a, mut b) = pair();
    let mut p = json!({"issue":id(10),"expected":issue(&a,10)["revision"],"comment":id(20),"body":"é ok","mentions":[{"person":id(5),"start":1,"end":2}]});
    assert!(apply(&mut a, "comment.create", 310, p.clone()).is_err());
    p["mentions"][0]["start"] = json!(0);
    let receipt = apply(&mut a, "comment.create", 310, p).unwrap();
    deliver(&mut b, &remote_event(&a, 310), 320).unwrap();
    let notes = query(&b, "comment.list", json!({"issue":id(10)}));
    let note = &notes["items"][0];
    assert_eq!(note["author"], id(2));
    let mut p = json!({"issue":id(10),"issueRevision":issue(&b,10)["revision"],"comment":id(20),"expected":note["revision"]});
    assert_eq!(
        apply(&mut b, "comment.delete", 311, p.clone())
            .unwrap_err()
            .code(),
        "denied"
    );
    p["plusOne"] = json!(true);
    apply(&mut b, "comment.react", 311, p).unwrap();
    deliver(&mut a, &remote_event(&b, 311), 321).unwrap();
    let notes = query(&a, "comment.list", json!({"issue":id(10)}));
    assert_eq!(notes["items"][0]["plusOne"], json!([id(5)]));
    assert_ne!(receipt["commentRevision"], notes["items"][0]["revision"]);
    let p = json!({"issue":id(10),"expected":issue(&a,10)["revision"],"comment":id(21),"replyTo":id(20),"body":"Reply"});
    apply(&mut a, "comment.create", 312, p).unwrap();
    let p = json!({"issue":id(10),"issueRevision":issue(&a,10)["revision"],"comment":id(20),"expected":notes["items"][0]["revision"]});
    apply(&mut a, "comment.delete", 313, p).unwrap();
    assert_eq!(a.purge_checkpoint(&[id(313)]).unwrap(), 1);
    let notes = query(&a, "comment.list", json!({"issue":id(10)}));
    let rows = notes["items"].as_array().unwrap();
    let placeholder = rows.iter().find(|c| c["comment"] == id(20)).unwrap();
    assert_eq!(placeholder["life"], "deleted");
    assert!(placeholder.get("body").is_none());
    a.validate().unwrap();
}
#[test]
fn delegated_session_limits_and_github_evidence() {
    let mut s = fresh();
    create(&mut s, 10);
    let mut p = json!({"op":id(400),"issue":id(10),"incarnation":id(4),"expected":issue(&s,10)["revision"],"patch":{"status":"review","title":"No"}});
    assert!(
        s.apply(&Context::command(&id(1400), 100), "issue.update", &p)
            .is_err()
    );
    p["patch"] = json!({"status":"review"});
    s.apply(&Context::delegated(&id(1400), 100), "issue.update", &p)
        .unwrap();
    let mut observation = json!({"repository":"12","branch":"test/cor-1","base":"main","sha":"0".repeat(40),"events":["start"],"pullRequests":[]});
    p = json!({"op":id(401),"issue":id(10),"incarnation":id(4),"expected":issue(&s,10)["revision"],"patch":{"status":"progress","assignee":id(2),"github":observation}});
    assert!(s.apply(&ctx(401), "issue.update", &p).is_err());
    s.apply(&Context::github(&id(1401), 100), "issue.update", &p)
        .unwrap();
    observation["events"] = json!(["start", "opened"]);
    observation["pullRequests"] = json!([{"id":"2","number":"482","state":"open","sha":"0".repeat(40),"draft":false,"additions":123,"deletions":0}]);
    p = json!({"op":id(402),"issue":id(10),"incarnation":id(4),"expected":issue(&s,10)["revision"],"patch":{"status":"review","github":observation}});
    s.apply(&Context::github(&id(1402), 100), "issue.update", &p)
        .unwrap();
    assert_eq!(issue(&s, 10)["pullRequest"]["number"], "482");
    update(&mut s, 10, 403, json!({"status":"progress"})).unwrap();
    p["op"] = json!(id(404));
    p["expected"] = issue(&s, 10)["revision"].clone();
    assert!(
        s.apply(&Context::github(&id(1404), 100), "issue.update", &p)
            .is_err()
    );
    assert_eq!(issue(&s, 10)["status"], "progress");
    update(&mut s, 10, 405, json!({"status":"done"})).unwrap();
    p["expected"] = issue(&s, 10)["revision"].clone();
    p["patch"] = json!({"status":"review"});
    assert!(
        s.apply(&Context::delegated(&id(1406), 100), "issue.update", &p)
            .is_err()
    );
    s.validate().unwrap();
}
#[test]
fn deterministic_legacy_transform() {
    let v = json!({"schema":1,"name":"Core","issues":[{"issue":id(11),"title":"Second","status":"done","labels":["Work"],"deleted":true},{"issue":id(10),"op":id(110),"title":"First","status":"open"}]});
    let s = State::from_v1(&v, &id(1), &id(2), &id(3), &id(4), 100).unwrap();
    assert_eq!(issue(&s, 10)["key"], "COR-1");
    assert_eq!(issue(&s, 10)["status"], "todo");
    assert_eq!(issue(&s, 11)["life"], "deleted");
    assert_eq!(issue(&s, 11)["labels"], json!(["Work"]));
    assert_eq!(issue(&s, 10)["priority"], "none");
}

#[test]
fn all_causal_orders_preserve_nonoverlapping_edits() {
    let (mut a, mut b) = pair();
    a.bind(&id(8), &id(9), "Third", 2).unwrap();
    let cut = a.checkpoint();
    b = State::join(&cut, &id(6), b.incarnation()).unwrap();
    let mut c = State::join(&cut, &id(9), &id(12)).unwrap();
    update(
        &mut a,
        10,
        501,
        json!({"priority":"urgent","title":"First"}),
    )
    .unwrap();
    update(
        &mut b,
        10,
        502,
        json!({"due":"2028-05-01","title":"Second"}),
    )
    .unwrap();
    update(&mut c, 10, 503, json!({"assignee":id(5),"title":"Third"})).unwrap();
    let events = [
        remote_event(&a, 501),
        remote_event(&b, 502),
        remote_event(&c, 503),
    ];
    let mut expected = None;
    for order in [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ] {
        let mut s = State::join(&cut, &id(3), &id(13)).unwrap();
        for (n, i) in order.into_iter().enumerate() {
            deliver(&mut s, &events[i], 550 + n).unwrap();
        }
        let r = issue(&s, 10);
        assert_eq!(r["title"], "Third");
        assert_eq!(r["priority"], "urgent");
        assert_eq!(r["assignee"], id(5));
        assert_eq!(r["due"], "2028-05-01");
        assert_eq!(r["conflicts"], json!(["title"]));
        assert_eq!(
            &r["observed"],
            expected.get_or_insert_with(|| r["observed"].clone())
        );
    }
}
#[test]
fn automatic_status_never_wins_concurrent_manual_edit() {
    let (mut a, mut b) = pair();
    let checked = 100;
    let pr = json!({"id":"1","number":"482","state":"open","sha":"0".repeat(40),"draft":true,"additions":10,"deletions":0,"checks":{"total":3,"passed":2,"failed":0}});
    let observation = json!({"repository":"12","branch":"topic/cor-1","base":"main","sha":"0".repeat(40),"events":["opened"],"pullRequests":[pr],"checked":checked});
    let p = json!({"op":id(650),"issue":id(10),"incarnation":a.incarnation(),"expected":issue(&a,10)["revision"],"patch":{"status":"review","github":observation}});
    a.apply(&Context::github(&id(1650), 100), "issue.update", &p)
        .unwrap();
    update(&mut b, 10, 620, json!({"status":"progress"})).unwrap();
    deliver(&mut a, &remote_event(&b, 620), 660).unwrap();
    deliver(&mut b, &remote_event(&a, 650), 661).unwrap();
    for s in [a, b] {
        let r = issue(&s, 10);
        assert_eq!(r["status"], "progress");
        assert_eq!(r["conflicts"], json!([]));
        assert_eq!(r["github"], observation);
        assert_eq!(r["pullRequest"]["checks"]["passed"], 2);
        let cut = s.checkpoint();
        let restored = State::join(&cut, &id(3), &id(18)).unwrap();
        assert_eq!(issue(&restored, 10)["github"]["events"][0], "opened");
    }
}
#[test]
fn bounded_search_continuation_and_mixed_language_limits() {
    let mut s = fresh();
    for i in 10..111 {
        create(&mut s, i);
    }
    update(
        &mut s,
        110,
        550,
        json!({"body":"界".repeat(2730)+"ab","title":"Á界".repeat(120)}),
    )
    .unwrap();
    let filter = json!({"text":"á界","groupBy":"none","sortBy":"key"});
    let result = query(&s, "issue.list", filter.clone());
    assert_eq!(result["counts"], Value::Null);
    assert_eq!(result["items"], json!([]));
    assert!(result["next"].is_string());
    let mut next = filter.clone();
    next["cursor"] = result["next"].clone();
    let hits = query(&s, "issue.list", next);
    assert_eq!(hits["next"], Value::Null);
    assert_eq!(hits["items"][0]["issue"], id(110));
    assert_eq!(query(&s, "issue.count", filter)["counts"]["total"], 1);
    assert_eq!(issue(&s, 110)["body"].as_str().unwrap().len(), 8192);
}
#[test]
fn metadata_matches_legacy_local_and_shared_bytes() {
    use sha2::{Digest, Sha256};
    let local = fresh();
    let mut shared = State::import_jsonl(
        &local.export_jsonl().unwrap(),
        &id(20),
        &id(21),
        &id(22),
        &id(23),
        "0123456789AB",
    )
    .unwrap();
    shared.bind(&id(21), &id(22), "Me", 0).unwrap();
    let mut digest = Sha256::new();
    for state in [local, shared] {
        let header = state.delta().unwrap().remove(0);
        assert_eq!(header.kind, "local");
        assert_eq!(header.id, "0");
        digest.update(header.data);
    }
    // Consecutive local rows from af33b6b, including an inert policy.
    assert_eq!(
        hex::encode(digest.finalize()),
        "ca279fb052161f9fc847124a073290a2eb21904dcef25d2352e988e8a3249a31"
    );
}

#[test]
fn both_import_paths_reject_reusing_the_source_workspace_as_a_fresh_identity() {
    let bytes = fresh().export_jsonl().unwrap();
    let suffix = "0123456789AB";
    for ids in [[20, 1, 22, 23], [20, 21, 1, 23], [20, 21, 22, 1]] {
        let [w, p, d, i] = ids.map(id);
        let fresh = State::new(&w, "Local", &p, &d, &i).unwrap();
        let mut reader = formola_core::rows::ArchiveReader::new(fresh, suffix, 0).unwrap();
        let header = bytes.split_inclusive(|b| *b == b'\n').next().unwrap();
        assert!(reader.line(header).is_err());
        assert!(reader.finish().is_err());
        assert!(State::import_jsonl(&bytes, &w, &p, &d, &i, suffix).is_err());
    }
}

#[test]
fn import_validates_before_exposing_records() {
    let mut s = fresh();
    create(&mut s, 10);
    let bytes = s.export_jsonl().unwrap();
    let mut fork =
        State::import_jsonl(&bytes, &id(20), &id(21), &id(22), &id(23), "0123456789AB").unwrap();
    // Split JSON, UTF-8 and newlines anywhere. A missing LF, extra row,
    // transport failure or line over the private bound must abort the fork.
    let restore = |b: &[u8]| {
        State::import_chunks(
            b.chunks(7).map(Ok),
            &id(20),
            &id(21),
            &id(22),
            &id(23),
            "0123456789AB",
        )
    };
    assert_eq!(
        restore(&bytes).unwrap().export_jsonl().unwrap(),
        fork.export_jsonl().unwrap()
    );
    assert!(restore(&bytes[..bytes.len() - 1]).is_err());
    assert!(restore(&[&bytes[..], b"{}\n"].concat()).is_err());
    assert_eq!(restore(&vec![b'a'; 262145]).err().unwrap().code(), "limit");
    let failed = [
        Ok(bytes.as_slice()),
        Err(formola_core::Error::storage_error()),
    ];
    assert_eq!(
        State::import_chunks(failed, &id(20), &id(21), &id(22), &id(23), "0123456789AB")
            .err()
            .unwrap()
            .code(),
        "storage"
    );
    assert_eq!(issue(&fork, 10)["key"], "COR-1");
    assert_ne!(issue(&fork, 10)["revision"], issue(&s, 10)["revision"]);
    assert_eq!(create(&mut fork, 11)["key"], "COR0123456789AB-1");
    assert!(
        fork.query(&ctx(0), "operation.get", &json!({"op":id(110)}))
            .is_err()
    );
    let mut corrupt = bytes.clone();
    let off = corrupt.iter().position(|&b| b == b'C').unwrap();
    corrupt[off] = b'B';
    assert!(
        State::import_jsonl(&corrupt, &id(20), &id(21), &id(22), &id(23), "0123456789AB").is_err()
    );
    let mut state = serde_json::to_value(&s).unwrap();
    state["issues"][id(10)]["fields"]["title"][id(110)] = json!("");
    assert!(serde_json::from_value::<State>(state).is_err());
}
#[test]
fn malformed_remote_event_cannot_smuggle_a_second_effect() {
    let (mut a, mut b) = pair();
    update(&mut b, 10, 775, json!({"status":"review"})).unwrap();
    let event = remote_event(&b, 775);
    let mut v = serde_json::to_value(&event).unwrap();
    let mut hidden = v["changes"][0].clone();
    hidden["id"] = json!(id(11));
    hidden["key"] = json!("COR-2");
    hidden["observed"] = json!({"status":[id(111)],"life":[id(111)]});
    v["changes"].as_array_mut().unwrap().push(hidden);
    let forged: DomainEvent = serde_json::from_value(v).unwrap();
    let before = a.snapshot().unwrap();
    assert!(deliver(&mut a, &forged, 776).is_err());
    assert_eq!(a.head(), 2);
    assert_eq!(before.len(), a.snapshot().unwrap().len());
    assert_eq!(issue(&a, 10)["status"], "todo");
    assert_eq!(issue(&a, 11)["status"], "todo");
}

#[test]
fn hostile_export_with_valid_digest_cannot_reintroduce_authority_or_hidden_history() {
    use sha2::{Digest, Sha256};
    let mut s = fresh();
    create(&mut s, 10);
    let transfer = s.export_jsonl().unwrap();
    let rows: Vec<Value> = transfer
        .split(|&b| b == b'\n')
        .filter(|line| !line.is_empty())
        .map(|line| serde_json::from_slice(line).unwrap())
        .collect();
    for (kind, field, value) in [
        ("history", "source", json!("trusted")),
        ("history", "actor", json!(id(999))),
        (
            "history",
            "changed",
            json!(["title", "arbitrary hidden text"]),
        ),
        ("workspace", "owner", json!(id(999))),
        ("person", "active", json!(true)),
    ] {
        let mut attack = rows.clone();
        let mut trailer = attack.pop().unwrap();
        let target = attack.iter_mut().find(|r| r["kind"] == kind).unwrap();
        target["value"][field] = value;
        let mut payload = Vec::new();
        for row in attack {
            serde_json::to_writer(&mut payload, &row).unwrap();
            payload.push(b'\n');
        }
        trailer["sha256"] = json!(hex::encode(Sha256::digest(&payload)));
        serde_json::to_writer(&mut payload, &trailer).unwrap();
        payload.push(b'\n');
        assert!(
            State::import_jsonl(&payload, &id(20), &id(21), &id(22), &id(23), "0123456789AB")
                .is_err()
        );
    }
}

#[test]
fn legacy_candidates_keep_tags_and_retained_status_provenance() {
    let source = json!({
        "schema":1,"name":"Core","people":{id(8):"QA"},
        "issues":[{
            "issue":id(10),"title":"Old issue","status":"open",
            "candidates":{"status":{id(57):"open",id(58):"done"},"life":{id(59):"deleted"}}
        }],
        "history":[{"issue":id(10),"actor":id(8),"op":id(57),"status":"open"}]
    });
    let s = State::from_v1(&source, &id(1), &id(2), &id(3), &id(4), 100).unwrap();
    assert_eq!(s.deleted_ops(), vec![id(59)]);
    let r = issue(&s, 10);
    assert_eq!(r["status"], "done");
    assert_eq!(r["conflicts"], json!(["status"]));
    let feed = query(&s, "changes.list", json!({}));
    assert_eq!(feed["items"][0]["status"], "todo");
    assert_eq!(feed["items"][0]["actor"], id(8));
    let bytes = s.export_jsonl().unwrap();
    let fork =
        State::import_jsonl(&bytes, &id(20), &id(21), &id(22), &id(23), "0123456789AB").unwrap();
    assert_eq!(issue(&fork, 10)["observed"], r["observed"]);
    assert_eq!(fork.deleted_ops(), s.deleted_ops());
}

#[test]
fn owned_join_matches_borrowed_binding_and_validation() {
    let (mut owner, _) = pair();
    update(&mut owner, 10, 700, json!({"body":"Σ語"})).unwrap();
    let good = owner.checkpoint();
    let borrowed = State::join(&good, &id(6), &id(7)).unwrap();
    let owned = State::join_owned(good.clone(), &id(6), &id(7)).unwrap();
    assert!(owned == borrowed);
    for (field, value) in [
        ("incarnation", json!(id(4))),
        ("owner", json!(id(6))),
        ("sample", json!(true)),
        ("ordinals", json!({})),
        ("bindings", json!({})),
        ("receipts", json!({"unknown":true})),
        ("unexpected", json!({})),
    ] {
        let mut cut = good.clone();
        cut[field] = value;
        let error = State::join(&cut, &id(6), &id(7)).err().unwrap();
        assert_eq!(State::join_owned(cut, &id(6), &id(7)).err(), Some(error));
    }
    assert_eq!(
        State::join_owned(good, &id(777), &id(7))
            .err()
            .unwrap()
            .code(),
        "denied"
    );
}

#[test]
fn failed_adoption_retains_the_exact_local_history_and_receipts() {
    let (owner, mut local) = pair();
    let receipt = create(&mut local, 12);
    let before = local.export_jsonl().unwrap();
    let saved = query(&local, "operation.get", json!({"op":receipt["op"]}));
    let cut = || State::join(&owner.checkpoint(), &id(6), &id(40)).unwrap();
    // A valid remote cut lacks the target of an unsynchronized local edit.
    // Rejection occurs only at history validation against the new graph.
    assert_eq!(local.adopt(cut(), &id(811)).unwrap_err().code(), "invalid");
    let mut conflicting = cut();
    update(&mut conflicting, 10, 112, json!({"title":"Different"})).unwrap();
    assert_eq!(
        local.adopt(conflicting, &id(812)).unwrap_err().code(),
        "op_reused"
    );
    assert_eq!(before, local.export_jsonl().unwrap());
    assert_eq!(
        query(&local, "operation.get", json!({"op":receipt["op"]})),
        saved
    );
    local.validate().unwrap();
}

#[test]
fn adopt_checkpoint_preserves_local_retries_and_invalidates_every_old_revision() {
    let (mut a, mut b) = pair();
    let expected = issue(&b, 10)["revision"].clone();
    let p = json!({"issue":id(10),"expected":expected,"patch":{"title":"Verified local edit"}});
    let receipt = apply(&mut b, "issue.update", 800, p.clone()).unwrap();
    deliver(&mut a, &remote_event(&b, 800), 810).unwrap();
    update(&mut a, 11, 801, json!({"priority":"high"})).unwrap();
    let cursor = b.cursor();
    let local_head = b.head();
    let local_rev = issue(&b, 10)["revision"].clone();
    let changed = State::join(&a.checkpoint(), &id(6), &id(41)).unwrap();
    b.adopt(changed, &id(811)).unwrap();
    assert_eq!(b.incarnation(), id(7));
    assert!(b.head() > local_head);
    assert_eq!(issue(&b, 11)["priority"], "high");
    assert_ne!(issue(&b, 10)["revision"], local_rev);
    assert_eq!(apply(&mut b, "issue.update", 800, p).unwrap(), receipt);
    let page = query(&b, "changes.list", json!({"cursor":cursor}));
    assert_eq!(page["items"][0]["changed"], json!(["checkpoint"]));
    let before = b.head();
    let old = State::join(&a.checkpoint(), &id(6), &id(42)).unwrap();
    assert_eq!(b.adopt(old, &id(811)).unwrap_err().code(), "stale");
    assert_eq!(b.head(), before);
    let changed = State::join(&a.checkpoint(), &id(6), &id(43)).unwrap();
    b.adopt(changed, &id(812)).unwrap();
    b.validate().unwrap();
    let copy = State::hydrate(b.snapshot().unwrap()).unwrap();
    assert_eq!(
        query(&copy, "operation.get", json!({"op":id(800)})),
        receipt
    );
}
#[test]
fn detached_plan_cache_is_disposable_and_invalidated() {
    let mut s = fresh();
    create(&mut s, 10);
    create(&mut s, 11);
    assert_eq!(issue(&s, 10)["plan"]["total"], 0);
    place(&mut s, 11, 801, 10, "0").unwrap();
    assert_eq!(issue(&s, 10)["plan"]["total"], 1);
    update(&mut s, 11, 802, json!({"status":"done"})).unwrap();
    assert_eq!(issue(&s, 10)["plan"]["done"], 1);
    let p = scope(&s, 11, "delete");
    apply(&mut s, "issue.delete", 803, p).unwrap();
    assert_eq!(issue(&s, 10)["plan"]["total"], 0);
    let p = scope(&s, 11, "restore");
    apply(&mut s, "issue.restore", 804, p).unwrap();
    let copy = State::hydrate(s.snapshot().unwrap()).unwrap();
    assert_eq!(issue(&s, 10)["plan"], issue(&copy, 10)["plan"]);
}
#[test]
fn identities_are_disjoint_and_broker_context_cannot_list() {
    let mut s = fresh();
    create(&mut s, 10);
    for i in [1, 2, 10] {
        let p = json!({"issue":id(i),"fields":{"title":"collision"}});
        assert!(apply(&mut s, "issue.create", 500, p).is_err());
        let p = json!({"issue":id(10),"comment":id(i),"body":"collision","expected":issue(&s,10)["revision"]});
        assert!(apply(&mut s, "comment.create", 500, p).is_err());
    }
    let call = s.query(&Context::delegated("", 0), "issue.list", &json!({}));
    assert_eq!(call.unwrap_err().code(), "denied");
}

#[test]
fn displayed_life_follows_surviving_witness_across_pages() {
    let (mut a, mut b) = pair();
    let note = json!({"issue":id(11),"expected":issue(&a,11)["revision"],"comment":id(20),"body":"Review"});
    apply(&mut a, "comment.create", 270, note).unwrap();
    deliver(&mut b, &remote_event(&a, 270), 271).unwrap();
    let preview = scope(&a, 10, "delete");
    apply(&mut a, "issue.delete", 275, preview).unwrap();
    update(&mut b, 10, 273, json!({"body":"Keep"})).unwrap();
    for (s, method, op) in [
        (&mut a, "comment.delete", 276),
        (&mut b, "comment.react", 274),
    ] {
        let notes = query(s, "comment.list", json!({"issue":id(11)}));
        let mut p = json!({"issue":id(11),"issueRevision":issue(s,11)["revision"],"comment":id(20),"expected":notes["items"][0]["revision"]});
        if method == "comment.react" {
            p["plusOne"] = json!(true);
        }
        apply(s, method, op, p).unwrap();
    }
    for op in [273, 274] {
        deliver(&mut a, &remote_event(&b, op), op + 20).unwrap();
    }
    for op in [275, 276] {
        deliver(&mut b, &remote_event(&a, op), op + 20).unwrap();
    }
    // Only its author can settle a comment, so only they are asked to look.
    let unsettled =
        |s: &State| -> Vec<String> { s.unsettled().iter().map(|(id, _)| (*id).into()).collect() };
    assert_eq!(unsettled(&a), [id(10), id(11)]);
    assert_eq!(unsettled(&b), [id(10)]);
    for s in [&a, &b] {
        let issue = issue(s, 10);
        let notes = query(s, "comment.list", json!({"issue":id(11)}));
        for (method, key, row) in [
            ("issue.alternatives", "issue", &issue),
            ("comment.alternatives", "comment", &notes["items"][0]),
        ] {
            assert_eq!(row["life"], "live");
            assert_eq!(row["conflicts"], json!(["life"]));
            let mut p = json!({key:row[key],"revision":row["revision"],"field":"life","limit":1});
            let page = query(s, method, p.clone());
            assert_eq!(page["items"][0]["value"], "deleted");
            assert_eq!(page["items"][0]["displayed"], false);
            p["cursor"] = page["next"].clone();
            let page = query(s, method, p);
            assert_eq!(page["items"][0]["value"], row["life"]);
            assert_eq!(page["items"][0]["displayed"], true);
            assert_eq!(page["next"], Value::Null);
        }
    }
}

#[test]
fn cycle_assignment_in_a_hidden_candidate_still_protects_the_schedule() {
    let (mut a, mut b) = pair();
    let settings = query(&a, "workspace.settings", json!({}));
    let cycles = json!({"enabled":true,"anchor":"2028-02-18","length":14});
    apply(
        &mut a,
        "workspace.update",
        60,
        json!({"expected":settings["revision"],"patch":{"cycles":cycles}}),
    )
    .unwrap();
    update(&mut a, 10, 61, json!({"cycle":1})).unwrap();
    for op in [60, 61] {
        deliver(&mut b, &remote_event(&a, op), op + 10).unwrap();
    }
    update(&mut a, 10, 62, json!({"cycle":2})).unwrap();
    update(&mut b, 10, 63, json!({"cycle":null})).unwrap();
    deliver(&mut a, &remote_event(&b, 63), 73).unwrap();
    let row = issue(&a, 10);
    assert_eq!(row["cycle"], Value::Null);
    assert_eq!(row["conflicts"], json!(["cycle"]));
    let settings = query(&a, "workspace.settings", json!({}));
    let change = json!({"expected":settings["revision"],"patch":{"cycles":{"enabled":false,"anchor":null,"length":14}}});
    let outcome = apply(&mut a, "workspace.update", 64, change);
    a.validate().unwrap();
    assert_eq!(outcome.unwrap_err().code(), "conflict");
    assert_eq!(query(&a, "workspace.settings", json!({}))["cycles"], cycles);
    let mut disabled = cycles;
    disabled["enabled"] = json!(false);
    apply(
        &mut a,
        "workspace.update",
        65,
        json!({"expected":settings["revision"],"patch":{"cycles":disabled}}),
    )
    .unwrap();
    assert_eq!(
        query(&a, "workspace.settings", json!({}))["cycles"],
        disabled
    );
    a.validate().unwrap();
}

#[test]
fn checkpoint_cannot_rewind_allocations_or_reissue_retired_keys() {
    // The frozen high-water is 2. Writer 1 owns blocks 2 and 4.
    let (mut owner, mut peer) = pair();
    for n in 0..=100 {
        let r = create(&mut peer, 200 + n);
        if n == 0 || n == 100 {
            assert_eq!(r["key"], if n == 0 { "COR-203" } else { "COR-403" });
        }
        deliver(&mut owner, &remote_event(&peer, 300 + n), 500 + n).unwrap();
    }
    let mut cut = owner.checkpoint();
    assert!(State::join(&cut, &id(6), &id(90)).is_ok());
    for invalid in [0, 1, 100, u64::MAX] {
        cut["ordinals"]["1"] = json!(invalid);
        assert!(State::join(&cut, &id(6), &id(90)).is_err());
    }

    let delete = scope(&owner, 300, "delete");
    apply(&mut owner, "issue.delete", 700, delete).unwrap();
    assert_eq!(owner.purge_checkpoint(&[id(700)]).unwrap(), 1);
    owner.revoke(&id(6)).unwrap();
    let mut cut = owner.checkpoint();
    assert_eq!(cut["retired"][id(300)]["key"], "COR-403");
    assert_eq!(cut["retired"][id(300)]["life"], json!([id(700)]));
    assert_eq!(cut["retired"][id(300)]["cut"], owner.head());
    for invalid in [json!([]), json!([id(700), id(700)]), json!(["bad"])] {
        let mut forged = cut.clone();
        forged["retired"][id(300)]["life"] = invalid;
        assert!(State::join(&forged, &id(3), &id(90)).is_err());
    }
    let mut legacy = cut.clone();
    legacy["retired"][id(300)] = json!("COR-403");
    assert!(State::join(&legacy, &id(3), &id(90)).is_ok());
    let mut forged = cut.clone();
    forged["retired"][id(300)]["cut"] = json!(owner.head() + 1);
    assert!(State::join(&forged, &id(3), &id(90)).is_err());
    assert!(State::hydrate(owner.snapshot().unwrap()).is_ok());
    let bytes = owner.export_jsonl().unwrap();
    let fork = State::import_jsonl(
        &bytes,
        &id(901),
        &id(902),
        &id(903),
        &id(904),
        "123456789ABC",
    )
    .unwrap();
    assert_eq!(fork.checkpoint()["retired"], cut["retired"]);
    assert!(State::join(&cut, &id(3), &id(90)).is_ok());
    cut["ordinals"]["1"] = json!(100);
    assert!(State::join(&cut, &id(3), &id(90)).is_err());
}

#[test]
fn checkpoint_must_not_accept_changed_intent_for_a_surviving_tag() {
    let (mut owner, mut peer) = pair();
    let before = issue(&peer, 10);
    assert_eq!(
        update(&mut peer, 10, 110, json!({"title":"Replacement"}))
            .unwrap_err()
            .code(),
        "op_reused"
    );
    update(&mut owner, 10, 120, json!({"title":"Replacement"})).unwrap();
    let mut event = serde_json::to_value(remote_event(&owner, 120)).unwrap();
    event["op"] = json!(id(110));
    let reused: DomainEvent = serde_json::from_value(event).unwrap();
    assert_eq!(
        deliver(&mut peer, &reused, 121).unwrap_err().code(),
        "op_reused"
    );
    assert_eq!(issue(&peer, 10), before);
    assert_eq!(peer.head(), 2);
}

#[test]
fn invalid_checkpoint_cannot_forge_discussion_or_trash_links() {
    let (mut owner, _) = pair();
    for (n, parent) in [(20, None), (21, Some(id(20)))] {
        let note = json!({"issue":id(10),"expected":issue(&owner,10)["revision"],
                          "comment":id(n),"body":"Note","replyTo":parent});
        apply(&mut owner, "comment.create", n, note).unwrap();
    }
    let trash = scope(&owner, 11, "delete");
    apply(&mut owner, "issue.delete", 33, trash).unwrap();
    let cut = owner.checkpoint();
    assert!(State::join(&cut, &id(6), &id(90)).is_ok());
    let mut malformed = cut.clone();
    malformed["comments"][id(20)]["reply_to"] = json!(id(21));
    assert!(State::join(&malformed, &id(6), &id(91)).is_err());
    let mut malformed = cut;
    malformed["issues"][id(11)]["group"] = json!(id(99));
    assert!(State::join(&malformed, &id(6), &id(92)).is_err());
}

#[test]
fn unseen_child_can_still_be_planned_after_ancestor_deletion() {
    let (mut a, mut b) = pair();
    let trash = scope(&a, 10, "delete");
    apply(&mut a, "issue.delete", 410, trash).unwrap();
    place(&mut b, 11, 411, 10, "0").unwrap();
    deliver(&mut a, &remote_event(&b, 411), 412).unwrap();
    deliver(&mut b, &remote_event(&a, 410), 413).unwrap();
    for state in [&mut a, &mut b] {
        assert_eq!(issue(state, 11)["detached"], true);
        assert_eq!(issue(state, 11)["parent"], Value::Null);
        assert_eq!(query(state, "issue.list", json!({}))["counts"]["total"], 1);
    }
    let child = json!({"title":"Grandchild", "parent":id(11), "rank":"0"});
    let params = json!({"issue":id(12),"fields":child});
    apply(&mut b, "issue.create", 414, params).unwrap();
    deliver(&mut a, &remote_event(&b, 414), 415).unwrap();
    let restore = scope(&a, 10, "restore");
    apply(&mut a, "issue.restore", 416, restore).unwrap();
    deliver(&mut b, &remote_event(&a, 416), 417).unwrap();
    for state in [&a, &b] {
        assert_eq!(issue(state, 11)["parent"], id(10));
        assert_eq!(issue(state, 12)["parent"], id(11));
        assert_eq!(issue(state, 10)["plan"]["total"], 1);
        assert_eq!(issue(state, 11)["plan"]["total"], 1);
    }
}

#[test]
fn a_third_edit_survives_a_simultaneous_choice_and_duplicate_delivery() {
    let (mut owner, _) = pair();
    owner.bind(&id(8), &id(9), "Third", 2).unwrap();
    let cut = owner.checkpoint();
    let mut b = State::join(&cut, &id(6), &id(7)).unwrap();
    let mut c = State::join(&cut, &id(9), &id(12)).unwrap();
    update(&mut owner, 10, 601, json!({"title":"A","priority":"low"})).unwrap();
    update(&mut b, 10, 602, json!({"title":"B"})).unwrap();
    update(&mut c, 10, 603, json!({"title":"C"})).unwrap();
    deliver(&mut owner, &remote_event(&b, 602), 610).unwrap();
    update(&mut owner, 10, 604, json!({"due":"2028-02-29"})).unwrap();
    let reviewed = issue(&owner, 10);
    let mut p = json!({"issue":id(10),"expected":reviewed["revision"],
                        "patch":{"title":"A"},"observed":{"title":reviewed["observed"]["title"]}});
    let mut race = owner.clone();
    apply(&mut owner, "issue.resolve", 605, p.clone()).unwrap();
    deliver(&mut race, &remote_event(&c, 603), 611).unwrap();
    assert_eq!(
        apply(&mut race, "issue.resolve", 605, p.clone())
            .unwrap_err()
            .code(),
        "stale"
    );
    p["expected"] = issue(&race, 10)["revision"].clone();
    assert_eq!(
        apply(&mut race, "issue.resolve", 605, p)
            .unwrap_err()
            .code(),
        "stale"
    );
    deliver(&mut race, &remote_event(&owner, 605), 612).unwrap();
    deliver(&mut owner, &remote_event(&c, 603), 613).unwrap();
    for state in [&mut owner, &mut race] {
        let before = issue(state, 10);
        deliver(state, &remote_event(&c, 603), 614).unwrap();
        assert_eq!(before, issue(state, 10));
        assert_eq!(before["title"], "A");
        assert_eq!(before["priority"], "low");
        assert_eq!(before["due"], "2028-02-29");
        let p = json!({"issue":id(10),"field":"title","revision":before["revision"]});
        let alternatives = query(state, "issue.alternatives", p);
        assert_eq!(alternatives["items"].as_array().unwrap().len(), 2);
        assert_eq!(alternatives["items"][0]["value"], "A");
        assert_eq!(alternatives["items"][1]["value"], "C");
        let page = query(state, "issue.list", json!({"text":"C"}));
        assert_eq!(page["counts"]["total"], 1);
        assert_eq!(page["items"][0]["matchedAlternative"], "title");
        let copy = State::hydrate(state.snapshot().unwrap()).unwrap();
        assert_eq!(issue(&copy, 10), before);
    }
}

#[test]
fn owner_retirement_scrubs_payloads_and_a_late_restore_cannot_revive_a_placeholder() {
    let (mut a, _) = pair();
    let note = json!({"issue":id(10),"expected":issue(&a,10)["revision"],
                      "comment":id(20),"body":"private-note-sentinel"});
    let receipt = apply(&mut a, "comment.create", 321, note).unwrap();
    let p = json!({"issue":id(10),"issueRevision":receipt["revision"],
                   "comment":id(20),"expected":receipt["commentRevision"]});
    let deleted = apply(&mut a, "comment.delete", 322, p).unwrap();
    let mut late = a.clone();
    let p = json!({"issue":id(10),"issueRevision":deleted["revision"],
                   "comment":id(20),"expected":deleted["commentRevision"]});
    apply(&mut late, "comment.restore", 323, p).unwrap();
    assert_eq!(a.purge_checkpoint(&[id(322)]).unwrap(), 1);
    let before = serde_json::to_string(&a).unwrap();
    assert!(!before.contains("private-note-sentinel"));
    assert!(deliver(&mut a, &remote_event(&late, 323), 324).is_err());
    let old = State::join(&late.checkpoint(), &id(3), &id(327)).unwrap();
    assert_eq!(a.adopt(old, &id(328)).unwrap_err().code(), "stale");
    let mut peer = a.clone();
    let current = State::join(&a.checkpoint(), &id(3), &id(329)).unwrap();
    peer.adopt(current, &id(330)).unwrap();
    assert_eq!(serde_json::to_string(&a).unwrap(), before);
    assert_eq!(query(&a, "operation.get", json!({"op":id(321)})), receipt);
    let notes = query(&a, "comment.list", json!({"issue":id(10)}));
    assert_eq!(notes["items"][0]["life"], "deleted");
    assert!(notes["items"][0].get("body").is_none());
    update(&mut a, 10, 325, json!({"title":"private-title-sentinel"})).unwrap();
    let trash = scope(&a, 10, "delete");
    apply(&mut a, "issue.delete", 326, trash).unwrap();
    assert_eq!(a.purge_checkpoint(&[id(326)]).unwrap(), 1);
    let cascade = State::join(&a.checkpoint(), &id(3), &id(331)).unwrap();
    peer.adopt(cascade, &id(332)).unwrap();
    assert_eq!(peer.checkpoint()["retired"], a.checkpoint()["retired"]);
    let bytes = String::from_utf8(a.export_jsonl().unwrap()).unwrap();
    for residue in [bytes, serde_json::to_string(&a).unwrap()] {
        assert!(!residue.contains("private-note-sentinel"));
        assert!(!residue.contains("private-title-sentinel"));
    }
}

#[test]
fn recovery_refuses_unchecked_prefixes() {
    use formola_core::rows::Recovery;
    for prefix in ["COR", "", "AB", "AB界", "aBC"] {
        let mut local = fresh()
            .snapshot()
            .unwrap()
            .into_iter()
            .find(|row| row.kind == "local")
            .unwrap();
        let mut header: Value = serde_json::from_slice(&local.data).unwrap();
        header["prefix"] = json!(prefix);
        local.data = serde_json::to_vec(&header).unwrap();
        let destination = State::new(&id(40), "Restored", &id(41), &id(42), &id(43)).unwrap();
        let outcome = Recovery::start(local, destination, "000011112222", 0);
        if prefix == "COR" {
            assert_eq!(outcome.unwrap().1.prefix(), "COR000011112222");
        } else {
            assert_eq!(outcome.err().unwrap().code(), "invalid");
        }
    }
}

#[test]
fn comment_replay_cannot_inject_an_issue_key() {
    let (mut owner, mut peer) = pair();
    let note = json!({"issue":id(10),"expected":issue(&owner,10)["revision"],
                      "comment":id(20),"body":"Note"});
    apply(&mut owner, "comment.create", 710, note).unwrap();
    let valid = remote_event(&owner, 710);
    let mut malformed = serde_json::to_value(&valid).unwrap();
    malformed["changes"][1]["key"] = json!("COR-1");
    let malformed: DomainEvent = serde_json::from_value(malformed).unwrap();
    let before = serde_json::to_value(&peer).unwrap();
    assert_eq!(
        deliver(&mut peer, &malformed, 711).unwrap_err().code(),
        "invalid"
    );
    assert_eq!(before, serde_json::to_value(&peer).unwrap());
    deliver(&mut peer, &valid, 712).unwrap();
    peer.validate().unwrap();
}

#[test]
fn compact_verification_matches_full_issue_checks() {
    use formola_core::rows::Audit;
    let mut s = fresh();
    create(&mut s, 10);
    create(&mut s, 11);
    place(&mut s, 11, 51, 10, "0").unwrap();
    let revision = issue(&s, 11)["revision"].clone();
    apply(
        &mut s,
        "comment.create",
        310,
        json!({"issue":id(11),"expected":revision,"comment":id(20),"body":"review"}),
    )
    .unwrap();
    assert!(Audit::new(s.snapshot().unwrap()).is_err());
    for fault in [
        "valid",
        "key",
        "binding",
        "retired",
        "person",
        "absent",
        "history",
        "reply",
        "comment history",
        "retired issue",
        "retired comment",
    ] {
        let fixture = || {
            let mut rows = s.snapshot().unwrap();
            let issue = rows.iter_mut().find(|r| r.id == id(10)).unwrap();
            let mut data: Value = serde_json::from_slice(&issue.data).unwrap();
            match fault {
                "key" => data["key"] = json!("COR-2"),
                "binding" => data["id"] = json!(id(12)),
                "person" => {
                    issue.id = id(2);
                    data["id"] = json!(issue.id);
                }
                _ => {}
            }
            issue.data = serde_json::to_vec(&data).unwrap();
            match fault {
                "retired" => rows.push(formola_core::StorageRow {
                    kind: "retired".into(),
                    id: id(10),
                    data: br#""""#.to_vec(),
                }),
                "absent" => rows.retain(|r| r.id != id(10) && r.kind != "history"),
                "reply" => {
                    let row = rows.iter_mut().find(|r| r.kind == "comment").unwrap();
                    let mut value: Value = serde_json::from_slice(&row.data).unwrap();
                    value["reply_to"] = json!(id(20));
                    row.data = serde_json::to_vec(&value).unwrap();
                }
                "comment history" => {
                    let row = rows.iter_mut().rev().find(|r| r.kind == "history").unwrap();
                    let mut value: Value = serde_json::from_slice(&row.data).unwrap();
                    assert_eq!(value["kind"], "comment");
                    value["issue"] = json!(id(10));
                    row.data = serde_json::to_vec(&value).unwrap();
                }
                "retired issue" => {
                    rows.push(formola_core::StorageRow {
                        kind: "retired".into(),
                        id: id(50),
                        data: br#""OLD-1""#.to_vec(),
                    });
                    let row = rows.iter_mut().rev().find(|r| r.kind == "history").unwrap();
                    let mut value: Value = serde_json::from_slice(&row.data).unwrap();
                    assert_eq!(value["kind"], "comment");
                    value["target"] = json!(id(50));
                    row.data = serde_json::to_vec(&value).unwrap();
                }
                "history" | "retired comment" => {
                    if fault == "retired comment" {
                        rows.push(formola_core::StorageRow {
                            kind: "retired".into(),
                            id: id(50),
                            data: br#""""#.to_vec(),
                        });
                    }
                    let row = rows.iter_mut().find(|r| r.kind == "history").unwrap();
                    let mut value: Value = serde_json::from_slice(&row.data).unwrap();
                    value["issue"] = json!(id(50));
                    value["target"] = json!(id(50));
                    row.data = serde_json::to_vec(&value).unwrap();
                }
                _ => {}
            }
            rows
        };
        let stream = || -> Result<(), Error> {
            let mut audit = Audit::new(
                fixture()
                    .into_iter()
                    .filter(|r| matches!(r.kind.as_str(), "person" | "local" | "retired"))
                    .collect(),
            )?;
            for row in fixture()
                .into_iter()
                .filter(|r| matches!(r.kind.as_str(), "issue" | "comment"))
            {
                audit.reference(row)?;
            }
            audit.references_complete()?;
            for row in fixture() {
                audit.inspect(&row)?;
            }
            Ok(())
        };
        assert_eq!(
            State::hydrate(fixture()).is_ok(),
            fault == "valid",
            "{fault}"
        );
        assert_eq!(stream().is_ok(), fault == "valid", "{fault}");
    }
}

#[test]
fn compact_state_preserves_published_bytes_and_rejects_partial_streams() {
    use sha2::{Digest, Sha256};
    let mut s = fresh();
    create(&mut s, 10);
    update(&mut s, 10, 300, json!({"status":"done","body":"صنف"})).unwrap();
    let mut digest = Sha256::new();
    digest.update(serde_json::to_vec(&s).unwrap());
    s.visit_rows(|row| {
        digest.update(row.kind);
        digest.update(row.id);
        digest.update(row.data);
        Ok(())
    })
    .unwrap();
    digest.update(s.export_jsonl().unwrap());
    // Obtained against the pre-change 22c7b4d implementation with snapshot().
    assert_eq!(
        hex::encode(digest.finalize()),
        "afd3b36bda30b0bb82c3b34ea5a7650c5544968b4730e3579f86f05a6b304caa"
    );

    let copy = State::hydrate_rows(s.snapshot().unwrap().into_iter().map(Ok)).unwrap();
    assert_eq!(
        serde_json::to_vec(&copy).unwrap(),
        serde_json::to_vec(&s).unwrap()
    );
    let mut emitted = 0;
    let stop = s.visit_rows(|_| {
        emitted += 1;
        if emitted == 3 {
            Err(Error::storage_error())
        } else {
            Ok(())
        }
    });
    assert_eq!(emitted, 3);
    assert_eq!(stop, Err(Error::storage_error()));
    let stream = s
        .snapshot()
        .unwrap()
        .into_iter()
        .map(Ok)
        .chain([Err(Error::storage_error())]);
    assert_eq!(
        State::hydrate_rows(stream).err(),
        Some(Error::storage_error())
    );
    for (key, value) in [
        ("status", Value::Null),
        ("sequence", json!("01")),
        ("unknown", json!("done")),
        ("changed", json!([null])),
    ] {
        let mut bad = serde_json::to_value(&s).unwrap();
        bad["history"][0][key] = value;
        assert!(serde_json::from_value::<State>(bad).is_err());
    }
}

#[test]
fn typed_segment_matches_full_reducer_and_preserves_history_offsets() {
    use formola_core::{Command, Incarnation, IssueId, OperationId, Query, Segment, Status};
    let mut s = fresh();
    for i in 10..30 {
        create(&mut s, i);
    }
    // This fixture has no plans or concurrent assignments. Metadata, the
    // actor, target and its create event contain all dependencies. The new
    // op is absent from both the event and the receipt tables.
    let mut dependencies = vec![];
    let mut history = 0;
    s.visit_rows(|row| {
        if row.kind == "history" {
            history += 1;
        } else if matches!(row.kind.as_str(), "local" | "person")
            || row.kind == "issue" && row.id == id(16)
            || row.kind == "event" && row.id == id(116)
        {
            dependencies.push(row);
        }
        Ok(())
    })
    .unwrap();
    assert_eq!(dependencies.len(), 4);
    let seg = Segment::read(dependencies).unwrap();
    let q = Query::issue(IssueId::parse(&id(16)).unwrap());
    let before = seg.read_issue(&ctx(0), &q).unwrap();
    assert_eq!(before.key(), "COR-7");
    let change = Command::set_status(
        &Incarnation::parse(s.incarnation()).unwrap(),
        &OperationId::parse(&id(601)).unwrap(),
        &before,
        Status::Done,
    );
    let (actual, rows) = seg.decide(&ctx(601), &change, history).unwrap();
    let expected = s.decide(&ctx(601), &change).unwrap();
    assert_eq!(actual.result(), expected.result());
    let expected_rows = s.delta().unwrap();
    assert_eq!(rows.len(), expected_rows.len());
    for (a, b) in rows.into_iter().zip(expected_rows) {
        assert_eq!((a.kind, a.id, a.data), (b.kind, b.id, b.data));
    }
}

#[test]
fn ordered_windows_recheck_filters_authority_continuations_and_writes() {
    let mut s = fresh();
    for i in 10..132 {
        create(&mut s, i);
    }
    update(
        &mut s,
        122,
        500,
        json!({"priority":"urgent","status":"review","labels":["urgent"]}),
    )
    .unwrap();
    let original = serde_json::to_vec(&s).unwrap();
    for mut filter in [
        json!({"groupBy":"none","sortBy":"key"}),
        json!({"assignee":null,"cycle":null}),
        json!({"label":"urgent"}),
        json!({"status":"review"}),
        json!({"priority":"urgent"}),
        json!({"view":"trash"}),
        json!({"assignee":"me"}),
        json!({}),
    ] {
        let page = query(&s, "issue.list", filter.clone());
        assert_eq!(query(&s, "issue.list", filter.clone()), page);
        filter["text"] = json!("issue 12");
        filter["limit"] = json!(3);
        loop {
            let warm = query(&s, "issue.list", filter.clone());
            let cold = query(&s.clone(), "issue.list", filter.clone());
            assert_eq!(warm, cold);
            if warm["next"].is_null() {
                break;
            }
            filter["cursor"] = warm["next"].clone();
        }
    }
    assert_eq!(serde_json::to_vec(&s).unwrap(), original);
    let mut p = json!({"limit":1});
    let page = query(&s, "issue.list", p.clone());
    assert_eq!(
        s.query(&Context::delegated("", 0), "issue.list", &p)
            .err()
            .unwrap()
            .code(),
        "denied"
    );
    p["cursor"] = page["next"].clone();
    let mut changed = p.clone();
    changed["text"] = json!("injected");
    assert_eq!(
        s.query(&ctx(0), "issue.list", &changed)
            .err()
            .unwrap()
            .code(),
        "cursor_reset"
    );
    update(&mut s, 122, 501, json!({"status":"done"})).unwrap();
    assert_eq!(
        s.query(&ctx(0), "issue.list", &p).err().unwrap().code(),
        "cursor_reset"
    );
    assert_eq!(query(&s, "issue.list", json!({}))["counts"]["total"], 121);
}

fn undo(s: &State, group: &[(usize, usize, usize)]) -> Value {
    let items = group
        .iter()
        .map(|(i, original, op)| json!({"issue":id(*i),"original":id(*original),"op":id(*op)}))
        .collect::<Vec<_>>();
    s.prepare_undo(
        &ctx(0),
        &json!({"incarnation":s.incarnation(),"items":items}),
    )
    .unwrap()
}

fn submit_inverse(s: &mut State, item: &Value, rev: usize) -> Result<Value, Error> {
    let c = &item["command"];
    s.apply(&ctx(rev), c["method"].as_str().unwrap(), &c["params"])
}

#[test]
fn one_undo_tracks_confirmed_unknown_and_racing_items_separately() {
    let mut s = fresh();
    for i in 10..=13 {
        create(&mut s, i);
    }
    update(
        &mut s,
        10,
        201,
        json!({"status":"done","labels":["scope"],"priority":"urgent","assignee":id(2)}),
    )
    .unwrap();
    update(&mut s, 11, 202, json!({"priority":"medium"})).unwrap();
    update(&mut s, 12, 203, json!({"labels":["needs review"]})).unwrap();
    update(&mut s, 12, 204, json!({"body":"new version"})).unwrap();
    let head = s.head();
    let mut s = State::hydrate(s.snapshot().unwrap()).unwrap();
    let plan = undo(
        &s,
        &[
            (10, 201, 301),
            (11, 202, 302),
            (12, 203, 303),
            (13, 205, 304),
        ],
    );
    assert_eq!(s.head(), head);
    let items = &plan["items"];
    assert_eq!(
        items[0]["command"]["params"]["patch"],
        json!({"status":"todo","priority":"none","assignee":null,"labels":[]})
    );
    assert_eq!(items[2]["error"], "stale");
    assert_eq!(items[3]["error"], "unknown");
    assert!(items[2].get("command").is_none());
    update(&mut s, 11, 209, json!({"priority":"high"})).unwrap();
    let receipt = submit_inverse(&mut s, &items[0], 301).unwrap();
    assert_eq!(receipt, submit_inverse(&mut s, &items[0], 401).unwrap());
    assert_eq!(
        submit_inverse(&mut s, &items[1], 302).unwrap_err().code(),
        "stale"
    );
    assert_eq!(issue(&s, 11)["priority"], "high");
    assert_eq!(issue(&s, 10)["status"], "todo");
    assert_eq!(issue(&s, 12)["body"], "new version");
    assert_eq!(s.head(), head + 2);
    assert_eq!(
        undo(&s, &[(10, 201, 301)])["items"][0]["error"],
        "op_reused"
    );

    let item = json!({"issue":id(10),"original":id(201),"op":id(301)});
    let request = json!({"incarnation":s.incarnation(),"items":[item]});
    assert_eq!(
        s.prepare_undo(&Context::delegated("", 0), &request)
            .unwrap_err()
            .code(),
        "denied"
    );
    assert_eq!(
        s.prepare_undo(&ctx(0).read_only(), &request)
            .unwrap_err()
            .code(),
        "read_only"
    );
    for bad in [
        json!({"incarnation":s.incarnation(),"items":[item,item]}),
        json!({"incarnation":s.incarnation(),"items":[item],"command":{}}),
        json!({"incarnation":s.incarnation(),"items":[{"issue":id(10),"original":id(201),"op":id(201)}]}),
        json!({"incarnation":id(88),"items":[item]}),
    ] {
        assert!(s.prepare_undo(&ctx(0), &bad).is_err());
    }
}

#[test]
fn undo_verifies_the_whole_deletion_group_and_rechecks_intervening_edits() {
    let mut s = fresh();
    for i in 10..=13 {
        create(&mut s, i);
    }
    place(&mut s, 11, 501, 10, "0").unwrap();
    let delete = scope(&s, 10, "delete");
    apply(&mut s, "issue.delete", 502, delete).unwrap();
    let first = undo(&s, &[(10, 502, 503)]);
    assert_eq!(first["items"][0]["command"]["method"], "issue.restore");
    update(&mut s, 13, 504, json!({"priority":"low"})).unwrap();
    assert_eq!(
        submit_inverse(&mut s, &first["items"][0], 503)
            .unwrap_err()
            .code(),
        "stale"
    );
    let fresh = undo(&s, &[(10, 502, 503)]);
    submit_inverse(&mut s, &fresh["items"][0], 503).unwrap();
    assert_eq!(issue(&s, 11)["life"], "live");
    let reverse = undo(&s, &[(10, 503, 505)]);
    assert_eq!(reverse["items"][0]["command"]["method"], "issue.delete");
    update(&mut s, 11, 506, json!({"title":"intervening child"})).unwrap();
    assert_eq!(undo(&s, &[(10, 503, 505)])["items"][0]["error"], "stale");
    assert_eq!(issue(&s, 11)["title"], "intervening child");
}

#[test]
fn negative_filter_preserves_sparse_and_mixed_script_offsets() {
    let mut s = fresh();
    for i in 20..145 {
        create(&mut s, i);
    }
    for (n, issue) in [22, 118, 119, 123, 131, 144].into_iter().enumerate() {
        update(&mut s, issue, 301 + n, json!({"body":"Áβ界 مرحبا review"})).unwrap();
    }
    let scope = json!({"sortBy":"key","groupBy":"none","limit":2});
    let baseline = query(&s, "issue.list", scope.clone());
    for search in ["absent", "áΒ界", "review", "مرحبا", "COR-125", "i", ""] {
        let mut args = scope.clone();
        args["text"] = json!(search);
        let mut matched = vec![];
        loop {
            let page = query(&s, "issue.list", args.clone());
            assert_eq!(page, query(&s.clone(), "issue.list", args.clone()));
            matched.extend(
                page["items"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|row| row["issue"].clone()),
            );
            if page["next"].is_null() {
                break;
            }
            args["cursor"] = page["next"].clone();
        }
        match search {
            "absent" => assert!(matched.is_empty()),
            "COR-125" => assert_eq!(matched, vec![json!(id(144))]),
            "i" | "" => assert_eq!(matched.len(), 125),
            _ => assert_eq!(matched, [22, 118, 119, 123, 131, 144].map(|n| json!(id(n)))),
        }
    }
    assert_eq!(baseline, query(&s, "issue.list", scope));
}

#[test]
fn portable_transfer_survives_split_unicode_and_rejects_an_interrupted_trailer() {
    let mut source = fresh();
    for n in 100..116 {
        create(&mut source, n);
        update(
            &mut source,
            n,
            n + 500,
            json!({"body":"تجربة 🧪".repeat(350)}),
        )
        .unwrap();
    }
    let transfer = source.export_jsonl().unwrap();
    assert!(transfer.len() > 64 * 1024);
    let import = |parts: Vec<Result<&[u8], Error>>| {
        State::import_chunks(parts, &id(20), &id(21), &id(22), &id(23), "0123456789AB")
    };
    let raw = import(vec![Ok(&transfer)]).unwrap().export_jsonl().unwrap();
    for width in [1, 65535, 65536, 65537] {
        let copy = import(transfer.chunks(width).map(Ok).collect()).unwrap();
        assert_eq!(copy.export_jsonl().unwrap(), raw);
        assert_eq!(issue(&copy, 100)["body"], "تجربة 🧪".repeat(350));
    }
    let at = transfer.len() - 4;
    for failure in [Ok(&[][..]), Err(Error::storage_error())] {
        assert!(import(vec![Ok(&transfer[..at]), failure, Ok(&transfer[at..])]).is_err());
    }
}

#[test]
fn staged_archive_matches_portable_contract_and_rejects_partial_transfers() {
    use formola_core::rows::{ArchiveReader, ArchiveWriter, Audit};
    let source = State::sample(&id(5), &id(6), &id(7), &id(8)).unwrap();
    let bytes = source.export_jsonl().unwrap();
    let source_rows = source.snapshot().unwrap();
    let find = |kind: &str| source_rows.iter().find(|r| r.kind == kind).unwrap();
    let mut writer =
        ArchiveWriter::new(find("local"), &find("history").history_sequence().unwrap()).unwrap();
    let mut streamed = writer.header().unwrap();
    for k in ["person", "issue", "comment", "retired", "history"] {
        let mut rows = source_rows
            .iter()
            .filter(|row| row.kind == k)
            .collect::<Vec<_>>();
        rows.sort_by_key(|row| &row.id);
        for r in rows {
            streamed.extend(writer.row(r).unwrap());
        }
    }
    streamed.extend(writer.finish().unwrap());
    assert_eq!(bytes, streamed);
    let reader = || ArchiveReader::new(fresh(), "12345678ABCD", 888).unwrap();
    let lines = || bytes.split_inclusive(|b| *b == b'\n');
    let mut codec = reader();
    let mut rows = vec![];
    for line in lines() {
        rows.extend(codec.line(line).unwrap());
    }
    codec.finish().unwrap();
    let mut reference =
        State::import_jsonl(&bytes, &id(1), &id(2), &id(3), &id(4), "12345678ABCD").unwrap();
    reference.start_import_grace(888).unwrap();
    let snapshot = State::hydrate(rows).unwrap();
    assert_eq!(
        snapshot.export_jsonl().unwrap(),
        reference.export_jsonl().unwrap()
    );
    let select = |k: &[&str]| {
        snapshot
            .snapshot()
            .unwrap()
            .into_iter()
            .filter(|r| k.contains(&r.kind.as_str()))
            .collect::<Vec<_>>()
    };
    let mut audit = Audit::new(select(&["local", "person", "retired"])).unwrap();
    for r in select(&["issue", "comment"]) {
        audit.reference(r).unwrap();
    }
    audit.references_complete().unwrap();
    for r in snapshot.snapshot().unwrap() {
        audit.inspect(&r).unwrap();
    }
    let mut incomplete = reader();
    let mut broken = reader();
    let mut extra = reader();
    let mut parts = lines().collect::<Vec<_>>();
    let mut tail = parts.pop().unwrap().to_vec();
    for l in parts {
        incomplete.line(l).unwrap();
        broken.line(l).unwrap();
        extra.line(l).unwrap();
    }
    assert!(incomplete.finish().is_err());
    extra.line(&tail).unwrap();
    assert!(extra.line(&tail).is_err() && extra.finish().is_err());
    let pos = tail.len() - 4;
    tail[pos] ^= 1;
    assert!(broken.line(&tail).is_err() && broken.finish().is_err());
    let mut duplicate = reader();
    let first = lines().next().unwrap();
    duplicate.line(first).unwrap();
    assert!(duplicate.line(first).is_err());
}

#[test]
fn indexed_history_follows_appends_and_hydration_without_copying_old_positions() {
    let mut s = fresh();
    create(&mut s, 10);
    create(&mut s, 11);
    for i in 0..130 {
        update(
            &mut s,
            10,
            500 + i,
            json!({"title":format!("Revision {i}")}),
        )
        .unwrap();
    }
    let recent =
        |state: &State, n| query(state, "issue.history", json!({"issue":id(n),"limit":100}));
    let history = recent(&s, 10);
    assert_eq!(history["items"].as_array().unwrap().len(), 100);
    assert_eq!(history["items"][0]["op"], id(629));
    assert_eq!(history["items"][99]["op"], id(530));
    let copy = s.clone();
    let bytes = serde_json::to_vec(&s).unwrap();
    update(&mut s, 11, 630, json!({"body":"Appended"})).unwrap();
    assert_eq!(recent(&s, 11)["items"][0]["op"], id(630));
    // Unrelated appends advance the snapshot sequence, while the selected
    // history and its truncation boundary remain unchanged.
    let mut advanced = history.clone();
    advanced["viewSequence"] = json!("133");
    assert_eq!(recent(&s, 10), advanced);
    let rebuilt: State = serde_json::from_slice(&bytes).unwrap();
    for old in [copy, rebuilt] {
        assert_eq!(recent(&old, 11)["items"].as_array().unwrap().len(), 1);
        assert_eq!(recent(&old, 10), history);
        assert_eq!(serde_json::to_vec(&old).unwrap(), bytes);
    }
}

#[test]
fn conditional_inverse_rejects_swapped_device_or_postimage() {
    let mut s = fresh();
    create(&mut s, 10);
    update(&mut s, 10, 201, json!({"title":"Local"})).unwrap();
    let request = json!({"incarnation":s.incarnation(),"items":[{"issue":id(10),"original":id(201),"op":id(501)}]});
    for mode in ["device", "postimage", "sequence", "baseline"] {
        let mut rows = s.snapshot().unwrap();
        for r in rows.iter_mut().filter(|r| r.id == id(201)) {
            let mut v: Value = serde_json::from_slice(&r.data).unwrap();
            match (mode, r.kind.as_str()) {
                ("device", "event") => v["device"] = json!(id(33)),
                ("postimage", "event") => v["changes"][0]["values"]["title"] = json!("Different"),
                ("sequence", "receipt") => v["value"]["sequence"] = json!("5"),
                _ => continue,
            }
            r.data = serde_json::to_vec(&v).unwrap();
        }
        let projected = formola_core::Segment::read(rows)
            .unwrap()
            .prepare_undo(&ctx(0), &request)
            .unwrap();
        let result = &projected["items"][0];
        if mode == "baseline" {
            assert_eq!(result["command"]["params"]["patch"]["title"], "Issue 10");
        } else {
            assert_eq!(result["error"], "conflict");
            assert!(result.get("command").is_none());
        }
    }
}

#[test]
fn adopt_invalidates_incoming_absolute_history_positions() {
    let (mut owner, mut local) = pair();
    update(&mut local, 10, 701, json!({"title":"Local"})).unwrap();
    deliver(&mut owner, &remote_event(&local, 701), 702).unwrap();
    let mut incoming = State::join(&owner.checkpoint(), &id(6), &id(40)).unwrap();
    for i in 0..102 {
        update(
            &mut incoming,
            11,
            800 + i,
            json!({"title":format!("Following {i}")}),
        )
        .unwrap();
    }
    let recent =
        |s: &State, issue| query(s, "issue.history", json!({"issue":id(issue),"limit":100}));
    let mut cold = local.clone();
    cold.adopt(incoming.clone(), &id(910)).unwrap();
    // Warm the incoming index before the known local rows are prepended.
    assert_eq!(recent(&incoming, 10)["items"], json!([]));
    assert_eq!(recent(&incoming, 11)["items"][0]["op"], id(901));
    local.adopt(incoming, &id(910)).unwrap();
    assert_eq!(recent(&local, 10)["items"][0]["op"], id(701));
    for issue in [10, 11] {
        assert_eq!(recent(&local, issue), recent(&cold, issue));
    }
}

#[test]
fn larger_groups_require_explicit_binding_and_checkpoint_reader() {
    let mut state = fresh();
    state.bind(&id(2), &id(3), "Owner", 0).unwrap();
    for i in 1..8 {
        state
            .bind(&id(i + 10), &id(i + 50), "Peer", i as u64)
            .unwrap();
    }
    let eight = state.checkpoint();
    State::join(&eight, &id(51), &id(90)).unwrap();
    assert!(state.bind(&id(18), &id(58), "Peer", 8).is_err());
    for i in 8..16 {
        state
            .bind_team(&id(i + 10), &id(i + 50), "Peer", i as u64)
            .unwrap();
    }
    assert!(state.bind_team(&id(26), &id(66), "Excess", 16).is_err());
    let large = state.checkpoint();
    assert!(State::join(&large, &id(51), &id(91)).is_err());
    assert!(State::join_owned(large.clone(), &id(51), &id(91)).is_err());
    let mut member = State::join_team(large, &id(51), &id(91)).unwrap();
    assert!(member.revoke(&id(3)).is_err());
    assert!(member.bind_team(&id(26), &id(66), "Forbidden", 16).is_err());
}
#[test]
fn a_person_edits_only_their_own_profile_and_two_names_wait_for_a_choice() {
    fn people(s: &State) -> Vec<Value> {
        query(s, "people.list", json!({}))["items"]
            .as_array()
            .unwrap()
            .clone()
    }
    fn profile(s: &mut State, person: usize, op: usize, patch: Value) -> Result<Value, Error> {
        let row = people(s)
            .into_iter()
            .find(|row| row["person"] == id(person))
            .unwrap();
        let mut p = json!({"person":id(person),"expected":row["revision"],"patch":patch});
        for field in ["name", "avatar"] {
            if row["conflicts"].as_array().unwrap().contains(&json!(field))
                && p["patch"].get(field).is_some()
            {
                p["observed"][field] = row["observed"][field].clone();
            }
        }
        apply(s, "person.update", op, p)
    }

    // Offline and alone, before any account or other device exists.
    let mut a = fresh();
    create(&mut a, 10);
    update(&mut a, 10, 300, json!({"assignee":id(2)})).unwrap();
    assert_eq!(people(&a)[0]["name"], "Me");
    assert_eq!(people(&a)[0]["color"], Value::Null);
    let looks = query(&a, "people.list", json!({}))["avatars"].clone();
    let looks = looks.as_array().unwrap();
    let colors = looks
        .iter()
        .map(|l| l["color"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!((looks.len(), colors.len()), (8, 8));
    assert!(
        looks
            .iter()
            .all(|l| valid_id(l["avatar"].as_str().unwrap()))
    );
    profile(
        &mut a,
        2,
        301,
        json!({"name":"Ada","avatar":looks[4]["avatar"]}),
    )
    .unwrap();
    let me = people(&a).remove(0);
    assert_eq!((&me["name"], &me["color"]), (&json!("Ada"), &json!("teal")));
    assert_eq!(issue(&a, 10)["assignee"], id(2));
    for bad in [
        json!({"name":""}),
        json!({"name":"Two\nlines"}),
        json!({"name":"x".repeat(81)}),
        json!({"avatar":"https://example.com/me.png"}),
        json!({"color":"teal"}),
        json!({"name":"Ada"}),
        json!({}),
    ] {
        assert!(profile(&mut a, 2, 302, bad.clone()).is_err(), "{bad}");
    }
    // A token from a later version is kept and shown as plain initials.
    profile(&mut a, 2, 303, json!({"avatar":id(77)})).unwrap();
    assert_eq!(people(&a)[0]["avatar"], id(77));
    assert_eq!(people(&a)[0]["color"], Value::Null);

    // Sharing gives the person a second device and keeps what they chose.
    a.bind(&id(2), &id(3), "Me", 0).unwrap();
    a.bind(&id(2), &id(8), "Me", 1).unwrap();
    a.bind(&id(5), &id(6), "QA", 2).unwrap();
    let cut = a.checkpoint();
    let mut b = State::join(&cut, &id(8), &id(7)).unwrap();
    let mut c = State::join(&cut, &id(6), &id(9)).unwrap();
    assert_eq!(people(&b)[0]["name"], "Ada");
    assert_eq!(
        profile(&mut c, 2, 304, json!({"name":"Not mine"}))
            .unwrap_err()
            .code(),
        "denied"
    );
    profile(&mut c, 5, 305, json!({"name":"Quinn"})).unwrap();
    let theirs = remote_event(&c, 305);
    deliver(&mut a, &theirs, 310).unwrap();
    deliver(&mut b, &theirs, 311).unwrap();
    assert_eq!(people(&a)[1]["name"], "Quinn");

    // Their two devices rename them at the same moment. Neither name is lost.
    profile(&mut a, 2, 306, json!({"name":"Ada L"})).unwrap();
    profile(&mut b, 2, 307, json!({"name":"Ada Lovelace"})).unwrap();
    let (one, two) = (remote_event(&a, 306), remote_event(&b, 307));
    deliver(&mut a, &two, 312).unwrap();
    deliver(&mut b, &one, 313).unwrap();
    let held = people(&a).remove(0);
    assert_eq!(held["conflicts"], json!(["name"]));
    assert_eq!(held["name"], people(&b)[0]["name"]);
    let choices = query(
        &a,
        "person.alternatives",
        json!({"person":id(2),"revision":held["revision"],"field":"name"}),
    );
    let names = choices["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["value"].as_str().unwrap())
        .collect::<BTreeSet<_>>();
    assert_eq!(names, ["Ada L", "Ada Lovelace"].into());
    // Keeping the name already shown also settles it, on both devices.
    let kept = held["name"].clone();
    profile(&mut a, 2, 308, json!({"name":kept})).unwrap();
    deliver(&mut b, &remote_event(&a, 308), 314).unwrap();
    for s in [&a, &b] {
        assert_eq!(people(s)[0]["conflicts"], json!([]));
        assert_eq!(people(s)[0]["name"], held["name"]);
        s.validate().unwrap();
    }
}

#[test]
fn only_a_fresh_unshared_copy_can_continue_as_somebody_it_already_knows() {
    let (owner, peer) = pair();
    let fork = |from: &State| {
        let bytes = from.export_jsonl().unwrap();
        State::import_jsonl(
            &bytes,
            &id(901),
            &id(902),
            &id(903),
            &id(904),
            "123456789ABC",
        )
        .unwrap()
    };
    let mut copy = fork(&owner);
    assert_eq!(copy.person(), id(902), "an import asserts no identity");
    assert_eq!(copy.continue_as(&id(77)).unwrap_err().code(), "absent");
    assert_eq!(copy.person(), id(902));
    copy.continue_as(peer.person()).unwrap();
    assert_eq!(copy.person(), id(5));
    let rows = query(&copy, "people.list", json!({}))["items"].clone();
    let mine: Vec<_> = rows
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["person"].clone(), p["me"].clone(), p["active"].clone()))
        .collect();
    assert_eq!(
        mine,
        [
            (json!(id(2)), json!(false), json!(false)),
            (json!(id(5)), json!(true), json!(true))
        ],
        "the placeholder leaves no trace"
    );
    let rows = copy.export_jsonl().unwrap();
    assert!(!String::from_utf8(rows).unwrap().contains(&id(902)));
    update(&mut copy, 10, 700, json!({"assignee":id(5)})).unwrap();

    // Not once it has work of its own, and never inside a group.
    assert_eq!(copy.continue_as(&id(2)).unwrap_err().code(), "invalid");
    let (mut shared, _) = pair();
    assert_eq!(shared.continue_as(&id(5)).unwrap_err().code(), "invalid");
    assert_eq!(shared.person(), id(2));
}
