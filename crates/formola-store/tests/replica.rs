use formola_core::{Context, DomainEvent, State};
use formola_store::{SyncPages, Workspace};
use serde_json::{Value, json};
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn pair() -> (State, State) {
    let (person, device, peer) = (id(), id(), id());
    let mut s = State::new(&id(), "Replica", &person, &device, &id()).unwrap();
    s.bind(&person, &device, "Owner", 0).unwrap();
    s.bind(&id(), &peer, "Peer", 1).unwrap();
    let t = State::join(&s.checkpoint(), &peer, &id()).unwrap();
    (s, t)
}
fn author(s: &mut State, method: &str, mut p: Value) -> (Value, DomainEvent) {
    let op = id();
    p["op"] = json!(op);
    p["incarnation"] = json!(s.incarnation());
    let receipt = s.apply(&Context::local(&id(), 42), method, &p).unwrap();
    (receipt, s.event(&op).unwrap())
}
fn context(e: &DomainEvent) -> Context {
    Context::local(&id(), 42).authenticated(e.actor(), e.device())
}
/// Delete an issue and let its time in Trash pass.
fn purge(owner: &mut State, issue: &str) {
    let here = Context::local(&id(), 42);
    let old = owner
        .query(&here, "issue.get", &json!({"issue":issue}))
        .unwrap();
    let scope = json!({"issue":issue,"action":"delete"});
    let preview = owner.query(&here, "issue.deletePreview", &scope).unwrap();
    let p = json!({"issue":issue,"expected":old["revision"],"observed":old["observed"],
        "viewSequence":preview["viewSequence"],"scopeDigest":preview["scopeDigest"]});
    let (_, deletion) = author(owner, "issue.delete", p);
    assert_eq!(owner.purge_checkpoint(&[deletion.op().into()]).unwrap(), 1);
    owner.forget_events();
}
fn equal(w: &Workspace, state: &State) {
    assert_eq!(
        serde_json::to_vec(&w.state().unwrap()).unwrap(),
        serde_json::to_vec(state).unwrap()
    );
}

#[test]
fn mixed_page_equivalent_to_full_reducer_even_after_local_edits() {
    let dir = tempfile::tempdir().unwrap();
    let (mut sender, recipient) = pair();
    let mut w = Workspace::join(&dir.path().join("db"), recipient, b"seed").unwrap();
    let request =
        json!({"issue":id(),"op":id(),"incarnation":w.incarnation(),"fields":{"title":"Local"}});
    let local = w.execute("issue.create", &request, &|| false).unwrap();
    let mut expected = w.state().unwrap();
    let issue = id();
    let (one, create) = author(
        &mut sender,
        "issue.create",
        json!({"issue":issue,"fields":{"title":"Subject"}}),
    );
    let (two, update) = author(
        &mut sender,
        "issue.update",
        json!({"issue":issue,"expected":one["revision"],"patch":{"title":"Revised","status":"done"}}),
    );
    let comment = id();
    let (three, post) = author(
        &mut sender,
        "comment.create",
        json!({"issue":issue,"comment":comment,"expected":two["revision"],"body":"Some text"}),
    );
    let (_, reply) = author(
        &mut sender,
        "comment.create",
        json!({"issue":issue,"comment":id(),"expected":three["revision"],"body":"Reply","replyTo":comment}),
    );
    let events = [create, update, post, reply];
    let contexts = events.iter().map(context).collect::<Vec<_>>();
    for (ctx, e) in contexts.iter().zip(&events) {
        expected.replay(ctx, e).unwrap();
    }
    assert_eq!(
        w.sync_replay(1, b"accepted", &[], &contexts, &events)
            .unwrap(),
        2
    );
    equal(&w, &expected);
    // Delivery retry changes neither history nor the local queue.
    assert_eq!(
        w.sync_replay(2, b"retried", &[], &contexts, &events)
            .unwrap(),
        3
    );
    assert_eq!(w.sync_head().unwrap(), expected.head());
    assert_eq!(w.sync_pending().unwrap(), 1);
    assert_eq!(
        w.execute("issue.create", &request, &|| false).unwrap(),
        local
    );
    equal(&w, &expected);
    w.verify().unwrap();
}

