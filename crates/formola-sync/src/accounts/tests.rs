//! Independent serialized account consumer. No sockets or real credentials.
use super::*;
use crate::MemoryProtector;
use serde_json::Value;

#[derive(Default)]
struct Directory {
    time: u64,
    proof: String,
    attempts: u8,
    polls: u8,
    body: Vec<u8>,
    lose: &'static str,
    stale: bool,
    late_reply: bool,
    takes: u64,
    calls: usize,
    messages: Vec<Value>,
    reference: String,
    full: bool,
    replaced: String,
    closing: u8,
}
const ORIGIN: &str = "https://accounts.example.com";
impl Boundary for Directory {
    fn origin(&self) -> &str {
        ORIGIN
    }
    fn now(&self) -> u64 {
        1000 + self.time
    }
    fn post(&mut self, r: Request<'_>, _: Cancel<'_>) -> Result<Response> {
        self.calls += 1;
        assert!(r.content_type == "application/json" && r.authorization.is_none());
        let body: Value = serde_json::from_slice(r.body).unwrap();
        let transaction = "ab".repeat(32);
        let session = "cd".repeat(32);
        let account = "42".repeat(16);
        let handle = "ee".repeat(32);
        let alias = "aa".repeat(16);
        match r.path {
            "/v1/device" | "/v1/capacity" => assert!(r.credential.is_none()),
            "/v1/poll" | "/v1/confirm" | "/v1/cancel" => {
                let (key, val) = r.credential.unwrap();
                assert!(
                    key == "x-formola-initiator"
                        && hex::encode(hash(&hex::decode(val).unwrap())) == self.proof
                );
                if r.path != "/v1/confirm" {
                    assert!(body == json!({"transaction":transaction}));
                }
            }
            _ => assert!(r.credential == Some(("x-formola-session", session.as_str()))),
        }
        let mut status = 200;
        let data = match r.path {
            "/v1/capacity" => {
                assert_eq!(body, json!({}));
                json!({"available":false})
            }
            "/v1/device" => {
                self.proof = body["initiator"].as_str().unwrap().into();
                assert!(body == json!({"initiator":self.proof}) && self.proof.len() == 64);
                json!({"transaction":transaction,"code":"test","url":"https://github.com/login/device","interval":1,"expires":1300})
            }
            "/v1/poll" => {
                self.polls += 1;
                if self.polls == 1 {
                    status = 202;
                    json!({"pending":true,"interval":6})
                } else {
                    json!({"account":"123","revoked":true,"login":"octocat"})
                }
            }
            "/v1/cancel" => json!({"canceled":true}),
            "/v1/confirm" => {
                let mut expected = json!({"transaction":transaction,"account":"123"});
                if self.full {
                    status = 202;
                    self.full = false;
                    json!({"sessions":[{"id":"0d".repeat(32),"issued":5,"expires":5000}]})
                } else {
                    if !self.replaced.is_empty() {
                        expected["replace"] = self.replaced.clone().into();
                    }
                    assert_eq!(body, expected);
                    json!({"account":account,"session":session,"expires":self.now()+30*86400})
                }
            }
            "/v1/reserve" => {
                assert_eq!(body.as_object().unwrap().len(), 3);
                for (key, n) in [("op", 16), ("slot", 16), ("digest", 32)] {
                    assert_eq!(hex::decode(body[key].as_str().unwrap()).unwrap().len(), n);
                }
                self.attempts += 1;
                if self.attempts == 1 {
                    self.body = r.body.to_vec();
                    return Err(Error::Unknown);
                }
                assert!(self.body == r.body);
                json!({"handle":handle,"alias":alias,"expires":self.now()+1800})
            }
            "/v1/initialize" => {
                assert!(body == json!({"confirmed":true,"handle":handle}));
                json!({"ticket":"cc".repeat(32),"expires":self.now()+300})
            }
            "/v1/recovery-info" => {
                assert!(body == json!({"handle":handle}));
                json!({"gen":if self.stale{0}else{2}})
            }
            "/v1/discover" => {
                assert!(body == json!({}));
                json!({"workspaces":[{"handle":handle,"alias":alias,"slots":[{"slot":"10".repeat(16),"owner":true}]}],
                    "invitations":[{"handle":handle,"expires":self.now()+300}]})
            }
            "/v1/pair" => {
                assert!(
                    body.as_object().unwrap().len() == 3
                        && body["ref"].as_str().unwrap().len() == 64
                );
                self.reference = body["ref"].as_str().unwrap().to_owned();
                json!({"handle":handle,"alias":alias,"seconds":300})
            }
            "/v1/send" => {
                assert_eq!(body.as_object().unwrap().len(), 3);
                assert!(body["ref"] == self.reference);
                let seq = self.messages.len();
                assert!(body["seq"] == seq && seq < 24);
                let payload = body["payload"].as_str().unwrap();
                let bytes = hex::decode(payload).unwrap();
                assert!((1..=16384).contains(&bytes.len()) && hex::encode(bytes) == payload);
                self.messages.push(json!({"seq":seq,"payload":payload}));
                json!({"seq":seq})
            }
            "/v1/receive" => {
                assert_eq!(body, json!({"ref":self.reference}));
                json!({"messages":self.messages})
            }
            "/v1/abort" => {
                assert_eq!(body, json!({"ref":self.reference}));
                self.messages.clear();
                self.reference.clear();
                json!({"ended":true})
            }
            "/v1/sessions" => {
                assert_eq!(body, json!({}));
                json!({"sessions":[{"id":"0c".repeat(32),"issued":900,"expires":9000,"current":true},
                    {"id":"0d".repeat(32),"issued":5,"expires":5000,"current":false}]})
            }
            "/v1/revoke" => {
                assert_eq!(body, json!({"session":"0d".repeat(32)}));
                json!({"revoked":true})
            }
            "/v1/close" => {
                assert_eq!(body, json!({}));
                self.closing += 1;
                if self.closing == 1 {
                    status = 202;
                    json!({"closed":false,"owned":1,"copies":false,"fresh":true})
                } else {
                    json!({"closed":true})
                }
            }
            "/v1/signout" => {
                assert!(body == json!({}));
                json!({"signedOut":true})
            }
            _ => panic!("unexpected account endpoint"),
        };
        if self.late_reply {
            self.time = 301;
        }
        self.time += self.takes;
        if self.lose == r.path {
            return Err(Error::Unknown);
        }
        Ok(Response {
            status,
            body: Zeroizing::new(serde_json::to_vec(&data).unwrap()),
        })
    }
}
fn profile() -> Result<DeviceFlow<Directory>> {
    let mut f = DeviceFlow::start(Directory::default(), Relay::loopback(1234), &|| false)?;
    assert_eq!(
        f.challenge(),
        ("https://github.com/login/device", "test", 1300)
    );
    assert!(matches!(f.poll(&|| false), Err(Error::Waiting)));
    f.boundary.time = 1;
    assert!(matches!(f.poll(&|| false), Err(Error::Waiting)));
    assert_eq!(f.next_poll(), 1007);
    f.boundary.time = 7;
    let p = f.poll(&|| false)?;
    assert!(p.revoked && p.account == "123");
    assert_eq!(p.login.as_deref(), Some("octocat"));
    assert_eq!(f.boundary.polls, 2);
    Ok(f)
}
/// A question that comes too early is misuse, and the service ends the sign-in.
#[test]
fn the_next_question_counts_from_the_end_of_the_last_one() -> Result<()> {
    for (lost, next) in [("/v1/poll", 1011), ("", 1016)] {
        let mut f = DeviceFlow::start(Directory::default(), Relay::loopback(1234), &|| false)?;
        f.boundary.time = 1;
        f.boundary.takes = 9;
        f.boundary.lose = lost;
        let first = f.poll(&|| false);
        assert!(matches!(first, Err(Error::Unknown)) != lost.is_empty());
        assert_eq!(f.next_poll(), next);
        f.boundary.takes = 0;
        f.boundary.lose = "";
        f.boundary.time = next - 1001;
        assert!(matches!(f.poll(&|| false), Err(Error::Waiting)));
        assert_eq!(f.boundary.polls, 1);
        f.boundary.time = next - 1000;
        assert_eq!(f.poll(&|| false)?.account, "123");
    }
    Ok(())
}
fn signed_in() -> Result<Hosted<Directory>> {
    match profile()?.confirm("123", None, &|| false)? {
        SignIn::Done(hosted) => Ok(*hosted),
        SignIn::Full(..) => Err(Error::Limit),
    }
}
#[test]
fn serialized_account_and_local_kit() -> Result<()> {
    let mut h = signed_in()?;
    let tmp = tempfile::tempdir().map_err(|_| Error::Storage)?;
    let mut w = Workspace::create(&tmp.path().join("test.db"), "Synthetic")?;
    let calls = h.boundary.calls;
    assert!(matches!(
        h.reserve(&w, Setup::default(), &|| true),
        Err(Error::Cancelled)
    ));
    assert_eq!(h.boundary.calls, calls);
    assert!(matches!(
        h.reserve(&w, Setup::default(), &|| false),
        Err(Error::Unknown)
    ));
    let (enrollment, kit) = h.reserve(&w, Setup::default(), &|| false)?;
    let mut d = enrollment.confirm(&mut w, &kit.export()?, Box::new(MemoryProtector::default()))?;
    let ticket = h.initialize(&w, &mut d, &|| false)?;
    let slot: Value = serde_json::from_slice(&h.boundary.body).unwrap();
    assert!(slot["slot"] == ticket.slot);
    assert!(matches!(
        h.activate(&mut w, &mut d, ticket, &|| true),
        Err(Error::Cancelled)
    ));
    let found = h.discover(&|| false)?;
    assert!(found.workspaces[0].slots[0].owner);
    assert_eq!(found.invitations[0].handle, "ee".repeat(32));
    assert_eq!(h.recovery_info(&kit, &|| false)?, 2);
    let mut newer = RecoveryKit::import(&kit.export()?)?;
    newer.floor.r#gen = 3;
    assert_eq!(h.recovery_info(&newer, &|| false), Err(Error::Continuity));
    h.boundary.stale = true;
    assert_eq!(h.recovery_info(&kit, &|| false), Err(Error::Unverified));
    let code = data_encoding::BASE32_NOPAD.encode(&[7; 32]);
    let reference = Pairing::reference(&code)?;
    h.pair(Some(&kit.handle()), &reference, &code, &|| false)?;
    h.sign_out(&|| false)
}
#[test]
fn cancellation_lost_confirmation_and_identity_substitution() -> Result<()> {
    profile()?.cancel(&|| false)?;
    assert!(matches!(
        profile()?.confirm("124", None, &|| false),
        Err(Error::Unverified)
    ));
    let mut f = profile()?;
    f.boundary.lose = "/v1/confirm";
    assert!(matches!(
        f.confirm("123", None, &|| false),
        Err(Error::Unknown)
    ));
    let mut f = profile()?;
    f.boundary.time = 300;
    assert!(matches!(
        f.confirm("123", None, &|| false),
        Err(Error::Expired)
    ));
    let mut h = signed_in()?;
    h.boundary.lose = "/v1/signout";
    assert_eq!(h.sign_out(&|| false), Err(Error::Unknown));
    Ok(())
}

