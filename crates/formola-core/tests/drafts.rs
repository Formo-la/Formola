#![forbid(unsafe_code)]
use formola_core::StorageRow;
use formola_core::draft::{
    Evidence, MAX_CHECKPOINT, attached, finished, needs_issue, remains, settled_draft, stranded,
    transition,
};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn id(n: u32) -> String {
    format!("00000000-0000-4000-8000-{n:012}")
}
fn owner() -> Value {
    json!({"workspace":id(1),"incarnation":id(2),"device":id(3),"person":id(4)})
}
fn issue() -> Value {
    json!({"issue":id(5),"revision":id(6),"title":"Initial","life":"live","conflicts":[],"body":"Body"})
}
fn call(
    action: Value,
    data: Option<&[u8]>,
    n: u32,
) -> Result<(Value, Option<Vec<u8>>), formola_core::Error> {
    on(&issue(), action, data, n)
}
/// The same with the issue as it is by now.
fn on(
    issue: &Value,
    action: Value,
    data: Option<&[u8]>,
    n: u32,
) -> Result<(Value, Option<Vec<u8>>), formola_core::Error> {
    let mut req = json!({"v":1,"issue":id(5),"incarnation":id(2)});
    req.as_object_mut()
        .unwrap()
        .extend(action.as_object().unwrap().clone());
    transition(
        &req,
        data,
        &id(n),
        Evidence {
            owner: &owner(),
            issue,
            receipt: None,
        },
    )
}
fn input() -> Value {
    json!({"action":"input","over":"Body","generation":null,"field":"body","text":"A\r\nB","composing":false,"editedAt":"12"})
}

#[test]
fn session_strict_routing_and_checkpoint_integrity() {
    let mut elsewhere = issue();
    elsewhere["issue"] = json!(id(99));
    let wrong = on(&elsewhere, input(), None, 7).unwrap_err();
    assert_eq!(wrong.code(), "stale");
    let (view, data) = call(input(), None, 7).unwrap();
    let mut data = data.unwrap();
    let previous = Some(data.as_slice());
    assert_eq!(view["draft"]["body"], "A\r\nB");
    assert_eq!(
        call(json!({"action":"read"}), previous, 8).unwrap(),
        (view, None)
    );
    for command in [
        json!({"action":"read","extra":null}),
        json!({"action":"escape","field":"bogus","generation":id(7)}),
        json!({"action":"rejected","op":id(44),"generation":id(7)}),
        json!({"action":"submit","field":"body","trigger":"pause","now":"002012","op":id(8),"generation":id(7)}),
        json!({"action":"read","v":2}),
        input(),
    ] {
        assert!(call(command, previous, 8).is_err());
    }
    let other = json!({"v":1,"issue":id(5),"incarnation":id(2),"action":"read"});
    for key in ["workspace", "device", "person"] {
        let mut swapped = owner();
        swapped[key] = json!(id(42));
        let result = transition(
            &other,
            previous,
            &id(8),
            Evidence {
                owner: &swapped,
                issue: &issue(),
                receipt: None,
            },
        );
        assert_eq!(result.unwrap_err().code(), "denied");
    }
    for i in [0, 31, 32, data.len() - 1] {
        data[i] ^= 1;
        assert_eq!(
            call(json!({"action":"read"}), Some(&data), 8)
                .unwrap_err()
                .code(),
            "storage"
        );
        data[i] ^= 1;
    }
    for bad in [&[][..], &[0; 31], &vec![0; MAX_CHECKPOINT + 1]] {
        assert_eq!(
            call(json!({"action":"read"}), Some(bad), 8)
                .unwrap_err()
                .code(),
            "storage"
        );
    }
}