#[test]
fn later_failure_rolls_back_entire_page_and_prefix() {
    let dir = tempfile::tempdir().unwrap();
    let (mut sender, recipient) = pair();
    let mut w = Workspace::join(&dir.path().join("db"), recipient, b"seed").unwrap();
    let op = id();
    w.execute(
        "issue.create",
        &json!({"op":op,"incarnation":w.incarnation(),"issue":id(),"fields":{"title":"Queued"}}),
        &|| false,
    )
    .unwrap();
    let before = w.state().unwrap();
    let (one, a) = author(
        &mut sender,
        "issue.create",
        json!({"issue":id(),"fields":{"title":"First"}}),
    );
    let (_, b) = author(
        &mut sender,
        "issue.update",
        json!({"issue":one["issue"],"expected":one["revision"],"patch":{"title":"Second"}}),
    );
    let ctx = [context(&a), context(&b)];
    let wrong = [
        context(&a),
        Context::local(&id(), 42).authenticated(&id(), b.device()),
    ];
    let mut forged = json!(b);
    forged["op"] = json!(a.op());
    let reused: DomainEvent = serde_json::from_value(forged).unwrap();
    let ack = std::slice::from_ref(&op);
    assert!(
        w.sync_replay(1, b"bad", ack, &ctx, &[a.clone(), reused])
            .is_err()
    );
    let events = [a, b];
    assert!(w.sync_replay(1, b"bad", ack, &wrong, &events).is_err());
    assert!(w.sync_replay(2, b"stale", ack, &ctx, &events).is_err());
    assert!(
        w.sync_replay(1, b"bad", &[op.clone(), id()], &ctx, &events)
            .is_err()
    );
    assert!(w.sync_replay(1, b"bad", ack, &ctx[..1], &events).is_err());
    assert_eq!(w.sync_record().unwrap(), (1, b"seed".to_vec()));
    assert_eq!(w.sync_pending().unwrap(), 1);
    equal(&w, &before);
    assert_eq!(w.sync_replay(1, b"ok", ack, &ctx, &events).unwrap(), 2);
    assert_eq!(w.sync_pending().unwrap(), 0);
    w.verify().unwrap();
}

#[test]
fn an_edit_of_a_value_that_was_replaced_meanwhile_needs_no_proof() {
    let dir = tempfile::tempdir().unwrap();
    let (mut sender, mut recipient) = pair();
    let issue = id();
    let (_, create) = author(
        &mut sender,
        "issue.create",
        json!({"issue":issue,"fields":{"title":"Base"}}),
    );
    recipient.replay(&context(&create), &create).unwrap();
    // Rejoining removes all events. Nothing here shows any more what the other
    // device saw. The paged and the full reducer still have to agree.
    let recipient = State::join(&sender.checkpoint(), recipient.device(), &id()).unwrap();
    let mut w = Workspace::join(&dir.path().join("db"), recipient, b"seed").unwrap();
    let req = json!({"issue":issue});
    let local = w.query("issue.get", &req, &|| false).unwrap();
    w.execute("issue.update",&json!({"op":id(),"issue":issue,"incarnation":w.incarnation(),"expected":local["revision"],"patch":{"title":"From local"}}),&|| false).unwrap();
    let remote = sender
        .query(&Context::local(&id(), 42), "issue.get", &req)
        .unwrap();
    let (_, event) = author(
        &mut sender,
        "issue.update",
        json!({"issue":issue,"expected":remote["revision"],"patch":{"title":"From remote"}}),
    );
    let mut expected = w.state().unwrap();
    let ctx = context(&event);
    expected.replay(&ctx, &event).unwrap();
    w.sync_replay(1, b"done", &[], &[ctx], &[event]).unwrap();
    equal(&w, &expected);
    assert_eq!(w.sync_pending().unwrap(), 1);
    w.verify().unwrap();
}

