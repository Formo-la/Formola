//! Changes to the group that other edits overtake, that a person takes back,
//! or that stop halfway.
use super::*;
use std::cell::{Cell, RefCell};

/// An owner and one member on their own server.
pub(super) struct Two {
    pub server: Server,
    pub relay: Relay,
    pub kit: RecoveryKit,
    pub a: Workspace,
    pub owner: Device,
    pub b: Workspace,
    pub guest: Device,
    pub dir: tempfile::TempDir,
}
pub(super) fn two() -> Result<Two> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let (enroll, mut kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, 10, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, 15, None, None, &|| false)?)?;
    let (guest, b) = join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    Ok(Two {
        server,
        relay,
        kit,
        a,
        owner,
        b,
        guest,
        dir,
    })
}
/// Decide on a change and store it, as if the server's two minutes without
/// other writers were over before anything else happened.
fn overtaken(
    (owner, w): (&mut Device, &mut Workspace),
    relay: &Relay,
    change: Change,
    seconds: u64,
    rotate: bool,
) -> Result<Option<RecoveryKit>> {
    let mut r = owner.load(w)?;
    let g = json!({"gen":r.at.r#gen});
    while relay
        .send(&r.access, "cleanup", g.clone(), &[], None)?
        .cleanup
    {}
    let overlay = w.sync_pending()? > 0;
    checkpoint::propose(&mut r, Some(w), change, relay.clock(seconds), overlay)?;
    let kit = rotate.then(|| r.rotate()).transpose()?;
    owner.flush(w, &mut r)?;
    Ok(kit)
}
fn removes(d: &mut Device, w: &Workspace, device: &str) -> Result<bool> {
    let change = d.status(w)?.change;
    Ok(matches!(change, Some(RosterChange::Removes(out)) if out.iter().any(|m| m.device == device)))
}

/// What the owner decided is still done, behind everything that was written in
/// the meantime, and with the very key the person has already saved.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_removal_with_a_new_key_outlives_the_edits_that_overtake_it() -> Result<()> {
    let Two {
        server,
        relay,
        kit: old,
        mut a,
        mut owner,
        mut b,
        mut guest,
        dir: _dir,
    } = two()?;
    let device = b.device().to_owned();
    let change = Change::Remove(vec![device.clone()]);
    let new_key = overtaken((&mut owner, &mut a), &relay, change, 20, true)?.unwrap();
    let saved = new_key.export()?;
    let mut owner = Device::resume(&a, owner.into_protector())?;
    let mut theirs = vec![new(&mut b, "Before the owner is back")?];
    current(&mut guest, &mut b, &relay)?;
    assert!(removes(&mut owner, &a, &device)?);
    let status = owner.status(&a)?;
    assert!(status.checkpoint_pending && status.rotation_pending);
    // The copy will need the new key, so nothing happens without its file.
    assert_eq!(
        owner.publish(&mut a, &relay, 30, None, None, &|| false),
        Err(Error::Review)
    );

    // Someone writes at every turn: while the owner asks for the position,
    // reads what came before and holds the others back.
    let writer = RefCell::new((&mut guest, &mut b, &mut theirs));
    let turns = Cell::new(0);
    let receipt = owner.publish(&mut a, &relay, 30, None, Some(&saved), &|| {
        turns.set(turns.get() + 1);
        if turns.get() == 3 {
            let (guest, b, theirs) = &mut *writer.borrow_mut();
            theirs.push(new(b, "While the owner reads").unwrap());
            current(guest, b, &relay).unwrap();
        }
        false
    })?;
    assert!(turns.get() > 4);
    let status = owner.status(&a)?;
    assert_eq!(status.members.len(), 1);
    assert!(status.change.is_none() && !status.checkpoint_pending && !status.rotation_pending);
    for issue in &theirs {
        assert!(get(&mut a, issue)?["title"].is_string());
    }
    new(&mut b, "After the removal")?;
    assert_eq!(
        guest.sync(&mut b, &relay, 30, false, &|| false),
        Err(Error::Revoked)
    );

    // The file from before the edits opens the copy that holds them.
    let mut kit = RecoveryKit::import(&saved)?;
    kit.advance(&receipt)?;
    let ticket = server.ticket("recovery", &kit.handle());
    let mut copy = kit
        .retrieve_view(&relay, &ticket, &|| false)?
        .fork(&_dir.path().join("fork.db"), |_| Ok(()))?;
    assert_eq!(
        get(&mut copy, &theirs[1])?["title"],
        "While the owner reads"
    );
    assert!(old.retrieve_view(&relay, &ticket, &|| false).is_err());
    current(&mut owner, &mut a, &relay)?;
    owner.verify_accepted(&a)?;
    a.verify()?;
    Ok(())
}

/// Whoever goes, goes with every device in one step. None of them is left to
/// read a copy that was made to shut the others out.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn two_devices_leave_in_one_change() -> Result<()> {
    let mut t = two()?;
    let (admit, join) = confirm(&mut t.owner, &t.a, &t.kit.handle(), &t.relay)?;
    (t.owner).prepare(&mut t.a, &t.relay, admit.into(), 15, false)?;
    (t.owner).publish(&mut t.a, &t.relay, 15, None, None, &|| false)?;
    let path = t.dir.path().join("c.db");
    let (mut third, mut c) = join.install(&path, &t.relay, |_| Ok(guard()), &|| false)?;
    t.guest.adopt(&mut t.b, &t.relay, 3, false, &|| false)?;
    let both = vec![t.b.device().to_owned(), c.device().to_owned()];

    // Nobody goes twice, or without being here, and never the owner.
    let own = t.a.device().to_owned();
    for wrong in [
        vec![],
        vec![id()],
        vec![both[0].clone(); 2],
        vec![own, both[0].clone()],
    ] {
        let change = Change::Remove(wrong);
        let done = t.owner.prepare(&mut t.a, &t.relay, change, 20, false);
        assert_eq!(done.err(), Some(Error::Invalid));
        assert!(!t.owner.status(&t.a)?.checkpoint_pending);
    }
    let change = Change::Remove(both.clone());
    let key = overtaken((&mut t.owner, &mut t.a), &t.relay, change, 20, true)?.unwrap();
    let last = new(&mut c, "From one of them, in between")?;
    current(&mut third, &mut c, &t.relay)?;
    for device in &both {
        assert!(removes(&mut t.owner, &t.a, device)?);
    }
    (t.owner).publish(&mut t.a, &t.relay, 30, None, Some(&key.export()?), &|| {
        false
    })?;
    let status = t.owner.status(&t.a)?;
    assert_eq!((status.members.len(), status.published_generation), (1, 4));
    assert_eq!(status.key_version, Some(2));
    assert!(get(&mut t.a, &last).is_ok());
    for (device, w) in [(&mut t.guest, &mut t.b), (&mut third, &mut c)] {
        new(w, "After the removal")?;
        let refused = device.sync(w, &t.relay, 30, false, &|| false);
        assert_eq!(refused, Err(Error::Revoked));
    }
    current(&mut t.owner, &mut t.a, &t.relay)?;
    t.owner.verify_accepted(&t.a)?;
    t.a.verify()?;
    Ok(())
}