#[test]
fn reject_ineligible_reservations_before_any_remote_call() -> Result<()> {
    let mut h = signed_in()?;
    let tmp = tempfile::tempdir().unwrap();
    let sample = Workspace::sample(&tmp.path().join("sample.db"))?;
    let calls = h.boundary.calls;
    assert!(matches!(
        h.reserve(&sample, Setup::default(), &|| false),
        Err(Error::Domain("denied"))
    ));
    assert_eq!(h.boundary.calls, calls);
    assert!(h.reservation.is_none());
    let mut w = Workspace::create(&tmp.path().join("test.db"), "Synthetic")?;
    let (enroll, kit) = Enrollment::prepare(&w, h.relay()?, None, 10)?;
    let _device = enroll.confirm(&mut w, &kit.export()?, Box::new(MemoryProtector::default()))?;
    assert!(matches!(
        h.reserve(&w, Setup::default(), &|| false),
        Err(Error::Conflict)
    ));
    assert_eq!(h.boundary.calls, calls);
    assert!(h.reservation.is_none());
    Ok(())
}

#[test]
fn identity_reply_after_expiry_stays_unconfirmed() -> Result<()> {
    let mut f = DeviceFlow::start(Directory::default(), Relay::loopback(1234), &|| false)?;
    f.boundary.time = 1;
    assert!(matches!(f.poll(&|| false), Err(Error::Waiting)));
    f.boundary.time = 299;
    f.boundary.late_reply = true;
    assert!(matches!(f.poll(&|| false), Err(Error::Expired)));
    assert!(f.profile.is_none());
    let mut f = profile()?;
    f.boundary.late_reply = true;
    assert!(matches!(
        f.confirm("123", None, &|| false),
        Err(Error::Unknown)
    ));
    Ok(())
}