#[test]
fn a_move_still_counts_after_a_cut_removed_the_neighbour_it_shifted() {
    let dir = tempfile::tempdir().unwrap();
    let (mut owner, mut member) = pair();
    let [parent, moved, gone] = [id(), id(), id()];
    let known = |s: &State, issue: &str| {
        let here = Context::local(&id(), 42);
        s.query(&here, "issue.get", &json!({"issue":issue}))
            .unwrap()["revision"]
            .clone()
    };
    for issue in [&parent, &moved, &gone] {
        let p = json!({"issue":issue,"fields":{"title":"Subject"}});
        let (_, event) = author(&mut owner, "issue.create", p);
        member.replay(&context(&event), &event).unwrap();
    }
    let p = json!({"issue":gone,"expected":known(&owner, &gone),"parent":parent,"rank":"1",
        "viewSequence":owner.head().to_string()});
    let (_, event) = author(&mut owner, "plan.move", p);
    member.replay(&context(&event), &event).unwrap();
    let p = json!({"issue":moved,"expected":known(&member, &moved),"parent":parent,"rank":"2",
        "viewSequence":member.head().to_string(),
        "rewrite":[{"issue":gone,"expected":known(&member, &gone),"rank":"3"}]});
    let (_, event) = author(&mut member, "plan.move", p);
    purge(&mut owner, &gone);
    let mut w = Workspace::join(&dir.path().join("db"), owner, b"seed").unwrap();
    let mut expected = w.state().unwrap();
    let ctx = context(&event);
    expected.replay(&ctx, &event).unwrap();
    w.sync_replay(1, b"done", &[], &[ctx], &[event]).unwrap();
    equal(&w, &expected);
    let mut get = |issue: &str| w.query("issue.get", &json!({"issue":issue}), &|| false);
    assert_eq!(get(&moved).unwrap()["placement"]["rank"], "2");
    assert_eq!(get(&gone).unwrap_err().code(), "absent");
    w.verify().unwrap();
}

#[test]
fn ordinary_page_has_no_dependency_on_unrelated_records_or_history() {
    use formola_core::Segment;
    let (mut sender, mut recipient) = pair();
    let unrelated = id();
    author(
        &mut recipient,
        "issue.create",
        json!({"issue":unrelated,"fields":{"title":"Do not touch"}}),
    );
    let issue = id();
    let (first, create) = author(
        &mut sender,
        "issue.create",
        json!({"issue":issue,"fields":{"title":"First"}}),
    );
    let (_, update) = author(
        &mut sender,
        "issue.update",
        json!({"issue":issue,"expected":first["revision"],"patch":{"title":"New"}}),
    );
    let contexts = [context(&create), context(&update)];
    let events = [create, update];
    let roots = recipient
        .snapshot()
        .unwrap()
        .into_iter()
        .filter(|row| matches!(row.kind.as_str(), "local" | "person"))
        .collect();
    let mut lookups = 0usize;
    let (segment, rows, _) = Segment::replay_page(roots, &contexts, &events, 1, |kind, key| {
        assert_ne!(key, unrelated);
        assert!(matches!(kind, "issue" | "comment" | "retired" | "event"));
        lookups += 1;
        Ok(None)
    })
    .unwrap()
    .expect("dependency-scoped replay");
    assert!(lookups <= 5);
    assert_eq!(segment.head(), 3);
    assert_eq!(rows.iter().filter(|r| r.kind == "issue").count(), 1);
    assert_eq!(rows.iter().filter(|r| r.kind == "event").count(), 2);
    assert_eq!(
        rows.iter()
            .filter(|r| r.kind == "history")
            .map(|r| r.id.as_str())
            .collect::<Vec<_>>(),
        ["00000000000000000001", "00000000000000000002"]
    );
    assert!(
        rows.iter()
            .all(|r| r.kind != "receipt" && r.id != unrelated)
    );
}

