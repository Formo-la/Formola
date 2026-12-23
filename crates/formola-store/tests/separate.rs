//! A copy that cannot follow its group any more stays usable, and this
//! computer can join that group again.
use formola_core::{Context, State};
use formola_store::{Error, Workspace};
use serde_json::{Value, json};
use std::{fs, path::Path};
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn read(w: &mut Workspace, method: &str, params: Value) -> Value {
    w.query(method, &params, &|| false).unwrap()
}
fn write(w: &mut Workspace, method: &str, mut params: Value) -> Value {
    params["op"] = json!(id());
    params["incarnation"] = json!(w.incarnation());
    w.execute(method, &params, &|| false).unwrap()
}
fn code(result: formola_store::Result<impl Sized>) -> &'static str {
    result.err().expect("must fail").code()
}
/// The owner's group with one issue, and this member's copy of it.
fn group(path: &Path) -> (State, Workspace, String) {
    let (owner, device, me, mine) = (id(), id(), id(), id());
    let mut s = State::new(&id(), "Replica", &owner, &device, &id()).unwrap();
    s.bind(&owner, &device, "Owner", 0).unwrap();
    s.bind(&me, &mine, "Peer", 1).unwrap();
    let issue = id();
    let params = json!({"issue":issue,"op":id(),"incarnation":s.incarnation(),
        "fields":{"title":"From the owner","assignee":me}});
    s.apply(&Context::local(&id(), 42), "issue.create", &params)
        .unwrap();
    let state = State::join(&s.checkpoint(), &mine, &id()).unwrap();
    (s, Workspace::join(path, state, b"seed").unwrap(), issue)
}