#[test]
fn pause_boundaries_ime_field_escape_and_pending_recovery() {
    let (_, mut data) = call(input(), None, 7).unwrap();
    for (n, trigger, now) in [
        (7, "enter", "12"),
        (8, "pause", "2011"),
        (9, "pause", "2012"),
    ] {
        let (view, next) = call(
            json!({"action":"submit","generation":id(n),"trigger":trigger,"now":now,
                              "field":"body","op":id(20)}),
            data.as_deref(),
            n + 1,
        )
        .unwrap();
        assert_eq!(view["draft"]["pending"].is_null(), n != 9);
        data = next;
    }
    let (sent,next)=call(json!({"action":"submit","generation":id(10),"trigger":"close","now":"4000","field":"body","op":id(21)}),data.as_deref(),11).unwrap();
    assert!(next.is_none());
    assert_eq!(sent["draft"]["pending"]["patch"]["body"], "A\nB");
    assert_eq!(sent["draft"]["pending"]["op"], id(20));
    let (view, data) = call(
        json!({"action":"escape","field":"body","generation":id(10)}),
        data.as_deref(),
        11,
    )
    .unwrap();
    assert_eq!(view["draft"]["body"], "Body");
    assert_eq!(view["draft"]["settled"], false);
    assert_eq!(
        call(
            json!({"action":"discard","generation":id(11)}),
            data.as_deref(),
            12
        )
        .unwrap_err()
        .code(),
        "conflict"
    );
    let (view, _) = call(
        json!({"action":"rejected","generation":id(11),"op":id(20)}),
        data.as_deref(),
        12,
    )
    .unwrap();
    assert_eq!(view["draft"]["body"], "Body");
    assert_eq!(view["draft"]["settled"], true);
}

/// The issue as it is once somebody else changed it.
fn later(revision: u32, title: &str, body: &str) -> Value {
    let mut now = issue();
    now["revision"] = json!(id(revision));
    now["title"] = json!(title);
    now["body"] = json!(body);
    now
}
fn typed(field: &str, generation: u32, text: &str) -> Value {
    json!({"action":"input","generation":id(generation),"field":field,
        "text":text,"composing":false,"editedAt":"12"})
}
/// The same by a writer who says which text they saw there.
fn replacing(over: &str, mut input: Value) -> Value {
    input["over"] = json!(over);
    input
}
fn save(field: &str, generation: u32) -> Value {
    json!({"action":"submit","field":field,"trigger":"blur","now":"13",
        "op":id(20),"generation":id(generation)})
}
fn read() -> Value {
    json!({"action":"read"})
}

/// Whatever else changes about the issue, a text that replaces the one its
/// writer saw is saved without a question.
#[test]
fn only_a_change_of_the_same_text_stands_in_the_way() {
    let (view, first) = call(input(), None, 7).unwrap();
    assert_eq!(view["draft"]["unsaved"], json!(["body"]));
    assert_eq!(view["draft"]["stale"], json!([]));
    // Typing on needs no look at the issue. Reading and saving do.
    let on_it = typed("body", 7, "Mine");
    assert!(!needs_issue(&on_it));
    assert!([input(), read(), save("body", 7)].iter().all(needs_issue));
    let (_, data) = on(&Value::Null, on_it, first.as_deref(), 8).unwrap();

    let renamed = later(9, "Theirs", "Body");
    let (view, data) = on(&renamed, save("body", 8), data.as_deref(), 10).unwrap();
    assert_eq!(view["draft"]["base"], id(9));
    assert_eq!(view["draft"]["title"], "Theirs");
    let pending = &view["draft"]["pending"];
    assert_eq!(pending["expected"], id(9));
    assert_eq!(pending["patch"], json!({"body":"Mine"}));

    // Text typed during a save goes on from it, whatever its writer says: what
    // stood there before, or what is being saved.
    for saw in ["Body", "Mine"] {
        let more = replacing(saw, typed("body", 10, "Mine, longer"));
        let (view, data) = on(&renamed, more, data.as_deref(), 11).unwrap();
        assert_eq!(view["draft"]["stale"], json!([]), "{saw}");
        // The save was refused, since somebody was faster.
        let refused = json!({"action":"rejected","generation":id(11),"op":id(20)});
        let (view, data) = call(refused, data.as_deref(), 12).unwrap();
        assert_eq!(view["draft"]["body"], "Mine, longer");
        let theirs = later(13, "Theirs", "Their body");
        let (view, _) = on(&theirs, save("body", 12), data.as_deref(), 14).unwrap();
        assert_eq!(view["draft"]["stale"], json!(["body"]));
        assert_eq!(view["draft"]["pending"], Value::Null);
    }
}

