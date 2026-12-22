//! Emptying Trash for a whole group, and what a cut means for edits that were
//! written before anyone heard of it.
use super::{
    cuts::{Two, two},
    *,
};
use wire::{SKEW, Skew};

const DAY: u64 = 86400;

/// How far the server's clock is off until this goes.
struct Server24(());
fn server_says(skew: Skew) -> Server24 {
    SKEW.set(skew);
    Server24(())
}
impl Drop for Server24 {
    fn drop(&mut self) {
        SKEW.set(Skew::Ahead(0));
    }
}
fn life(w: &mut Workspace, issue: &str, action: &str) -> Result<()> {
    let seen = w.query(
        "issue.deletePreview",
        &json!({"issue":issue,"action":action}),
        &|| false,
    )?;
    let now = get(w, issue)?;
    w.call(
        &format!("issue.{action}"),
        &json!({
            "incarnation":w.incarnation(),"op":id(),"issue":issue,
            "expected":now["revision"],"observed":now["observed"],
            "viewSequence":seen["viewSequence"],"scopeDigest":seen["scopeDigest"]
        }),
        &|| false,
    )?;
    Ok(())
}
fn comment(w: &mut Workspace, issue: &str, body: &str) -> Result<()> {
    let seen = get(w, issue)?;
    w.call(
        "comment.create",
        &json!({"incarnation":w.incarnation(),"issue":issue,"op":id(),"comment":id(),"body":body,"expected":seen["revision"]}),
        &|| false,
    )?;
    Ok(())
}
impl Two {
    fn owner_at(&mut self, seconds: u64) -> Result<bool> {
        match self
            .owner
            .sync(&mut self.a, &self.relay, seconds, false, &|| false)?
        {
            Outcome::Current {
                owner_cut_requested,
                ..
            } => Ok(owner_cut_requested),
            other => panic!("{other:?}"),
        }
    }
    fn guest_at(&mut self, seconds: u64) -> Result<Outcome> {
        self.guest
            .sync(&mut self.b, &self.relay, seconds, false, &|| false)
    }
    fn cut(&mut self, seconds: u64) -> Result<u32> {
        self.owner
            .prepare(&mut self.a, &self.relay, Change::Refresh, seconds, false)?;
        self.owner
            .publish(&mut self.a, &self.relay, seconds, None, None, &|| false)?;
        Ok(self.owner.status(&self.a)?.published_generation)
    }
}

/// Neither this computer nor the server can empty Trash by itself.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn both_clocks_have_to_agree_before_trash_is_emptied() -> Result<()> {
    let mut t = two()?;
    let issue = new(&mut t.a, "Still wanted")?;
    t.owner_at(1000)?;
    life(&mut t.a, &issue, "delete")?;
    t.owner_at(1000)?;
    let year = 365 * DAY;
    for (local, server) in [
        // This Mac thinks it is next year, then the server does.
        (1000 + year, Skew::Ahead(-(year as i64))),
        (1000 + 29 * DAY, Skew::Ahead(year as i64)),
        // A server that says no time at all confirms nothing.
        (1000 + year, Skew::None),
    ] {
        let _clock = server_says(server);
        t.cut(local)?;
        assert_eq!(get(&mut t.a, &issue)?["life"], "deleted");
    }
    // The copy everyone else starts from still holds it, and the wait goes on
    // from the day it was deleted.
    let g = t.owner.status(&t.a)?.published_generation;
    t.guest.adopt(&mut t.b, &t.relay, g, false, &|| false)?;
    assert_eq!(get(&mut t.b, &issue)?["life"], "deleted");
    t.cut(1000 + 30 * DAY)?;
    assert!(get(&mut t.a, &issue).is_err());
    t.owner.verify_accepted(&t.a)?;
    a_verifies(&mut t.a)
}
fn a_verifies(w: &mut Workspace) -> Result<()> {
    w.verify()?;
    Ok(())
}

/// A real server says the time with every answer.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn the_server_dates_its_answers() -> Result<()> {
    let _clock = server_says(Skew::Real);
    let dir = tempfile::tempdir().unwrap();
    let (_server, relay) = Server::start(dir.path());
    assert_eq!(relay.clock(5).server, None);
    relay.verify()?;
    let real = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs();
    let heard = relay.clock(5);
    assert_eq!(heard.local, 5);
    assert!(heard.server.unwrap().abs_diff(real) <= 2);
    Ok(())
}

