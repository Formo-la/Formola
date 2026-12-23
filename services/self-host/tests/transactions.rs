#![cfg(feature = "server")]
#![forbid(unsafe_code)]
use formola_self_host::{
    Auth, Fault, Records, credential, handle, hash,
    native::{issue, open, request},
    parse,
};
use rusqlite::Connection;
use serde_json::{Value, json};
use std::{cell::RefCell, collections::BTreeMap, path::Path};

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
/// The owner alone, at the start of generation one.
fn cut(db: &mut Connection, id: &str) -> Value {
    let prev = send(db, "head", json!({"gen":1}), &[], 5).unwrap()["prev"].clone();
    json!({"gen":1,"head":0,"prev":prev,"cut":id})
}
fn commit(mut h: Value, added: Option<Value>) -> Value {
    let id = h["cut"].clone();
    let owner = json!({"slot":OWNER,"alias":OWNER,"digest":credential(&bearer()).unwrap()});
    h["roster"] = Value::Array([Some(owner), added].into_iter().flatten().collect());
    h["frames"] = json!([{"id":id,"size":1,"digest":hash(b"x")}]);
    h
}
#[test]
fn a_cut_the_owner_gave_up_never_commits() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let none = "00".repeat(16);
    let [first, second] = ["ab", "cd"].map(|c| cut(&mut db, &c.repeat(16)));
    send(&mut db, "pause", first.clone(), &[], 10).unwrap();
    // The same request again does not lengthen the lease.
    send(&mut db, "pause", first.clone(), &[], 100).unwrap();
    assert_eq!(
        request(&mut db, "append", &input("append"), &bearer(), "", 129),
        Err(Fault::Busy)
    );
    // It ran out, and the owner has a newer cut. Late copies of the older
    // requests may arrive in any order.
    send(&mut db, "pause", second.clone(), &[], 200).unwrap();
    for t in 201..204 {
        assert_eq!(
            send(&mut db, "pause", first.clone(), &[], t),
            Err(Fault::Stale)
        );
        assert_eq!(
            send(&mut db, "transition", commit(first.clone(), None), b"x", t),
            Err(Fault::Stale)
        );
    }
    // Giving that one up as well lets everyone write again at once.
    let resume = cut(&mut db, &none);
    for t in 204..206 {
        send(&mut db, "pause", resume.clone(), &[], t).unwrap();
    }
    for old in [&first, &second] {
        assert_eq!(
            send(&mut db, "pause", old.clone(), &[], 206),
            Err(Fault::Stale)
        );
        assert_eq!(
            send(&mut db, "transition", commit(old.clone(), None), b"x", 206),
            Err(Fault::Stale)
        );
    }
    let third = cut(&mut db, &"ef".repeat(16));
    send(&mut db, "pause", third.clone(), &[], 207).unwrap();
    send(&mut db, "transition", commit(third, None), b"x", 208).unwrap();
    // An accepted cut can only go forward.
    assert_eq!(send(&mut db, "pause", resume, &[], 209), Err(Fault::Busy));
}
#[test]
fn writers_continue_as_soon_as_a_cut_is_given_up() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let first = cut(&mut db, &"ab".repeat(16));
    send(&mut db, "pause", first.clone(), &[], 10).unwrap();
    let resume = cut(&mut db, &"00".repeat(16));
    send(&mut db, "pause", resume, &[], 11).unwrap();
    request(&mut db, "append", &input("append"), &bearer(), "", 12).unwrap();
    // The position moved, which voids every cut made for the one before.
    for op in ["pause", "transition"] {
        let h = if op == "pause" {
            first.clone()
        } else {
            commit(first.clone(), None)
        };
        let data: &[u8] = if op == "pause" { &[] } else { b"x" };
        assert_eq!(send(&mut db, op, h, data, 13), Err(Fault::Stale), "{op}");
    }
}
#[test]
fn an_upload_continues_where_the_server_says() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let first = cut(&mut db, &"ab".repeat(16));
    let head = |db: &mut Connection, t| send(db, "head", json!({"gen":1}), &[], t).unwrap();
    assert!(head(&mut db, 9).get("index").is_none());
    send(&mut db, "pause", first.clone(), &[], 10).unwrap();
    let reply = send(&mut db, "transition", commit(first.clone(), None), b"x", 11);
    assert_eq!(reply.unwrap()["index"], 0);
    let mut part = |index: usize, t: u64| {
        let kind = ["manifest", "descriptor", "archive"][index];
        let data = [index as u8 + 1; 9];
        let frame =
            json!({"id":format!("{:032x}", index + 1),"size":9,"kind":kind,"digest":hash(&data)});
        let h = json!({"gen":2,"cut":first["cut"],"index":index,"frames":[frame]});
        send(&mut db, "stage", h, &data, t).map(|r| r["index"].clone())
    };
    assert_eq!(part(0, 12), Ok(json!(1)));
    assert_eq!(part(1, 13), Ok(json!(2)));
    // Sent twice, because the answer to it was lost.
    assert_eq!(part(1, 14), Ok(json!(2)));
    // A day later the parts are needed again from the start.
    assert_eq!(part(2, 11 + 86400), Err(Fault::Stale));
    assert_eq!(part(0, 12 + 86400), Ok(json!(1)));
    assert_eq!(head(&mut db, 13 + 86400)["index"], 1);
    assert_eq!(head(&mut db, 13 + 2 * 86400)["index"], 0);
}
fn enroll(db: &mut Connection, key: &str, mut body: Value, now: u64) -> Result<Value, Fault> {
    body["handle"] = workspace().into();
    if body.get("ticket").is_none() {
        body["ticket"] = "ce".repeat(32).into();
    }
    request(db, "enroll", body.to_string().as_bytes(), key, "", now)
        .map(|reply| serde_json::from_slice(&reply).unwrap())
}
#[test]
fn one_link_is_open_only_until_expiry_replacement_or_withdrawal() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let key = bearer();
    let offer = json!({"action":"open","owner":OWNER,"expires":10});
    let close = json!({"action":"close","owner":OWNER});
    let inspect = json!({"action":"inspect","owner":OWNER});
    let mut bad = offer.clone();
    bad["slot"] = OWNER.into();
    assert_eq!(enroll(&mut db, &key, bad, 5), Err(Fault::Invalid));
    assert_eq!(
        enroll(&mut db, &"88".repeat(32), offer.clone(), 5),
        Err(Fault::Denied)
    );
    let mut later = offer.clone();
    later["expires"] = 604806.into();
    assert_eq!(enroll(&mut db, &key, later.clone(), 5), Err(Fault::Denied));
    enroll(&mut db, &key, offer.clone(), 5).unwrap();
    assert_eq!(enroll(&mut db, &key, later.clone(), 6), Err(Fault::Denied));
    assert_eq!(enroll(&mut db, &key, inspect.clone(), 9), Ok(json!({})));
    assert_eq!(
        enroll(&mut db, &key, inspect.clone(), 10),
        Err(Fault::Denied)
    );
    let retained: u32 = db
        .query_row(
            "SELECT COUNT(*) FROM records WHERE key='enrollment'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(retained, 0);
    later["ticket"] = "cd".repeat(32).into();
    enroll(&mut db, &key, later, 11).unwrap();
    assert_eq!(enroll(&mut db, &key, close.clone(), 12), Err(Fault::Denied));
    let mut updated = close;
    updated["ticket"] = "cd".repeat(32).into();
    for t in [13, 14] {
        enroll(&mut db, &key, updated.clone(), t).unwrap();
    }
    let mut old = inspect;
    old["ticket"] = "cd".repeat(32).into();
    assert_eq!(enroll(&mut db, &key, old, 15), Err(Fault::Denied));
}
#[test]
fn a_device_on_its_way_in_is_told_to_wait() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let (slot, secret) = ("03".repeat(16), "88".repeat(32));
    let member = json!({"slot":slot,"alias":slot,"digest":credential(&secret).unwrap()});
    let ask = |db: &mut Connection, t| {
        let b = pack(json!({"slot":slot,"gen":2,"index":0}), &[]);
        request(db, "checkpoint", &b, &secret, "", t).map(|b| unpack(&b).0["total"].clone())
    };
    let key = bearer();
    let offer = json!({"action":"open","owner":OWNER,"expires":604805});
    let inspect = json!({"action":"inspect","owner":OWNER});
    let deliver = json!({"action":"deliver","owner":OWNER,"payload":"sealed_answer-1"});
    let check = json!({"action":"check","slot":slot});
    let mut apply = json!({"action":"apply","slot":slot});
    enroll(&mut db, &key, offer.clone(), 5).unwrap();
    for invalid in ["".into(), "==".into(), "a".repeat(12001)] {
        apply["payload"] = invalid.into();
        assert_eq!(
            enroll(&mut db, &secret, apply.clone(), 5),
            Err(Fault::Invalid)
        );
    }
    apply["payload"] = "sealed_request-1".into();
    enroll(&mut db, &secret, apply.clone(), 6).unwrap();
    apply["payload"] = "retry".into();
    assert_eq!(
        enroll(&mut db, &"99".repeat(32), apply.clone(), 6),
        Err(Fault::Denied)
    );
    enroll(&mut db, &secret, apply, 7).unwrap();
    enroll(&mut db, &key, offer, 8).unwrap();
    assert_eq!(
        enroll(&mut db, &key, inspect, 8),
        Ok(json!({"payload":"sealed_request-1"}))
    );
    assert_eq!(enroll(&mut db, &secret, check.clone(), 8), Ok(json!({})));
    assert_eq!(
        enroll(&mut db, &key, deliver.clone(), 8),
        Err(Fault::Denied)
    );
    assert_eq!(ask(&mut db, 9), Err(Fault::Denied));
    let first = cut(&mut db, &"ab".repeat(16));
    send(&mut db, "pause", first.clone(), &[], 10).unwrap();
    assert_eq!(ask(&mut db, 11), Err(Fault::Denied));
    let adding = commit(first.clone(), Some(member));
    send(&mut db, "transition", adding, b"x", 12).unwrap();
    assert_eq!(ask(&mut db, 13), Err(Fault::Busy));
    let mut data = vec![];
    let mut frames = vec![];
    for (i, kind) in ["manifest", "descriptor", "archive", "welcome"]
        .iter()
        .enumerate()
    {
        let part = [i as u8 + 1; 9];
        frames.push(
            json!({"id":format!("{:032x}", i + 1),"size":9,"kind":kind,"digest":hash(&part)}),
        );
        data.extend(part);
    }
    let upload = json!({"gen":2,"cut":first["cut"],"index":0,"frames":frames});
    send(&mut db, "stage", upload, &data, 14).unwrap();
    assert_eq!(
        enroll(&mut db, &key, deliver.clone(), 15),
        Err(Fault::Denied)
    );
    assert_eq!(ask(&mut db, 15), Err(Fault::Busy));
    let publish = json!({"gen":2,"cut":first["cut"],"total":4});
    send(&mut db, "publish", publish, &[], 16).unwrap();
    enroll(&mut db, &key, deliver, 17).unwrap();
    enroll(
        &mut db,
        &key,
        json!({"action":"deliver","owner":OWNER,"payload":"retry"}),
        17,
    )
    .unwrap();
    assert_eq!(enroll(&mut db, &key, check.clone(), 17), Err(Fault::Denied));
    assert_eq!(
        enroll(&mut db, &secret, check, 17),
        Ok(json!({"payload":"sealed_answer-1"}))
    );
    assert_eq!(ask(&mut db, 17), Ok(json!(4)));
}
#[test]
fn only_the_owner_hears_twice_that_a_group_ended() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    for t in 5..8 {
        let reply = send(&mut db, "retire", json!({"gen":1}), &[], t).unwrap();
        assert_eq!(reply["retired"], true);
    }
    let other = pack(json!({"slot":"03".repeat(16),"gen":1}), &[]);
    assert_eq!(
        request(&mut db, "retire", &other, &"88".repeat(32), "", 8),
        Err(Fault::Denied)
    );
    assert_eq!(
        send(&mut db, "head", json!({"gen":1}), &[], 9),
        Err(Fault::Denied)
    );
}
/// The hosted adapter's side of the transaction, without its Worker.
#[derive(Default)]
struct Memory(RefCell<BTreeMap<String, Vec<u8>>>);
impl Records for Memory {
    fn get(&self, k: &str) -> Result<Option<Vec<u8>>, Fault> {
        Ok(self.0.borrow().get(k).cloned())
    }
    fn set(&self, k: &str, v: &[u8]) -> Result<(), Fault> {
        self.0.borrow_mut().insert(k.into(), v.into());
        Ok(())
    }
    fn delete(&self, k: &str) -> Result<(), Fault> {
        self.0.borrow_mut().remove(k);
        Ok(())
    }
    fn clean(&self, prefix: &str) -> Result<u32, Fault> {
        let before = self.0.borrow().len();
        self.0.borrow_mut().retain(|k, _| !k.starts_with(prefix));
        Ok((before - self.0.borrow().len()) as u32)
    }
}
#[test]
fn an_ended_invitation_is_a_different_refusal() {
    let db = Memory::default();
    let digest = credential(&bearer()).unwrap();
    let call = |op: &str, body: &[u8], admitted: &[&str], now: u64| {
        let admitted = admitted.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let auth = Auth {
            digest: &digest,
            alias: OWNER,
            now,
            initialize: op == "activate",
            recovery: false,
            admitted: &admitted,
        };
        handle(&db, op, parse(op, body)?, auth).map(|b| unpack(&b).0)
    };
    for op in ["activate", "stage", "publish"] {
        call(op, &input(op), &["none"], 2).unwrap();
    }
    let head = call("head", &pack(json!({"gen":1}), &[]), &["none"], 3).unwrap();
    let first = json!({"gen":1,"head":0,"prev":head["prev"],"cut":"ab".repeat(16)});
    call("pause", &pack(first.clone(), &[]), &["none"], 4).unwrap();
    let (slot, alias, secret) = ("03".repeat(16), "04".repeat(16), hash(b"device"));
    let member = json!({"slot":slot,"alias":alias,"digest":secret});
    let adding = pack(commit(first, Some(member)), b"x");
    let grant = format!("1:{alias}:{slot}:{secret}");
    let older = format!("0:{alias}:{slot}:{secret}");
    for admitted in [["none"], [older.as_str()]] {
        assert_eq!(
            call("transition", &adding, &admitted, 5),
            Err(Fault::Invitation)
        );
    }
    assert_eq!(Fault::Invitation.status(), (403, "invitation"));
    call("transition", &adding, &[&grant], 6).unwrap();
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
    let recovery = issue(&mut db, &workspace(), "recovery", 265).unwrap();
    let mut index = 0;
    for i in 0..64_u64 {
        let body = pack(json!({"gen":1, "index":index, "slot":"ef".repeat(16)}), &[]);
        let output = request(&mut db, "recovery", &body, "", &recovery, 266 + 2 * i).unwrap();
        let (h, raw) = unpack(&output);
        let frames = h["frames"].as_array().unwrap();
        assert_eq!(h["total"], 511);
        assert_eq!(h["index"], index);
        for metadata in frames {
            index += 1;
            assert_eq!(metadata["id"], format!("{index:032x}"));
            assert_eq!(
                metadata["kind"],
                if index == 1 { "descriptor" } else { "archive" }
            );
        }
        assert_eq!(raw, &page[..frames.len() * 65536]);
    }
    assert_eq!(index, 511);
    println!(
        "512-frame checkpoint: {rows} rows, {bytes} value bytes, {} ms for stage, publish, read and recovery",
        begin.elapsed().as_millis()
    );
    assert_eq!(
        send(
            &mut db,
            "pause",
            json!({"gen":1,"head":0,"prev":digest,"cut":"09".repeat(16)}),
            &[],
            420
        ),
        Err(Fault::Rate(85980))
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

#[test]
fn retirement_must_name_the_current_generation() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    assert_eq!(
        send(&mut db, "retire", json!({"gen":2}), &[], 4),
        Err(Fault::Stale)
    );
    send(&mut db, "head", json!({"gen":1}), &[], 5).unwrap();
}

#[test]
fn recovery_cannot_claim_an_enrolled_slot() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let key = issue(&mut db, &workspace(), "recovery", 20).unwrap();
    let input = pack(json!({"gen":1,"index":0}), &[]);
    assert_eq!(
        request(&mut db, "recovery", &input, "", &key, 21).err(),
        Some(Fault::Denied)
    );
}