/// Another text came where this one was written. Both are kept, and only the
/// writer says which one stays.
#[test]
fn a_text_never_replaces_one_its_writer_did_not_see() {
    let theirs = later(8, "Initial", "Theirs");
    let stale = |view: &Value| view["draft"]["stale"] == json!(["body"]);
    // It came before the first letter, or after it.
    let (view, early) = on(&theirs, input(), None, 7).unwrap();
    assert!(stale(&view));
    assert_eq!(view["draft"]["base"], id(8));
    let (_, late) = call(input(), None, 7).unwrap();
    for data in [early, late] {
        let (view, _) = on(&theirs, read(), data.as_deref(), 9).unwrap();
        assert!(stale(&view));
        assert_eq!(view["draft"]["body"], "A\r\nB");
        assert_eq!(view["generation"], id(7));
        // Neither typing on nor leaving the field is an answer.
        let more = typed("body", 7, "Mine");
        let (_, data) = on(&Value::Null, more, data.as_deref(), 9).unwrap();
        let (view, data) = on(&theirs, save("body", 9), data.as_deref(), 10).unwrap();
        assert!(stale(&view));
        assert_eq!(view["draft"]["pending"], Value::Null);
        assert_eq!(view["draft"]["body"], "Mine");
        assert_eq!(view["draft"]["unsaved"], json!(["body"]));
        // The other field has nothing to do with it.
        let title = replacing("Initial", typed("title", 10, "My title"));
        let (view, _) = on(&theirs, title, data.as_deref(), 11).unwrap();
        assert!(stale(&view));

        // They have seen it now, and keep theirs. Or a third one came by then.
        let keep = replacing("Theirs", typed("body", 10, "Mine"));
        let (view, kept) = on(&theirs, keep, data.as_deref(), 11).unwrap();
        assert_eq!(view["draft"]["stale"], json!([]));
        let (view, _) = on(&theirs, save("body", 11), kept.as_deref(), 12).unwrap();
        assert_eq!(view["draft"]["pending"]["patch"]["body"], "Mine");
        let third = later(13, "Initial", "A third");
        let (view, _) = on(&third, save("body", 11), kept.as_deref(), 12).unwrap();
        assert!(stale(&view));

        // It went back to what it was, or both wrote the same. Nothing is open.
        let back = later(13, "Initial", "Body");
        let (view, _) = on(&back, read(), data.as_deref(), 11).unwrap();
        assert_eq!(view["draft"]["stale"], json!([]));
        let same = later(13, "Initial", "Mine");
        let (view, _) = on(&same, save("body", 10), data.as_deref(), 11).unwrap();
        assert_eq!(view["draft"]["settled"], true);
        assert_eq!(view["draft"]["stale"], json!([]));
    }
}

