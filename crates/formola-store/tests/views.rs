#![forbid(unsafe_code)]
use formola_core::{Context, State};
use formola_store::Workspace;
use serde_json::{Value, json};
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn read(w: &mut Workspace, m: &str, p: Value) -> Value {
    w.query(m, &p, &|| false).unwrap()
}
fn views(w: &mut Workspace) -> Value {
    read(w, "view.list", json!({}))
}
fn put(w: &mut Workspace, scope: &str, key: &str, v: Value) -> Value {
    let expected = views(w)[format!("{scope}Revision")].clone();
    json!({"scope":scope,"id":key,"definition":v,"expected":expected,"op":id(),"incarnation":w.incarnation()})
}
fn save(w: &mut Workspace, p: &Value) -> Value {
    w.execute("view.put", p, &|| false).unwrap()
}

#[test]
fn save_edit_retry_delete_and_fork_without_private_preferences() {
    let d = tempfile::tempdir().unwrap();
    let path = d.path().join("original");
    let mut w = Workspace::create(&path, "Views").unwrap();
    let workspace = w.workspace().to_owned();
    let key = id();
    let presentation =
        json!({"layout":"board","density":"compact","properties":["cycle","priority"]});
    let def = json!({"name":"Device only","presentation":presentation,"query":{"where":{"not":{"cycleMin":1}}}});
    let initial = views(&mut w);
    assert_eq!(initial["personal"], json!({}));
    let p = put(&mut w, "personal", &key, def.clone());
    let receipt = save(&mut w, &p);
    let op = &p["op"];
    assert!(w.state().unwrap().event(op.as_str().unwrap()).is_none());
    assert_eq!(read(&mut w, "operation.get", json!({"op":op})), receipt);
    let mut another = Workspace::open(&path, &workspace).unwrap();
    assert_eq!(save(&mut another, &p), receipt);
    let mut stale = p.clone();
    stale["definition"]["name"] = json!("Renamed");
    assert_eq!(
        another
            .execute("view.put", &stale, &|| false)
            .unwrap_err()
            .code(),
        "op_reused"
    );
    stale["op"] = json!(id());
    assert_eq!(
        another
            .execute("view.put", &stale, &|| false)
            .unwrap_err()
            .code(),
        "stale"
    );
    drop(another);
    drop(w);
    let mut w = Workspace::open(&path, &workspace).unwrap();
    assert_eq!(views(&mut w)["personal"][&key], def);
    let edit = put(&mut w, "personal", &key, stale["definition"].clone());
    save(&mut w, &edit);
    let shared = put(
        &mut w,
        "shared",
        &key,
        json!({"name":"Team","query":{"where":{"assignee":["me"]}}}),
    );
    save(&mut w, &shared);
    w.verify().unwrap();
    let export = d.path().join("portable");
    w.export(&export).unwrap();
    let bytes = std::fs::read_to_string(&export).unwrap();
    assert!(!bytes.contains("Renamed") && !bytes.contains("Device only"));
    let mut fresh = Workspace::import(&d.path().join("import"), &export).unwrap();
    assert_eq!(views(&mut fresh)["personal"], json!({}));
    assert_eq!(views(&mut fresh)["shared"][&key]["name"], "Team");
    assert_eq!(
        views(&mut w)["personal"][&key]["presentation"],
        presentation
    );
    for scope in ["personal", "shared"] {
        let delete = put(&mut w, scope, &key, Value::Null);
        let receipt = save(&mut w, &delete);
        assert_eq!(save(&mut w, &delete), receipt);
        assert_eq!(views(&mut w)[scope], json!({}));
        assert_eq!(
            w.query(
                "issue.list",
                &json!({"query":format!("{scope}/{key}")}),
                &|| false
            )
            .unwrap_err()
            .code(),
            "absent"
        );
    }
    w.verify().unwrap();
}