#[test]
fn append_rejects_null_stage_field() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let append = input("append");
    let (mut h, d) = unpack(&append);
    h["frames"][0]["kind"] = Value::Null;
    assert_eq!(send(&mut db, "append", h, d, 4).err(), Some(Fault::Invalid));
}

#[test]
fn store_version_protects_operator_and_mailbox_paths() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    db.execute_batch("UPDATE records SET value=CAST(json_set(CAST(value AS TEXT),'$.format',2) AS BLOB) WHERE key='state'").unwrap();
    assert_eq!(
        issue(&mut db, &workspace(), "recovery", 10).err(),
        Some(Fault::Version)
    );
    let h = pack(json!({"index":0}), &[]);
    assert_eq!(
        request(&mut db, "invite", &h, &bearer(), &"66".repeat(32), 10).err(),
        Some(Fault::Version)
    );
}

#[test]
fn only_named_fields_define_wire_records() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let command = |n| {
        let data = json!([1, workspace(), OWNER, n]).to_string();
        [
            (data.len() as u32).to_be_bytes().as_slice(),
            data.as_bytes(),
        ]
        .concat()
    };
    let mut failures = Vec::new();
    for (op, n) in [("head", 1), ("invite", 0)] {
        let ticket = if op == "invite" {
            "aa".repeat(32)
        } else {
            String::new()
        };
        if request(&mut db, op, &command(n), &bearer(), &ticket, 5) != Err(Fault::Invalid) {
            failures.push(op);
        }
    }
    let append = input("append");
    let (mut h, d) = unpack(&append);
    let f = &h["frames"][0];
    h["frames"][0] = json!([f["id"], f["size"], f["digest"]]);
    if send(&mut db, "append", h, d, 6) != Err(Fault::Invalid) {
        failures.push("frame");
    }
    assert!(
        failures.is_empty(),
        "unexpected positional records: {failures:?}"
    );
}