/// Someone moves the issue to Trash, and empties it later. What was typed
/// stays readable, and is saved only where the issue is still alive.
#[test]
fn typed_text_outlives_the_issue_it_belongs_to() {
    let mut trashed = issue();
    trashed["life"] = json!("deleted");
    trashed["revision"] = json!(id(8));
    let (_, open) = call(input(), None, 7).unwrap();
    for data in [open, on(&trashed, input(), None, 7).unwrap().1] {
        let more = replacing("Body", typed("body", 7, "Mine"));
        for now in [&trashed, &Value::Null] {
            let (view, data) = on(now, more.clone(), data.as_deref(), 9).unwrap();
            assert_eq!(view["draft"]["body"], "Mine");
            let data = data.as_deref();
            assert_eq!(on(now, read(), data, 10).unwrap().0, view);
            let refused = on(now, save("body", 9), data, 10).unwrap_err();
            assert_eq!(refused.code(), "absent");
            // It was brought back.
            let (view, _) = on(&later(11, "Initial", "Body"), save("body", 9), data, 10).unwrap();
            assert_eq!(view["draft"]["pending"]["patch"]["body"], "Mine");
        }
    }
    let nowhere = on(&Value::Null, input(), None, 7).unwrap_err();
    assert_eq!(nowhere.code(), "absent");
}

/// Two devices wrote the description apart from each other. One of the texts is
/// shown, and the digest stands for both.
fn versions(mut row: Value, digest: char) -> Value {
    row["conflicts"] = json!(["body"]);
    row["observed"] = json!({"title":"0","body":digest.to_string().repeat(64)});
    row
}

/// A version that came after the first letter waits for a choice, even while the
/// text it was written over is still the one shown.
#[test]
fn a_version_its_writer_did_not_see_is_never_settled_by_typing() {
    let two = versions(later(8, "Initial", "Body"), 'a');
    let stale = |view: &Value| view["draft"]["stale"] == json!(["body"]);
    let seen = |digest: char, mut input: Value| {
        input["observed"] = json!(digest.to_string().repeat(64));
        input
    };
    // It came before the first letter, or after it.
    let (view, early) = on(&two, input(), None, 7).unwrap();
    assert!(stale(&view));
    let (_, late) = call(input(), None, 7).unwrap();
    for data in [early, late] {
        let (view, data) = on(&two, save("body", 7), data.as_deref(), 8).unwrap();
        assert!(stale(&view));
        assert_eq!(on(&two, read(), data.as_deref(), 9).unwrap().0, view);
        // Settled elsewhere, with the text they knew or with another one.
        let one = later(9, "Initial", "Body");
        let (view, _) = on(&one, save("body", 8), data.as_deref(), 9).unwrap();
        assert_eq!(view["draft"]["pending"]["patch"]["body"], "A\nB");
        let other = later(9, "Initial", "The other version");
        assert!(stale(&on(&other, read(), data.as_deref(), 9).unwrap().0));

        // They have seen both. Their own text settles them, but not a third one.
        let keep = seen('a', replacing("Body", typed("body", 8, "Mine")));
        let (view, data) = on(&two, keep, data.as_deref(), 9).unwrap();
        assert!(!stale(&view));
        let held = on(&two, save("body", 9), data.as_deref(), 10);
        assert_eq!(held.unwrap_err().code(), "conflict");
        let three = versions(later(10, "Initial", "Body"), 'b');
        assert!(stale(&on(&three, read(), data.as_deref(), 10).unwrap().0));
        // Whoever typed what is shown has nothing to choose.
        let same = typed("body", 9, "Body");
        let (_, data) = on(&two, same, data.as_deref(), 10).unwrap();
        let (view, _) = on(&two, save("body", 10), data.as_deref(), 11).unwrap();
        assert_eq!(view["draft"]["settled"], true);
    }
    // Both were on the screen when they began.
    let (view, data) = on(&two, seen('a', input()), None, 7).unwrap();
    assert!(!stale(&view));
    assert!(!stale(&on(&two, read(), data.as_deref(), 8).unwrap().0));
}

