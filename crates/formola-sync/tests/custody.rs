#![cfg(unix)]
use formola_store::Workspace;
use formola_sync::{ChannelProtector, Device, Enrollment, Error, Protector, Relay, Result};
use std::{
    io::{Read, Write},
    os::unix::net::{UnixListener, UnixStream},
    thread,
};
use zeroize::Zeroizing;

fn pair() -> (ChannelProtector, UnixStream) {
    let (a, b) = UnixStream::pair().unwrap();
    (ChannelProtector::new(a).unwrap(), b)
}

#[test]
fn rejects_named_connections() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("endpoint");
    let listener = UnixListener::bind(&path).unwrap();
    let a = UnixStream::connect(&path).unwrap();
    let (b, _) = listener.accept().unwrap();
    assert!(ChannelProtector::new(a).is_err());
    assert!(ChannelProtector::new(b).is_err());
}

#[test]
fn distinguishes_absence_from_failure_and_closes_on_error() {
    for (response, expected) in [
        (&[1, 2, 0, 0][..], Error::Paused),
        (&[1, 3, 0, 0], Error::Revoked),
        (&[1, 4, 0, 0], Error::Continuity),
        (&[1, 5, 0, 0], Error::Storage),
        (&[1, 0, 4, 1], Error::Storage),
        (&[1, 0, 0, 0], Error::Storage),
        (&[2, 1, 0, 0], Error::Storage),
        (&[1, 1, 0, 1], Error::Storage),
        (&[1, 0, 0, 8, 1], Error::Storage),
        (&[], Error::Storage),
    ] {
        let (mut vault, mut peer) = pair();
        peer.write_all(response).unwrap();
        peer.shutdown(std::net::Shutdown::Write).unwrap();
        assert_eq!(vault.read().unwrap_err(), expected);
        assert_eq!(vault.replace(&[1]).unwrap_err(), expected);
        assert_eq!(vault.read().unwrap_err(), expected);
        let mut request = Vec::new();
        peer.read_to_end(&mut request).unwrap();
        assert_eq!(request, [1, 1, 0, 0]);
    }
}

#[test]
fn lost_acknowledgement_does_not_retry_or_reinitialize() {
    let (mut vault, mut peer) = pair();
    assert_eq!(vault.replace(&[9]), Err(Error::Continuity));
    peer.write_all(&[1, 1, 0, 0]).unwrap();
    assert!(vault.read().unwrap().is_none());
    assert_eq!(vault.replace(&[]), Err(Error::Invalid));
    assert_eq!(vault.replace(&[0; 1025]), Err(Error::Invalid));
    peer.shutdown(std::net::Shutdown::Write).unwrap();
    assert_eq!(vault.replace(&[9]), Err(Error::Unknown));
    assert_eq!(vault.read().unwrap_err(), Error::Unknown);
    let mut request = Vec::new();
    peer.read_to_end(&mut request).unwrap();
    assert_eq!(request, [1, 1, 0, 0, 1, 2, 0, 1, 9]);
}

// Independent fixture for the host wire format. No platform store or live data.
fn respond(
    mut peer: UnixStream,
    mut slot: Zeroizing<Vec<u8>>,
    lose_ack: Option<usize>,
) -> (usize, Zeroizing<Vec<u8>>) {
    let mut rotations = 0;
    while let Ok(version) = read_byte(&mut peer) {
        assert_eq!(version, 1);
        let mut header = [0; 3];
        peer.read_exact(&mut header).unwrap();
        let [op, hi, lo] = header;
        let len = usize::from(u16::from_be_bytes([hi, lo]));
        match (op, len) {
            (1, 0) if slot.is_empty() => peer.write_all(&[1, 1, 0, 0]).unwrap(),
            (1, 0) => {
                let [a, b] = (slot.len() as u16).to_be_bytes();
                peer.write_all(&[1, 0, a, b]).unwrap();
                peer.write_all(&slot).unwrap();
            }
            (2, 1..=1024) => {
                let mut next = Zeroizing::new(vec![0; len]);
                peer.read_exact(&mut next).unwrap();
                assert!(next != slot);
                slot = next;
                rotations += 1;
                if lose_ack == Some(rotations) {
                    break;
                }
                peer.write_all(&[1, 0, 0, 0]).unwrap();
            }
            _ => panic!("invalid custody request"),
        }
    }
    (rotations, slot)
}

fn read_byte(peer: &mut UnixStream) -> std::io::Result<u8> {
    let mut version = [0];
    peer.read_exact(&mut version)?;
    Ok(version[0])
}

#[derive(serde::Deserialize, zeroize::ZeroizeOnDrop)]
struct Canary {
    key: [u8; 32],
}

fn canary(vault: &dyn Protector) -> Result<Canary> {
    let bytes = vault.read()?.ok_or(Error::Continuity)?;
    ciborium::from_reader(bytes.as_slice()).map_err(|_| Error::Invalid)
}

