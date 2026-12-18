#![cfg(feature = "server")]
#![forbid(unsafe_code)]
use formola_self_host::{
    Fault, credential, hash,
    native::{issue, open, request},
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::path::Path;

const OWNER: &str = "01010101010101010101010101010101";
fn fixture() -> Value {
    serde_json::from_str(include_str!("../../../contracts/hosted/relay.json")).unwrap()
}
fn input(name: &str) -> Vec<u8> {
    hex::decode(fixture()["cases"][name]["hex"].as_str().unwrap()).unwrap()
}
fn workspace() -> String {
    "02".repeat(32)
}
fn bearer() -> String {
    "77".repeat(32)
}
fn unpack(b: &[u8]) -> (Value, &[u8]) {
    let n = 4 + u32::from_be_bytes(b[..4].try_into().unwrap()) as usize;
    (serde_json::from_slice(&b[4..n]).unwrap(), &b[n..])
}
fn pack(mut h: Value, d: &[u8]) -> Vec<u8> {
    h["v"] = 1.into();
    h["handle"] = workspace().into();
    if h["slot"].is_null() {
        h["slot"] = OWNER.into()
    }
    let s = h.to_string().into_bytes();
    [(s.len() as u32).to_be_bytes().as_slice(), &s, d].concat()
}
fn send(db: &mut Connection, op: &str, h: Value, d: &[u8], t: u64) -> Result<Value, Fault> {
    request(db, op, &pack(h, d), &bearer(), "", t).map(|b| unpack(&b).0)
}
fn seed(db: &mut Connection) {
    let ticket = issue(db, &workspace(), "ticket", 1).unwrap();
    let b = input("activate");
    assert_eq!(
        request(db, "activate", &b, &bearer(), &ticket, 301),
        Err(Fault::Denied)
    );
    request(db, "activate", &b, &bearer(), &ticket, 2).unwrap();
    assert_eq!(
        request(db, "activate", &b, &bearer(), &ticket, 3),
        Err(Fault::Denied)
    );
    for op in ["stage", "publish"] {
        request(db, op, &input(op), &bearer(), "", 3).unwrap();
    }
}
#[test]
fn vectors_and_recovery_filter() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    for name in [
        "append",
        "receipt",
        "read",
        "stale",
        "changed",
        "digest",
        "plaintext",
    ] {
        let f = fixture();
        let op = f["cases"][name]["route"]
            .as_str()
            .unwrap()
            .strip_prefix("/v1/")
            .unwrap();
        let status = request(&mut db, op, &input(name), &bearer(), "", 4)
            .map(|_| 200)
            .unwrap_or_else(|e| e.status().0);
        assert_eq!(Value::from(status), f["expected"][name], "{name}");
    }
    let first = request(&mut db, "append", &input("append"), &bearer(), "", 5).unwrap();
    assert_eq!(
        first,
        request(&mut db, "receipt", &input("receipt"), &bearer(), "", 6).unwrap()
    );
    let key = issue(&mut db, &workspace(), "recovery", 20).unwrap();
    let input = pack(json!({"gen":1,"index":0,"slot":"ab".repeat(16)}), &[]);
    assert_eq!(
        request(&mut db, "recovery", &input, &bearer(), "", 21),
        Err(Fault::Denied)
    );
    assert_eq!(
        request(&mut db, "recovery", &input, "", &"ee".repeat(32), 21),
        Err(Fault::Denied)
    );
    let page = request(&mut db, "recovery", &input, "", &key, 21).unwrap();
    let h = unpack(&page).0;
    assert_eq!(h["total"], 2);
    assert_eq!(h["frames"][0]["kind"], "descriptor");
    assert_eq!(h["frames"][1]["kind"], "archive");
    assert_eq!(
        request(&mut db, "recovery", &input, "", &key, 320),
        Err(Fault::Denied)
    );
    assert_eq!(
        request(&mut db, "checkpoint", &input, "", &key, 21),
        Err(Fault::Denied)
    );
}
#[test]
fn cut_fences_old_writer_and_exposes_commit() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let cut = "ab".repeat(16);
    let prev = send(&mut db, "head", json!({"gen":1}), &[], 5).unwrap()["prev"].clone();
    let mut h = json!({"gen":1,"head":0,"prev":prev,"cut":cut});
    send(&mut db, "pause", h.clone(), &[], 10).unwrap();
    assert_eq!(
        request(&mut db, "append", &input("append"), &bearer(), "", 11),
        Err(Fault::Busy)
    );
    h["roster"] = json!([{"slot":OWNER,"alias":OWNER,"digest":credential(&bearer()).unwrap()}]);
    h["frames"] = json!([{"id":cut,"size":1,"digest":hash(b"x")}]);
    send(&mut db, "transition", h.clone(), b"x", 12).unwrap();
    send(&mut db, "transition", h, b"x", 13).unwrap();
    let stage = input("stage");
    let (mut hdr, d) = unpack(&stage);
    hdr["gen"] = 2.into();
    hdr["cut"] = cut.clone().into();
    send(&mut db, "stage", hdr.clone(), d, 14).unwrap();
    send(&mut db, "stage", hdr, d, 90000).unwrap();
    let publish = json!({"gen":2,"cut":cut,"total":3});
    send(&mut db, "publish", publish.clone(), &[], 90001).unwrap();
    send(&mut db, "publish", publish, &[], 90002).unwrap();
    assert_eq!(
        request(&mut db, "append", &input("append"), &bearer(), "", 90003),
        Err(Fault::Stale)
    );
    assert_eq!(
        send(&mut db, "transitions", json!({"gen":1}), &[], 90004).unwrap()["cut"],
        cut
    );
    assert_eq!(
        send(&mut db, "cleanup", json!({"gen":2}), &[], 90005).unwrap()["cleanup"],
        false
    );
    send(&mut db, "retire", json!({"gen":2}), &[], 90006).unwrap();
    assert_eq!(
        send(&mut db, "head", json!({"gen":2}), &[], 90007),
        Err(Fault::Denied)
    );
    assert_eq!(
        issue(&mut db, &workspace(), "purge", 90010).unwrap(),
        "removed"
    );
}
#[test]
fn error_rolls_back_frame_ids_and_data() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    db.execute_batch("CREATE TRIGGER fail BEFORE UPDATE ON records WHEN NEW.key='state' BEGIN SELECT RAISE(ABORT,'injected'); END;").unwrap();
    assert_eq!(
        request(&mut db, "append", &input("append"), &bearer(), "", 10),
        Err(Fault::Storage)
    );
    db.execute_batch("DROP TRIGGER fail;").unwrap();
    assert_eq!(
        send(&mut db, "head", json!({"gen":1}), &[], 11).unwrap()["head"],
        0
    );
    request(&mut db, "append", &input("append"), &bearer(), "", 12).unwrap();
}