/// Whoever starts to type says what they replace. A draft without anything to
/// choose is stored as it always was, so one from an earlier build opens too.
#[test]
fn a_draft_says_what_it_replaces_only_where_it_matters() {
    let mut blind = input();
    blind.as_object_mut().unwrap().remove("over");
    assert_eq!(call(blind, None, 7).unwrap_err().code(), "invalid");
    let (_, data) = call(input(), None, 7).unwrap();
    let other = call(typed("title", 7, "Mine"), data.as_deref(), 8);
    assert_eq!(other.unwrap_err().code(), "invalid");
    let stored = |data: Option<Vec<u8>>| {
        let row: Value = serde_json::from_slice(&data.unwrap()[32..]).unwrap();
        row["queued"][1].clone()
    };
    let plain = stored(data);
    assert_eq!(plain["text"], "A\r\nB");
    assert!(plain.get("over").is_none());
    let theirs = later(8, "Initial", "Theirs");
    let (_, data) = on(&theirs, input(), None, 7).unwrap();
    assert_eq!(stored(data)["over"], "Body");
    // Earlier builds noted only that versions compete. Which ones, nobody knows.
    let two = versions(issue(), 'a');
    let mut began = input();
    began["observed"] = two["observed"]["body"].clone();
    let (view, data) = on(&two, began, None, 7).unwrap();
    assert_eq!(view["draft"]["stale"], json!([]));
    let mut row: Value = serde_json::from_slice(&data.unwrap()[32..]).unwrap();
    assert_eq!(row["disputed"], json!([false, two["observed"]["body"]]));
    row["disputed"] = json!([false, true]);
    let text = row.to_string();
    let earlier = [&Sha256::digest(&text)[..], text.as_bytes()].concat();
    let (view, _) = on(&two, read(), Some(&earlier), 8).unwrap();
    assert_eq!(view["draft"]["body"], "A\r\nB");
    assert_eq!(view["draft"]["stale"], json!(["body"]));
    // Escape leaves nothing to save or to choose.
    let (_, data) = on(&theirs, input(), None, 7).unwrap();
    let gone = json!({"action":"escape","field":"body","generation":id(7)});
    let (view, _) = call(gone, data.as_deref(), 8).unwrap();
    assert_eq!(view["draft"]["body"], "Theirs");
    for none in ["unsaved", "stale"] {
        assert_eq!(view["draft"][none], json!([]));
    }
    assert_eq!(view["draft"]["settled"], true);
}

/// Text typed over competing versions in an earlier build, which noted only
/// that there are some.
fn earlier() -> Vec<u8> {
    let row = json!({"v":1,"owner":owner(),"issue":id(5),"generation":id(7),"base":id(6),
        "confirmed":["Initial","Body"],"disputed":[false,true],
        "queued":[null,{"text":"Mine","composing":false,"editedAt":"12","session":null}],
        "sent":null,"group":null});
    let text = row.to_string();
    [&Sha256::digest(&text)[..], text.as_bytes()].concat()
}

#[test]
fn a_draft_of_an_earlier_build_stays_readable_whatever_is_written_to_it() {
    let two = versions(issue(), 'a');
    let mut settled = later(8, "Initial", "The other version");
    settled["observed"] = json!({"title":"0","body":"0"});
    let title = replacing("Initial", typed("title", 7, "My title"));
    for (now, first) in [
        (&two, save("body", 7)),
        (&two, title),
        (&settled, save("body", 7)),
    ] {
        let (view, kept) = on(now, first, Some(&earlier()), 9).unwrap();
        assert_eq!(view["draft"]["stale"], json!(["body"]));
        let (view, _) = on(now, read(), kept.as_deref(), 10).unwrap();
        assert_eq!(view["draft"]["body"], "Mine");
        // It goes on like any other: typing, a choice, and letting go of it.
        let on_it = on(now, typed("body", 9, "Mine too"), kept.as_deref(), 10).unwrap();
        assert_eq!(on_it.0["draft"]["body"], "Mine too");
        assert_eq!(on_it.0["draft"]["stale"], json!(["body"]));
        let drop = json!({"action":"escape","field":"body","generation":id(9)});
        let (view, _) = on(now, drop, kept.as_deref(), 10).unwrap();
        assert_eq!(view["draft"]["body"], now["body"]);
    }
    // Only a file can say so little. Whoever types names the versions they saw.
    let mut vague = input();
    vague["observed"] = json!(true);
    assert_eq!(on(&two, vague, None, 7).unwrap_err().code(), "invalid");
}

