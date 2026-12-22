use super::{mls::*, pairing::Offer, recovery::*, wire::*, *};
fn scope() -> Result<(Keys, Signer, RecoveryKit)> {
    let (signer, secret) = Signer::new()?;
    let keys = Keys::generate()?;
    let scope = Scope {
        handle: random()?,
        origin: Relay::loopback(42).origin().into(),
        verifier: signer.verifier()?,
        owner: keys.fingerprint(),
    };
    Ok((
        keys,
        signer,
        RecoveryKit::new(
            scope,
            Floor {
                r#gen: 1,
                digest: [0; 32],
            },
            1,
            secret,
        ),
    ))
}
fn initial() -> Head {
    Head {
        r#gen: 0,
        head: 0,
        prev: [0; 32],
    }
}
fn handshake() -> Result<(Pairing, Pairing)> {
    let (_, _, kit) = scope()?;
    let mut owner = Pairing::invite(Offer {
        profile: stream::Profile::Packed,
        scope: kit.scope.clone(),
        workspace: uuid::Uuid::new_v4().to_string(),
        at: initial(),
        slot: random()?,
        alias: random()?,
        person: "person".into(),
        name: "guest".into(),
    })?;
    let mut join = Pairing::join(&owner.code(), &Relay::loopback(42), None)?;
    assert_eq!(owner.mailbox(), join.mailbox());
    let hello = join.exchange(&[])?;
    let response = owner.exchange(&hello)?;
    let finished = join.exchange(&response)?;
    let hello = owner.exchange(&finished)?;
    assert!(join.exchange(&hello)?.is_empty());
    Ok((owner, join))
}
#[test]
fn compare_requires_both_approvals() -> Result<()> {
    let (mut owner, mut join) = handshake()?;
    let left = owner.compare()?.words;
    let right = join.compare()?.words;
    assert_eq!(left, right);
    owner.confirm(&right)?;
    join.confirm(&left)?;
    let flight = owner.exchange(&[])?;
    let reply = join.exchange(&flight)?;
    assert!(owner.exchange(&reply)?.is_empty());
    owner.admission()?;
    join.finish()?;
    // Both sides learn which workspace this is before anybody agrees.
    let (owner, join) = handshake()?;
    assert_eq!(owner.compare()?.workspace, join.compare()?.workspace);
    let (mut owner, _) = handshake()?;
    owner.offer.as_mut().ok_or(Error::Invalid)?.workspace = "Core".into();
    assert_eq!(owner.compare().err(), Some(Error::Authentication));
    let (mut owner, join) = handshake()?;
    assert_eq!(owner.confirm(&["no"]), Err(Error::Authentication));
    assert_eq!(owner.exchange(&[]), Err(Error::Cancelled));
    assert!(join.finish().is_err());
    let (mut owner, mut join) = handshake()?;
    owner.confirm(&join.compare()?.words)?;
    join.exchange(&owner.exchange(&[])?)?;
    assert!(owner.admission().is_err());
    assert!(join.finish().is_err());
    Ok(())
}
#[test]
fn pinned_tls_rejects_different_owner_and_replay() -> Result<()> {
    let (_, _, kit) = scope()?;
    let offer = Offer {
        profile: stream::Profile::Packed,
        scope: kit.scope.clone(),
        workspace: uuid::Uuid::new_v4().to_string(),
        at: initial(),
        slot: random()?,
        alias: random()?,
        person: "person".into(),
        name: "guest".into(),
    };
    let intended = Pairing::invite(offer.clone())?;
    let mut wrong = Pairing::invite(offer)?;
    let mut join = Pairing::join(&intended.code(), &Relay::loopback(42), None)?;
    let bytes = wrong.exchange(&join.exchange(&[])?)?;
    assert!(join.exchange(&bytes).is_err());
    let (mut owner, mut join) = handshake()?;
    owner.confirm(&join.compare()?.words)?;
    let bytes = owner.exchange(&[])?;
    join.exchange(&bytes)?;
    assert!(join.exchange(&bytes).is_err());
    Ok(())
}
#[test]
fn owner_and_peer_restart_then_revoke() -> Result<()> {
    let owner = Keys::generate()?;
    let handle = random()?;
    let pin = owner.fingerprint();
    let mut a = owner.create(handle)?;
    let guest = Candidate::new()?;
    let member = package_pin(&guest.package)?;
    let (_, welcome) = a.propose(Rotation::Add(&guest.package), vec![])?;
    let mut a = owner.load(handle, 1, &a.save()?)?;
    a.accept()?;
    let welcome = welcome.unwrap();
    let (peer, mut b) = guest.join(handle, 2, pin, &welcome)?;
    assert!(Candidate::new()?.join(handle, 2, pin, &welcome).is_err());
    a.verify_roster(crate::stream::Profile::Packed, pin, vec![pin, member])?;
    b.verify_roster(crate::stream::Profile::Packed, pin, vec![pin, member])?;
    let sealed = a.seal(b"sentinel-private", vec![1])?;
    assert!(!sealed.windows(16).any(|b| b == b"sentinel-private"));
    let bytes = b.save()?;
    assert!(peer.load(handle, 2, &bytes)?.open(&sealed, &[2]).is_err());
    b = peer.load(handle, 2, &bytes)?;
    assert_eq!(b.open(&sealed, &[1])?, (pin, b"sentinel-private".to_vec()));
    assert!(b.open(&sealed, &[1]).is_err());
    let missing = a.seal(b"offline delivery", vec![3])?;
    let second = a.seal(b"later", vec![4])?;
    b.open(&second, &[4])?;
    // A successful receive must not retain skipped application keys on disk.
    b = peer.load(handle, 2, &b.save()?)?;
    assert!(b.open(&missing, &[3]).is_err());
    let unseen = a.seal(b"old epoch", vec![5])?;
    let (commit, _) = a.propose(Rotation::Refresh, vec![2])?;
    a.accept()?;
    b.advance(&commit, &[2], pin)?;
    b = peer.load(handle, 3, &b.save()?)?;
    assert!(b.open(&unseen, &[5]).is_err());
    let msg = b.seal(b"member", vec![3])?;
    assert_eq!(a.open(&msg, &[3])?.0, member);
    let (remove, _) = a.propose(Rotation::Remove(member), vec![4])?;
    a.accept()?;
    assert!(b.advance(&remove, &[4], pin).is_err());
    assert!(b.open(&a.seal(b"owner only", vec![])?, &[]).is_err());
    Ok(())
}
#[test]
fn one_file_dual_recipient_and_independent_floor() -> Result<()> {
    let (_, mut signer, mut kit) = scope()?;
    let data = vec![9; 3 * FRAME];
    let (manifest, frames) = Archive::new(kit.scope.clone(), initial(), [0; 32], random()?, 1, 1)?
        .encrypt(&signer, &data)?;
    kit.floor.digest = manifest.digest;
    let mut kit = RecoveryKit::import(&kit.export()?)?;
    assert_eq!(*kit.open(&frames)?.1, data);
    assert_eq!(
        *Archive::decrypt(&kit.scope, &manifest.key, &frames)?.2,
        data
    );
    for mut bad in [
        frames.clone(),
        frames.clone(),
        frames.clone(),
        frames.clone(),
        frames.clone(),
    ]
    .into_iter()
    .enumerate()
    {
        match bad.0 {
            0 => bad.1[0].data[0] ^= 1,
            1 => bad.1[1].data[0] ^= 1,
            2 => {
                bad.1.pop();
            }
            3 => bad.1.swap(2, 3),
            _ => bad.1.push(frames[1].clone()),
        }
        assert!(kit.open(&bad.1).is_err())
    }
    let mut duplicate = frames.clone();
    duplicate[0].id = duplicate[1].id;
    assert!(kit.open(&duplicate).is_err());
    let old = signer.receipt(&kit.scope, &kit.floor)?;
    let floor = Floor {
        r#gen: 2,
        digest: random()?,
    };
    let receipt = signer.receipt(&kit.scope, &floor)?;
    let secret = signer.rotate()?;
    let replacement = RecoveryKit::new(kit.scope.clone(), floor.clone(), 2, secret);
    assert!(replacement.open(&frames).is_err());
    assert!(kit.advance(&signer.receipt(&kit.scope, &floor)?).is_err());
    kit.advance(&receipt)?;
    assert!(kit.open(&frames).is_err());
    assert_eq!(kit.advance(&old), Err(Error::Continuity));
    Ok(())
}
