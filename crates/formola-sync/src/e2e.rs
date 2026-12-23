//! Cross-package boundary exercises with disposable workspaces. Never contact a live relay.
use super::*;
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    process::{Child, Command},
    time::{Duration, Instant},
};
mod cuts;
mod trash;
fn guard() -> Box<dyn Protector> {
    Box::new(MemoryProtector::default())
}
fn team() -> Setup<'static> {
    Setup {
        team: true,
        ..Setup::default()
    }
}
fn new(w: &mut Workspace, title: &str) -> Result<String> {
    let issue = id();
    w.call(
        "issue.create",
        &json!({"incarnation":w.incarnation(),"op":id(),"issue":issue,"fields":{"title":title}}),
        &|| false,
    )?;
    Ok(issue)
}
fn get(w: &mut Workspace, issue: &str) -> Result<Value> {
    Ok(w.query("issue.get", &json!({"issue":issue}), &|| false)?)
}
fn edit(w: &mut Workspace, issue: &str, title: &str) -> Result<()> {
    let item = get(w, issue)?;
    w.call("issue.update",&json!({"incarnation":w.incarnation(),"op":id(),"issue":issue,"expected":item["revision"],"patch":{"title":title}}),&||false)?;
    Ok(())
}
fn confirm(
    d: &mut Device,
    w: &Workspace,
    handle: &str,
    relay: &Relay,
) -> Result<(Admission, Joiner)> {
    let mut owner = d.invite(w, None, "Guest")?;
    let mut left = d.mailbox(w, relay, &mut owner)?;
    let mut guest = Pairing::join(&owner.code(), relay, None)?;
    let mut right = guest.mailbox_join(relay, Some(handle))?;
    assert_eq!(left.advance(&mut owner), Err(Error::Waiting));
    agree((&mut left, &mut owner), (&mut right, &mut guest))?;
    Ok((owner.admission()?, guest.finish()?))
}
/// From first contact until both people have answered.
fn agree(
    (left, owner): (&mut Mailbox<'_>, &mut Pairing),
    (right, guest): (&mut Mailbox<'_>, &mut Pairing),
) -> Result<()> {
    for _ in 0..2 {
        right.advance(guest)?;
        left.advance(owner)?;
    }
    right.advance(guest)?;
    // Both people answer before either device hears about the other.
    owner.confirm(&guest.compare()?.words)?;
    guest.confirm(&owner.compare()?.words)?;
    assert!(!owner.agreed() && !guest.agreed());
    left.advance(owner)?;
    right.advance(guest)?;
    left.advance(owner)?;
    assert!(owner.agreed() && guest.agreed());
    Ok(())
}
/// Adding a device closes its channel, often before the owner's answer is read
/// there. Its own delivered answer is all that device still owed.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_device_is_added_even_when_its_channel_closes_first() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let (enroll, kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?;

    let mut invitation = owner.invite(&a, None, "Guest")?;
    let mut left = owner.mailbox(&a, &relay, &mut invitation)?;
    let mut guest = Pairing::join(&invitation.code(), &relay, None)?;
    let mut right = guest.mailbox_join(&relay, None)?;
    for _ in 0..2 {
        right.advance(&mut guest)?;
        left.advance(&mut invitation)?;
    }
    right.advance(&mut guest)?;
    guest.confirm(&invitation.compare()?.words)?;
    assert!(!guest.answered());
    right.advance(&mut guest)?;
    assert!(guest.answered() && !guest.agreed());

    invitation.confirm(&guest.compare()?.words)?;
    assert!(!invitation.agreed());
    left.advance(&mut invitation)?;
    owner.prepare(&mut a, &relay, invitation.admission()?.into(), 15, false)?;
    owner.publish(&mut a, &relay, 30, None, None, &|| false)?;
    assert_eq!(right.advance(&mut guest), Err(Error::Revoked));
    assert!(guest.answered() && !guest.agreed());
    let mut join = guest.finish()?;
    join.fetch(&relay, &|| false)?;
    let (_, b) = join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    assert_eq!(b.workspace(), a.workspace());
    assert_ne!(b.person(), a.person());
    Ok(())
}
#[test]
fn enrollment_kit_and_rollback_guard() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut w = Workspace::create(&path, "Synthetic")?;
    let relay = Relay::loopback(1234);
    let (prepare, kit) = Enrollment::prepare(&w, &relay, None, 10)?;
    let issue = new(&mut w, "changed after preparation")?;
    let untouched = std::rc::Rc::new(std::cell::Cell::new(1));
    let slot = Box::new(FailOne {
        root: guard(),
        countdown: untouched.clone(),
    });
    assert!(matches!(
        prepare.confirm(&mut w, &kit.export()?, slot),
        Err(Error::Conflict)
    ));
    assert_eq!(untouched.get(), 1);
    assert_eq!(w.sync_record()?.0, 0);
    let (prepare, kit) = Enrollment::prepare(&w, &relay, None, 11)?;
    let mut d = prepare.confirm(&mut w, &kit.export()?, guard())?;
    let (v, before) = w.sync_record()?;
    assert!(!before.windows(9).any(|w| w == b"Synthetic"));
    let mut r = d.load(&w)?;
    assert!(r.destination(&Relay::loopback(1235)).is_err());
    assert!(Device::resume(&w, guard()).is_err());
    edit(&mut w, &issue, "remains local")?;
    let queue = w.sync_outbox()?;
    assert_eq!(queue.len(), 1);
    r.reserve(&queue)?;
    device::IO.set((0, 0, 0));
    d.flush(&mut w, &mut r)?;
    assert_eq!(device::IO.get().0, 0);
    assert_eq!(device::IO.get().1, 0);
    let after = w.sync_record()?;
    assert_eq!(after.0, v + 1);
    let mut d = Device::resume(&w, d.into_protector())?;
    let resumed = d.load(&w)?;
    assert!(resumed.pending.unwrap().frames == r.pending.unwrap().frames);
    w.sync_cas(after.0, &before)?;
    assert!(matches!(d.load(&w), Err(Error::Continuity)));
    assert_eq!(get(&mut w, &issue)?["title"], "remains local");
    Ok(())
}