#[test]
fn status_keeps_manual_choice_when_concurrent_tag_was_from_github() {
    let dir = tempfile::tempdir().unwrap();
    let (mut receiver, guest) = pair();
    let issue = id();
    let (created, _) = author(
        &mut receiver,
        "issue.create",
        json!({"issue":issue,"fields":{"title":"Review"}}),
    );
    let mut sender = State::join(&receiver.checkpoint(), guest.device(), &id()).unwrap();
    let pr = json!({"id":"1","number":"482","state":"open","sha":"0".repeat(40),"draft":true,"additions":10,"deletions":0,"checks":{"total":3,"passed":2,"failed":0}});
    let observation = json!({"repository":"12","branch":"topic/rep-1","base":"main","sha":"0".repeat(40),"events":["opened"],"pullRequests":[pr],"checked":100});
    let external = json!({"op":id(),"issue":issue,"incarnation":receiver.incarnation(),"expected":created["revision"],"patch":{"status":"review","github":observation}});
    receiver
        .apply(&Context::github(&id(), 100), "issue.update", &external)
        .unwrap();
    let request = json!({"issue":issue});
    let initial = sender
        .query(&Context::local(&id(), 100), "issue.get", &request)
        .unwrap();
    let (_, manual) = author(
        &mut sender,
        "issue.update",
        json!({"issue":issue,"expected":initial["revision"],"patch":{"status":"progress"}}),
    );
    let mut w = Workspace::join(&dir.path().join("db"), receiver.clone(), b"seed").unwrap();
    let ctx = context(&manual);
    receiver.replay(&ctx, &manual).unwrap();
    w.sync_replay(1, b"ok", &[], &[ctx], &[manual]).unwrap();
    equal(&w, &receiver);
    let item = w.query("issue.get", &request, &|| false).unwrap();
    assert_eq!(item["status"], "progress");
    assert_eq!(item["conflicts"], json!([]));
    assert_eq!(item["github"], observation);
    w.verify().unwrap();
}

#[test]
fn owner_views_follow_events_and_checkpoints_personal_views_stay_local() {
    let d = tempfile::tempdir().unwrap();
    let (a, b) = pair();
    let mut owner = Workspace::join(&d.path().join("owner"), a, b"seed").unwrap();
    let mut peer = Workspace::join(&d.path().join("peer"), b, b"seed").unwrap();
    let key = id();
    let me = peer.person().to_owned();
    let catalog = |w: &mut Workspace| w.query("view.list", &json!({}), &|| false).unwrap();
    let command = |w: &mut Workspace, scope: &str, name: &str| {
        let revision = &catalog(w)[format!("{scope}Revision")];
        json!({"incarnation":w.incarnation(),"id":key,"expected":revision,"scope":scope,"op":id(),
        "definition":{"name":name,"query":{"where":{"assignee":["me"]}}}})
    };
    assert_eq!(catalog(&mut peer)["canShare"], false);
    let forbidden = command(&mut peer, "shared", "Foreign");
    assert_eq!(
        peer.execute("view.put", &forbidden, &|| false)
            .unwrap_err()
            .code(),
        "denied"
    );
    let private = command(&mut peer, "personal", "Only here");
    peer.execute("view.put", &private, &|| false).unwrap();
    assert_eq!(peer.sync_pending().unwrap(), 0);
    let state = peer.state().unwrap();
    assert!(!state.checkpoint().to_string().contains("Only here"));
    for row in state.into_accepted_rows().unwrap() {
        assert!(!String::from_utf8(row.data).unwrap().contains("Only here"))
    }
    owner.execute("issue.create",&json!({"incarnation":owner.incarnation(),"op":id(),"issue":id(),"fields":{"title":"Delegated","assignee":me}}),&||false).unwrap();
    // A local revision between two public commands must leave neither
    // an outbox entry nor a gap that blocks later shared updates.
    let local = command(&mut owner, "personal", "Owner only");
    owner.execute("view.put", &local, &|| false).unwrap();
    let shared = command(&mut owner, "shared", "Each reader");
    owner.execute("view.put", &shared, &|| false).unwrap();
    let events = owner.sync_outbox().unwrap();
    assert_eq!(events.len(), 2);
    let contexts = events.iter().map(context).collect::<Vec<_>>();
    peer.sync_replay(1, b"received", &[], &contexts, &events)
        .unwrap();
    peer.sync_replay(2, b"retry", &[], &contexts, &events)
        .unwrap();
    assert_eq!(catalog(&mut peer)["shared"], catalog(&mut owner)["shared"]);
    assert_eq!(catalog(&mut peer)["personal"][&key], private["definition"]);
    let params = json!({"query":format!("shared/{key}")});
    assert_eq!(
        owner.query("issue.count", &params, &|| false).unwrap()["counts"]["total"],
        0
    );
    assert_eq!(
        peer.query("issue.count", &params, &|| false).unwrap()["counts"]["total"],
        1
    );
    let joined = State::join(&owner.state().unwrap().checkpoint(), peer.device(), &id()).unwrap();
    let fresh = joined
        .query(&Context::local("", 0), "view.list", &json!({}))
        .unwrap();
    assert_eq!(fresh["shared"][&key], shared["definition"]);
    assert_eq!(fresh["personal"], json!({}));
    for (version, name) in [(3, Some("Revised")), (4, None)] {
        let mut edit = command(&mut owner, "shared", name.unwrap_or_default());
        if name.is_none() {
            edit["definition"] = Value::Null;
        }
        owner.execute("view.put", &edit, &|| false).unwrap();
        let pending = owner.sync_outbox().unwrap();
        assert_eq!(pending.len(), version as usize);
        let event = pending.last().unwrap();
        peer.sync_replay(
            version,
            b"next",
            &[],
            &[context(event)],
            std::slice::from_ref(event),
        )
        .unwrap();
        let current = catalog(&mut peer);
        assert_eq!(current["shared"], catalog(&mut owner)["shared"]);
        assert_eq!(current["shared"][&key], edit["definition"]);
        assert_eq!(current["personal"][&key], private["definition"]);
        assert_eq!(catalog(&mut owner)["personal"][&key], local["definition"]);
    }
    peer.verify().unwrap();
    owner.verify().unwrap();
}