#[test]
fn fresh_recovery_and_offline_device_sign_out() -> Result<()> {
    let mut h = signed_in()?;
    let tmp = tempfile::tempdir().unwrap();
    let mut w = Workspace::create(&tmp.path().join("device.db"), "Synthetic")?;
    let (enroll, kit) = Enrollment::prepare(&w, h.relay()?, None, 10)?;
    let mut device =
        enroll.confirm(&mut w, &kit.export()?, Box::new(MemoryProtector::default()))?;
    let calls = h.boundary.calls;
    h.boundary.time += 300;
    assert_eq!(h.recovery_info(&kit, &|| false), Err(Error::Expired));
    assert_eq!(h.retrieve(&kit, 1, &|| false), Err(Error::Expired));
    assert_eq!(h.boundary.calls, calls);
    h.boundary.lose = "/v1/signout";
    assert_eq!(
        h.sign_out_device(&mut w, &mut device, &|| false),
        Err(Error::Unknown)
    );
    let mut device = Device::resume(&w, device.into_protector())?;
    assert!(device.status(&w)?.unlinked);
    assert_eq!(
        device.sync(&mut w, &Relay::loopback(1234), 400, true, &|| false),
        Err(Error::Authentication)
    );
    Ok(())
}

#[test]
fn a_full_account_replaces_only_a_chosen_place() -> Result<()> {
    let mut f = profile()?;
    f.boundary.full = true;
    let SignIn::Full(mut f, places) = f.confirm("123", None, &|| false)? else {
        panic!("nothing was full")
    };
    assert!(places.len() == 1 && !places[0].current);
    f.boundary.replaced = places[0].id.clone();
    assert!(matches!(
        profile()?.confirm("123", Some("not an id"), &|| false),
        Err(Error::Invalid)
    ));
    let SignIn::Done(mut h) = f.confirm("123", Some(&places[0].id), &|| false)? else {
        panic!("still full")
    };
    let places = h.sessions(&|| false)?;
    assert!(places[0].current && !places[1].current);
    h.revoke(&places[1].id, &|| false)?;
    let blocked = h.close(&|| false)?;
    assert!(!blocked.closed && blocked.owned == 1 && blocked.fresh);
    assert!(h.close(&|| false)?.closed);
    Ok(())
}