/// A removal is still owed when the owner's device goes offline between
/// reading the others' edits and making the cut again.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_owed_removal_survives_a_stop_at_every_turn() -> Result<()> {
    let mut t = two()?;
    let device = t.b.device().to_owned();
    let change = Change::Remove(vec![device.clone()]);
    let key = overtaken((&mut t.owner, &mut t.a), &t.relay, change, 20, true)?.unwrap();
    let saved = key.export()?;
    for title in ["One", "Two", "Three"] {
        new(&mut t.b, title)?;
        current(&mut t.guest, &mut t.b, &t.relay)?;
    }
    // Allow one more turn each time. Every stop leaves something to go on with.
    let mut last = 1;
    let receipt = loop {
        let turns = Cell::new(0);
        let done = t
            .owner
            .publish(&mut t.a, &t.relay, 30, None, Some(&saved), &|| {
                turns.set(turns.get() + 1);
                turns.get() > last
            });
        t.owner = Device::resume(&t.a, t.owner.into_protector())?;
        t.owner.verify_accepted(&t.a)?;
        match done {
            Ok(receipt) => break receipt,
            Err(Error::Cancelled) => {}
            Err(other) => return Err(other),
        }
        assert!(removes(&mut t.owner, &t.a, &device)?, "{last}");
        assert!(t.owner.status(&t.a)?.rotation_pending);
        last += 1;
        assert!(last < 40);
    };
    RecoveryKit::import(&saved)?.advance(&receipt)?;
    assert_eq!(t.owner.status(&t.a)?.members.len(), 1);
    assert_eq!(
        t.a.query("issue.list", &json!({"limit":10}), &|| false)?["items"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
    Ok(())
}

/// Nobody is owed a plain new copy or a device that was approved for another
/// place. Both give way to an edit that got there first.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_overtaken_addition_or_plain_copy_is_taken_back() -> Result<()> {
    let mut t = two()?;
    let (admit, mut join) = confirm(&mut t.owner, &t.a, &t.kit.handle(), &t.relay)?;
    let third = admit.hello.device.clone();
    for change in [Some(admit), None] {
        let adds = change.is_some();
        let change = change.map_or(Change::Refresh, Into::into);
        overtaken((&mut t.owner, &mut t.a), &t.relay, change, 20, false)?;
        let named = t.owner.status(&t.a)?.change;
        assert_eq!(
            adds,
            matches!(named, Some(RosterChange::Adds(m)) if m.device == third)
        );
        let issue = new(&mut t.b, "First")?;
        current(&mut t.guest, &mut t.b, &t.relay)?;
        assert_eq!(
            t.owner
                .publish(&mut t.a, &t.relay, 30, None, None, &|| false),
            Err(Error::Conflict)
        );
        let status = t.owner.status(&t.a)?;
        assert!(!status.checkpoint_pending && status.change.is_none());
        assert_eq!((status.members.len(), status.published_generation), (2, 2));
        current(&mut t.owner, &mut t.a, &t.relay)?;
        assert_eq!(get(&mut t.a, &issue)?["title"], "First");
    }
    assert_eq!(join.fetch(&t.relay, &|| false), Err(Error::Revoked));
    // The handshake positions those cuts used up do not stop a later one.
    t.owner
        .prepare(&mut t.a, &t.relay, Change::Refresh, 30, false)?;
    t.owner
        .publish(&mut t.a, &t.relay, 30, None, None, &|| false)?;
    t.guest.adopt(&mut t.b, &t.relay, 3, false, &|| false)?;
    current(&mut t.guest, &mut t.b, &t.relay)
}