#[test]
fn a_new_group_keeps_the_people_and_work_but_no_other_device() {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Workspace::create(&dir.path().join("db"), "Replica").unwrap();
    let (me, device) = (w.person().to_owned(), w.device().to_owned());
    let none = SyncPages::default();
    assert_eq!(
        w.sync_restart_pages(0, b"first", &none, |_| Ok(()))
            .unwrap_err()
            .code(),
        "stale",
        "nothing ended yet"
    );
    let (person, peer) = (id(), id());
    w.sync_apply(0, b"first", &[], |s| {
        s.bind(&me, &device, "Owner", 0)?;
        s.bind(&person, &peer, "Peer", 1)
    })
    .unwrap();
    let issue = id();
    let request = json!({"issue":issue,"op":id(),"incarnation":w.incarnation(),
        "fields":{"title":"Unsent","assignee":person}});
    w.execute("issue.create", &request, &|| false).unwrap();
    let before = w.query("issue.get", &json!({"issue":issue}), &|| false);

    // A refused change keeps the old group and everything that waits.
    let refused = w.sync_restart_pages(1, b"second", &none, |s| {
        s.regroup()?;
        s.bind(&me, &device, "Owner", 0)
    });
    assert_eq!(refused.unwrap_err().code(), "invalid");
    assert_eq!(w.sync_pending().unwrap(), 1);
    assert_eq!(w.sync_record().unwrap(), (1, b"first".to_vec()));

    let next = std::cell::Cell::new(0);
    let version = w.sync_restart_pages(1, b"second", &none, |s| {
        next.set(s.regroup()?);
        Ok(())
    });
    assert_eq!(version.unwrap(), 2);
    assert_eq!(w.sync_record().unwrap(), (2, b"second".to_vec()));
    assert_eq!((w.sync_pending().unwrap(), next.get()), (0, 2));
    let after = w.query("issue.get", &json!({"issue":issue}), &|| false);
    assert_eq!(after.unwrap(), before.unwrap());
    let people = w.query("people.list", &json!({}), &|| false).unwrap();
    let rows = people["items"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    for row in rows {
        assert_eq!(row["active"], row["person"] == me.as_str(), "{row}");
    }

    // The same device can come back only as a newcomer with a fresh number.
    let used = w.sync_apply(2, b"third", &[], |s| s.bind(&person, &peer, "Peer", 1));
    assert_eq!(used.unwrap_err().code(), "invalid");
    w.sync_apply(2, b"third", &[], |s| s.bind(&person, &peer, "Peer", 2))
        .unwrap();
    w.verify().unwrap();
}

#[test]
fn a_cut_drops_only_the_edits_that_lost_their_issue_and_keeps_their_text() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let (mut owner, mut member) = pair();
    let [gone, stays, new] = [id(), id(), id()];
    for (issue, title) in [(&gone, "Gone"), (&stays, "Stays")] {
        let p = json!({"issue":issue,"fields":{"title":title}});
        let (_, event) = author(&mut owner, "issue.create", p);
        member.replay(&context(&event), &event).unwrap();
    }
    let mut w = Workspace::join(&path, member, b"seed").unwrap();
    let write = |w: &mut Workspace, method: &str, mut p: Value| {
        let op = id();
        p["op"] = json!(op);
        p["incarnation"] = json!(w.incarnation());
        w.execute(method, &p, &|| false).unwrap();
        op
    };
    let revision = |w: &mut Workspace, issue: &str| {
        w.query("issue.get", &json!({"issue":issue}), &|| false)
            .unwrap()["revision"]
            .clone()
    };
    let edit = |w: &mut Workspace, issue: &str, patch: Value| {
        let expected = revision(w, issue);
        let p = json!({"issue":issue,"expected":expected,"patch":patch});
        write(w, "issue.update", p)
    };
    // The first edit arrived in time. The others wait on this device.
    let arrived = edit(&mut w, &stays, json!({"priority":"high"}));
    let event = w.state().unwrap().event(&arrived).unwrap();
    owner.replay(&context(&event), &event).unwrap();
    let mut lost = vec![edit(&mut w, &gone, json!({"body":"Unsent"}))];
    let mut sent = vec![write(
        &mut w,
        "issue.create",
        json!({"issue":new,"fields":{"title":"New"}}),
    )];
    let long = "x".repeat(8000);
    for _ in 0..40 {
        let expected = revision(&mut w, &gone);
        let p = json!({"issue":gone,"expected":expected,"comment":id(),"body":long});
        lost.push(write(&mut w, "comment.create", p));
    }
    sent.push(edit(&mut w, &stays, json!({"title":"Still here"})));
    let typing = json!({"v":1,"issue":gone,"incarnation":w.incarnation(),"action":"input","generation":null,
        "over":"Unsent","field":"body","text":"Unsent, and unfinished","composing":false,"editedAt":"1"});
    w.edit_draft(&typing).unwrap();

    purge(&mut owner, &gone);

    let before = w.state().unwrap();
    let mut next = State::join(&owner.checkpoint(), w.device(), &id()).unwrap();
    let mut unsent = Vec::new();
    let mut vanished = Vec::new();
    let ack = std::slice::from_ref(&arrived);
    w.sync_overlay(before.head(), ack, &|| false, |e| {
        unsent.push(e.op().to_owned());
        if next.vanished(e) {
            vanished.push(e.op().to_owned());
            return Ok(());
        }
        next.replay(&context(e), e)
    })
    .unwrap();
    assert_eq!(vanished, lost);
    let none = SyncPages::default();
    let adopt = |w: &mut Workspace, lost: &[String]| {
        w.sync_adopt_pages(1, b"next", (ack, lost), &none, |s| {
            s.salvage(&next, &unsent)?;
            s.adopt(next.clone(), &id())
        })
    };
    let unknown = [lost.clone(), vec![id()]].concat();
    assert_eq!(adopt(&mut w, &unknown).unwrap_err().code(), "stale");
    equal(&w, &before);
    assert_eq!(w.sync_pending().unwrap(), 44);
    assert_eq!(adopt(&mut w, &lost).unwrap(), 2);
    let queue = w.sync_outbox().unwrap();
    assert_eq!(queue.iter().map(DomainEvent::op).collect::<Vec<_>>(), sent);
    let status = w.query("workspace.status", &json!({}), &|| false).unwrap();
    assert_eq!(status["pending"], "2");
    w.verify().unwrap();

    // More than fits one reply comes in pages.
    let mut ask = json!({"incarnation":w.incarnation()});
    let mut items = Vec::new();
    loop {
        let page = w.kept(&ask).unwrap();
        assert!(page.to_string().len() < 255 * 1024);
        items.extend(page["items"].as_array().unwrap().clone());
        if page["next"].is_null() {
            break;
        }
        ask["from"] = page["next"].clone();
    }
    assert!(ask["from"].is_u64());
    assert_eq!(items.len(), 42);
    assert_eq!(items.pop().unwrap()["body"], "Unsent, and unfinished");
    assert_eq!(items[0]["body"], "Unsent");
    assert_eq!(items[0].get("comment"), None);
    for item in &items[1..] {
        assert_eq!(item["body"], long);
        assert_eq!(item["title"], "Gone");
    }

    let refused = |w: &mut Workspace, field: &str, value: Value| {
        let mut request = json!({"incarnation":w.incarnation()});
        request[field] = value;
        w.kept(&request).unwrap_err().code()
    };
    assert_eq!(refused(&mut w, "incarnation", json!(id())), "stale");
    assert_eq!(refused(&mut w, "from", json!(43)), "cursor_reset");
    assert_eq!(refused(&mut w, "from", json!(-1)), "invalid");
    assert_eq!(refused(&mut w, "discard", json!("all")), "invalid");
    assert_eq!(refused(&mut w, "discard", json!(stays)), "absent");
    assert_eq!(refused(&mut w, "issue", json!(gone)), "invalid");

    let head = w.sync_head().unwrap();
    let cursor = w.query("workspace.status", &json!({}), &|| false).unwrap();
    let request = json!({"incarnation":w.incarnation(),"discard":gone});
    let empty = json!({"items":[],"next":null});
    assert_eq!(w.kept(&request).unwrap(), empty);
    assert_eq!(w.kept(&request).unwrap_err().code(), "absent");
    assert_eq!(w.sync_head().unwrap(), head);
    let after = w.query("workspace.status", &json!({}), &|| false).unwrap();
    assert_eq!(after, cursor);
    w.verify().unwrap();
    let workspace = w.workspace().to_owned();
    drop(w);
    let mut w = Workspace::open(&path, &workspace).unwrap();
    let request = json!({"incarnation":w.incarnation()});
    assert_eq!(w.kept(&request).unwrap(), empty);
    assert_eq!(revision(&mut w, &new).as_str().unwrap().len(), 36);
}

