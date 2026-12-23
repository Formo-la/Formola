//! What turning sync off leaves behind, and what it doesn't when it fails.
use super::{between::*, *};

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn turning_sync_off_reads_what_others_wrote_first() {
    for damaged in [false, true] {
        let mut p = Pair::new();
        let theirs = p.write_on_laptop("Not read on the desk yet");
        p.laptop.synced(&p.workspace);
        let pause = json!({"pause":{"value":true}});
        p.desk.quiet(&p.workspace, pause);
        // No answer is no reason to leave their work behind.
        p.relay.way.set(|op| match op {
            "read" => refused(),
            _ => Act::Pass,
        });
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off, json!({"error":"offline"}));
        assert_eq!(p.status()["retired"], false);
        // Something nobody can read must not keep sync on for ever.
        p.relay.way.set(move |op| match op {
            "read" if damaged => Act::Spoil,
            _ => Act::Pass,
        });
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["result"]["retired"], true, "{off}");
        assert_eq!(p.on_desk(&theirs), !damaged);
    }
}

/// Also when a change to the group waits here, taken by the server or not.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn turning_sync_off_reads_on_behind_a_waiting_change() {
    let mut p = Pair::new();
    p.relay
        .way
        .set(|op| if op == "pause" { refused() } else { Act::Pass });
    p.remove(|_| YES);
    p.relay.way.clear();
    let theirs = p.write_on_laptop("Written before anybody took their access");
    p.laptop.synced(&p.workspace);
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    assert!(p.on_desk(&theirs));

    // The server is full. The owner's new copy gets there, and no answer to it
    // comes back. The laptop goes on behind that copy.
    let mut p = Pair::new();
    let mut lost = false;
    p.relay.way.set(move |op| match op {
        _ if lost => enough(),
        "append" => Act::Refuse(413, r#"{"v":1,"error":"capacity"}"#),
        "publish" => {
            lost = true;
            Act::Lose
        }
        _ => Act::Pass,
    });
    let mine = issue(&mut p.desk.open(&p.workspace), "Written on the desk");
    assert_eq!(p.desk.sync(&p.workspace)["error"], "throttled");
    assert_eq!(p.status()["checkpointPending"], true);
    p.relay.way.clear();
    let theirs = p.write_on_laptop("Written behind the new copy");
    p.laptop.synced(&p.workspace);
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    assert!(p.on_desk(&theirs) && p.on_desk(&mine));
}

/// Sync that stays on after all leaves a removal and its key as they were, also
/// when they had to make way for what others wrote.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_failed_or_stopped_end_changes_nothing() {
    for (stopped, behind) in [(false, false), (true, false), (false, true)] {
        let mut p = Pair::new();
        p.relay.way.set(move |op| match op {
            // From then on nobody else can write for a while.
            "pause" if behind => refused(),
            "transition" => enough(),
            _ => Act::Pass,
        });
        let action = json!({"remove":{"devices":[p.device],"rotate":true}});
        let (_, key) = p.desk.rekey(&p.workspace, action);
        p.relay
            .way
            .set(|op| if op == "retire" { enough() } else { Act::Pass });
        let theirs = behind.then(|| {
            let issue = p.write_on_laptop("Written meanwhile");
            p.laptop.synced(&p.workspace);
            issue
        });
        let scope = p.desk.scope(&p.workspace);
        let off = p.desk.run(&scope, None, json!("retire"), |ask| match ask {
            Ask::Step(_) if stopped => STOP.to_vec(),
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        });
        let error = if stopped { "cancelled" } else { "throttled" };
        assert_eq!(off["error"], error);
        p.relay.way.clear();
        assert!(theirs.is_none_or(|issue| p.on_desk(&issue)));
        p.removal_waits(false);
        let status = p.status();
        assert_eq!(status["retired"], false);
        assert_eq!(status["rotationPending"], true);
        let done = p.with_key("finish", &key);
        assert_eq!(members(&done["result"]), 1, "{done}");
        assert_eq!(p.with_key("checkKit", &key)["result"]["keyVersion"], 2);
    }
}