fn note(comment: u32, generation: Value, text: &str) -> Value {
    json!({"action":"input","field":"comment","comment":id(comment),"text":text,"generation":generation})
}
fn change(comment: u32, generation: u32, over: &str, text: &str) -> Value {
    replacing(over, note(comment, json!(id(generation)), text))
}

#[test]
fn text_for_the_discussion_is_kept_until_it_is_sent_or_dropped() {
    // A reply has the identity of its comment from the first letter on.
    let (view, data) = call(note(30, Value::Null, "H"), None, 7).unwrap();
    assert_eq!(
        view["draft"]["notes"],
        json!([{"comment":id(30),"text":"H"}])
    );
    assert_eq!(view["draft"]["unsaved"], json!([]));
    assert_eq!(view["draft"]["settled"], false);
    let (_, data) = call(note(30, json!(id(7)), "Hello"), data.as_deref(), 8).unwrap();
    // The change of a comment remembers what its writer saw there.
    let (view, data) = call(change(20, 8, "Before", "After"), data.as_deref(), 9).unwrap();
    let both = json!([{"comment":id(20),"text":"After","over":"Before"},
                      {"comment":id(30),"text":"Hello"}]);
    assert_eq!(view["draft"]["notes"], both);
    // The issue goes on by itself, and is saved without them.
    let theirs = later(10, "Theirs", "Body");
    let title = replacing("Theirs", typed("title", 9, "Mine"));
    let (_, data) = on(&theirs, title, data.as_deref(), 10).unwrap();
    let (view, data) = on(&theirs, save("title", 10), data.as_deref(), 11).unwrap();
    assert_eq!(view["draft"]["pending"]["patch"], json!({"title":"Mine"}));
    assert_eq!(view["draft"]["notes"], both);
    let no = json!({"action":"escape","field":"title","generation":id(11)});
    let (_, data) = on(&theirs, no, data.as_deref(), 12).unwrap();
    // Nothing with text in it makes room for others.
    let entry = data.as_deref().unwrap();
    assert_eq!(finished(entry, &owner(), &id(5)).unwrap(), None);
    assert!(!settled_draft(entry, &id(1), &id(2), &id(5)).unwrap());
    // One is sent, the other put back the way it was. Neither is left.
    let (_, data) = call(input(), None, 7).unwrap();
    let (_, data) = call(note(30, json!(id(7)), "Hi"), data.as_deref(), 8).unwrap();
    let (_, data) = call(change(20, 8, "Before", "After"), data.as_deref(), 9).unwrap();
    let sent = json!({"action":"escape","field":"comment","comment":id(30),"generation":id(9)});
    let (_, data) = call(sent, data.as_deref(), 10).unwrap();
    let (view, data) = call(change(20, 10, "Before", "Before"), data.as_deref(), 11).unwrap();
    assert_eq!(view["draft"]["notes"], json!([]));
    let row: Value = serde_json::from_slice(&data.as_deref().unwrap()[32..]).unwrap();
    assert!(row.get("notes").is_none());
    // An empty reply is none.
    let (view, _) = call(note(31, json!(id(11)), ""), data.as_deref(), 12).unwrap();
    assert_eq!(view["draft"]["notes"], json!([]));
    let (view, _) = call(change(20, 11, "Before", ""), data.as_deref(), 12).unwrap();
    assert_eq!(view["draft"]["notes"][0]["text"], "");
}