#[test]
fn hand_computed_order_visibility_nullable_filters_and_bound_cursors() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&dir.path().join("db"), "Core").unwrap();
    for (i, (status, priority)) in [
        ("todo", "urgent"),
        ("todo", "high"),
        ("progress", "high"),
        ("done", "urgent"),
        ("progress", "high"),
        ("todo", "none"),
        ("review", "low"),
        ("canceled", "none"),
        ("review", "urgent"),
        ("review", "urgent"),
    ]
    .into_iter()
    .enumerate()
    {
        db.execute("issue.create",&json!({"incarnation":db.incarnation(),"issue":id(),"op":id(),
        "fields":{"title":"Example","status":status,"priority":priority,"assignee":if i%2==0{Some(db.person())}else{None},
        "labels":if i==2{vec!["A","B"]}else{vec!["A"]}}}),&||false).unwrap();
    }
    for (query, n) in [
        (json!("all"), 8),
        (json!("mine"), 5),
        (json!("urgent"), 3),
        (json!({}), 10),
    ] {
        assert_eq!(
            read(&mut db, "issue.count", json!({"query":query}))["counts"]["total"],
            n
        );
    }
    let query = json!({"where":{"all":[{"any":[{"status":["progress","review"]},{"priority":["high","urgent"]}]},
        {"not":{"label":["B"]}},{"not":{"cycleMax":3}}]},
        "groupBy":"priority","order":["status","-key"],"hide":["low"]});
    let key = id();
    let put = put(
        &mut db,
        "personal",
        &key,
        json!({"name":"Sorted","query":query}),
    );
    save(&mut db, &put);
    let reference = format!("personal/{key}");
    let totals =
        formola_core::query::count_pages(json!(reference), |m, p| db.query(m, p, &|| false))
            .last()
            .unwrap()
            .unwrap()["counts"]
            .clone();
    assert_eq!(
        totals["byPriority"],
        json!({"urgent":4,"high":2,"medium":0,"low":0,"none":0})
    );
    let mut keys = vec![];
    let mut cursor = Value::Null;
    for page in
        formola_core::query::list_pages(json!(reference), 2, |m, p| db.query(m, p, &|| false))
    {
        let v = page.unwrap();
        assert_eq!(v["counts"], totals);
        assert_eq!(v["counts"]["total"], 6);
        assert_eq!(v["counts"]["open"], 5);
        for row in v["items"].as_array().unwrap() {
            keys.push(row["key"].as_str().unwrap().to_owned());
        }
        if !v["next"].is_null() {
            cursor = v["next"].clone();
        }
    }
    assert_eq!(
        keys,
        ["COR-10", "COR-9", "COR-1", "COR-4", "COR-5", "COR-2"]
    );
    assert_eq!(
        db.query(
            "issue.list",
            &json!({"query":query,"cursor":cursor}),
            &|| false
        )
        .unwrap_err()
        .code(),
        "cursor_reset"
    );
    let page = json!({"query":reference,"limit":2,"cursor":cursor});
    let mut invalid =
        formola_core::query::list_pages(json!(reference), 101, |m, p| db.query(m, p, &|| false));
    assert_eq!(invalid.next().unwrap().unwrap_err().code(), "invalid");
    assert!(invalid.next().is_none());
    drop(invalid);
    let mut edit = put;
    edit["op"] = json!(id());
    edit["expected"] = views(&mut db)["personalRevision"].clone();
    edit["definition"]["query"] = json!({});
    save(&mut db, &edit);
    assert_eq!(
        db.query("issue.list", &page, &|| false).unwrap_err().code(),
        "cursor_reset"
    );
    // The name is unchanged. Both the edited definition and a subsequent
    // commit by another connection must invalidate the previous counts.
    let count = json!({"query":reference});
    assert_eq!(
        read(&mut db, "issue.count", count.clone())["counts"]["total"],
        10
    );
    let mut writer = Workspace::open(&dir.path().join("db"), db.workspace()).unwrap();
    writer.execute("issue.create",&json!({"incarnation":writer.incarnation(),"issue":id(),"op":id(),"fields":{"title":"New"}}),&||false).unwrap();
    assert_eq!(read(&mut db, "issue.list", count)["counts"]["total"], 11);
}

#[test]
fn invalid_or_over_budget_views_leave_no_receipt() {
    let dir = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&dir.path().join("db"), "Core").unwrap();
    let before = views(&mut db);
    for query in [
        json!({"where":{"any":[]}}),
        json!({"where":{"status":["open"]}}),
        json!({"where":{"status":["todo"],"key":["COR-1"]}}),
        json!({"where":{"cycle":[-1]}}),
        json!({"where":{"label":[null]}}),
        json!({"where":{"priority":["bad"]}}),
        json!({"where":{"any":vec![json!({"cycle":[null]});32]}}),
        json!({"where":{"not":{"not":{"not":{"not":{"not":{"key":["A"]}}}}}}}),
        json!({"where":{"cycle":vec![1;65]}}),
        json!({"order":["key","-key"]}),
        json!({"groupBy":"none","hide":["todo"]}),
        json!({"hide":["urgent"]}),
        json!({"where":{"body":["example"]}}),
        json!({"order":["userInput"]}),
        json!({"groupBy":"cycle"}),
        json!({"groupBy":"label"}),
        json!({"groupBy":"assignee"}),
        json!({"order":["-due"]}),
    ] {
        let req = put(
            &mut db,
            "shared",
            &id(),
            json!({"name":"Rejected","query":query}),
        );
        assert!(db.execute("view.put", &req, &|| false).is_err(), "{query}");
        assert!(
            db.query("issue.list", &json!({"query":query}), &|| false)
                .is_err()
        );
        assert!(
            db.query("operation.get", &json!({"op":req["op"]}), &|| false)
                .is_err()
        );
    }
    for v in [
        json!({"properties":["priority","priority"]}),
        json!({"density":"tiny"}),
        json!({"layout":"unsupported"}),
    ] {
        let req = put(
            &mut db,
            "personal",
            &id(),
            json!({"name":"Bad","query":{},"presentation":v}),
        );
        assert!(db.execute("view.put", &req, &|| false).is_err());
    }
    assert_eq!(views(&mut db), before);
    let mut state: State = db.state().unwrap();
    let save = put(
        &mut db,
        "personal",
        &id(),
        json!({"name":"Safe","query":{}}),
    );
    let delegated = Context::delegated(&id(), 0);
    for (method, params) in [
        ("view.list", json!({})),
        ("issue.list", json!({"query":"mine"})),
        ("view.put", save),
    ] {
        assert_eq!(
            state.apply(&delegated, method, &params).unwrap_err().code(),
            "denied"
        );
    }
}