/// Stop takes a change back until the server has it. From then on it can only
/// be completed, and until it is, everyone else is told to wait.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_person_can_take_a_change_back_until_the_server_has_it() -> Result<()> {
    let mut t = two()?;
    let device = t.b.device().to_owned();
    let remove = || Change::Remove(vec![device.clone()]);
    // Nothing is owed yet when the person stops before it is even stored.
    assert!(matches!(
        t.owner
            .prepare_checked(&mut t.a, &t.relay, remove(), 20, None, &|| false),
        Ok(())
    ));
    new(&mut t.b, "Held back")?;
    assert_eq!(
        t.guest.sync(&mut t.b, &t.relay, 21, false, &|| false)?,
        Outcome::Held
    );
    assert!(t.owner.withdraw(&mut t.a, &t.relay)?);
    assert!(t.owner.status(&t.a)?.change.is_none());
    assert!(t.owner.withdraw(&mut t.a, &t.relay)?, "nothing left to do");
    // The others need not sit out the two minutes.
    current(&mut t.guest, &mut t.b, &t.relay)?;
    current(&mut t.owner, &mut t.a, &t.relay)?;
    assert_eq!(t.owner.status(&t.a)?.members.len(), 2);

    // Stopped once the server has it: what is left is the upload.
    t.owner.prepare(&mut t.a, &t.relay, remove(), 30, false)?;
    let turns = Cell::new(0);
    assert_eq!(
        t.owner.publish(&mut t.a, &t.relay, 30, None, None, &|| {
            turns.set(turns.get() + 1);
            turns.get() > 2
        }),
        Err(Error::Cancelled)
    );
    assert!(!t.owner.withdraw(&mut t.a, &t.relay)?);
    assert!(removes(&mut t.owner, &t.a, &device)?);
    assert_eq!(
        t.guest.sync(&mut t.b, &t.relay, 31, false, &|| false),
        Err(Error::Revoked)
    );
    t.owner
        .publish(&mut t.a, &t.relay, 30, None, None, &|| false)?;
    assert_eq!(t.owner.status(&t.a)?.members.len(), 1);
    t.owner.verify_accepted(&t.a)
}

