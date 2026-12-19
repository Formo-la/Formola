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

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn added_recipient_cannot_receive_a_racing_overlay_without_fresh_review() -> Result<()> {
    let exe = std::env::var_os("FORMOLA_SELF_HOST").unwrap();
    let dir = tempfile::tempdir().unwrap();
    let db = dir.path().join("operator");
    let addr = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let _operator = Operator(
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
    kit.advance(&owner.publish(&mut w, &relay, Some(ticket.trim()), None, &|| false)?)?;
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
    kit.advance(&owner.publish(&mut w, &relay, None, None, &|| {
        if let Some(mut other) = concurrent.borrow_mut().take() {
            queue(&mut other).unwrap();
        }
        false
    })?)?;
    let (mut peer, mut copy) = join.install(
        &dir.path().join("member"),
        &relay,
        Box::<MemoryProtector>::default(),
        &|| false,
    )?;
    assert!(
        copy.query("issue.get", &json!({"issue":first}), &|| false)
            .is_err()
    );
    let mut owner = Device::resume(&w, owner.into_protector())?;
    let held = owner.status(&w, 21)?;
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
    let fresh = owner.status(&w, 22)?;
    assert_eq!(fresh.pending, 3);
    assert_eq!(owner.head(&w)?, (2, 0));
    owner.confirm_recipients(&mut w, 2, fresh.recipient_review_head.unwrap())?;
    assert_eq!(owner.status(&w, 22)?.recipient_review_head, None);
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
