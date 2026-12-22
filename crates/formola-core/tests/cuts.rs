//! An owner's cut replaces the log for everyone. What a member did before it
//! learned of the cut must still arrive, or stay with the person who wrote it.
#![forbid(unsafe_code)]
use formola_core::{DomainEvent, Segment, State};
use serde_json::{Value, json};
mod shared;
use shared::*;

/// Finish a cut on the owner's side. Its base starts over without the log.
fn cut(owner: &mut State, expired: &[usize]) -> Value {
    let ops = expired.iter().map(|op| id(*op)).collect::<Vec<_>>();
    owner.purge_checkpoint(&ops).unwrap();
    owner.forget_events();
    owner.checkpoint()
}

/// What a member does with a cut: put its own unsent edits on top, keep the
/// text that no longer has a place, and adopt the result. Then the edits
/// travel to the owner. Returns those that can't.
fn catch_up(owner: &mut State, member: &mut State, unsent: &[usize], seed: usize) -> Vec<String> {
    let mut next = State::join(&owner.checkpoint(), &id(6), &id(seed)).unwrap();
    let ops = unsent.iter().map(|op| id(*op)).collect::<Vec<_>>();
    let events = ops.iter().map(|op| member.event(op).unwrap());
    let (gone, sent): (Vec<_>, Vec<_>) = events.partition(|e| next.vanished(e));
    for (n, event) in sent.iter().enumerate() {
        deliver(&mut next, event, seed + 10 + n).unwrap();
    }
    member.salvage(&next, &ops).unwrap();
    member.adopt(next, &id(seed + 1)).unwrap();
    for (n, event) in sent.iter().enumerate() {
        deliver(owner, event, seed + 50 + n).unwrap();
    }
    for state in [&*owner, &*member] {
        state.validate().unwrap();
        State::hydrate(state.snapshot().unwrap()).unwrap();
    }
    gone.iter().map(|e| e.op().to_owned()).collect()
}

/// What every replica has to agree on. Revisions and positions are its own.
fn shown(s: &State, n: usize) -> Value {
    let mut row = issue(s, n);
    for field in ["revision", "sequence"] {
        row.as_object_mut().unwrap().remove(field);
    }
    row
}
fn kept(s: &State) -> Vec<Value> {
    let page = Segment::read(s.snapshot().unwrap())
        .unwrap()
        .kept(0, &[])
        .unwrap();
    assert_eq!(page["next"], Value::Null);
    page["items"].as_array().unwrap().clone()
}

#[test]
fn a_late_edit_outlives_the_cut_that_replaced_what_it_saw() {
    for (theirs, mine, conflicts) in [
        (json!({"title":"A"}), json!({"title":"B"}), json!(["title"])),
        (json!({"title":"A"}), json!({"priority":"high"}), json!([])),
        (
            json!({"status":"review"}),
            json!({"status":"done"}),
            json!(["status"]),
        ),
        (
            json!({"labels":["bug"],"body":"A"}),
            json!({"body":"B"}),
            json!(["body"]),
        ),
    ] {
        let (mut owner, mut member) = pair();
        update(&mut member, 10, 800, mine.clone()).unwrap();
        update(&mut member, 10, 801, json!({"due":"2028-02-29"})).unwrap();
        update(&mut owner, 10, 802, theirs.clone()).unwrap();
        cut(&mut owner, &[]);
        assert!(catch_up(&mut owner, &mut member, &[800, 801], 900).is_empty());
        let row = shown(&member, 10);
        assert_eq!(row, shown(&owner, 10));
        assert_eq!(row["conflicts"], conflicts);
        assert_eq!(row["due"], "2028-02-29");
        for (field, value) in theirs
            .as_object()
            .unwrap()
            .iter()
            .chain(mine.as_object().unwrap())
        {
            if row["conflicts"] == json!([field]) {
                let p = json!({"issue":id(10),"field":field,
                               "revision":issue(&member, 10)["revision"]});
                let page = query(&member, "issue.alternatives", p);
                let items = page["items"].as_array().unwrap();
                assert!(items.iter().any(|v| &v["value"] == value), "{page}");
            } else {
                assert_eq!(&row[field], value);
            }
        }
        // A second cut changes nothing for somebody with nothing to send.
        cut(&mut owner, &[]);
        assert!(catch_up(&mut owner, &mut member, &[], 950).is_empty());
        assert_eq!(shown(&member, 10), row);
        assert!(kept(&member).is_empty());
    }
}