fn check_files(root: &std::path::Path, keys: [&Canary; 2]) {
    for file in std::fs::read_dir(root).unwrap() {
        let file = file.unwrap();
        if file.file_type().unwrap().is_file() {
            let data = Zeroizing::new(std::fs::read(file.path()).unwrap());
            for canary in keys {
                let mut encoding = Zeroizing::new(Vec::new());
                ciborium::into_writer(&canary.key, &mut *encoding).unwrap();
                for bytes in [canary.key.as_slice(), encoding.as_slice()] {
                    assert!(!data.windows(bytes.len()).any(|window| window == bytes));
                }
            }
        }
    }
}

fn cycle(vault: ChannelProtector) -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.db");
    let mut workspace = Workspace::create(&path, "Synthetic")?;
    let expected = workspace.workspace().to_string();
    let relay = Relay::loopback(1234);
    let (prepare, kit) = Enrollment::prepare(&workspace, &relay, None, 11)?;
    let device = prepare.confirm(&mut workspace, &kit.export()?, Box::new(vault))?;
    let (version, sealed) = workspace.sync_record()?;
    let vault = device.into_protector();
    let first = canary(vault.as_ref())?;
    let mut device = Device::resume(&workspace, vault)?;
    device.pause(&mut workspace, true)?;
    assert_eq!(workspace.sync_record()?.0, version + 1);
    let vault = device.into_protector();
    let second = canary(vault.as_ref())?;
    assert!(first.key != second.key);
    check_files(dir.path(), [&first, &second]);
    drop(workspace);
    check_files(dir.path(), [&first, &second]);
    let mut workspace = Workspace::open(&path, &expected)?;
    let mut device = Device::resume(&workspace, vault)?;
    assert!(device.status(&workspace, 12)?.paused);
    workspace.sync_cas(version + 1, &sealed)?;
    assert!(matches!(
        device.status(&workspace, 13),
        Err(Error::Continuity)
    ));
    Ok(())
}

#[test]
fn fresh_anchor_per_durable_update_and_refuse_database_replay() {
    use std::os::fd::AsFd;
    if std::env::var("FORMOLA_CUSTODY_FIXTURE_WORKER").as_deref() == Ok("1") {
        let input = std::io::stdin().as_fd().try_clone_to_owned().unwrap();
        cycle(ChannelProtector::new(UnixStream::from(input)).unwrap()).unwrap();
        return;
    }
    let (vault, peer) = pair();
    let host = thread::spawn(move || respond(peer, Zeroizing::default(), None));
    cycle(vault).unwrap();
    assert_eq!(host.join().unwrap().0, 2);
    if cfg!(target_os = "macos") || std::env::var("FORMOLA_TEST_SWIFT").as_deref() == Ok("1") {
        swift_cycle();
    }
}

// Include the macOS package's actual channel on Apple runners, or on a
// Linux host with a Swift 6 toolchain when FORMOLA_TEST_SWIFT=1 is set.
fn swift_cycle() {
    use std::process::Command;
    let dir = tempfile::tempdir().unwrap();
    let bin = dir.path().join("fixture");
    assert!(
        Command::new("swiftc")
            .args([
                "-swift-version",
                "6",
                "-parse-as-library",
                "../../apps/mac/Sources/FormolaProcess/Custody.swift",
                "tests/fixtures/CustodyFixture.swift",
                "-o"
            ])
            .arg(&bin)
            .status()
            .unwrap()
            .success()
    );
    assert!(
        Command::new(&bin)
            .arg(std::env::current_exe().unwrap())
            .env_clear()
            .status()
            .unwrap()
            .success()
    );
    eprintln!("Swift host / Rust replica fixture passed");
}

#[test]
fn interrupted_rotation_cannot_resume_with_the_old_database() -> Result<()> {
    let dir = tempfile::tempdir().unwrap();
    let mut workspace = Workspace::create(&dir.path().join("interrupted.db"), "Synthetic")?;
    let relay = Relay::loopback(1234);
    let (prepare, kit) = Enrollment::prepare(&workspace, &relay, None, 11)?;
    let (vault, peer) = pair();
    let host = thread::spawn(move || respond(peer, Zeroizing::default(), Some(2)));
    let mut device = prepare.confirm(&mut workspace, &kit.export()?, Box::new(vault))?;
    let before = workspace.sync_record()?;
    assert_eq!(device.pause(&mut workspace, true), Err(Error::Unknown));
    assert!(workspace.sync_record()? == before);
    drop(device);
    let (count, current) = host.join().unwrap();
    assert_eq!(count, 2);

    let (vault, peer) = pair();
    let restarted = thread::spawn(move || respond(peer, current, None));
    assert!(matches!(
        Device::resume(&workspace, Box::new(vault)),
        Err(Error::Continuity)
    ));
    assert_eq!(restarted.join().unwrap().0, 0);
    Ok(())
}