#[test]
fn typing_joins_the_kept_text_once_its_issue_is_gone() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("db");
    let (mut owner, mut member) = pair();
    let [gone, saved, stays, late] = [id(), id(), id(), id()];
    for issue in [&gone, &saved, &stays, &late] {
        let p = json!({"issue":issue,"fields":{"title":"Plan"}});
        let (_, event) = author(&mut owner, "issue.create", p);
        member.replay(&context(&event), &event).unwrap();
    }
    let mut w = Workspace::join(&path, member, b"seed").unwrap();
    let incarnation = w.incarnation().to_owned();
    let draft = |issue: &str, more: Value| {
        let mut p = json!({"v":1,"issue":issue,"incarnation":incarnation});
        p.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        p
    };
    let typed = |issue: &str, field: &str, over: &str, text: &str| {
        draft(
            issue,
            json!({"action":"input","generation":null,"over":over,"field":field,
            "text":text,"composing":false,"editedAt":"1"}),
        )
    };
    let mut left = w
        .edit_draft(&typed(&gone, "body", "", "Half a thought"))
        .unwrap();
    // A blank title is no name for anything. The last one stays.
    let mut blank = typed(&gone, "title", "Plan", " ");
    blank["generation"] = left["generation"].take();
    left = w.edit_draft(&blank).unwrap();
    assert_eq!(left["draft"]["unsaved"], json!(["title", "body"]));
    let note = |issue: &str, generation: Value, comment: &str, text: &str| {
        draft(
            issue,
            json!({"action":"input","generation":generation,"field":"comment",
            "comment":comment,"text":text}),
        )
    };
    let reply = id();
    w.edit_draft(&note(
        &gone,
        left["generation"].take(),
        &reply,
        "Half a reply",
    ))
    .unwrap();
    w.edit_draft(&typed(&stays, "body", "", "Still going"))
        .unwrap();
    let done = w.edit_draft(&typed(&saved, "body", "", "")).unwrap();
    let submit = json!({"action":"submit","generation":done["generation"],"op":id(),"field":"body",
        "trigger":"blur","now":"2"});
    let done = w.edit_draft(&draft(&saved, submit)).unwrap();
    assert_eq!(done["draft"]["settled"], true);
    let ask = json!({"incarnation":incarnation});
    let empty = json!({"items":[],"next":null});
    assert_eq!(w.kept(&ask).unwrap(), empty, "nothing is lost yet");

    purge(&mut owner, &gone);
    purge(&mut owner, &saved);
    purge(&mut owner, &late);
    let next = State::join(&owner.checkpoint(), w.device(), &id()).unwrap();
    w.sync_adopt_pages(1, b"next", (&[], &[]), &SyncPages::default(), |s| {
        s.adopt(next, &id())
    })
    .unwrap();
    let row = |issue: &str, key: &str, title: &str, body: &str| json!({"issue":issue,"key":key,"title":title,"body":body});
    let waits = row(&gone, "REP-1", "Plan", "Half a thought");
    let mut answer = row(&gone, "REP-1", "Plan", "Half a reply");
    answer["comment"] = json!(reply);
    assert_eq!(
        w.kept(&ask).unwrap(),
        json!({"items":[waits, answer],"next":null})
    );
    let read = draft(&gone, json!({"action":"read"}));
    let mut kept = w.edit_draft(&read).unwrap();
    assert_eq!(kept["draft"]["body"], "Half a thought");
    // Its window hasn't heard of that yet. The issue keeps its name.
    let mut more = typed(&gone, "body", "", "Half a thought, and more");
    more["generation"] = kept["generation"].take();
    w.edit_draft(&more).unwrap();
    let waits = row(&gone, "REP-1", "Plan", "Half a thought, and more");
    assert_eq!(w.kept(&ask).unwrap()["items"][0], waits);

    let mut discard = ask.clone();
    discard["discard"] = json!(gone);
    assert_eq!(w.kept(&discard).unwrap(), empty);
    assert_eq!(w.kept(&discard).unwrap_err().code(), "absent");
    // Whoever had it open and began to write only now loses nothing either.
    let first = w
        .edit_draft(&note(&late, Value::Null, &reply, "First words"))
        .unwrap();
    let mut seen = typed(&late, "title", "REP-4", "Plan");
    seen["generation"] = first["generation"].clone();
    w.edit_draft(&seen).unwrap();
    let mut answer = row(&late, "REP-4", "Plan", "First words");
    answer["comment"] = json!(reply);
    let kept = w.kept(&ask).unwrap();
    assert_eq!(kept["items"][1], answer);
    assert_eq!(kept["items"][0]["title"], "Plan");
    discard["discard"] = json!(late);
    assert_eq!(w.kept(&discard).unwrap(), empty);
    let never = w.edit_draft(&note(&id(), Value::Null, &reply, "Nowhere"));
    assert_eq!(never.unwrap_err().code(), "absent");
    assert_eq!(w.edit_draft(&read).unwrap()["draft"], Value::Null);
    let still = w
        .edit_draft(&draft(&stays, json!({"action":"read"})))
        .unwrap();
    assert_eq!(still["draft"]["body"], "Still going");
    w.verify().unwrap();
}