#[test]
fn a_late_edit_and_a_deletion_before_the_cut_wait_for_a_choice() {
    let (mut owner, mut member) = pair();
    update(&mut member, 10, 800, json!({"body":"Still needed"})).unwrap();
    let p = scope(&owner, 10, "delete");
    apply(&mut owner, "issue.delete", 801, p).unwrap();
    // Deleted, but not long enough ago to be emptied from Trash.
    cut(&mut owner, &[]);
    assert!(catch_up(&mut owner, &mut member, &[800], 900).is_empty());
    let row = shown(&member, 10);
    assert_eq!(row, shown(&owner, 10));
    assert_eq!(row["conflicts"], json!(["life"]));
    assert_eq!(row["body"], "Still needed");
    assert_eq!(owner.purge_checkpoint(&[id(801)]).unwrap(), 0);
}

#[test]
fn observed_values_still_have_to_be_well_formed() {
    let (mut owner, mut member) = pair();
    update(&mut member, 10, 800, json!({"title":"B"})).unwrap();
    let event = serde_json::to_value(remote_event(&member, 800)).unwrap();
    for tags in [
        json!(["not an operation"]),
        json!([id(111), id(110)]),
        json!([id(110), id(110)]),
        json!((0..513).map(|n| id(n + 2000)).collect::<Vec<_>>()),
    ] {
        let mut bad = event.clone();
        bad["changes"][0]["observed"]["title"] = tags;
        let bad: DomainEvent = serde_json::from_value(bad).unwrap();
        assert_eq!(
            deliver(&mut owner, &bad, 810).unwrap_err().code(),
            "invalid"
        );
    }
    assert_eq!(owner.head(), 2);
}

#[test]
fn a_calendar_change_and_an_issue_planned_meanwhile_both_stand() {
    let on = json!({"enabled":true,"anchor":"2028-02-18","length":14});
    for next in [
        json!({"enabled":true,"anchor":"2028-02-18","length":7}),
        json!({"enabled":true,"anchor":"2028-03-01","length":14}),
        json!({"enabled":false,"anchor":null,"length":14}),
    ] {
        let (mut owner, mut member) = pair();
        let settings = |s: &State| query(s, "workspace.settings", json!({}));
        let calendar = |s: &mut State, op, cycles: &Value| {
            let expected = settings(s)["revision"].clone();
            let p = json!({"expected":expected,"patch":{"cycles":cycles}});
            apply(s, "workspace.update", op, p)
        };
        calendar(&mut owner, 700, &on).unwrap();
        deliver(&mut member, &remote_event(&owner, 700), 710).unwrap();
        // Neither side has heard of the other.
        update(&mut member, 10, 701, json!({"cycle":2})).unwrap();
        calendar(&mut owner, 702, &next).unwrap();
        deliver(&mut owner, &remote_event(&member, 701), 711).unwrap();
        deliver(&mut member, &remote_event(&owner, 702), 712).unwrap();
        for s in [&owner, &member] {
            s.validate().unwrap();
            assert_eq!(settings(s)["cycles"], next);
            assert_eq!(issue(s, 10)["cycle"], 2);
            assert_eq!(issue(s, 10)["conflicts"], json!([]));
        }
        assert_eq!(shown(&owner, 10), shown(&member, 10));
        // Somebody who can see both still can't move the dates of a planned issue.
        assert_eq!(
            calendar(&mut owner, 703, &on).unwrap_err().code(),
            "conflict"
        );
        // Nor plan an issue where no calendar has a date for it.
        let planned = update(&mut member, 11, 704, json!({"cycle":3}));
        assert_eq!(planned.is_ok(), next["enabled"] == true);
        cut(&mut owner, &[]);
        let unsent: &[usize] = if planned.is_ok() { &[704] } else { &[] };
        assert!(catch_up(&mut owner, &mut member, unsent, 900).is_empty());
        assert_eq!(issue(&member, 10)["cycle"], 2);
    }
    let (mut owner, mut member) = pair();
    let expected = query(&owner, "workspace.settings", json!({}))["revision"].clone();
    let p = json!({"expected":expected,"patch":{"cycles":on}});
    apply(&mut owner, "workspace.update", 700, p).unwrap();
    deliver(&mut member, &remote_event(&owner, 700), 710).unwrap();
    update(&mut member, 10, 701, json!({"cycle":2})).unwrap();
    for number in [json!(0), json!(-1), json!(1u64 << 31), json!("2")] {
        let mut bad = serde_json::to_value(remote_event(&member, 701)).unwrap();
        bad["changes"][0]["values"]["cycle"] = number;
        let bad: DomainEvent = serde_json::from_value(bad).unwrap();
        assert_eq!(
            deliver(&mut owner, &bad, 711).unwrap_err().code(),
            "invalid"
        );
    }
}