#[test]
fn a_changed_comment_remembers_what_its_writer_saw_and_asked_for() {
    // Two versions of it competed when they began.
    let mut first = change(20, 7, "Before", "After");
    (first["generation"], first["observed"]) = (Value::Null, json!("digest"));
    let (view, data) = call(first.clone(), None, 7).unwrap();
    let kept = json!({"comment":id(20),"text":"After","over":"Before","observed":"digest"});
    assert_eq!(view["draft"]["notes"], json!([kept]));
    // They save it and type on. No answer comes, and the next process reads all of that.
    let mut asked = change(20, 7, "Before", "After, and more");
    asked["asked"] = json!("After");
    let (_, data) = call(asked.clone(), data.as_deref(), 8).unwrap();
    let (view, _) = call(json!({"action":"read"}), data.as_deref(), 9).unwrap();
    let kept = json!({"comment":id(20),"text":"After, and more","over":"Before","asked":"After"});
    assert_eq!(view["draft"]["notes"], json!([kept]));
    // Back at the first words, there is still something to say while nobody knows what the
    // comment says. Then it is like any other.
    (asked["text"], asked["generation"]) = (json!("Before"), json!(id(8)));
    let (view, data) = call(asked, data.as_deref(), 9).unwrap();
    assert_eq!(view["draft"]["notes"][0]["text"], "Before");
    let (view, _) = call(change(20, 9, "Before", "Before"), data.as_deref(), 10).unwrap();
    assert_eq!(view["draft"]["notes"], json!([]));
    // A new comment has neither.
    for (key, value) in [("observed", "digest"), ("asked", "Hello")] {
        let mut reply = note(30, Value::Null, "Hello");
        reply[key] = json!(value);
        assert_eq!(call(reply, None, 7).unwrap_err().code(), "invalid");
    }
    for (key, value) in [
        ("observed", json!(true)),
        ("asked", json!("A\r\nB")),
        ("asked", json!(1)),
    ] {
        let mut odd = first.clone();
        odd[key] = value;
        assert_eq!(call(odd, None, 7).unwrap_err().code(), "invalid");
    }
}

#[test]
fn text_for_the_discussion_takes_no_other_form() {
    let mut elsewhere = note(30, Value::Null, "Hello");
    elsewhere["comment"] = json!("30");
    let mut spare = note(30, Value::Null, "Hello");
    spare["composing"] = json!(false);
    let mut unseen = note(30, Value::Null, "Hello");
    unseen["over"] = json!("Never\u{7}stored");
    for command in [elsewhere, spare, unseen] {
        assert_eq!(call(command, None, 7).unwrap_err().code(), "invalid");
    }
    let long = note(30, Value::Null, &"x".repeat(256 * 1024 + 1));
    assert_eq!(call(long, None, 7).unwrap_err().code(), "limit");
    // Its first letter needs the issue, and the text of a comment never does.
    assert!(needs_issue(&note(30, Value::Null, "H")));
    assert!(!needs_issue(&note(30, json!(id(7)), "Hello")));
    assert!(!needs_issue(&change(20, 7, "Before", "After")));
    assert!(needs_issue(&input()));
    assert!(!needs_issue(&typed("body", 7, "More")));
    assert!(needs_issue(&replacing("Body", typed("body", 7, "More"))));
    let gone = on(&Value::Null, note(30, Value::Null, "H"), None, 7);
    assert_eq!(gone.unwrap_err().code(), "absent");
}

fn marker() -> StorageRow {
    let left = json!({"key":"CORE-5","life":[id(6)],"cut":3});
    StorageRow {
        kind: "retired".into(),
        id: id(5),
        data: left.to_string().into_bytes(),
    }
}

