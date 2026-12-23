//! A normal writer can append while the owner is changing recipients.
use super::*;
use serde_json::json;
use std::{
    net::{TcpListener, TcpStream},
    process::{Child, Command},
    time::{Duration, Instant},
};

struct Operator(Child);
impl Drop for Operator {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn queue(w: &mut Workspace) -> Result<String> {
    let issue = id();
    w.call("issue.create",&json!({"issue":issue,"op":id(),"incarnation":w.incarnation(),"fields":{"title":"Private overlay"}}),&||false)?;
    Ok(issue)
}

/// An owner that kept writing while it added a device. Two edits are held.
struct Held {
    _operator: Operator,
    _dir: tempfile::TempDir,
    relay: Relay,
    w: Workspace,
    owner: Device,
    copy: Workspace,
    peer: Device,
    first: String,
}
fn held() -> Result<Held> {
    let exe = std::env::var_os("FORMOLA_SELF_HOST").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("operator");
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let operator = Operator(
        Command::new(&exe)
            .arg("serve")
            .arg(&db)
            .arg(addr.to_string())
            .spawn()
            .unwrap(),
    );
    let start = Instant::now();
    while TcpStream::connect(addr).is_err() {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    let relay = Relay::loopback(addr.port());
    let path = dir.path().join("owner");
    let mut w = Workspace::create(&path, "Test")?;
    let (enroll, mut kit) = Enrollment::prepare(&w, &relay, None, 10)?;
    let out = Command::new(&exe)
        .arg("ticket")
        .arg(&db)
        .arg(enroll.handle())
        .output()
        .unwrap();
    assert!(out.status.success());
    let ticket = String::from_utf8(out.stdout).unwrap();
    let mut owner = enroll.confirm(&mut w, &kit.export()?, Box::<MemoryProtector>::default())?;
    kit.advance(&owner.publish(&mut w, &relay, 20, Some(ticket.trim()), None, &|| false)?)?;
    let mut invitation = owner.invite(&w, None, "New member")?;
    let mut guest = Pairing::join(&invitation.code(), &relay, None)?;
    let hello = guest.exchange(&[])?;
    let reply = invitation.exchange(&hello)?;
    let finished = guest.exchange(&reply)?;
    guest.exchange(&invitation.exchange(&finished)?)?;
    invitation.confirm(&guest.compare()?.words)?;
    guest.confirm(&invitation.compare()?.words)?;
    let flight = invitation.exchange(&[])?;
    let response = guest.exchange(&flight)?;
    invitation.exchange(&response)?;
    let join = guest.finish()?;
    owner.prepare(&mut w, &relay, invitation.admission()?.into(), 20, false)?;
    let first = queue(&mut w)?;
    let concurrent = std::cell::RefCell::new(Some(Workspace::open(&path, w.workspace())?));
    kit.advance(&owner.publish(&mut w, &relay, 20, None, None, &|| {
        if let Some(mut other) = concurrent.borrow_mut().take() {
            queue(&mut other).unwrap();
        }
        false
    })?)?;
    let (peer, mut copy) = join.install(
        &dir.path().join("member"),
        &relay,
        |_| Ok(Box::<MemoryProtector>::default()),
        &|| false,
    )?;
    assert!(
        copy.query("issue.get", &json!({"issue":first}), &|| false)
            .is_err()
    );
    let owner = Device::resume(&w, owner.into_protector())?;
    Ok(Held {
        _operator: operator,
        _dir: dir,
        relay,
        w,
        owner,
        copy,
        peer,
        first,
    })
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn an_owner_reads_and_removes_while_its_own_work_is_held() -> Result<()> {
    let mut h = held()?;
    let theirs = queue(&mut h.copy)?;
    assert!(matches!(
        h.peer.sync(&mut h.copy, &h.relay, 21, false, &|| false)?,
        Outcome::Current { .. }
    ));
    let read = json!({"issue":theirs});
    assert!(h.w.query("issue.get", &read, &|| false).is_err());
    assert_eq!(
        h.owner.sync(&mut h.w, &h.relay, 22, false, &|| false),
        Err(Error::Review)
    );
    assert!(h.w.query("issue.get", &read, &|| false).is_ok());
    let status = h.owner.status(&h.w)?;
    assert_eq!(status.pending, 2);
    assert!(status.recipient_review_head.is_some() && !status.prepared_append);

    let device = h.copy.device().to_owned();
    h.owner
        .prepare(&mut h.w, &h.relay, Change::Remove(vec![device]), 23, false)?;
    h.owner
        .publish(&mut h.w, &h.relay, 23, None, None, &|| false)?;
    let status = h.owner.status(&h.w)?;
    assert_eq!((status.members.len(), status.pending), (1, 2));
    // Fewer recipients, and still the owner's word before anything leaves.
    let head = status.recipient_review_head.unwrap();
    h.owner.confirm_recipients(&mut h.w, 3, head)?;
    assert!(matches!(
        h.owner.sync(&mut h.w, &h.relay, 25, false, &|| false)?,
        Outcome::Current { .. }
    ));
    assert_eq!(h.w.sync_pending()?, 0);
    assert!(
        h.peer
            .sync(&mut h.copy, &h.relay, 26, false, &|| false)
            .is_err()
    );
    assert!(
        h.copy
            .query("issue.get", &json!({"issue":h.first}), &|| false)
            .is_err()
    );
    assert!(h.copy.query("issue.get", &read, &|| false).is_ok());
    Ok(())
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn added_recipient_cannot_receive_a_racing_overlay_without_fresh_review() -> Result<()> {
    let Held {
        _operator,
        _dir,
        relay,
        mut w,
        mut owner,
        mut copy,
        mut peer,
        first,
    } = held()?;
    let held = owner.status(&w)?;
    let head = held.recipient_review_head.unwrap();
    assert_eq!((held.published_generation, held.pending), (2, 2));
    assert_eq!(held.members.len(), 2);
    assert_eq!(
        owner.sync(&mut w, &relay, 21, false, &|| false),
        Err(Error::Review)
    );
    owner.pause(&mut w, true)?;
    assert_eq!(
        owner.sync(&mut w, &relay, 21, true, &|| false),
        Err(Error::Review)
    );
    owner.pause(&mut w, false)?;
    assert_eq!(
        owner.confirm_recipients(&mut w, 1, head),
        Err(Error::Conflict)
    );
    queue(&mut w)?;
    assert_eq!(
        owner.confirm_recipients(&mut w, 2, head),
        Err(Error::Domain("stale"))
    );
    let mut owner = Device::resume(&w, owner.into_protector())?;
    let fresh = owner.status(&w)?;
    assert_eq!(fresh.pending, 3);
    assert_eq!(owner.head(&w)?, (2, 0));
    owner.confirm_recipients(&mut w, 2, fresh.recipient_review_head.unwrap())?;
    assert_eq!(owner.status(&w)?.recipient_review_head, None);
    assert_eq!(owner.head(&w)?, (2, 0));
    assert!(matches!(
        owner.sync(&mut w, &relay, 23, false, &|| false)?,
        Outcome::Current { .. }
    ));
    assert!(matches!(
        peer.sync(&mut copy, &relay, 24, false, &|| false)?,
        Outcome::Current { .. }
    ));
    assert_eq!(
        copy.query("issue.get", &json!({"issue":first}), &|| false)?["title"],
        "Private overlay"
    );
    assert_eq!(w.sync_pending()?, 0);
    Ok(())
}