#[test]
fn a_late_move_leaves_out_a_neighbour_that_was_emptied_from_trash() {
    let (mut owner, mut member) = pair();
    create(&mut owner, 12);
    deliver(&mut member, &remote_event(&owner, 112), 712).unwrap();
    for (n, op) in [(11, 701), (12, 702)] {
        place(&mut owner, n, op, 10, "0").unwrap();
        deliver(&mut member, &remote_event(&owner, op), op + 10).unwrap();
    }
    // The member puts 11 after 12, which rewrites both positions.
    let p = json!({"issue":id(11),"expected":issue(&member, 11)["revision"],
        "viewSequence":member.head().to_string(),"parent":id(10),"rank":"2",
        "rewrite":[{"issue":id(12),"expected":issue(&member, 12)["revision"],"rank":"1"}]});
    apply(&mut member, "plan.move", 800, p).unwrap();
    let p = scope(&owner, 12, "delete");
    apply(&mut owner, "issue.delete", 801, p).unwrap();
    cut(&mut owner, &[801]);
    assert!(catch_up(&mut owner, &mut member, &[800], 900).is_empty());
    assert_eq!(shown(&member, 11), shown(&owner, 11));
    assert_eq!(issue(&owner, 11)["placement"]["rank"], "2");
    for s in [&owner, &member] {
        let gone = s.query(&ctx(0), "issue.get", &json!({"issue":id(12)}));
        assert_eq!(gone.unwrap_err().code(), "absent");
    }
    // Making room for another issue is no edit of the one that went.
    assert!(kept(&member).is_empty());

    // The issue an edit is about can't be left out, and nothing hides behind one.
    let mut forged = serde_json::to_value(remote_event(&member, 800)).unwrap();
    forged["op"] = json!(id(802));
    forged["changes"].as_array_mut().unwrap().swap(0, 1);
    let forged: DomainEvent = serde_json::from_value(forged).unwrap();
    assert_eq!(
        deliver(&mut owner, &forged, 990).unwrap_err().code(),
        "absent"
    );
    let p = json!({"issue":id(11),"expected":issue(&member, 11)["revision"],
        "comment":id(20),"body":"A comment under a used name"});
    apply(&mut member, "comment.create", 803, p).unwrap();
    let mut forged = serde_json::to_value(remote_event(&member, 803)).unwrap();
    forged["changes"][1]["id"] = json!(id(12));
    let forged: DomainEvent = serde_json::from_value(forged).unwrap();
    assert_eq!(
        deliver(&mut owner, &forged, 991).unwrap_err().code(),
        "absent"
    );
}