#[test]
fn what_was_typed_when_an_issue_went_for_good_is_kept_too() {
    let gone = remains(&marker()).unwrap();
    // The first letters arrive after it went.
    let mut first = input();
    first["text"] = json!("Mine");
    let (view, data) = on(&gone, first, None, 7).unwrap();
    assert_eq!(view["draft"]["stale"], json!(["body"]));
    let (_, data) = on(&gone, note(30, json!(id(7)), "Reply"), data.as_deref(), 8).unwrap();
    let left = |data: &Option<Vec<u8>>| stranded(data.as_deref().unwrap(), &owner(), &marker());
    let row =
        |title: &str, body: &str| json!({"issue":id(5),"key":"CORE-5","title":title,"body":body});
    let mut reply = row("CORE-5", "Reply");
    reply["comment"] = json!(id(30));
    assert_eq!(left(&data).unwrap(), [row("CORE-5", "Mine"), reply]);
    // Whoever saw its title says so.
    let title = replacing("CORE-5", typed("title", 8, "Initial"));
    let (_, data) = on(&gone, title, data.as_deref(), 9).unwrap();
    assert_eq!(left(&data).unwrap()[0], row("Initial", "Mine"));
    // A reply alone isn't a text of the issue.
    let (_, only) = on(&gone, note(30, Value::Null, "Reply"), None, 7).unwrap();
    assert_eq!(left(&only).unwrap().len(), 1);
    assert_eq!(left(&only).unwrap()[0]["comment"], id(30));
    // Nobody saves anything there.
    let no = on(&gone, save("body", 9), data.as_deref(), 10);
    assert_eq!(no.unwrap_err().code(), "absent");
}

#[test]
fn waiting_text_goes_along_to_the_next_copy_of_its_writer() {
    let next = json!({"workspace":id(51),"incarnation":id(52),"device":id(53),"person":id(4)});
    let entry = |data: &[u8]| attached(data, &id(1), &id(2), &id(5)).unwrap().unwrap();
    let theirs = later(8, "Initial", "Theirs");
    let (_, data) = on(&theirs, input(), None, 7).unwrap();
    let (_, data) = on(&theirs, note(30, json!(id(7)), "Reply"), data.as_deref(), 8).unwrap();
    let moved = entry(data.as_deref().unwrap())
        .carry(&next, &id(60))
        .unwrap();
    let read = json!({"v":1,"issue":id(5),"incarnation":id(52),"action":"read"});
    let there = |issue: &Value| {
        let evidence = Evidence {
            owner: &next,
            issue,
            receipt: None,
        };
        transition(&read, Some(&moved), &id(9), evidence).unwrap().0
    };
    let view = there(&theirs);
    assert_eq!(view["generation"], id(60));
    assert_eq!(view["draft"]["body"], "A\r\nB");
    assert_eq!(view["draft"]["stale"], json!(["body"]));
    assert_eq!(
        view["draft"]["notes"],
        json!([{"comment":id(30),"text":"Reply"}])
    );
    // Only its own store hands it over, and only once nothing is on the way.
    let other = attached(data.as_deref().unwrap(), &id(1), &id(99), &id(5));
    assert_eq!(other.err().unwrap().code(), "denied");
    let (_, data) = call(input(), None, 7).unwrap();
    let (_, sent) = call(save("body", 7), data.as_deref(), 8).unwrap();
    let refused = entry(&sent.unwrap()).carry(&next, &id(60));
    assert_eq!(refused.unwrap_err().code(), "conflict");
}

#[test]
fn invalid_text_is_recoverable_without_making_it_dispatchable() {
    let mut text = input();
    text["text"] = json!("\u{1b}escape");
    let (view, data) = call(text, None, 7).unwrap();
    let submit = json!({"action":"submit","field":"body","generation":id(7),"trigger":"close","now":"12","op":id(12)});
    assert_eq!(
        call(submit, data.as_deref(), 8).unwrap_err().code(),
        "invalid"
    );
    assert_eq!(
        call(json!({"action":"read"}), data.as_deref(), 8)
            .unwrap()
            .0,
        view
    );
    let mut huge = input();
    huge["text"] = json!("x".repeat(256 * 1024));
    assert_eq!(call(huge, None, 7).unwrap_err().code(), "limit");
}