/// The new device waits ten minutes. A copy made for it later would only cost
/// everyone else a step, so the owner's device lets go of it by itself.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_addition_nobody_waits_for_any_more_is_dropped() -> Result<()> {
    let mut t = two()?;
    for (late, goes_on) in [(600, false), (599, true)] {
        let (admit, mut join) = confirm(&mut t.owner, &t.a, &t.kit.handle(), &t.relay)?;
        t.owner
            .prepare(&mut t.a, &t.relay, admit.into(), 20, false)?;
        // It is this computer that counts them. The server may say anything.
        let far = if goes_on { 86400 } else { -86400 };
        wire::SKEW.set(wire::Skew::Ahead(far));
        let done = (t.owner).publish(&mut t.a, &t.relay, 20 + late, None, None, &|| false);
        wire::SKEW.set(wire::Skew::Ahead(0));
        if goes_on {
            done?;
            join.fetch(&t.relay, &|| false)?;
            assert_eq!(t.owner.status(&t.a)?.members.len(), 3);
        } else {
            assert_eq!(done, Err(Error::Expired));
            assert_eq!(join.fetch(&t.relay, &|| false), Err(Error::Revoked));
            let status = t.owner.status(&t.a)?;
            assert!(!status.checkpoint_pending && status.members.len() == 2);
            // Nobody has to wait for the place to be free again.
            new(&mut t.b, "At once")?;
            current(&mut t.guest, &mut t.b, &t.relay)?;
            current(&mut t.owner, &mut t.a, &t.relay)?;
        }
    }
    Ok(())
}

/// Two devices that write at the same moment both get everything across.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_append_someone_else_overtook_is_sent_behind_it() -> Result<()> {
    let mut t = two()?;
    let mine = new(&mut t.a, "Mine")?;
    let theirs = RefCell::new(Vec::new());
    let writer = RefCell::new((&mut t.guest, &mut t.b));
    let turns = Cell::new(0);
    // Turn three comes after this device has read up to the end.
    let done = t.owner.sync(&mut t.a, &t.relay, 20, false, &|| {
        turns.set(turns.get() + 1);
        if (3..6).contains(&turns.get()) {
            let (guest, b) = &mut *writer.borrow_mut();
            theirs.borrow_mut().push(new(b, "Theirs").unwrap());
            current(guest, b, &t.relay).unwrap();
        }
        false
    })?;
    assert!(matches!(done, Outcome::Current { .. }), "{done:?}");
    assert_eq!(t.a.sync_pending()?, 0);
    for issue in theirs.take() {
        assert_eq!(get(&mut t.a, &issue)?["title"], "Theirs");
    }
    current(&mut t.guest, &mut t.b, &t.relay)?;
    assert_eq!(get(&mut t.b, &mine)?["title"], "Mine");
    t.owner.verify_accepted(&t.a)
}