#[test]
fn text_that_lost_its_issue_stays_with_the_person_who_wrote_it() {
    let (mut owner, mut member) = pair();
    let note = |s: &mut State, n: usize, comment: usize, op, body: &str| {
        let p = json!({"issue":id(n),"expected":issue(s, n)["revision"],
                       "comment":id(comment),"body":body});
        apply(s, "comment.create", op, p).unwrap()
    };
    // Both know 10 with a comment by the member, which is already sent.
    note(&mut member, 10, 20, 700, "Sent");
    deliver(&mut owner, &remote_event(&member, 700), 710).unwrap();
    // Offline, the member goes on with 10 and 11.
    update(&mut member, 10, 801, json!({"body":"First"})).unwrap();
    update(
        &mut member,
        10,
        802,
        json!({"title":"Mine","body":"Second"}),
    )
    .unwrap();
    note(&mut member, 10, 21, 803, "Never sent");
    note(&mut member, 10, 22, 804, "Regretted");
    let comments = query(&member, "comment.list", json!({"issue":id(10)}));
    let row = |n: usize| {
        let items = comments["items"].as_array().unwrap();
        items.iter().find(|c| c["comment"] == id(n)).unwrap()["revision"].clone()
    };
    let p = json!({"issue":id(10),"issueRevision":issue(&member, 10)["revision"],
                   "comment":id(22),"expected":row(22)});
    apply(&mut member, "comment.delete", 805, p).unwrap();
    let p = json!({"issue":id(10),"issueRevision":issue(&member, 10)["revision"],
                   "comment":id(20),"expected":row(20),"body":"Sent, then changed"});
    apply(&mut member, "comment.update", 806, p).unwrap();
    update(&mut member, 11, 807, json!({"title":"Arrives"})).unwrap();
    // Meanwhile 10 was deleted, and nobody missed it for the whole grace.
    let p = scope(&owner, 10, "delete");
    apply(&mut owner, "issue.delete", 810, p).unwrap();
    cut(&mut owner, &[810]);
    let unsent = [801, 802, 803, 804, 805, 806, 807];
    let gone = catch_up(&mut owner, &mut member, &unsent, 900);
    assert_eq!(
        gone,
        unsent[..6].iter().map(|op| id(*op)).collect::<Vec<_>>()
    );
    assert_eq!(issue(&owner, 11)["title"], "Arrives");
    let item = |comment: Option<usize>, body: &str| {
        let mut v = json!({"issue":id(10),"key":"COR-1","title":"Mine","body":body});
        if let Some(n) = comment {
            v["comment"] = json!(id(n));
        }
        v
    };
    let expected = [
        item(None, "Second"),
        item(Some(21), "Never sent"),
        item(Some(20), "Sent, then changed"),
    ];
    assert_eq!(kept(&member), expected);

    // It is this device's alone, and it survives what the workspace goes through.
    let copy = State::hydrate(member.snapshot().unwrap()).unwrap();
    assert_eq!(kept(&copy), expected);
    let exported = String::from_utf8(member.export_jsonl().unwrap()).unwrap();
    let accepted = member.clone().into_accepted_rows().unwrap();
    assert!(!exported.contains("Never sent"));
    assert!(!member.checkpoint().to_string().contains("Never sent"));
    assert!(kept(&State::hydrate(accepted).unwrap()).is_empty());
    let mut forged = member.checkpoint();
    forged["kept"] = json!(expected);
    assert!(State::join(&forged, &id(6), &id(990)).is_err());
    let fork = State::import_jsonl(
        exported.as_bytes(),
        &id(30),
        &id(31),
        &id(32),
        &id(33),
        "0123456789AB",
    );
    fork.unwrap().validate().unwrap();
    cut(&mut owner, &[]);
    assert!(catch_up(&mut owner, &mut member, &[], 950).is_empty());
    assert_eq!(kept(&member), expected);

    // Done with it, the person discards it. Nothing else changes.
    let mut segment = Segment::read(member.snapshot().unwrap()).unwrap();
    let head = segment.head();
    let row = segment.discard_kept(&id(10)).unwrap();
    assert_eq!(
        segment.discard_kept(&id(10)).err().unwrap().code(),
        "absent"
    );
    assert_eq!(segment.head(), head);
    let mut rows = member.snapshot().unwrap();
    rows.retain(|r| r.kind != "local");
    rows.push(row);
    let done = State::hydrate(rows).unwrap();
    assert!(kept(&done).is_empty());
    assert_eq!(shown(&done, 11), shown(&member, 11));
}