#[test]
fn a_separated_copy_keeps_the_person_and_every_change_and_frees_the_identity() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("old"), dir.path().join("new"));
    let (owner, mut w, received) = group(&old);
    let (workspace, me, device) = (
        w.workspace().to_owned(),
        w.person().to_owned(),
        w.device().to_owned(),
    );
    let incarnation = w.incarnation().to_owned();
    let unsent = id();
    let made = write(
        &mut w,
        "issue.create",
        json!({"issue":unsent,"fields":{"title":"Never sent","assignee":me,"labels":[]}}),
    );
    let note = id();
    write(
        &mut w,
        "comment.create",
        json!({"issue":unsent,"comment":note,"expected":made["revision"],"body":"Mine"}),
    );
    let gone = write(
        &mut w,
        "issue.create",
        json!({"issue":id(),"fields":{"title":"Thrown away"}}),
    );
    let trashed = gone["issue"].as_str().unwrap().to_owned();
    let preview = read(
        &mut w,
        "issue.deletePreview",
        json!({"issue":trashed,"action":"delete"}),
    );
    let row = read(&mut w, "issue.get", json!({"issue":trashed}));
    write(
        &mut w,
        "issue.delete",
        json!({"issue":trashed,"expected":row["revision"],"observed":row["observed"],
            "viewSequence":preview["viewSequence"],"scopeDigest":preview["scopeDigest"]}),
    );
    let view = id();
    let expected = read(&mut w, "view.list", json!({}))["personalRevision"].clone();
    write(
        &mut w,
        "view.put",
        json!({"scope":"personal","id":view,"expected":expected,
            "definition":{"name":"Only here","query":{}}}),
    );
    assert_eq!(w.sync_pending().unwrap(), 4);
    let before: Vec<Value> = [&received, &unsent]
        .map(|issue| read(&mut w, "issue.get", json!({"issue":issue})))
        .into();
    let people = read(&mut w, "people.list", json!({}));

    // Nothing moves while anybody still uses this copy.
    assert_eq!(code(Workspace::separate(&old, &workspace, &new)), "busy");
    // Two saves whose answers got lost. One of them happened.
    let draft = |issue: &str, more: Value| {
        let mut p = json!({"v":1,"incarnation":incarnation,"issue":issue});
        p.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        p
    };
    let session = id();
    let send = |w: &mut Workspace, issue: &str, over: &Value, text: &str| {
        let typing = json!({"action":"input","generation":null,"over":over,"field":"title",
            "text":text,"composing":false,"editedAt":"0","session":session});
        let typing = w.edit_draft(&draft(issue, typing)).unwrap();
        let submit = json!({"action":"submit","generation":typing["generation"],"field":"title",
            "trigger":"blur","now":"1","op":id()});
        w.edit_draft(&draft(issue, submit)).unwrap()
    };
    let sent = send(&mut w, &unsent, &before[1]["title"], "Typing");
    let done = send(&mut w, &received, &before[0]["title"], "Saved after all");
    w.execute("issue.update", &done["draft"]["pending"], &|| false)
        .unwrap();
    let reply = id();
    let typing = json!({"action":"input","generation":sent["generation"],"field":"comment",
        "comment":reply,"text":"Half a reply"});
    w.edit_draft(&draft(&unsent, typing)).unwrap();
    // One more save that happened, with other text behind it.
    let both = id();
    let plan = json!({"issue":both,"fields":{"title":"Plan"}});
    write(&mut w, "issue.create", plan);
    let done = send(&mut w, &both, &json!("Plan"), "Saved too");
    w.execute("issue.update", &done["draft"]["pending"], &|| false)
        .unwrap();
    let typing = json!({"action":"input","generation":done["generation"],"over":"","field":"body",
        "text":"And more","composing":false,"editedAt":"2"});
    w.edit_draft(&draft(&both, typing)).unwrap();
    drop(w);
    assert_eq!(code(Workspace::separate(&old, &id(), &new)), "denied");
    // A power cut in the middle of a letter leaves this behind.
    let drafts = dir.path().join(format!(".drafts-{incarnation}"));
    fs::write(drafts.join(".tmpAbCdEf"), "Half").unwrap();

    let (mut kept, removal) = Workspace::separate(&old, &workspace, &new).unwrap();
    kept.verify().unwrap();
    assert_ne!(kept.workspace(), workspace);
    assert_ne!(kept.incarnation(), incarnation);
    assert_ne!(kept.device(), device);
    assert_eq!((kept.person(), kept.name()), (me.as_str(), "Replica"));
    assert_eq!(kept.sync_record().unwrap().0, 0);
    let status = read(&mut kept, "workspace.status", json!({}));
    assert_eq!(status["sync"], "off");
    for old in &before {
        let row = read(&mut kept, "issue.get", json!({"issue":old["issue"]}));
        for field in ["key", "assignee", "status", "life"] {
            assert_eq!(row[field], old[field], "{field}");
        }
    }
    let title = |w: &mut Workspace, issue: &str| {
        read(w, "issue.get", json!({"issue":issue}))["title"].clone()
    };
    assert_eq!(title(&mut kept, &received), "Saved after all");
    assert_eq!(title(&mut kept, &unsent), before[1]["title"]);
    let found = read(&mut kept, "comment.list", json!({"issue":unsent}));
    assert_eq!(found["items"][0]["author"], me.as_str());
    let bin = read(&mut kept, "issue.get", json!({"issue":trashed}));
    assert_eq!(bin["life"], "deleted");
    let views = read(&mut kept, "view.list", json!({}));
    assert_eq!(views["personal"][&view]["name"], "Only here");
    // What was typed and never saved waits here the way it did there, and
    // nothing else does.
    let look = |w: &mut Workspace, issue: &str| {
        let look = json!({"v":1,"incarnation":w.incarnation(),"issue":issue,"action":"read"});
        w.edit_draft(&look).unwrap()["draft"].take()
    };
    assert_eq!(look(&mut kept, &received), Value::Null);
    let waits = look(&mut kept, &unsent);
    assert_eq!(waits["pending"], Value::Null);
    assert_eq!(waits["title"], "Typing");
    assert_eq!(waits["unsaved"], json!(["title"]));
    assert_eq!(waits["stale"], json!([]));
    assert_eq!(
        waits["notes"],
        json!([{"comment":reply,"text":"Half a reply"}])
    );
    let waits = look(&mut kept, &both);
    assert_eq!(waits["title"], "Saved too");
    assert_eq!(waits["unsaved"], json!(["body"]));
    assert!(waits.get("group").is_none());
    // Saved here, it leaves nothing. What the old history would need for an
    // undo stayed with that history.
    let here = json!({"v":1,"incarnation":kept.incarnation(),"issue":both});
    let ask = |more: Value| {
        let mut ask = here.clone();
        let more = more.as_object().unwrap().clone();
        ask.as_object_mut().unwrap().extend(more);
        ask
    };
    let typed = kept.edit_draft(&ask(json!({"action":"read"}))).unwrap();
    let submit = json!({"action":"submit","generation":typed["generation"],"field":"body",
        "trigger":"blur","now":"3","op":id()});
    let sent = kept.edit_draft(&ask(submit)).unwrap();
    let pending = &sent["draft"]["pending"];
    kept.execute("issue.update", pending, &|| false).unwrap();
    let settle = json!({"action":"settle","generation":sent["generation"],"op":pending["op"]});
    kept.edit_draft(&ask(settle)).unwrap();
    let discard = kept.edit_draft(&ask(json!({"action":"read"}))).unwrap();
    let discard = json!({"action":"discard","generation":discard["generation"]});
    kept.edit_draft(&ask(discard)).unwrap();
    let folder = dir.path().join(format!(".drafts-{}", kept.incarnation()));
    let names = fs::read_dir(folder)
        .unwrap()
        .map(|e| e.unwrap().file_name());
    let names: Vec<_> = names.collect();
    assert_eq!(names, [unsent.as_str()]);
    let after = read(&mut kept, "people.list", json!({}));
    let names = |list: &Value| -> Vec<(String, String, bool)> {
        list["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["person"].as_str().unwrap().into(),
                    p["name"].as_str().unwrap().into(),
                    p["me"].as_bool().unwrap(),
                )
            })
            .collect()
    };
    assert_eq!(names(&after), names(&people), "nobody new and nobody lost");
    // Only this person is here now. Work goes on under keys of its own.
    for row in after["items"].as_array().unwrap() {
        assert_eq!(row["active"], row["me"], "{row}");
    }
    let next = write(
        &mut kept,
        "issue.create",
        json!({"issue":id(),"fields":{"title":"Later","assignee":me}}),
    );
    let key = read(&mut kept, "issue.get", json!({"issue":next["issue"]}))["key"].clone();
    assert!(key.as_str().unwrap().starts_with(kept.prefix()));
    assert_eq!(kept.sync_pending().unwrap(), 0);

    // The old copy goes only once its successor is safe.
    assert!(old.exists());
    removal.finish().unwrap();
    assert!(!old.exists() && !dir.path().join("old.floor").exists());
    assert!(!drafts.exists());

    // The same workspace fits here again beside what was kept.
    let mut group = owner;
    let back = id();
    group.bind(&me, &back, "Peer", 2).unwrap();
    let state = State::join(&group.checkpoint(), &back, &id()).unwrap();
    let mut again = Workspace::join(&old, state, b"again").unwrap();
    assert_eq!(
        (again.workspace(), again.person()),
        (workspace.as_str(), me.as_str())
    );
    again.verify().unwrap();
    kept.verify().unwrap();
}

