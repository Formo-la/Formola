//! What a device makes of a server that lost its data, or came back from an
//! older copy of it.
use super::{between::*, *};
use std::sync::atomic::AtomicUsize;

/// A server that lost the group, or came back from a backup, has no say in
/// whether the owner can turn sync off, whatever change still waits here.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_server_without_its_data_keeps_nobody_on_it() {
    #[derive(PartialEq, Debug)]
    enum Has {
        Nothing,
        OldEdits,
        OldDevices,
    }
    for (has, apart) in [
        (Has::Nothing, false),
        (Has::OldEdits, false),
        (Has::OldDevices, false),
        (Has::Nothing, true),
        (Has::OldDevices, true),
    ] {
        let mut p = Pair::new();
        let copy = (has != Has::Nothing).then(|| p.relay.backup());
        issue(&mut p.desk.open(&p.workspace), "After the backup");
        p.desk.synced(&p.workspace);
        if has == Has::OldDevices {
            let (done, _) = p.desk.rekey(&p.workspace, json!("rotateKit"));
            assert_eq!(done["result"]["publishedGeneration"], 3, "{done}");
        }
        // The laptop is lost, and the server never takes its removal.
        p.relay.way.set(|op| match op {
            "transition" => refused(),
            _ => Act::Pass,
        });
        p.remove(|_| YES);
        p.relay.way.clear();
        assert_eq!(p.status()["checkpointPending"], true);
        if apart {
            p.desk.quiet(&p.workspace, json!("signOut"));
        }
        p.relay.lose_data(copy);
        if apart {
            // Coming back doesn't work, and says why.
            let back = p.desk.quiet(&p.workspace, json!("relink"));
            let nothing = has == Has::Nothing;
            assert_eq!(
                back["error"],
                if nothing { "revoked" } else { "continuity" }
            );
            assert_eq!(p.status()["unlinked"], true);
        }

        let asked = Arc::new(AtomicUsize::new(0));
        let count = asked.clone();
        p.relay.way.set(move |_| {
            count.fetch_add(1, Relaxed);
            Act::Pass
        });
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["result"]["retired"], true, "{has:?} {off}");
        // One look tells that nothing can be read there any more.
        assert!(asked.load(Relaxed) <= 8, "{has:?} {asked:?}");
        assert_eq!(off["result"]["checkpointPending"], false);
        assert_eq!(off["result"]["change"], Value::Null);
        // Nobody goes on there, and a new set-up can.
        let theirs = p.laptop.sync(&p.workspace);
        assert_eq!(theirs, json!({"error":"revoked"}), "{has:?}");
        p.desk.enroll(&p.workspace, p.relay.own(), true);
        let live = p.desk.activate(&p.workspace, &p.relay);
        assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");
        p.desk.synced(&p.workspace);
    }
}

/// A backup can hold a change half done that is long finished here. Neither
/// side may take that for a change that is still going on, or for the one that
/// waits here.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_backup_from_the_middle_of_a_change_is_recognised() {
    for waiting in [None, Some(false), Some(true)] {
        let mut p = Pair::new();
        p.relay
            .way
            .set(|op| if op == "stage" { enough() } else { Act::Pass });
        let (_, key) = p.desk.rekey(&p.workspace, json!("rotateKit"));
        let copy = p.relay.backup();
        p.relay.way.clear();
        assert_eq!(
            p.with_key("finish", &key)["result"]["publishedGeneration"],
            3
        );
        p.laptop.synced(&p.workspace);
        if let Some(stopped) = waiting {
            p.remove_unheard(stopped);
        }
        p.relay.lose_data(Some(copy));

        let older = json!({"error":"continuity"});
        assert_eq!(p.desk.sync(&p.workspace), older, "{waiting:?}");
        assert_eq!(p.laptop.sync(&p.workspace), older);
        if let Some(stopped) = waiting {
            p.removal_waits(stopped);
        } else {
            assert_eq!(p.remove(|_| YES), older);
        }
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["result"]["retired"], true, "{off}");
    }
}

/// A server can lose a change it had, or one that waits here for the file of a
/// new key. Nothing that the owner sends or brings can finish it there, so every
/// run says what is wrong, also one that nobody watches.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_change_goes_with_the_data_of_its_server() {
    for (last, rotate, older) in [
        ("stage", false, true),
        ("stage", true, true),
        ("transition", true, true),
        ("transition", true, false),
    ] {
        let mut p = Pair::new();
        let copy = p.relay.backup();
        issue(&mut p.desk.open(&p.workspace), "After the backup");
        p.desk.synced(&p.workspace);
        p.relay
            .way
            .set(move |op| if op == last { enough() } else { Act::Pass });
        if rotate {
            p.desk.rekey(&p.workspace, json!("rotateKit"));
        } else {
            p.remove(|_| YES);
        }
        p.relay.way.clear();
        let before = p.status();
        assert_eq!(before["checkpointPending"], true);
        assert_eq!(before["rotationPending"], rotate);
        if rotate {
            // All is well there, so only the file is missing.
            let run = p.desk.sync(&p.workspace);
            assert_eq!(run["result"]["progress"]["state"], "unfinished", "{run}");
        }
        p.relay.lose_data(older.then_some(copy));

        let lost = json!({"error":if older { "continuity" } else { "revoked" }});
        assert_eq!(p.desk.sync(&p.workspace), lost, "{last} {rotate}");
        // Nobody has to look for a file that can't help.
        let finish = p.desk.quiet(&p.workspace, json!("finish"));
        assert_eq!(finish, lost, "{last} {rotate}");
        assert_eq!(p.status()["change"], before["change"]);
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["result"]["retired"], true, "{off}");
    }
}