/// Every cut makes the others take a step, so one a month does for the copy
/// and for Trash, and never one that would change nothing.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_unasked_copy_comes_once_a_month_and_only_with_a_reason() -> Result<()> {
    let mut t = two()?;
    let asks = |t: &mut Two, seconds| {
        let record = t.owner.load(&t.a)?;
        record.monthly(&t.a, t.relay.clock(seconds))
    };
    // The copy from adding the member is dated 15.
    let start = 15 + 30 * DAY;
    assert!(!asks(&mut t, start * 3)?, "nothing has changed since");
    let issue = new(&mut t.a, "Short-lived")?;
    life(&mut t.a, &issue, "delete")?;
    assert!(!t.owner_at(start - 1)?);
    assert!(t.owner_at(start)?);
    t.cut(start)?;
    assert!(!t.owner_at(start + 1)?);

    // Trash is due a month after the deletion was dated. There is nothing
    // else to send, and once it is empty nothing is due again.
    assert!(!asks(&mut t, start + 30 * DAY - 1)?);
    assert!(t.owner_at(start + 30 * DAY)?);
    t.cut(start + 30 * DAY)?;
    assert!(get(&mut t.a, &issue).is_err());
    for later in [0, 1, 30, 90, 900] {
        assert!(!asks(&mut t, start + (30 + later) * DAY)?, "{later}");
    }

    // A clock that ran a year ahead once must not hold the copies back for a
    // year. It must not ask for another one at every turn either.
    let now = start + 1000 * DAY;
    new(&mut t.a, "Another")?;
    t.owner_at(now)?;
    t.cut(now + 365 * DAY)?;
    new(&mut t.a, "One more")?;
    assert!(t.owner_at(now + 1)?);
    t.cut(now + 1)?;
    new(&mut t.a, "And another")?;
    assert!(!t.owner_at(now + 2)?);
    Ok(())
}

/// Someone was offline while an issue was deleted, waited for and removed for
/// good. What they wrote about it stays with them, and the rest still syncs.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_edit_of_an_emptied_issue_never_blocks_the_others() -> Result<()> {
    let mut t = two()?;
    let gone = new(&mut t.a, "Deleted meanwhile")?;
    let kept = new(&mut t.a, "Still there")?;
    t.owner_at(1000)?;
    t.guest_at(1000)?;
    edit(&mut t.b, &gone, "Edited offline")?;
    comment(&mut t.b, &gone, "Said offline")?;
    edit(&mut t.b, &kept, "Also edited offline")?;
    // One upload was prepared before the connection went.
    let mut r = t.guest.load(&t.b)?;
    r.reserve(&t.b.sync_outbox()?)?;
    t.guest.flush(&mut t.b, &mut r)?;
    let other = new(&mut t.b, "New offline")?;

    life(&mut t.a, &gone, "delete")?;
    t.owner_at(1000)?;
    let g = t.cut(1000 + 30 * DAY)?;
    assert_eq!(
        t.guest_at(1000 + 31 * DAY)?,
        Outcome::Checkpoint { generation: g }
    );
    let seen = std::cell::Cell::new(None);
    t.guest
        .adopt_checked(&mut t.b, &t.relay, g, &|| false, |review| {
            seen.set(Some((review.unsent, review.acknowledged)));
            Ok(())
        })?;
    assert_eq!(seen.get(), Some((2, 0)), "only what can still go out");
    assert!(get(&mut t.b, &gone).is_err());
    let texts = t.b.kept(&json!({"incarnation":t.b.incarnation()}))?;
    let texts = texts["items"].as_array().unwrap();
    assert!(texts.iter().all(|item| item["issue"] == gone.as_str()));
    let all = texts.iter().map(Value::to_string).collect::<String>();
    assert!(all.contains("Edited offline") && all.contains("Said offline"));

    t.guest_at(1000 + 31 * DAY)?;
    assert_eq!(t.b.sync_pending()?, 0);
    t.owner_at(1000 + 31 * DAY)?;
    assert_eq!(get(&mut t.a, &kept)?["title"], "Also edited offline");
    assert_eq!(get(&mut t.a, &other)?["title"], "New offline");
    assert!(t.a.kept(&json!({"incarnation":t.a.incarnation()}))?["items"] == json!([]));
    t.owner.verify_accepted(&t.a)?;
    t.guest.verify_accepted(&t.b)?;
    a_verifies(&mut t.a)?;
    a_verifies(&mut t.b)
}

