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
fn guard() -> Box<dyn Protector> {
    Box::new(MemoryProtector::default())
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
    let mut right = guest.mailbox_join(relay, handle)?;
    assert_eq!(left.receive(relay), Err(Error::Waiting));
    right.send(relay, &guest.exchange(&[])?)?;
    let message = left.receive(relay)?;
    left.send(relay, &owner.exchange(&message)?)?;
    let message = right.receive(relay)?;
    right.send(relay, &guest.exchange(&message)?)?;
    let message = left.receive(relay)?;
    left.send(relay, &owner.exchange(&message)?)?;
    guest.exchange(&right.receive(relay)?)?;
    owner.confirm(&guest.compare()?.words)?;
    guest.confirm(&owner.compare()?.words)?;
    left.send(relay, &owner.exchange(&[])?)?;
    let message = right.receive(relay)?;
    right.send(relay, &guest.exchange(&message)?)?;
    owner.exchange(&left.receive(relay)?)?;
    Ok((owner.admission()?, guest.finish()?))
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
    kit.advance(&owner.publish(&mut a, &relay, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    let mut owner = Device::resume(&a, owner.into_protector())?;
    let count = std::cell::Cell::new(0);
    let cancel = || {
        count.set(count.get() + 1);
        count.get() >= 2
    };
    assert_eq!(
        owner.publish(&mut a, &relay, None, None, &cancel),
        Err(Error::Cancelled)
    );
    let mut owner = Device::resume(&a, owner.into_protector())?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
    let (mut guest, mut b) = join.install(&dir.path().join("b.db"), &relay, guard(), &|| false)?;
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
    assert!(guest.status(&b, 22)?.unlinked);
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
    // Prepare a cut, then let the member consume its predecessor.
    owner.prepare(&mut a, &relay, Change::Refresh, 25, false)?;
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
    assert!(staged.receive(Some(&a), &bad, &[], 25).is_err());
    assert!(staged.at == r.at);
    assert_eq!(owner.head(&a)?, at);
    assert_eq!(
        owner.publish(&mut a, &relay, None, None, &|| false),
        Err(Error::Conflict)
    );
    assert!(!owner.status(&a, 28)?.checkpoint_pending);
    current(&mut owner, &mut a, &relay)?;
    assert_eq!(get(&mut a, &issue2)?["title"], "Indivisible upload");
    owner.prepare(&mut a, &relay, Change::Refresh, 40, false)?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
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
        Err(Error::Domain("stale"))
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
        kit.retrieve_view(&relay, 3, &ticket, &|| true),
        Err(Error::Cancelled)
    ));
    assert!(matches!(
        kit.retrieve_view(&relay, 2, &ticket, &|| false),
        Err(Error::Authentication)
    ));
    assert_eq!(wire::TRAFFIC.get(), [0; 4]);
    checkpoint::RESTORES.set(0);
    // This checkpoint fits one page. A cancellation during its read must
    // prevent hydration even though no further page is needed.
    assert!(matches!(
        kit.retrieve_view(&relay, 3, &ticket, &|| wire::TRAFFIC.get()[1] != 0),
        Err(Error::Cancelled)
    ));
    assert!(wire::TRAFFIC.get()[1] > 0);
    assert_eq!(checkpoint::RESTORES.get(), 0);
    let view = kit.retrieve_view(&relay, 3, &ticket, &|| false)?;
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
        let mut fork = checkpoint.fork(&dir.path().join(file))?;
        assert_ne!(fork.workspace(), a.workspace());
        assert!(fork.sync_record()?.1.is_empty());
        assert_eq!(get(&mut fork, &issue2)?["title"], "Indivisible upload");
    }
    // A cut without a lost receipt must still replay and review every local edit.
    let offline = new(&mut b, "Local only")?;
    owner.prepare(&mut a, &relay, Change::Refresh, 42, false)?;
    let prior_kit = RecoveryKit::import(&kit.export()?)?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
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
        .prepare(&mut a, &relay, Change::Remove(b.device().into()), 45, true)?
        .unwrap();
    assert!(
        owner
            .publish(&mut a, &relay, None, Some(&kit.export()?), &|| false)
            .is_err()
    );
    replacement.advance(&owner.publish(
        &mut a,
        &relay,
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
    assert!(kit.retrieve_view(&relay, 5, &ticket, &|| false).is_err());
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
    assert!(owner.status(&a, 60)?.retired);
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
    kit.advance(&owner.publish(&mut a, &relay, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
    let (mut guest, mut b) = join.install(&dir.path().join("b.db"), &relay, guard(), &|| false)?;
    assert_eq!(guest.status(&b, 16)?.origin, relay.origin());
    edit(&mut b, &issue, "From the second device")?;
    current(&mut guest, &mut b, &relay)?;
    current(&mut owner, &mut a, &relay)?;
    assert_eq!(get(&mut a, &issue)?["title"], "From the second device");
    // The same server under its other address is a different destination.
    assert_eq!(
        guest.sync(&mut b, &local, 20, false, &|| false),
        Err(Error::Authentication)
    );
    let ticket = server.ticket("recovery", &kit.handle());
    assert!(matches!(
        kit.retrieve_view(&local, 2, &ticket, &|| false),
        Err(Error::Authentication)
    ));
    let view = kit.retrieve_view(&relay, 2, &ticket, &|| false)?;
    assert_eq!(view.name(), "Synthetic");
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
    let (enroll, kit) = registration.prepare_hosted(&w, &relay, &handle, &alias, 100)?;
    assert_eq!(enroll.handle(), handle);
    let mut owner = enroll.confirm(&mut w, &kit.export()?, guard())?;
    let state = owner.load(&w)?;
    let member = &state.roster[0];
    assert_eq!(hex::encode(member.slot), slot);
    assert_eq!(hex::encode(member.digest), digest);
    assert_eq!(hex::encode(member.alias), alias);
    assert_eq!(hash(&state.access.bearer), member.digest);
    let mut invitation = Pairing::invite(pairing::Offer {
        profile: state.profile,
        scope: state.scope,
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
    let mut join = registration.join_hosted(&code, &relay, &handle, &alias)?;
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
    // A lost publication acknowledgement must not require another ticket.
    fail.set(1);
    assert_eq!(
        owner.publish(&mut w, &relay, Some(&ticket), None, &|| false),
        Err(Error::Storage)
    );
    owner = Device::resume(&w, owner.into_protector())?;
    kit.advance(&owner.publish(&mut w, &relay, None, None, &|| false)?)?;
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
    assert!(!owner.status(&w, 20)?.checkpoint_pending);
    owner.prepare(&mut w, &relay, Change::Refresh, 21, false)?;
    // Fail after transition acceptance, after sealing, and after publication.
    for _ in 0..3 {
        fail.set(1);
        assert_eq!(
            owner.publish(&mut w, &relay, None, None, &|| false),
            Err(Error::Storage)
        );
        owner = Device::resume(&w, owner.into_protector())?;
        assert!(owner.status(&w, 22)?.checkpoint_pending);
        assert_eq!(owner.status(&w, 22)?.published_generation, 1);
    }
    kit.advance(&owner.publish(&mut w, &relay, None, None, &|| false)?)?;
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
    kit.advance(&owner.publish(&mut w, &relay, Some(&ticket), None, &|| false)?)?;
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
    assert_eq!(owner.status(&w, deadline - 1)?.eligible_trash, 0);
    assert_eq!(owner.status(&w, deadline)?.eligible_trash, 1);
    owner.prepare(&mut w, &relay, Change::Refresh, deadline, false)?;
    trash(&mut w, "restore")?;
    kit.advance(&owner.publish(&mut w, &relay, None, None, &|| false)?)?;
    assert_eq!(w.sync_pending()?, 1);
    assert!(matches!(
        owner.sync(&mut w, &relay, deadline + 1, false, &|| false)?,
        Outcome::Current { .. }
    ));
    assert_eq!(w.sync_pending()?, 0);
    assert_eq!(get(&mut w, &issue)?["title"], "Preserve this issue");
    assert_eq!(owner.status(&w, deadline + 1)?.eligible_trash, 0);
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
    kit.advance(&owner.publish(&mut a, &relay, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
    let (mut guest, mut b) = join.install(&dir.path().join("b.db"), &relay, guard(), &|| false)?;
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
    kit.advance(&owner.publish(&mut a, &relay, Some(&ticket), None, &|| false)?)?;
    let (admit, join) = confirm(&mut owner, &a, &kit.handle(), &relay)?;
    owner.prepare(&mut a, &relay, admit.into(), 15, false)?;
    kit.advance(&owner.publish(&mut a, &relay, None, None, &|| false)?)?;
    let (mut guest, mut b) = join.install(&dir.path().join("b.db"), &relay, guard(), &|| false)?;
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
    let (enroll, mut kit) = Enrollment::prepare_team(&a, &relay, 1)?;
    let ticket = server.ticket("ticket", &enroll.handle());
    let mut owner = enroll.confirm(&mut a, &kit.export()?, guard())?;
    kit.advance(&owner.publish(&mut a, &relay, Some(&ticket), None, &|| false)?)?;
    let mut guests = Vec::new();
    for i in 2..=16 {
        retry_minute(|| {
            let (admit, join) = if i == 2 {
                confirm(&mut owner, &a, &kit.handle(), &relay)?
            } else {
                direct_join(&mut owner, &a, &relay)?
            };
            owner.prepare(&mut a, &relay, admit.into(), i, false)?;
            let receipt = retry_minute(|| owner.publish(&mut a, &relay, None, None, &|| false))?;
            kit.advance(&receipt)?;
            guests.push(join.install(
                &dir.path().join(format!("{i}.db")),
                &relay,
                guard(),
                &|| false,
            )?);
            Ok(())
        })?;
        owner = Device::resume(&a, owner.into_protector())?;
        let status = owner.status(&a, i)?;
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
    assert_eq!(first.status(b, 16)?.members.len(), 16);
    assert_eq!(get(b, &issue)?["title"], "First issue");
    let offline = new(b, "Member change")?;
    current(first, b, &relay)?;
    retry_minute(|| current(&mut owner, &mut a, &relay))?;
    assert_eq!(get(&mut a, &offline)?["title"], "Member change");
    let ticket = server.ticket("recovery", &kit.handle());
    let view = kit.retrieve_view(&relay, 16, &ticket, &|| false)?;
    let mut fork = view.fork(&dir.path().join("fork.db"))?;
    fork.verify()?;
    assert_eq!(get(&mut fork, &issue)?["title"], "First issue");
    assert!(get(&mut fork, &offline).is_err());
    let (last, c) = guests.last_mut().unwrap();
    retry_minute(|| owner.prepare(&mut a, &relay, Change::Remove(c.device().into()), 17, false))?;
    kit.advance(&retry_minute(|| {
        owner.publish(&mut a, &relay, None, None, &|| false)
    })?)?;
    assert_eq!(
        last.sync(c, &relay, 18, false, &|| false),
        Err(Error::Revoked)
    );
    assert_eq!(owner.status(&a, 18)?.members.len(), 15);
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
        Enrollment::prepare_team(&w, &relay, 1),
        Err(Error::Incompatible)
    ));
    peer.join().unwrap();
    assert!(!relay.verify()?);
    assert_eq!(w.sync_record()?.0, 0);
    Enrollment::prepare(&w, &relay, None, 1)?;
    Ok(())
}