struct Server {
    child: Child,
    db: PathBuf,
    exe: PathBuf,
}
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
impl Server {
    fn start(dir: &Path) -> (Self, Relay) {
        let exe = PathBuf::from(
            std::env::var_os("FORMOLA_SELF_HOST")
                .expect("set FORMOLA_SELF_HOST to the freshly built local W9 binary"),
        );
        let db = dir.join("opaque.db");
        let addr = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap();
        let child = Command::new(&exe)
            .arg("serve")
            .arg(&db)
            .arg(addr.to_string())
            .spawn()
            .unwrap();
        let server = Self { child, db, exe };
        let start = Instant::now();
        while TcpStream::connect(addr).is_err() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
        (server, Relay::loopback(addr.port()))
    }
    fn ticket(&self, mode: &str, handle: &str) -> String {
        let out = Command::new(&self.exe)
            .arg(mode)
            .arg(&self.db)
            .arg(handle)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }
}
fn current(d: &mut Device, w: &mut Workspace, relay: &Relay) -> Result<()> {
    assert!(matches!(
        d.sync(w, relay, 30, false, &|| false)?,
        Outcome::Current { .. }
    ));
    Ok(())
}
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn loopback_replication() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, mut relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Private synthetic")?;
    let issue = new(&mut a, "Synthetic checkpoint text")?;
    let (enroll, mut kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    let mut owner = Device::resume(&a, owner.into_protector())?;
    let count = std::cell::Cell::new(0);
    let cancel = || {
        count.set(count.get() + 1);
        count.get() >= 3
    };
    assert_eq!(
        owner.publish(&mut a, &relay, 30, None, None, &cancel),
        Err(Error::Cancelled)
    );
    assert!(!owner.withdraw(&mut a, &relay)?, "the server has it");
    let mut owner = Device::resume(&a, owner.into_protector())?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    let (mut guest, mut b) =
        join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    assert_eq!(get(&mut b, &issue)?["title"], "Synthetic checkpoint text");
    edit(&mut a, &issue, "Owner candidate")?;
    guest.pause(&mut b, true)?;
    edit(&mut b, &issue, "Guest candidate")?;
    assert_eq!(
        guest.sync(&mut b, &relay, 20, false, &|| false),
        Err(Error::Paused)
    );
    guest.pause(&mut b, false)?;
    guest.sign_out(&mut b, &mut relay)?;
    assert!(guest.status(&b)?.unlinked);
    assert_eq!(
        guest.sync(&mut b, &relay, 22, true, &|| false),
        Err(Error::Authentication)
    );
    guest.relink(&mut b, &relay)?;
    // A colliding reservation cannot rewind the MLS application ratchet.
    let mut r = guest.load(&b)?;
    r.reserve(&b.sync_outbox()?)?;
    guest.flush(&mut b, &mut r)?;
    current(&mut owner, &mut a, &relay)?;
    current(&mut guest, &mut b, &relay)?;
    current(&mut owner, &mut a, &relay)?;
    let left = get(&mut a, &issue)?;
    let right = get(&mut b, &issue)?;
    assert_eq!(left["observed"]["title"], right["observed"]["title"]);
    assert_eq!(left["alternateCounts"]["title"], 1);
    // Prepare a cut whose hold on other writers has run out, then let the
    // member consume its predecessor.
    let mut r = owner.load(&a)?;
    checkpoint::propose(&mut r, Some(&a), Change::Refresh, relay.clock(25), false)?;
    owner.flush(&mut a, &mut r)?;
    let issue2 = new(&mut b, "Indivisible upload")?;
    let expected = get(&mut b, &issue2)?;
    b.call("comment.create",&json!({"incarnation":b.incarnation(),"issue":issue2,"op":id(),"comment":id(),"body":"Grouped action","expected":expected["revision"]}),&||false)?;
    // Force a three-frame packed append. A bad final frame must also
    // block the grouped command at the start of the same lost response.
    for i in 0..30 {
        b.call(
            "issue.create",
            &json!({
                "incarnation": b.incarnation(), "op": id(), "issue": id(),
                "fields":{"title":format!("Queued {i}"), "body":"x".repeat(8192)}
            }),
            &|| false,
        )?;
    }
    let mut r = guest.load(&b)?;
    r.reserve(&b.sync_outbox()?)?;
    guest.flush(&mut b, &mut r)?;
    let frames = &r.pending.as_ref().unwrap().frames;
    assert_eq!(frames.len(), 3);
    let header = json!({"gen":r.at.r#gen,"head":r.at.head,"prev":hex::encode(r.at.prev)});
    relay.send(&r.access, "append", header.clone(), frames, None)?;
    relay.send(&r.access, "append", header.clone(), frames, None)?;
    let mut bad = frames.clone();
    bad[2].data[0] ^= 1;
    assert!(relay.send(&r.access, "append", header, &bad, None).is_err());
    let at = owner.head(&a)?;
    let mut staged = owner.load(&a)?;
    assert!(
        staged
            .receive(Some(&a), &bad, &[], relay.clock(25))
            .is_err()
    );
    assert!(staged.at == r.at);
    assert_eq!(owner.head(&a)?, at);
    assert_eq!(
        owner.publish(&mut a, &relay, 30, None, None, &|| false),
        Err(Error::Conflict)
    );
    assert!(!owner.status(&a)?.checkpoint_pending);
    current(&mut owner, &mut a, &relay)?;
    assert_eq!(get(&mut a, &issue2)?["title"], "Indivisible upload");
    owner.prepare(&mut a, &relay, Change::Refresh, 40, false)?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    let mut guest = Device::resume(&b, guest.into_protector())?;
    assert_eq!(
        guest.sync(&mut b, &relay, 41, false, &|| false)?,
        Outcome::Checkpoint { generation: 3 }
    );
    let pending = new(&mut b, "Queued across checkpoint")?;
    for _ in 1..64 {
        new(&mut b, "Also queued")?;
    }
    let tail = new(&mut b, "Beyond one reservation")?;
    assert_eq!(
        guest.adopt(&mut b, &relay, 3, false, &|| false),
        Err(Error::Review)
    );
    // A second handle appends after the review boundary but before
    // download. Do not share that work with the newly approved group.
    let other = Workspace::open(&dir.path().join("b.db"), b.workspace())?;
    let writer = std::cell::RefCell::new(Some(other));
    let late = std::cell::Cell::new(None);
    let previous = guest.head(&b)?;
    // The previous 32-event lost receipt still belongs to the queue until
    // a successful cut proves that exact prefix was already accepted.
    assert_eq!(b.sync_pending()?, 32 + 65);
    assert_eq!(
        guest.adopt(&mut b, &relay, 3, true, &|| {
            if let Some(mut w) = writer.borrow_mut().take() {
                late.set(Some(new(&mut w, "After review").unwrap()));
            }
            false
        }),
        Err(Error::Review)
    );
    assert_eq!(guest.head(&b)?, previous);
    assert_eq!(b.sync_pending()?, 32 + 66);
    let local_head = b.sync_head()?;
    let approve = |view: &AdoptionReview| {
        assert_eq!((view.previous, view.generation), (2, 3));
        assert_eq!(
            (view.local_head, view.acknowledged, view.unsent),
            (local_head, 32, 66)
        );
        assert_eq!(view.members.len(), 2);
        assert!(
            view.members
                .iter()
                .any(|m| m.owner && m.device == a.device())
        );
        assert_eq!(view.handle, kit.handle());
        Ok(())
    };
    assert_eq!(
        guest.adopt_checked(&mut b, &relay, 3, &|| false, |view| {
            approve(view)?;
            Err(Error::Review)
        }),
        Err(Error::Review)
    );
    assert_eq!(guest.head(&b)?, previous);
    assert_eq!(b.sync_pending()?, 98);
    guest.adopt_checked(&mut b, &relay, 3, &|| false, approve)?;
    assert_eq!(b.sync_pending()?, 66);
    current(&mut guest, &mut b, &relay)?;
    current(&mut owner, &mut a, &relay)?;
    assert_eq!(get(&mut a, &pending)?["title"], "Queued across checkpoint");
    assert_eq!(get(&mut a, &tail)?["title"], "Beyond one reservation");
    assert_eq!(get(&mut a, &late.take().unwrap())?["title"], "After review");
    owner.verify_accepted(&a)?;
    guest.verify_accepted(&b)?;
    assert!(b.sync_outbox()?.is_empty());
    let ticket = server.ticket("recovery", &kit.handle());
    let archive = kit.retrieve(&relay, 3, &ticket, &|| false)?;
    let exported = kit.inspect(&archive)?;
    assert_eq!((exported.generation, exported.seconds), (3, 40));
    wire::TRAFFIC.set([0; 4]);
    assert!(matches!(
        kit.retrieve_view(&relay, &ticket, &|| true),
        Err(Error::Cancelled)
    ));
    // A copy older than this kit's own checkpoint is refused unread.
    assert!(matches!(
        kit.retrieve(&relay, 2, &ticket, &|| false),
        Err(Error::Unverified)
    ));
    assert_eq!(wire::TRAFFIC.get(), [0; 4]);
    checkpoint::RESTORES.set(0);
    // This checkpoint fits one page. A cancellation during its read must
    // prevent hydration even though no further page is needed.
    assert!(matches!(
        kit.retrieve_view(&relay, &ticket, &|| wire::TRAFFIC.get()[1] != 0),
        Err(Error::Cancelled)
    ));
    assert!(wire::TRAFFIC.get()[1] > 0);
    assert_eq!(checkpoint::RESTORES.get(), 0);
    let view = kit.retrieve_view(&relay, &ticket, &|| false)?;
    assert_eq!(checkpoint::RESTORES.get(), 1);
    assert_eq!(
        (view.name(), view.generation, view.seconds, view.gap),
        (
            exported.name(),
            exported.generation,
            exported.seconds,
            exported.gap
        ),
    );
    for (file, checkpoint) in [("fork.db", exported), ("direct.db", view)] {
        let mut fork = checkpoint.fork(&dir.path().join(file), |_| Ok(()))?;
        assert_ne!(fork.workspace(), a.workspace());
        assert!(fork.sync_record()?.1.is_empty());
        assert_eq!(get(&mut fork, &issue2)?["title"], "Indivisible upload");
    }
    // A cut without a lost receipt must still replay and review every local edit.
    let offline = new(&mut b, "Local only")?;
    owner.prepare(&mut a, &relay, Change::Refresh, 42, false)?;
    let prior_kit = RecoveryKit::import(&kit.export()?)?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    assert!(matches!(kit.inspect(&archive), Err(Error::Continuity)));
    guest.adopt_checked(&mut b, &relay, 4, &|| false, |view| {
        assert_eq!((view.acknowledged, view.unsent), (0, 1));
        Ok(())
    })?;
    assert_eq!(get(&mut b, &offline)?["title"], "Local only");
    assert_eq!(b.sync_pending()?, 1);
    current(&mut guest, &mut b, &relay)?;
    current(&mut owner, &mut a, &relay)?;
    assert_eq!(get(&mut a, &offline)?["title"], "Local only");
    let mut replacement = owner
        .prepare(
            &mut a,
            &relay,
            Change::Remove(vec![b.device().into()]),
            45,
            true,
        )?
        .unwrap();
    assert!(
        owner
            .publish(&mut a, &relay, 30, None, Some(&kit.export()?), &|| false)
            .is_err()
    );
    replacement.advance(&owner.publish(
        &mut a,
        &relay,
        30,
        None,
        Some(&replacement.export()?),
        &|| false,
    )?)?;
    new(&mut b, "Pending after removal")?;
    assert_eq!(
        guest.sync(&mut b, &relay, 50, false, &|| false),
        Err(Error::Revoked)
    );
    assert_eq!(b.sync_outbox()?.len(), 1);
    let ticket = server.ticket("recovery", &kit.handle());
    assert!(kit.retrieve(&relay, 5, &ticket, &|| false).is_err());
    assert!(kit.retrieve_view(&relay, &ticket, &|| false).is_err());
    replacement.retrieve(&relay, 5, &ticket, &|| false)?;
    assert!(replacement.inspect(&archive).is_err());
    assert!(prior_kit.inspect(&archive).is_ok());
    for path in [&server.db, &server.db.with_extension("db-wal")] {
        if let Ok(data) = std::fs::read(path) {
            for word in [
                "Synthetic checkpoint text",
                "Guest candidate",
                "Grouped action",
                "Private synthetic",
            ] {
                assert!(!data.windows(word.len()).any(|w| w == word.as_bytes()))
            }
        }
    }
    owner.retire(&mut a, &relay)?;
    assert!(owner.status(&a)?.retired);
    assert_eq!(
        owner.sync(&mut a, &relay, 60, false, &|| false),
        Err(Error::Revoked)
    );
    Ok(())
}

/// An operator terminates HTTPS and removes the base path in front of the
/// same relay. Every pinned address must carry both through pairing and use.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn https_base_path_carries_a_whole_group() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, local) = Server::start(dir.path());
    let port = local.origin().rsplit(':').next().unwrap().parse().unwrap();
    let front = secure::Front::start("/team", secure::forward(port));
    front.trust();
    let relay = Relay::at(&format!("https://localhost:{}/team", front.port))?;
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let issue = new(&mut a, "Before sync")?;
    let (enroll, mut kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    let (mut guest, mut b) =
        join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    assert_eq!(guest.status(&b)?.origin, relay.origin());
    edit(&mut b, &issue, "From the second device")?;
    current(&mut guest, &mut b, &relay)?;
    current(&mut owner, &mut a, &relay)?;
    assert_eq!(get(&mut a, &issue)?["title"], "From the second device");
    // The same server under its other address is a different destination.
    assert_eq!(
        guest.sync(&mut b, &local, 20, false, &|| false),
        Err(Error::Unverified)
    );
    let ticket = server.ticket("recovery", &kit.handle());
    assert!(matches!(
        kit.retrieve_view(&local, &ticket, &|| false),
        Err(Error::Unverified)
    ));
    let view = kit.retrieve_view(&relay, &ticket, &|| false)?;
    assert_eq!(view.name(), "Synthetic");
    Ok(())
}

/// The second device knows a server address and what a person read out. It
/// arrives after someone else has edited, and both screens name it.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_typed_code_adds_a_named_device_at_the_current_position() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let issue = new(&mut a, "Before sync")?;
    let setup = Setup {
        label: Some("Desk Mac"),
        ..Setup::default()
    };
    let (enroll, kit) = Enrollment::prepare_with(&a, &relay, 10, setup)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?;

    let person = a.person().to_owned();
    let mut invitation = owner.invite(&a, Some(&person), "Owner")?;
    let copied = Invitation::read(&invitation.invitation()?)?;
    assert_eq!(copied.handle.as_deref(), Some(kit.handle().as_str()));
    assert_eq!(copied.origin.as_deref(), Some(relay.origin()));
    let mut left = owner.mailbox(&a, &relay, &mut invitation)?;
    assert_eq!(left.advance(&mut invitation), Err(Error::Waiting));
    assert!(!invitation.arrived());

    // Nobody else's code opens this mailbox, and a refusal names nothing.
    let stranger = owner.invite(&a, None, "Someone else")?.code();
    assert!(matches!(
        Pairing::join(&stranger, &relay, None)?.mailbox_join(&relay, None),
        Err(Error::Revoked)
    ));
    let typed = Invitation::read(&copied.code.to_lowercase())?;
    let mut guest = Pairing::join(&typed.code, &relay, None)?;
    assert_eq!(guest.name_device("Two\nlines"), Err(Error::Invalid));
    guest.name_device("Travel Mac")?;
    let mut right = guest.mailbox_join(&relay, None)?;
    right.advance(&mut guest)?;
    left.advance(&mut invitation)?;
    assert!(invitation.arrived());

    // The offer waits for the device, so this edit does not spoil it.
    edit(&mut a, &issue, "Edited while waiting")?;
    assert_eq!(
        owner.refresh(&a, &mut invitation),
        Err(Error::Conflict),
        "unsent work first"
    );
    current(&mut owner, &mut a, &relay)?;
    owner.refresh(&a, &mut invitation)?;
    right.advance(&mut guest)?;
    left.advance(&mut invitation)?;
    right.advance(&mut guest)?;
    // Once the offer is out, both people are confirming that position.
    assert_eq!(owner.refresh(&a, &mut invitation), Err(Error::Unverified));
    let (here, there) = (invitation.compare()?, guest.compare()?);
    assert_eq!(here.label.as_deref(), Some("Travel Mac"));
    assert_eq!((here.words, &here.person), (there.words, &there.person));
    invitation.confirm(&there.words)?;
    guest.confirm(&here.words)?;
    left.advance(&mut invitation)?;
    right.advance(&mut guest)?;
    left.advance(&mut invitation)?;
    let (admit, mut join) = (invitation.admission()?, guest.finish()?);

    // Approved, not yet admitted. Asking again is safe.
    for _ in 0..2 {
        assert_eq!(join.fetch(&relay, &|| false), Err(Error::Revoked));
    }
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    assert_eq!(join.fetch(&relay, &|| false), Err(Error::Revoked));
    owner.publish(&mut a, &relay, 30, None, None, &|| false)?;
    join.fetch(&relay, &|| false)?;
    let seen = std::cell::Cell::new(None);
    let (mut guest, mut b) = join.install(
        &dir.path().join("b.db"),
        &relay,
        |state| {
            seen.set(Some((
                state.workspace().to_owned(),
                state.person().to_owned(),
                state.device().to_owned(),
            )));
            Ok(guard())
        },
        &|| false,
    )?;
    assert_eq!(
        seen.take().unwrap(),
        (
            a.workspace().to_owned(),
            person.clone(),
            b.device().to_owned()
        )
    );
    assert_eq!(b.person(), person);
    assert_eq!(get(&mut b, &issue)?["title"], "Edited while waiting");
    for status in [owner.status(&a)?, guest.status(&b)?] {
        let names = status
            .members
            .iter()
            .map(|m| (m.label.as_deref(), m.person == person))
            .collect::<Vec<_>>();
        assert_eq!(
            names,
            [(Some("Desk Mac"), true), (Some("Travel Mac"), true)]
        );
        assert_eq!(status.account, None);
    }
    // Names are the group's business alone.
    for path in [&server.db, &server.db.with_extension("db-wal")] {
        let data = std::fs::read(path).unwrap_or_default();
        for name in ["Desk Mac", "Travel Mac"] {
            assert!(!data.windows(name.len()).any(|w| w == name.as_bytes()));
        }
    }
    // A kit from the first day still opens the copy the server holds now.
    let ticket = server.ticket("recovery", &kit.handle());
    let view = kit.retrieve_view(&relay, &ticket, &|| false)?;
    assert_eq!((view.generation, kit.floor()), (2, 1));
    Ok(())
}

/// Setup can stop at any point, and a group can be closed on purpose. Either
/// way the same workspace, person and history move into the next group.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_owner_starts_again_without_a_new_identity() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let issue = new(&mut a, "Kept through every start")?;
    let identity =
        |w: &Workspace| [w.workspace(), w.incarnation(), w.person(), w.device()].map(str::to_owned);
    let before = identity(&a);
    let (enroll, kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let abandoned = enroll.handle();
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    edit(&mut a, &issue, "Edited before activation")?;
    assert_eq!(a.sync_pending()?, 1);

    // The one-use ticket ran out, so the group never reached the server.
    let (enroll, kit) = Enrollment::prepare_with(
        &a,
        &relay,
        20,
        Setup {
            previous: Some(&mut owner),
            ..Setup::default()
        },
    )?;
    assert_ne!(enroll.handle(), abandoned);
    let saved = kit.export()?;
    // An edit while the person saves the kit makes this preview stale. The
    // earlier record stays usable.
    edit(&mut a, &issue, "Edited while saving")?;
    assert_eq!(
        enroll.replace(&mut a, &saved, &mut owner),
        Err(Error::Conflict)
    );
    assert_eq!(owner.status(&a)?.handle, abandoned);
    let again = |a: &Workspace, owner: &mut Device, seconds| {
        Enrollment::prepare_with(
            a,
            &relay,
            seconds,
            Setup {
                label: Some("Desk Mac"),
                previous: Some(owner),
                ..Setup::default()
            },
        )
    };
    let (enroll, mut kit) = again(&a, &mut owner, 30)?;
    let handle = enroll.handle();
    enroll.replace(&mut a, &kit.export()?, &mut owner)?;
    assert_eq!(a.sync_pending()?, 0);
    a.verify()?;
    let mut owner = Device::resume(&a, owner.into_protector())?;
    let ticket = server.ticket("ticket", &handle);
    kit.advance(&owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?)?;

    // Someone joins. A live group is never replaced under its members.
    let (admit, join) = confirm(&mut owner, &a, &handle, &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 40, false)?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    let (mut guest, mut b) =
        join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    assert_eq!(get(&mut b, &issue)?["title"], "Edited while saving");
    assert!(matches!(again(&a, &mut owner, 41), Err(Error::Conflict)));
    assert!(matches!(
        again(&b, &mut guest, 41),
        Err(Error::Authentication)
    ));
    let theirs = new(&mut b, "From the other person")?;
    current(&mut guest, &mut b, &relay)?;
    current(&mut owner, &mut a, &relay)?;
    let mine = b.person().to_owned();

    // Closing the group keeps every issue and person, including the guest's.
    owner.retire(&mut a, &relay)?;
    edit(&mut a, &issue, "Edited after closing")?;
    assert_eq!(a.sync_pending()?, 1);
    let (enroll, kit) = again(&a, &mut owner, 50)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    enroll.replace(&mut a, &kit.export()?, &mut owner)?;
    owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?;
    current(&mut owner, &mut a, &relay)?;
    let status = owner.status(&a)?;
    assert_eq!((status.members.len(), status.retired), (1, false));
    assert_eq!(identity(&a), before);
    assert_eq!(get(&mut a, &theirs)?["title"], "From the other person");
    let people = a.query("people.list", &json!({"limit":10}), &|| false)?;
    let row = people["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["person"] == mine.as_str())
        .unwrap();
    assert_eq!(row["active"], false);

    // The same person comes back with a new device in the new group.
    let mut invitation = owner.invite(&a, Some(&mine), "Guest")?;
    let mut left = owner.mailbox(&a, &relay, &mut invitation)?;
    let mut returning = Pairing::join(&invitation.code(), &relay, None)?;
    let mut right = returning.mailbox_join(&relay, None)?;
    agree((&mut left, &mut invitation), (&mut right, &mut returning))?;
    owner.prepare(&mut a, &relay, invitation.admission()?.into(), 60, false)?;
    owner.publish(&mut a, &relay, 30, None, None, &|| false)?;
    let (_, mut c) =
        returning
            .finish()?
            .install(&dir.path().join("c.db"), &relay, |_| Ok(guard()), &|| false)?;
    assert_eq!(c.person(), mine);
    assert_eq!(get(&mut c, &issue)?["title"], "Edited after closing");
    a.verify()?;
    c.verify()?;
    Ok(())
}

#[cfg(unix)]
#[test]
fn lease_release_does_not_wait_for_an_inherited_descriptor() -> Result<()> {
    let root = tempfile::tempdir().unwrap();
    let path = root.path().join("owner.db");
    let w = Workspace::create(&path, "Synthetic")?;
    let other = Workspace::open(&path, w.workspace())?;
    // try_clone duplicates the open file description just as fork does
    // before the unrelated child closes its descriptors at exec.
    let interrupted = || -> Result<std::fs::File> {
        let owner = crate::SyncLease::take(&w)?;
        let inherited = owner.0.try_clone().unwrap();
        assert_eq!(other.sync_lease().unwrap_err().code(), "busy");
        Ok(inherited)
    };
    let inherited = interrupted()?;
    let next = crate::SyncLease::take(&other)?;
    drop(inherited);
    assert_eq!(w.sync_lease().unwrap_err().code(), "busy");
    drop(next);
    let _owner = crate::SyncLease::take(&w)?;
    Ok(())
}

#[test]
fn hosted_slot_and_readback_match_prepared_credentials() -> Result<()> {
    let root = tempfile::tempdir().unwrap();
    let mut w = Workspace::create(&root.path().join("owner.db"), "Synthetic")?;
    let relay = Relay::loopback(42);
    let registration = DeviceRegistration::fresh()?;
    let slot = registration.slot();
    let digest = registration.digest();
    let handle = hex::encode(random::<32>()?);
    let alias = hex::encode(random::<16>()?);
    let account = hex::encode(random::<16>()?);
    let place = (handle.as_str(), alias.as_str());
    let (enroll, kit) =
        registration.prepare_hosted(&w, &relay, &account, place, 100, Setup::default())?;
    assert_eq!(enroll.handle(), handle);
    let mut owner = enroll.confirm(&mut w, &kit.export()?, guard())?;
    assert_eq!(owner.account(&w)?, Some(account));
    let state = owner.load(&w)?;
    let member = &state.roster[0];
    assert_eq!(hex::encode(member.slot), slot);
    assert_eq!(hex::encode(member.digest), digest);
    assert_eq!(hex::encode(member.alias), alias);
    assert_eq!(hash(&state.access.bearer), member.digest);
    let mut invitation = Pairing::invite(pairing::Offer {
        profile: state.profile,
        scope: state.scope,
        workspace: w.workspace().into(),
        at: state.at,
        slot: member.slot,
        alias: member.alias,
        person: id(),
        name: "New person".into(),
    })?;
    let code = invitation.code();
    assert_eq!(
        Pairing::reference(&code)?,
        hex::encode(invitation.mailbox())
    );
    let registration = DeviceRegistration::fresh()?;
    let slot = registration.slot();
    let digest = registration.digest();
    let alias = hex::encode(random::<16>()?);
    let account = hex::encode(random::<16>()?);
    let mut join = registration.join_hosted(&code, &relay, &account, (&handle, &alias))?;
    let reply = invitation.exchange(&join.exchange(&[])?)?;
    let final_flight = join.exchange(&reply)?;
    join.exchange(&invitation.exchange(&final_flight)?)?;
    let comparison = join.compare()?;
    assert_eq!(hex::encode(comparison.member_alias), alias);
    invitation.confirm(&comparison.words)?;
    join.confirm(&invitation.compare()?.words)?;
    let flight = invitation.exchange(&[])?;
    invitation.exchange(&join.exchange(&flight)?)?;
    let approved = invitation.admission()?;
    assert_eq!(hex::encode(approved.hello.slot), slot);
    assert_eq!(hex::encode(approved.hello.digest), digest);
    Ok(())
}

#[test]
fn no_credential_before_compatible_discovery() -> Result<()> {
    use std::io::{Read, Write};
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut relay = Relay::loopback(listener.local_addr().unwrap().port());
    let peer = std::thread::spawn(move || {
        let (mut sock, _) = listener.accept().unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
        let mut data = Vec::new();
        while !data.ends_with(b"\r\n\r\n") && data.len() < 4096 {
            let mut b = [0];
            sock.read_exact(&mut b).unwrap();
            data.push(b[0]);
        }
        let raw = String::from_utf8(data).unwrap().to_lowercase();
        assert!(raw.starts_with("post /v1/capabilities "));
        for header in ["authorization:", "x-formola-session:", "x-formola-ticket:"] {
            assert!(!raw.contains(header))
        }
        sock.write_all(b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: 6\r\nConnection: close\r\n\r\n\0\0\0\x02{}").unwrap();
    });
    let access = wire::Access::fresh(random()?)?;
    relay.set_session(Some(hex::encode(random::<32>()?)));
    assert!(matches!(
        relay.send(
            &access,
            "head",
            json!({"gen":1}),
            &[],
            Some(&hex::encode(random::<32>()?))
        ),
        Err(Error::Incompatible)
    ));
    peer.join().unwrap();
    Ok(())
}

/// Fail *before* a protected write without changing its previous value.
struct FailOne {
    root: Box<dyn Protector>,
    countdown: std::rc::Rc<std::cell::Cell<usize>>,
}
impl Protector for FailOne {
    fn read(&self) -> Result<Option<zeroize::Zeroizing<Vec<u8>>>> {
        self.root.read()
    }
    fn replace(&mut self, data: &[u8]) -> Result<()> {
        let count = self.countdown.get();
        self.countdown.set(count.saturating_sub(1));
        if count == 1 {
            return Err(Error::Storage);
        }
        self.root.replace(data)
    }
}
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn interrupted_transitions_are_reconciled_before_resend() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut w = Workspace::create(&dir.path().join("a.db"), "Interruptions")?;
    let (prepare, mut kit) = Enrollment::prepare(&w, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &prepare.handle());
    let fail = std::rc::Rc::new(std::cell::Cell::new(0));
    let vault = Box::new(FailOne {
        root: guard(),
        countdown: fail.clone(),
    });
    let mut owner = prepare.confirm(&mut w, &kit.export()?, vault)?;
    // The server hears nothing before this device has noted that it asks.
    fail.set(1);
    assert_eq!(
        owner.publish(&mut w, &relay, 30, Some(&ticket), None, &|| false),
        Err(Error::Storage)
    );
    owner = Device::resume(&w, owner.into_protector())?;
    owner.ended(&w)?;
    assert_eq!(
        owner.publish(&mut w, &relay, 30, None, None, &|| false),
        Err(Error::Authentication)
    );
    // A lost publication acknowledgement must not require another ticket.
    fail.set(2);
    assert_eq!(
        owner.publish(&mut w, &relay, 30, Some(&ticket), None, &|| false),
        Err(Error::Storage)
    );
    owner = Device::resume(&w, owner.into_protector())?;
    assert_eq!(owner.ended(&w), Err(Error::Conflict));
    kit.advance(&owner.publish(&mut w, &relay, 30, None, None, &|| false)?)?;
    // A reservation which never became durable cannot have transmitted anything.
    new(&mut w, "One local edit")?;
    fail.set(1);
    assert_eq!(
        owner.sync(&mut w, &relay, 12, false, &|| false),
        Err(Error::Storage)
    );
    assert_eq!(owner.head(&w)?, (1, 0));
    // Lose a verified append receipt at the local CAS, then reconcile the echo.
    fail.set(2);
    assert_eq!(
        owner.sync(&mut w, &relay, 13, false, &|| false),
        Err(Error::Storage)
    );
    assert_eq!(w.sync_pending()?, 1);
    owner = Device::resume(&w, owner.into_protector())?;
    current(&mut owner, &mut w, &relay)?;
    assert_eq!(owner.head(&w)?, (1, 1));
    assert_eq!(w.sync_pending()?, 0);
    // A failed pending-Commit write is still local. No pause or membership change.
    fail.set(1);
    assert!(matches!(
        owner.prepare(&mut w, &relay, Change::Refresh, 20, false),
        Err(Error::Storage)
    ));
    assert!(!owner.status(&w)?.checkpoint_pending);
    owner.prepare(&mut w, &relay, Change::Refresh, 21, false)?;
    // Fail after transition acceptance, after sealing, and after publication.
    for _ in 0..3 {
        fail.set(1);
        assert_eq!(
            owner.publish(&mut w, &relay, 30, None, None, &|| false),
            Err(Error::Storage)
        );
        owner = Device::resume(&w, owner.into_protector())?;
        assert!(owner.status(&w)?.checkpoint_pending);
        assert_eq!(owner.status(&w)?.published_generation, 1);
    }
    kit.advance(&owner.publish(&mut w, &relay, 30, None, None, &|| false)?)?;
    assert_eq!(kit.floor(), 2);
    assert_eq!(owner.head(&w)?, (2, 0));
    Ok(())
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn pending_restore_after_cut_preparation_survives_publication() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut w = Workspace::create(&dir.path().join("trash.db"), "Private")?;
    let issue = new(&mut w, "Preserve this issue")?;
    let (prepare, mut kit) = Enrollment::prepare(&w, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &prepare.handle());
    let mut owner = prepare.confirm(&mut w, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut w, &relay, 30, Some(&ticket), None, &|| false)?)?;
    let trash = |w: &mut Workspace, action: &str| -> Result<()> {
        let prev = w.query(
            "issue.deletePreview",
            &json!({"issue":issue,"action":action}),
            &|| false,
        )?;
        let current = get(w, &issue)?;
        w.call(
            &format!("issue.{action}"),
            &json!({
                "incarnation":w.incarnation(),"op":id(),"issue":issue,
                "expected":current["revision"],"observed":current["observed"],
                "viewSequence":prev["viewSequence"],"scopeDigest":prev["scopeDigest"]
            }),
            &|| false,
        )?;
        Ok(())
    };
    trash(&mut w, "delete")?;
    current(&mut owner, &mut w, &relay)?;
    let deadline = 30 + 2_592_000;
    let due = |d: &mut Device, w: &Workspace, seconds| -> Result<usize> {
        Ok(d.load(w)?.eligible(relay.clock(seconds)).count())
    };
    assert_eq!(due(&mut owner, &w, deadline - 1)?, 0);
    assert_eq!(due(&mut owner, &w, deadline)?, 1);
    owner.prepare(&mut w, &relay, Change::Refresh, deadline, false)?;
    trash(&mut w, "restore")?;
    kit.advance(&owner.publish(&mut w, &relay, 30, None, None, &|| false)?)?;
    assert_eq!(w.sync_pending()?, 1);
    assert!(matches!(
        owner.sync(&mut w, &relay, deadline + 1, false, &|| false)?,
        Outcome::Current { .. }
    ));
    assert_eq!(w.sync_pending()?, 0);
    assert_eq!(get(&mut w, &issue)?["title"], "Preserve this issue");
    assert_eq!(due(&mut owner, &w, 2 * deadline)?, 0);
    Ok(())
}

#[test]
#[ignore = "Requires FORMOLA_SELF_HOST and an isolated local benchmarking session"]
fn accepted_cost() -> Result<()> {
    let n = match std::env::var("FORMOLA_REPLICA_PROBE").as_deref() {
        Ok("M") => 10_000,
        Ok("S") => 100,
        _ => return Ok(()),
    };
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic cost")?;
    let issue = new(&mut a, "Target")?;
    for _ in 1..n {
        a.call("issue.create",&json!({"incarnation":a.incarnation(),"op":id(),"issue":id(),"fields":{"title":"Other","body":"x".repeat(512)}}),&||false)?;
    }
    let start = Instant::now();
    let (enroll, mut kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    let (mut guest, mut b) =
        join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    eprintln!("enroll_us={}", start.elapsed().as_micros());
    for i in 0..5 {
        let title = format!("Title {i}");
        edit(&mut a, &issue, &title)?;
        device::IO.set((0, 0, 0));
        let start = Instant::now();
        owner = Device::resume(&a, owner.into_protector())?;
        let resume = start.elapsed().as_micros();
        current(&mut owner, &mut a, &relay)?;
        let sent = start.elapsed().as_micros();
        let owner_io = device::IO.replace((0, 0, 0));
        current(&mut guest, &mut b, &relay)?;
        let received = start.elapsed().as_micros();
        assert_eq!(get(&mut b, &issue)?["title"], title);
        assert_eq!(a.sync_pending()?, 0);
        assert_eq!(b.sync_pending()?, 0);
        assert_eq!(owner.head(&a)?, guest.head(&b)?);
        let total = start.elapsed().as_micros();
        eprintln!(
            "n={n} i={i} resume_us={resume} sender_us={} receiver_us={} total_us={total} owner_bytes={} guest_bytes={}",
            sent - resume,
            received - sent,
            a.sync_record()?.1.len(),
            b.sync_record()?.1.len()
        );
        let guest_io = device::IO.get();
        eprintln!("owner_io={owner_io:?} guest_io={guest_io:?}");
        assert!(owner_io.1 > 0 && guest_io.1 > 0);
        assert!(
            [owner_io, guest_io]
                .iter()
                .all(|(reads, writes, _)| *reads <= 66 && *writes <= 66)
        );
    }
    owner.verify_accepted(&a)?;
    guest.verify_accepted(&b)?;
    a.verify()?;
    b.verify()?;
    Ok(())
}

// PERF-04. Workload from docs/systems/sync-probe.md, with the Packed
// fixture position and a test-only counter at the transport boundary.
#[test]
#[ignore = "Requires FORMOLA_SELF_HOST and PROBE_SEED from the same build"]
fn catch_up() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let Some(seed) = std::env::var_os("PROBE_SEED") else {
        return Ok(());
    };
    let (server, relay) = Server::start(dir.path());
    let db = dir.path().join("a.db");
    let w = Workspace::create(&db, "Core")?;
    let workspace = w.workspace().to_owned();
    drop(w);
    let out = Command::new(seed)
        .arg("S")
        .arg(&db)
        .arg(&workspace)
        .output()
        .unwrap();
    assert!(out.status.success());
    let fixture: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        fixture["fixture_sha256"],
        "6d295bb306a1d9c40e22c2dbb4f199a32f727c9d9d6a1d222c0a43f68cb3e7a1"
    );
    let mut a = Workspace::open(&db, &workspace)?;
    let (enroll, mut kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, 30, None, None, &|| false)?)?;
    let (mut guest, mut b) =
        join.install(&dir.path().join("b.db"), &relay, |_| Ok(guard()), &|| false)?;
    let key = |i: u32| format!("00000041-0000-4000-8000-{i:012x}");
    let mut bodies = Vec::new();
    let append = std::env::var_os("APPEND_128").is_some();
    for i in 1..=100 {
        let issue = key(i);
        let item = get(&mut a, &issue)?;
        let mut text = format!("{i:0128}");
        if append {
            text.insert_str(0, item["body"].as_str().unwrap())
        }
        a.call(
            "issue.update",
            &json!({"issue":issue,"op":id(),"incarnation":a.incarnation(),
            "expected":item["revision"],"patch":{"body":text}}),
            &|| false,
        )?;
        bodies.push(text);
    }
    assert_eq!(a.sync_pending()?, 100);
    wire::TRAFFIC.set([0; 4]);
    device::IO.set((0, 0, 0));
    let start = Instant::now();
    for (participant, w, event) in [
        (&mut owner, &mut a, Trigger::Reconnect),
        (&mut guest, &mut b, Trigger::Focus),
    ] {
        let mut runner = Triggers::default();
        runner.signal(event, 0);
        assert!(runner.begin(0));
        assert!(matches!(
            participant.sync(w, &relay, 30, false, &|| false)?,
            Outcome::Current {
                position: 4,
                generation: 2,
                ..
            }
        ));
        runner.finish(start.elapsed().as_millis() as u64);
        assert_eq!(runner.due(), None);
        assert_eq!(w.sync_pending()?, 0);
        println!("applied {}", start.elapsed().as_micros());
    }
    for (i, text) in bodies.iter().enumerate() {
        for w in [&mut a, &mut b] {
            assert_eq!(&get(w, &key(i as u32 + 1))?["body"], text);
        }
    }
    println!("verified {}", start.elapsed().as_micros());
    let traffic = wire::TRAFFIC.get();
    println!(
        "append={append} traffic={traffic:?} io={:?}",
        device::IO.get()
    );
    assert!(traffic[0] > 0 && traffic[0] <= 96 * 1024 && traffic[0] == traffic[1]);
    assert_eq!(owner.head(&a)?, guest.head(&b)?);
    owner.verify_accepted(&a)?;
    guest.verify_accepted(&b)?;
    a.verify()?;
    b.verify()?;
    Ok(())
}