/// A disconnected device ends the group as well. It reads what the others wrote
/// and sends nothing. If the end doesn't work out, it is still disconnected.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_disconnected_owner_ends_sync_and_sends_nothing() {
    let mut p = Pair::new();
    p.desk.quiet(&p.workspace, json!("signOut"));
    let mine = issue(&mut p.desk.open(&p.workspace), "Stays on the desk");
    let theirs = p.write_on_laptop("Written while the desk was apart");
    p.laptop.synced(&p.workspace);
    p.relay
        .way
        .set(|op| if op == "retire" { enough() } else { Act::Pass });
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["error"], "throttled", "{off}");
    p.relay.way.clear();
    let status = p.status();
    for (fact, is) in [("retired", false), ("unlinked", true)] {
        assert_eq!(status[fact], is, "{fact}");
    }
    assert_eq!(status["pending"], 1);
    assert!(p.on_desk(&theirs));
    let there = json!({"error":"authentication"});
    assert_eq!(p.desk.sync(&p.workspace), there);
    p.laptop.synced(&p.workspace);
    let query = json!({"issue":mine});
    let heard = (p.laptop.open(&p.workspace)).query("issue.get", &query, &|| false);
    assert!(heard.is_err());

    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    // Being apart ended with the group.
    assert_eq!(off["result"]["unlinked"], false, "{off}");
    assert_eq!(p.laptop.sync(&p.workspace), json!({"error":"revoked"}));
    p.desk.enroll(&p.workspace, p.relay.own(), true);
    let live = p.desk.activate(&p.workspace, &p.relay);
    assert_eq!(live["result"]["unlinked"], false, "{live}");
    p.desk.synced(&p.workspace);
    assert!(p.on_desk(&mine) && p.on_desk(&theirs));
}

/// A copy that the server has and that nobody heard about is read on from, also
/// by a device that is disconnected.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_disconnected_owner_reads_on_behind_a_copy_that_got_there() {
    let mut p = Pair::new();
    let mut lost = false;
    p.relay.way.set(move |op| match op {
        _ if lost => enough(),
        "publish" => {
            lost = true;
            Act::Lose
        }
        _ => Act::Pass,
    });
    p.remove(|_| YES);
    p.relay.way.clear();
    assert_eq!(p.status()["checkpointPending"], true);
    p.desk.quiet(&p.workspace, json!("signOut"));
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    // The removal had happened, so that is what stays true.
    assert_eq!(members(&off["result"]), 1);
}

/// A removal that someone stopped doesn't come back when sync stays on after
/// all, and it is over once sync is.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_stopped_change_stays_stopped() {
    for works in [false, true] {
        let mut p = Pair::new();
        p.remove_unheard(true);
        if !works {
            p.write_on_laptop("Written meanwhile");
            p.laptop.synced(&p.workspace);
            p.relay
                .way
                .set(|op| if op == "retire" { enough() } else { Act::Pass });
        }
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["error"] == "throttled", !works, "{off}");
        let status = p.status();
        assert_eq!(status["retired"], works);
        for left in ["stopped", "checkpointPending"] {
            assert_eq!(status[left], false, "{left}");
        }
        assert_eq!((&status["change"], members(&status)), (&Value::Null, 2));
    }
}

/// A server from before the last new copy says no at first. Until it has said
/// where it stands, nothing is in doubt.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_older_server_is_asked_where_it_stands() {
    let mut p = Pair::new();
    let copy = p.relay.backup();
    p.desk.rekey(&p.workspace, json!("rotateKit"));
    p.relay.lose_data(Some(copy));
    let mut refuses = false;
    p.relay.way.set(move |op| {
        refuses |= op == "retire";
        if refuses && op == "head" {
            refused()
        } else {
            Act::Pass
        }
    });
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off, json!({"error":"offline"}));
    assert_eq!(p.status()["retired"], false);
    p.relay.way.clear();
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
}

/// A server that says no and still knows the group has not ended it.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_no_is_not_the_end() {
    let mut p = Pair::new();
    let no = || Act::Refuse(403, r#"{"v":1,"error":"denied"}"#);
    p.relay
        .way
        .set(move |op| if op == "retire" { no() } else { Act::Pass });
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off, json!({"error":"offline"}));
    assert_eq!(p.status()["retired"], false);
    p.relay.way.clear();
    p.desk.synced(&p.workspace);
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn turning_sync_off_knows_when_only_the_answer_is_missing() {
    let mut p = Pair::new();
    // It asks again by itself, and says so when no answer ever comes.
    let way = &p.relay.way;
    way.set(|op| match op {
        "retire" => Act::Lose,
        _ => Act::Pass,
    });
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off, json!({"error":"unknown"}));
    assert_eq!(p.status()["retired"], false);
    p.relay.way.once("retire", Act::Lose);
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
}