#[test]
fn a_late_restore_keeps_the_text_and_a_late_deletion_keeps_nothing() {
    let (mut owner, mut member) = pair();
    for n in [10, 11] {
        let p = scope(&owner, n, "delete");
        apply(&mut owner, "issue.delete", 700 + n, p).unwrap();
    }
    deliver(&mut member, &remote_event(&owner, 710), 810).unwrap();
    let p = scope(&member, 10, "restore");
    apply(&mut member, "issue.restore", 801, p).unwrap();
    let p = scope(&member, 11, "delete");
    apply(&mut member, "issue.delete", 802, p).unwrap();
    cut(&mut owner, &[710, 711]);
    let gone = catch_up(&mut owner, &mut member, &[801, 802], 900);
    assert_eq!(gone, [id(801), id(802)]);
    let kept = kept(&member);
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0]["issue"], id(10));
    assert_eq!(kept[0]["title"], "Issue 10");
}

#[test]
fn a_comment_can_go_while_its_issue_stays() {
    let (mut owner, mut member) = pair();
    let p = json!({"issue":id(10),"expected":issue(&member, 10)["revision"],
                   "comment":id(20),"body":"Sent"});
    let sent = apply(&mut member, "comment.create", 700, p).unwrap();
    deliver(&mut owner, &remote_event(&member, 700), 710).unwrap();
    // The same person deletes it here and rewrites it on another device.
    let mut laptop = member.clone();
    let mut p = json!({"issue":id(10),"issueRevision":sent["revision"],
                       "comment":id(20),"expected":sent["commentRevision"]});
    apply(&mut laptop, "comment.delete", 701, p.clone()).unwrap();
    deliver(&mut owner, &remote_event(&laptop, 701), 711).unwrap();
    p["body"] = json!("Rewritten");
    apply(&mut member, "comment.update", 800, p).unwrap();
    let r = issue(&member, 10);
    let comment = &query(&member, "comment.list", json!({"issue":id(10)}))["items"][0];
    let p = json!({"issue":id(10),"issueRevision":r["revision"],
                   "comment":id(20),"expected":comment["revision"],"plusOne":true});
    apply(&mut member, "comment.react", 801, p).unwrap();
    cut(&mut owner, &[701]);
    let gone = catch_up(&mut owner, &mut member, &[800, 801], 900);
    assert_eq!(gone, [id(800), id(801)]);
    assert_eq!(shown(&member, 10), shown(&owner, 10));
    let expected = json!({"issue":id(10),"key":"COR-1","title":"Issue 10",
                          "comment":id(20),"body":"Rewritten"});
    assert_eq!(kept(&member), [expected]);
}

#[test]
fn among_competing_versions_the_writers_own_is_kept() {
    let (mut owner, mut member) = pair();
    update(&mut member, 10, 800, json!({"body":"Mine"})).unwrap();
    // The greater operation is the one shown. It isn't the one that got lost.
    update(&mut owner, 10, 801, json!({"body":"Theirs"})).unwrap();
    deliver(&mut member, &remote_event(&owner, 801), 811).unwrap();
    assert_eq!(issue(&member, 10)["body"], "Theirs");
    let p = scope(&owner, 10, "delete");
    apply(&mut owner, "issue.delete", 802, p).unwrap();
    cut(&mut owner, &[802]);
    assert_eq!(catch_up(&mut owner, &mut member, &[800], 900), [id(800)]);
    assert_eq!(kept(&member)[0]["body"], "Mine");
    // Only edits of this device can be missed here.
    assert!(owner.clone().salvage(&member, &[id(800)]).is_err());
}

#[test]
fn a_cut_empties_only_records_whose_every_deletion_is_due() {
    let (mut owner, mut member) = pair();
    let p = scope(&owner, 10, "delete");
    apply(&mut owner, "issue.delete", 700, p).unwrap();
    let p = scope(&member, 10, "delete");
    apply(&mut member, "issue.delete", 701, p).unwrap();
    deliver(&mut owner, &remote_event(&member, 701), 711).unwrap();
    // Two people deleted it. The later one still has a say.
    assert_eq!(owner.deleted_ops(), [id(700), id(701)]);
    for due in [&[][..], &[id(700)], &[id(701)], &[id(702)]] {
        assert!(!owner.expires(due));
        assert_eq!(owner.clone().purge_checkpoint(due).unwrap(), 0);
    }
    let due = [id(700), id(701)];
    assert!(owner.expires(&due));
    update(&mut member, 10, 702, json!({"title":"No"})).unwrap_err();
    assert_eq!(owner.purge_checkpoint(&due).unwrap(), 1);
    assert!(!owner.expires(&due));
}