// Separate test from the mailbox case. Pair directly over the two channels so
// the enrollment test exercises the full signed group without mailbox polling.
fn direct_join(owner: &mut Device, a: &Workspace, relay: &Relay) -> Result<(Admission, Joiner)> {
    let mut inviter = owner.invite(a, None, "Synthetic guest")?;
    let mut guest = Pairing::join(&inviter.code(), relay, None)?;
    let first = guest.exchange(&[])?;
    let second = inviter.exchange(&first)?;
    let third = guest.exchange(&second)?;
    guest.exchange(&inviter.exchange(&third)?)?;
    inviter.confirm(&guest.compare()?.words)?;
    guest.confirm(&inviter.compare()?.words)?;
    let proof = inviter.exchange(&[])?;
    inviter.exchange(&guest.exchange(&proof)?)?;
    Ok((inviter.admission()?, guest.finish()?))
}

fn retry_minute<T>(mut op: impl FnMut() -> Result<T>) -> Result<T> {
    match op() {
        Err(Error::Throttled(n @ 1..=60)) => {
            std::thread::sleep(Duration::from_secs(n + 1));
            op()
        }
        other => other,
    }
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn team16_pair_restart_catch_up_restore_and_revoke() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("team.db"), "Synthetic")?;
    let issue = new(&mut a, "First issue")?;
    let (enroll, mut kit) = Enrollment::prepare_with(&a, &relay, 1, team())?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?)?;
    let mut guests = Vec::new();
    for i in 2..=16 {
        retry_minute(|| {
            let (admit, join) = if i == 2 {
                confirm(&mut owner, &a, &kit.handle(), &relay)?
            } else {
                direct_join(&mut owner, &a, &relay)?
            };
            owner.prepare(&mut a, &relay, admit.into(), i, false)?;
            let receipt =
                retry_minute(|| owner.publish(&mut a, &relay, 30, None, None, &|| false))?;
            kit.advance(&receipt)?;
            guests.push(join.install(
                &dir.path().join(format!("{i}.db")),
                &relay,
                |_| Ok(guard()),
                &|| false,
            )?);
            Ok(())
        })?;
        owner = Device::resume(&a, owner.into_protector())?;
        let status = owner.status(&a)?;
        assert_eq!(
            (status.members.len(), status.device_limit),
            (i as usize, 16)
        );
    }
    assert!(matches!(
        owner.invite(&a, None, "Over cap"),
        Err(Error::Limit)
    ));
    let (first, b) = &mut guests[0];
    first.adopt(b, &relay, 16, false, &|| false)?;
    assert_eq!(first.status(b)?.members.len(), 16);
    assert_eq!(get(b, &issue)?["title"], "First issue");
    let offline = new(b, "Member change")?;
    current(first, b, &relay)?;
    retry_minute(|| current(&mut owner, &mut a, &relay))?;
    assert_eq!(get(&mut a, &offline)?["title"], "Member change");
    let ticket = server.ticket("recovery", &kit.handle());
    let view = kit.retrieve_view(&relay, &ticket, &|| false)?;
    let mut fork = view.fork(&dir.path().join("fork.db"), |_| Ok(()))?;
    fork.verify()?;
    assert_eq!(get(&mut fork, &issue)?["title"], "First issue");
    assert!(get(&mut fork, &offline).is_err());
    let (last, c) = guests.last_mut().unwrap();
    retry_minute(|| {
        owner.prepare(
            &mut a,
            &relay,
            Change::Remove(vec![c.device().into()]),
            17,
            false,
        )
    })?;
    kit.advance(&retry_minute(|| {
        owner.publish(&mut a, &relay, 30, None, None, &|| false)
    })?)?;
    assert_eq!(
        last.sync(c, &relay, 18, false, &|| false),
        Err(Error::Revoked)
    );
    assert_eq!(owner.status(&a)?.members.len(), 15);
    Ok(())
}