#[test]
fn only_a_shared_copy_can_be_separated_and_a_leftover_can_be_discarded() {
    let dir = tempfile::tempdir().unwrap();
    let (old, new) = (dir.path().join("old"), dir.path().join("new"));
    let own = Workspace::create(&dir.path().join("own"), "Mine").unwrap();
    let id = own.workspace().to_owned();
    drop(own);
    assert_eq!(
        code(Workspace::separate(&dir.path().join("own"), &id, &new)),
        "denied"
    );
    let (_, mut w, issue) = group(&old);
    let shared = w.workspace().to_owned();
    let reply = json!({"v":1,"incarnation":w.incarnation(),"issue":issue,"action":"input",
        "generation":null,"field":"comment","comment":issue,"text":"Not sent"});
    w.edit_draft(&reply).unwrap();
    drop(w);
    let waits = |w: &mut Workspace| {
        let look = json!({"v":1,"incarnation":w.incarnation(),"issue":issue,"action":"read"});
        w.edit_draft(&look).unwrap()["draft"]["notes"][0]["text"].take()
    };
    let (mut kept, removal) = Workspace::separate(&old, &shared, &new).unwrap();
    assert_eq!(waits(&mut kept), "Not sent");
    drop(removal);
    assert_eq!(code(Workspace::discard(&new)), "busy");
    drop(kept);
    // An existing file is never replaced.
    assert_eq!(code(Workspace::separate(&old, &shared, &new)), "conflict");
    Workspace::discard(&new).unwrap();
    assert!(!new.exists() && !dir.path().join("new.floor").exists());
    assert_eq!(code(Workspace::discard(&new)), "absent");
    let mut w = Workspace::open(&old, &shared).unwrap();
    assert_eq!(waits(&mut w), "Not sent", "the old one loses nothing");
    drop(w);
    let (mut kept, removal) = Workspace::separate(&old, &shared, &new).unwrap();
    assert_eq!(waits(&mut kept), "Not sent");
    removal.finish().unwrap();
    assert!(!old.exists());
    drop(kept);
    let leftovers: Vec<_> = fs::read_dir(dir.path())
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.contains(".tmp"))
        .collect();
    assert!(leftovers.is_empty(), "{leftovers:?}");
}

#[test]
fn a_recovered_copy_belongs_to_the_owner_and_an_imported_file_to_nobody_here() {
    let dir = tempfile::tempdir().unwrap();
    let (owner, mut w, issue) = group(&dir.path().join("member"));
    // Whoever asked learns the new identity before a file exists, and may stop.
    let path = dir.path().join("fork");
    let stop = |_: &State| Err(Error::from(std::io::Error::other("stop")));
    assert!(Workspace::fork(&path, &owner, stop).is_err());
    assert!(!path.exists());
    let mut named = None;
    let mut fork = Workspace::fork(&path, &owner, |next| {
        named = Some((next.workspace().to_owned(), next.incarnation().to_owned()));
        Ok::<_, Error>(())
    })
    .unwrap();
    fork.verify().unwrap();
    let made = (fork.workspace().to_owned(), fork.incarnation().to_owned());
    assert_eq!(named, Some(made));
    assert_eq!(fork.person(), owner.person());
    assert_ne!(fork.device(), owner.device());
    assert_ne!(fork.workspace(), owner.workspace());
    let row = read(&mut fork, "issue.get", json!({"issue":issue}));
    assert_eq!(row["assignee"], w.person());
    let people = read(&mut fork, "people.list", json!({}));
    assert_eq!(people["items"].as_array().unwrap().len(), 2);
    let me = |p: &&Value| p["me"] == true;
    let mine = people["items"].as_array().unwrap().iter().find(me).unwrap();
    assert_eq!(
        (&mine["name"], &mine["active"]),
        (&json!("Me"), &json!(true))
    );

    let file = dir.path().join("portable.jsonl");
    w.export(&file).unwrap();
    let imported = Workspace::import(&dir.path().join("import"), &file).unwrap();
    assert_ne!(imported.person(), w.person());
    assert_ne!(imported.person(), owner.person());
}