#[test]
fn catalog_capacity_and_untrusted_storage_have_explicit_boundaries() {
    let inc = id();
    let (person, device) = (id(), id());
    let mut s = State::new(&id(), "Limit", &person, &device, &inc).unwrap();
    let start = s.snapshot().unwrap();
    let legacy = start.iter().find(|r| r.kind == "local").unwrap();
    assert!(
        serde_json::from_slice::<Value>(&legacy.data)
            .unwrap()
            .get("personal")
            .is_none()
    );
    let c = Context::local("", 0);
    let before = s.query(&c, "view.list", &json!({})).unwrap();
    let mut expected = before["personalRevision"].clone();
    let mut req =
        json!({"incarnation":inc,"scope":"personal","definition":{"name":"V","query":{}}});
    for i in 0..=32 {
        req["op"] = json!(id());
        req["id"] = json!(id());
        req["expected"] = expected.clone();
        let result = s.apply(&Context::local(&id(), 0), "view.put", &req);
        if i < 32 {
            expected = result.unwrap()["revision"].clone()
        } else {
            assert_eq!(result.unwrap_err().code(), "limit");
        }
    }
    assert_eq!(
        s.query(&c, "view.list", &json!({})).unwrap()["personal"]
            .as_object()
            .unwrap()
            .len(),
        32
    );
    let mut rows = s.snapshot().unwrap();
    let local = rows.iter_mut().find(|r| r.kind == "local").unwrap();
    let mut json: Value = serde_json::from_slice(&local.data).unwrap();
    json["personal"]["person"] = json!(id());
    local.data = serde_json::to_vec(&json).unwrap();
    assert!(State::hydrate(rows).is_err());
    let request = json!({"expected":before["sharedRevision"],"op":id(),"incarnation":inc,"id":id(),"scope":"shared",
      "definition":{"name":"Wide","query":{"where":{"label":vec!["大".repeat(40);40]}}}});
    assert_eq!(
        s.apply(&Context::local(&id(), 0), "view.put", &request)
            .unwrap_err()
            .code(),
        "limit"
    );
    assert_eq!(
        s.apply(&Context::local(&id(), 0).read_only(), "view.put", &request)
            .unwrap_err()
            .code(),
        "read_only"
    );
    assert_eq!(s.head(), 32);
    let local = s.query(&c, "view.list", &json!({})).unwrap();
    s.bind(&person, &device, "Owner", 0).unwrap();
    let cut = s.checkpoint();
    assert!(cut.get("personal").is_none());
    let checkpoint = State::join(&cut, s.device(), &id()).unwrap();
    s.adopt(checkpoint, &id()).unwrap();
    assert_eq!(
        s.query(&c, "view.list", &json!({})).unwrap()["personal"],
        local["personal"]
    );
}

#[test]
fn removable_creation_choices_follow_the_resolved_view() {
    let d = tempfile::tempdir().unwrap();
    let mut db = Workspace::create(&d.path().join("hints"), "Views").unwrap();
    let query = json!({"where":{"all":[
        {"not":{"status":["todo","review"]}},
        {"priority":["medium","high"]}, {"assignee":["me"]},
        {"label":["red","blue"]}, {"cycle":[2]},
        {"any":[{"key":["Q-1"]},{"status":["backlog"]}]}
    ]},"groupBy":"priority","hide":["high"]});
    let key = id();
    let req = put(
        &mut db,
        "personal",
        &key,
        json!({"name":"Review","query":query}),
    );
    save(&mut db, &req);
    let expected = json!([
        {"field":"status","value":"progress"},
        {"field":"priority","value":"medium"},
        {"field":"assignee","value":db.person()},
        {"field":"labels","value":["red"]}]);
    for q in [query, json!(format!("personal/{key}"))] {
        let params = json!({"query":q});
        let page = read(&mut db, "issue.list", params.clone());
        assert_eq!(page["prefill"], expected);
        assert_eq!(page["counts"]["total"], 0);
        assert!(
            read(&mut db, "issue.count", params)
                .get("prefill")
                .is_none()
        );
    }
    for q in [
        json!("mine"),
        json!({"where":{"any":[{"priority":["urgent"]},{"cycle":[1]}]}}),
        json!({"where":{"all":[{"status":["todo","progress"]},{"priority":["high","none"]},{"not":{"label":["red"]}}]}}),
    ] {
        assert!(
            read(&mut db, "issue.list", json!({"query":q}))
                .get("prefill")
                .is_none()
        );
    }
}