#[test]
fn team_selection_refuses_an_ordinary_operator_before_enrollment() -> Result<()> {
    use std::io::{Read, Write};
    let dir = tempfile::tempdir().unwrap();
    let w = Workspace::create(&dir.path().join("a.db"), "Offline")?;
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let relay = Relay::loopback(listener.local_addr().unwrap().port());
    let peer = std::thread::spawn(move || {
        let (mut socket, _) = listener.accept().unwrap();
        socket
            .set_read_timeout(Some(Duration::from_secs(5)))
            .unwrap();
        let mut request = Vec::new();
        while !request.ends_with(b"\r\n\r\n") && request.len() < 4096 {
            let mut byte = [0];
            socket.read_exact(&mut byte).unwrap();
            request.push(byte[0]);
        }
        let text = String::from_utf8(request).unwrap().to_ascii_lowercase();
        assert!(text.starts_with("post /v1/capabilities "));
        assert!(!text.contains("authorization:") && !text.contains("x-formola-"));
        let body=serde_json::to_vec(&json!({"v":1,"auth":"operator","frame":131072,"page":524288,"frames":64,"header":32768,
            "operations":["activate","head","append","read","receipt","pause","transition","transitions","stage","publish","checkpoint","recovery","cleanup","retire"]})).unwrap();
        write!(socket,"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",4+body.len()).unwrap();
        socket
            .write_all(&(body.len() as u32).to_be_bytes())
            .unwrap();
        socket.write_all(&body).unwrap();
    });
    assert!(matches!(
        Enrollment::prepare_with(&w, &relay, 1, team()),
        Err(Error::Incompatible)
    ));
    peer.join().unwrap();
    assert!(!relay.verify()?);
    assert_eq!(w.sync_record()?.0, 0);
    Enrollment::prepare(&w, &relay, None, 1)?;
    Ok(())
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn only_the_current_published_cut_can_reshare_a_private_reply() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let (server, relay) = Server::start(dir.path());
    let mut a = Workspace::create(&dir.path().join("a.db"), "Synthetic")?;
    let (enroll, kit) = Enrollment::prepare(&a, &relay, None, 10)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    owner.publish(&mut a, &relay, 30, Some(&ticket), None, &|| false)?;
    let guest = PendingRequest::create("Tablet", None)?;
    let addition = owner.approve(&a, guest.address()?, None, "Guest")?;
    owner.prepare(&mut a, &relay, addition.into(), 40, false)?;
    assert!(owner.status(&a)?.private_invitation.is_none());
    owner.publish(&mut a, &relay, 50, None, None, &|| false)?;
    let first = owner.status(&a)?.private_invitation.ok_or(Error::Review)?;
    let other = PendingRequest::create("Phone", None)?;
    let addition = owner.approve(&a, other.address()?, None, "Other")?;
    owner.prepare(&mut a, &relay, addition.into(), 60, false)?;
    assert!(owner.withdraw(&mut a, &relay)?);
    assert_eq!(
        owner.status(&a)?.private_invitation.as_deref(),
        Some(first.as_str())
    );
    owner.prepare(&mut a, &relay, Change::Refresh, 70, false)?;
    owner.publish(&mut a, &relay, 80, None, None, &|| false)?;
    assert!(owner.status(&a)?.private_invitation.is_none());
    let mut missed = guest.open(&first)?.join(None)?;
    assert_eq!(missed.fetch(&relay, &|| false), Err(Error::Missed));
    Ok(())
}