/// A copy that stopped halfway goes on where it stopped.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_interrupted_upload_sends_no_page_twice() -> Result<()> {
    let mut t = two()?;
    for _ in 0..12 {
        for _ in 0..12 {
            let body = hex::encode(random::<4096>()?);
            t.a.call(
                "issue.create",
                &json!({"incarnation":t.a.incarnation(),"op":id(),"issue":id(),"fields":{"title":"Large","body":body}}),
                &|| false,
            )?;
        }
        current(&mut t.owner, &mut t.a, &t.relay)?;
    }
    t.owner
        .prepare(&mut t.a, &t.relay, Change::Refresh, 40, false)?;
    let sent = || wire::TRAFFIC.get()[0];
    wire::TRAFFIC.set([0; 4]);
    assert_eq!(
        t.owner.publish(&mut t.a, &t.relay, 30, None, None, &|| {
            sent() > PAGE / 2
        }),
        Err(Error::Cancelled)
    );
    let first = sent();
    let mut owner = Device::resume(&t.a, t.owner.into_protector())?;
    wire::TRAFFIC.set([0; 4]);
    t.kit
        .advance(&owner.publish(&mut t.a, &t.relay, 30, None, None, &|| false)?)?;
    let rest = sent();
    let total = {
        let r = owner.load(&t.a)?;
        assert_eq!((r.at.r#gen, r.at.head), (3, 0));
        wire::TRAFFIC.set([0; 4]);
        t.guest.adopt(&mut t.b, &t.relay, 3, false, &|| false)?;
        wire::TRAFFIC.get()[1]
    };
    assert!(first > PAGE / 2 && rest > 0);
    // The one other message is the change itself, a few kilobytes at most.
    assert!(
        (total..total + FRAME).contains(&(first + rest)),
        "{first} {rest} {total}"
    );
    current(&mut t.guest, &mut t.b, &t.relay)
}

/// A first set-up whose answer never came may still hold a place and a copy.
/// Starting over ends that one instead of leaving it behind for good.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn starting_over_ends_what_the_server_may_hold() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let (enroll, kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let first = enroll.handle();
    let ticket = server.ticket("ticket", &first);
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    // Nothing was asked of any server, so nothing has to be ended.
    owner.ended(&a)?;
    owner.abandon(&mut a, &Relay::loopback(9))?;
    assert!(!owner.status(&a)?.retired);

    let asked = Cell::new(false);
    assert_eq!(
        owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| {
            asked.replace(true)
        }),
        Err(Error::Cancelled)
    );
    let mut owner = Device::resume(&a, owner.into_protector())?;
    let restart = |a: &Workspace, owner: &mut Device| {
        Enrollment::prepare_with(
            a,
            &relay,
            20,
            Setup {
                previous: Some(owner),
                ..Setup::default()
            },
        )
    };
    assert!(matches!(restart(&a, &mut owner), Err(Error::Conflict)));
    // Without that server there is no telling, so the old place is kept.
    let handle = first.clone();
    let mut other = Relay::loopback(9);
    other.set_session(None);
    assert_eq!(owner.abandon(&mut a, &other), Err(Error::Unverified));
    assert_eq!(owner.status(&a)?.handle, handle);

    owner.abandon(&mut a, &relay)?;
    assert!(owner.status(&a)?.retired);
    let out = Command::new(&server.exe)
        .arg("purge")
        .arg(&server.db)
        .arg(&first)
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "a place that has ended can be emptied"
    );
    let (enroll, kit) = restart(&a, &mut owner)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    enroll.replace(&mut a, &kit.export()?, &mut owner)?;
    owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?;
    current(&mut owner, &mut a, &relay)
}