/// Someone restores an issue with its sub-issue and goes offline before that
/// is sent. An edit nobody had seen kept the issue itself, while the sub-issue
/// is gone by now. The rest of the restore still goes out, so nothing is
/// refused, and yet the text of the sub-issue must not go without a word.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_restore_that_loses_a_part_keeps_its_text() -> Result<()> {
    let mut t = two()?;
    let parent = new(&mut t.a, "Parent")?;
    let child = new(&mut t.a, "Child")?;
    let row = get(&mut t.a, &child)?;
    t.a.call(
        "plan.move",
        &json!({"incarnation":t.a.incarnation(),"op":id(),"issue":child,"parent":parent,"rank":"0",
            "expected":row["revision"],"viewSequence":t.a.sync_head()?.to_string()}),
        &|| false,
    )?;
    t.owner_at(1000)?;
    t.guest_at(1000)?;
    edit(&mut t.b, &parent, "Edited offline")?;
    life(&mut t.a, &parent, "delete")?;
    t.owner_at(1000)?;
    t.guest_at(1001)?;
    life(&mut t.b, &parent, "restore")?;
    for issue in [&parent, &child] {
        assert_eq!(get(&mut t.b, issue)?["life"], "live");
    }
    t.owner_at(1001)?;
    let g = t.cut(1000 + 31 * DAY)?;
    assert!(get(&mut t.a, &child).is_err());

    t.guest_at(1000 + 32 * DAY)?;
    t.guest.adopt(&mut t.b, &t.relay, g, true, &|| false)?;
    assert_eq!(get(&mut t.b, &parent)?["title"], "Edited offline");
    assert!(get(&mut t.b, &child).is_err());
    let texts = t.b.kept(&json!({"incarnation":t.b.incarnation()}))?;
    let texts = texts["items"].as_array().unwrap();
    assert_eq!(texts.len(), 1);
    assert_eq!(
        (&texts[0]["issue"], &texts[0]["title"]),
        (&json!(child), &json!("Child"))
    );

    t.guest_at(1000 + 32 * DAY)?;
    assert_eq!(t.b.sync_pending()?, 0);
    t.owner_at(1000 + 32 * DAY)?;
    assert_eq!(get(&mut t.a, &parent)?["life"], "live");
    t.owner.verify_accepted(&t.a)?;
    t.guest.verify_accepted(&t.b)?;
    a_verifies(&mut t.a)?;
    a_verifies(&mut t.b)
}

/// The owner vouches for the date of a copy, so only the owner's own clock can
/// set it. What the server says about the time would let it pass off an old
/// copy as a new one.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn the_server_never_dates_what_the_owner_signs() -> Result<()> {
    let mut t = two()?;
    let year = 365 * DAY;
    let now = 10 * year;
    for (day, far) in [(0, year as i64), (1, -(year as i64))] {
        let _clock = server_says(Skew::Ahead(far));
        let now = now + day * DAY;
        t.owner
            .prepare(&mut t.a, &t.relay, Change::Refresh, now, false)?;
        let receipt = (t.owner).publish(&mut t.a, &t.relay, now, None, None, &|| false)?;
        t.kit.advance(&receipt)?;
        assert_eq!(t.owner.status(&t.a)?.published_seconds, Some(now));
        let ticket = t.server.ticket("recovery", &t.kit.handle());
        assert_eq!(
            t.kit.retrieve_view(&t.relay, &ticket, &|| false)?.seconds,
            now
        );
        // Nor does it decide when the next one is due.
        new(&mut t.a, "Later")?;
        assert!(!t.owner_at(now + 60)?);
    }
    Ok(())
}

/// The value an offline edit replaced was replaced by someone else as well,
/// and a cut has forgotten how. Both values stand, on every device.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_offline_edit_of_a_replaced_value_crosses_any_cut() -> Result<()> {
    let mut t = two()?;
    let issue = new(&mut t.a, "First")?;
    t.owner_at(1000)?;
    t.guest_at(1000)?;
    edit(&mut t.b, &issue, "Offline")?;
    edit(&mut t.a, &issue, "Second")?;
    t.owner_at(1001)?;
    edit(&mut t.a, &issue, "Third")?;
    // The owner's own edit waits too, on top of what the cut leaves out.
    let mut last = 0;
    for seconds in [1002, 1003] {
        last = t.cut(seconds)?;
    }
    assert_eq!(t.guest_at(1004)?, Outcome::Checkpoint { generation: last });
    t.guest.adopt(&mut t.b, &t.relay, last, true, &|| false)?;
    t.guest_at(1005)?;
    assert_eq!(t.b.sync_pending()?, 0);
    t.owner_at(1006)?;
    t.guest_at(1007)?;
    let (here, there) = (get(&mut t.a, &issue)?, get(&mut t.b, &issue)?);
    assert_eq!(here["observed"]["title"], there["observed"]["title"]);
    assert_eq!(here["alternateCounts"]["title"], 1);
    for w in [&mut t.a, &mut t.b] {
        let p = json!({"issue":issue,"field":"title","revision":get(w, &issue)?["revision"]});
        let all = w.query("issue.alternatives", &p, &|| false)?.to_string();
        assert!(all.contains("Offline") && all.contains("Third") && !all.contains("Second"));
        w.verify()?;
    }
    t.owner.verify_accepted(&t.a)?;
    t.guest.verify_accepted(&t.b)
}