#[test]
fn team_activation_requires_distinct_operator_capability_and_ticket() {
    for hosted in [true, false] {
        let (caps, _) = unpack(&formola_self_host::capabilities(hosted).unwrap());
        assert_eq!(
            caps["operations"]
                .as_array()
                .unwrap()
                .contains(&json!("activate-team16")),
            !hosted
        );
    }
    let mut db = open(Path::new(":memory:")).unwrap();
    let activate = input("activate");
    assert!(formola_self_host::parse("activate-team16", &activate).is_err());
    assert_eq!(
        request(&mut db, "activate-team16", &activate, &bearer(), "", 2).err(),
        Some(Fault::Denied)
    );
    seed(&mut db);
    let frame = b"synthetic";
    let roster= (0..9).map(|i|json!({"alias":format!("{i:032x}"),"slot":format!("{i:032x}"),"digest":format!("{i:064x}")})).collect::<Vec<_>>();
    let h = json!({"gen":1,"head":0,"prev":"00".repeat(32),"cut":"11".repeat(16),
        "frames":[{"id":"22".repeat(16),"size":frame.len(),"digest":hash(frame)}],"roster":roster});
    assert_eq!(
        send(&mut db, "transition", h, frame, 4).err(),
        Some(Fault::Capacity)
    );
    assert!(send(&mut db, "head", json!({"gen":1}), &[], 5).is_ok());
}
fn mail(handle: &str, slot: &str, index: u32, d: &[u8]) -> Vec<u8> {
    let h = json!({"v":1,"handle":handle,"slot":slot,"index":index}).to_string();
    [(h.len() as u32).to_be_bytes().as_slice(), h.as_bytes(), d].concat()
}
#[test]
fn a_typed_code_finds_only_its_own_open_mailbox() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let (code, unnamed, peer) = ("90".repeat(32), "00".repeat(32), "88".repeat(32));
    let slot = "03".repeat(16);
    let find = |db: &mut Connection, code: &str, t| {
        request(db, "pair", &mail(&unnamed, &slot, 0, &[]), &peer, code, t)
    };
    // Nothing is open yet, and a refusal looks the same as a wrong code.
    assert_eq!(find(&mut db, &code, 5), Err(Fault::Denied));
    let invite = mail(&workspace(), OWNER, 0, &[]);
    let opened = request(&mut db, "invite", &invite, &bearer(), &code, 10).unwrap();
    assert!(unpack(&opened).0.get("handle").is_none());
    assert_eq!(find(&mut db, &"91".repeat(32), 11), Err(Fault::Denied));
    for op in ["send", "receive", "abort", "invite"] {
        let body = mail(&unnamed, &slot, 0, if op == "send" { b"x" } else { &[] });
        assert_eq!(
            request(&mut db, op, &body, &peer, &code, 11),
            Err(Fault::Denied),
            "{op}"
        );
    }
    assert_eq!(find(&mut db, &code, 310), Err(Fault::Denied));
    let reply = unpack(&find(&mut db, &code, 12).unwrap()).0;
    assert_eq!(
        reply,
        json!({"v":1,"index":0,"total":0,"expires":310,"handle":workspace()})
    );
    // One device per invitation. From here on it names the workspace.
    assert_eq!(find(&mut db, &code, 13), Err(Fault::Denied));
    let body = mail(&workspace(), &slot, 0, b"x");
    let sent = request(&mut db, "send", &body, &peer, "", 13).unwrap();
    assert!(unpack(&sent).0.get("handle").is_none());

    // An ended invitation leaves nothing to find.
    let next = "92".repeat(32);
    request(&mut db, "abort", &invite, &bearer(), "", 14).unwrap();
    assert_eq!(find(&mut db, &code, 15), Err(Fault::Denied));
    request(&mut db, "invite", &invite, &bearer(), &next, 16).unwrap();
    let rows = |db: &Connection| -> u32 {
        db.query_row(
            "SELECT count(*) FROM records WHERE handle='invitations'",
            [],
            |r| r.get(0),
        )
        .unwrap()
    };
    assert_eq!(rows(&db), 1);
    // Expiry, then a fresh one, replaces the row instead of collecting them.
    request(&mut db, "invite", &invite, &bearer(), &code, 316).unwrap();
    assert_eq!(rows(&db), 1);
    assert_eq!(find(&mut db, &next, 317), Err(Fault::Denied));
    // So does a new one while the last is still open, for its owner alone.
    let stranger = mail(&workspace(), &slot, 0, &[]);
    assert_eq!(
        request(&mut db, "invite", &stranger, &peer, &next, 317),
        Err(Fault::Denied)
    );
    request(&mut db, "invite", &invite, &bearer(), &next, 317).unwrap();
    assert_eq!(rows(&db), 1);
    assert_eq!(find(&mut db, &code, 317), Err(Fault::Denied));
    assert_eq!(
        unpack(&find(&mut db, &next, 317).unwrap()).0["expires"],
        617
    );
    // A membership change closes the mailbox and its entry together.
    send(&mut db, "retire", json!({"gen":1}), &[], 318).unwrap();
    assert_eq!(rows(&db), 0);
}
#[test]
fn an_old_kit_reads_the_current_generation_only_from_its_start() {
    let mut db = open(Path::new(":memory:")).unwrap();
    seed(&mut db);
    let cut = "ab".repeat(16);
    let prev = send(&mut db, "head", json!({"gen":1}), &[], 5).unwrap()["prev"].clone();
    let mut h = json!({"gen":1,"head":0,"prev":prev,"cut":cut});
    send(&mut db, "pause", h.clone(), &[], 10).unwrap();
    h["roster"] = json!([{"slot":OWNER,"alias":OWNER,"digest":credential(&bearer()).unwrap()}]);
    h["frames"] = json!([{"id":cut,"size":1,"digest":hash(b"x")}]);
    send(&mut db, "transition", h, b"x", 12).unwrap();
    let stage = input("stage");
    let (mut hdr, d) = unpack(&stage);
    hdr["gen"] = 2.into();
    hdr["cut"] = cut.clone().into();
    send(&mut db, "stage", hdr, d, 14).unwrap();
    let publish = json!({"gen":2,"cut":cut,"total":3});
    send(&mut db, "publish", publish, &[], 15).unwrap();

    let key = issue(&mut db, &workspace(), "recovery", 20).unwrap();
    let mut read = |generation: u32, index: u32, key: &str| {
        let body = pack(
            json!({"gen":generation,"index":index,"slot":"cd".repeat(16)}),
            &[],
        );
        request(&mut db, "recovery", &body, "", key, 21).map(|b| unpack(&b).0)
    };
    for generation in [1, 2] {
        let page = read(generation, 0, &key).unwrap();
        assert_eq!((&page["gen"], &page["index"]), (&json!(2), &json!(0)));
    }
    assert_eq!(read(1, 1, &key), Err(Fault::Stale));
    assert_eq!(read(3, 0, &key), Err(Fault::Stale));
    assert_eq!(read(1, 0, &"ee".repeat(32)), Err(Fault::Denied));
    // A device has to know its generation. This rule is for recovery alone.
    assert_eq!(
        send(&mut db, "checkpoint", json!({"gen":1,"index":0}), &[], 22),
        Err(Fault::Stale)
    );
}