#[test]
fn a_saved_grant_returns_only_to_its_own_services() -> Result<()> {
    let h = signed_in()?;
    let saved = h.grant().seal()?;
    assert!(saved.len() < 512);
    let grant = Grant::open(&saved)?;
    assert_eq!(grant.login(), Some("octocat"));
    assert_eq!(grant.origins(), (ORIGIN, "http://127.0.0.1:1234"));
    let mut h = Hosted::resume(Directory::default(), Relay::loopback(1234), grant.clone())?;
    assert_eq!(h.discover(&|| false)?.workspaces.len(), 1);
    assert!(matches!(
        Hosted::resume(Directory::default(), Relay::loopback(1235), grant.clone()),
        Err(Error::Authentication)
    ));
    let late = Directory {
        time: 31 * 86400,
        ..Directory::default()
    };
    assert!(matches!(
        Hosted::resume(late, Relay::loopback(1234), grant),
        Err(Error::Expired)
    ));
    Ok(())
}

#[test]
fn anonymous_capacity_and_changed_mailbox_prefix() -> Result<()> {
    let mut directory = Directory::default();
    assert!(!capacity(&mut directory, &|| false)?);
    let mut h = signed_in()?;
    let code = data_encoding::BASE32_NOPAD.encode(&[7; 32]);
    let mut p = h.pair(
        Some(&"ee".repeat(32)),
        &Pairing::reference(&code)?,
        &code,
        &|| false,
    )?;
    h.advance_pairing(&mut p, &|| false)?;
    assert_eq!(h.boundary.messages.len(), 1);
    assert_eq!(h.advance_pairing(&mut p, &|| false), Err(Error::Waiting));
    h.boundary.messages[0]["payload"] = "00".into();
    assert_eq!(h.advance_pairing(&mut p, &|| false), Err(Error::Unverified));
    assert_eq!(p.exchange(&[]), Err(Error::Cancelled));
    h.abort_pairing(p, &|| false)?;
    assert!(h.boundary.messages.is_empty());
    Ok(())
}