#[test]
fn maximum_checkpoint_is_paged_in_both_directions() {
    let mut db = open(Path::new(":memory:")).unwrap();
    let ticket = issue(&mut db, &workspace(), "ticket", 1).unwrap();
    request(
        &mut db,
        "activate",
        &input("activate"),
        &bearer(),
        &ticket,
        2,
    )
    .unwrap();
    let cut = fixture()["cases"]["activate"]["header"]["cut"].clone();
    let frame = vec![0xaa; 65536];
    let digest = hash(&frame);
    let page = frame.repeat(8);
    let begin = std::time::Instant::now();
    for i in 0..64_u64 {
        let index = i * 8;
        let frames: Vec<_> = (index..index + 8)
            .map(|p| {
                let kind = match p {
                    0 => "manifest",
                    1 => "descriptor",
                    _ => "archive",
                };
                json!({"id":format!("{p:032x}"),"size":65536,"kind":kind,"digest":digest})
            })
            .collect();
        send(
            &mut db,
            "stage",
            json!({"gen":1,"cut":cut,"index":index,"frames":frames}),
            &page,
            3 + 2 * i,
        )
        .unwrap();
    }
    send(
        &mut db,
        "publish",
        json!({"gen":1,"cut":cut,"total":512}),
        &[],
        135,
    )
    .unwrap();
    let (rows, bytes): (i64, i64) = db
        .query_row("SELECT count(*),sum(length(value)) FROM records", [], |r| {
            Ok((r.get(0)?, r.get(1)?))
        })
        .unwrap();
    assert_eq!(rows, 1025);
    assert!(bytes >= 33554432);
    for i in 0..64_u64 {
        let body = pack(json!({"gen":1,"index":i*8}), &[]);
        let output = request(&mut db, "checkpoint", &body, &bearer(), "", 136 + 2 * i).unwrap();
        let (h, raw) = unpack(&output);
        assert_eq!(h["frames"].as_array().unwrap().len(), 8);
        assert_eq!(h["total"], 512);
        assert_eq!(raw, page);
    }
    println!(
        "512-frame checkpoint: {rows} rows, {bytes} value bytes, {} ms for stage, publish and read",
        begin.elapsed().as_millis()
    );
    assert_eq!(
        send(
            &mut db,
            "pause",
            json!({"gen":1,"head":0,"prev":digest,"cut":"09".repeat(16)}),
            &[],
            300
        ),
        Err(Fault::Rate(86100))
    );
    send(
        &mut db,
        "pause",
        json!({"gen":1,"head":0,"prev":digest,"cut":"09".repeat(16)}),
        &[],
        86401,
    )
    .unwrap();
}