/// A server from before it said what its frames follow has lost nothing.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_earlier_version_of_the_server_is_no_backup() {
    let mut p = Pair::new();
    let theirs = p.write_on_laptop("Written on the laptop");
    p.laptop.synced(&p.workspace);
    p.relay.way.once("read", Act::Older);
    let refused = p.desk.sync(&p.workspace);
    assert_eq!(refused, json!({"error":"incompatible"}));
    p.desk.synced(&p.workspace);
    assert!(p.on_desk(&theirs));
}

/// A server takes no change while it still holds the copy before the present
/// one, and a backup can bring that back. A change that waits goes on all the
/// same, and so does taking it back.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_waiting_change_goes_on_with_a_backup() {
    for stopped in [false, true] {
        let mut p = Pair::new();
        let copy = p.relay.backup();
        p.remove_unheard(stopped);
        p.relay.lose_data(Some(copy));
        p.desk.synced(&p.workspace);
        let status = p.status();
        assert_eq!(status["checkpointPending"], false);
        assert_eq!(members(&status), if stopped { 2 } else { 1 });
    }
}

/// Connecting again asks for proof of this device's place. A change the server
/// has and hasn't finished yet isn't lost data.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn connecting_again_tells_a_waiting_change_from_a_backup() {
    let mut p = Pair::new();
    let before = p.relay.backup();
    p.desk.rekey(&p.workspace, json!("rotateKit"));
    p.relay
        .way
        .set(|op| if op == "publish" { enough() } else { Act::Pass });
    p.remove(|_| YES);
    p.relay.way.clear();
    let now = p.relay.backup();
    p.desk.quiet(&p.workspace, json!("signOut"));
    p.relay.lose_data(Some(before));
    let older = p.desk.quiet(&p.workspace, json!("relink"));
    assert_eq!(older, json!({"error":"continuity"}));
    p.relay.lose_data(Some(now));
    let linked = p.desk.quiet(&p.workspace, json!("relink"));
    assert_eq!(linked["result"]["unlinked"], false, "{linked}");
    p.desk.synced(&p.workspace);
    assert_eq!(members(&p.status()), 1);
}

/// What a device sent is gone, and others have written in its place since.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_device_notices_that_what_it_sent_is_gone() {
    let mut p = Pair::new();
    let copy = p.relay.backup();
    let lost = p.write_on_laptop("Sent, and then gone");
    p.laptop.synced(&p.workspace);
    p.relay.lose_data(Some(copy));
    let older = json!({"error":"continuity"});
    for title in ["Instead of it", "Behind it", "And more"] {
        assert_eq!(p.laptop.sync(&p.workspace), older, "{title}");
        issue(&mut p.desk.open(&p.workspace), title);
        p.desk.synced(&p.workspace);
    }
    assert_eq!(p.laptop.sync(&p.workspace), older);
    // A new copy doesn't have it either.
    p.desk.rekey(&p.workspace, json!("rotateKit"));
    assert_eq!(p.laptop.sync(&p.workspace), older);
    get(&mut p.laptop.open(&p.workspace), &lost);
}

/// A file that vouches for a newer copy than the server has refuses that one.
/// An earlier file of the same key opens it, if the person wants that.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_kit_refuses_an_older_copy_than_it_knows() {
    let mut p = Pair::new();
    let copy = p.relay.backup();
    p.remove(|_| YES);
    let scope = p.desk.scope(&p.workspace);
    let mut newer = vec![];
    p.desk
        .run(&scope, None, json!("updateKit"), |ask| match ask {
            Ask::Kit(false) => p.kit.clone(),
            Ask::Save(bytes) => {
                newer.clone_from(&bytes);
                bytes
            }
            other => panic!("{other:?}"),
        });
    p.relay.lose_data(Some(copy));
    let (refused, ..) = App::new().look_for(&p.relay, &newer);
    assert_eq!(refused, json!({"error":"continuity"}));
    App::new().recover(&p.relay, &p.kit);
}

/// The first copy was only on its way there when the backup was made.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn sync_ends_with_the_oldest_backup_too() {
    let mut relay = Operator::start();
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.enroll(&workspace, relay.own(), false);
    relay
        .way
        .set(|op| if op == "stage" { enough() } else { Act::Pass });
    assert_eq!(desk.activate(&workspace, &relay)["error"], "throttled");
    let copy = relay.backup();
    relay.way.clear();
    desk.quiet(&workspace, json!("activate"));
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (None, "Someone else"),
        (false, People::Agree),
    );
    laptop.adopt(&done.slot, &done.guest["result"]["joined"]);
    relay.lose_data(Some(copy));
    let off = desk.quiet(&workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    assert_eq!(laptop.sync(&workspace), json!({"error":"revoked"}));
}
