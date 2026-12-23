#![forbid(unsafe_code)]
#![cfg(unix)]
use formola_core::{Context, State};
use formola_publication::*;
use formola_store::Workspace;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, os::unix::fs::PermissionsExt};
use tempfile::TempDir;

const START: u64 = 1_800_000_000;
fn id(n: usize) -> String {
    format!("00000000-0000-4000-8000-{n:012x}")
}
fn binding() -> Binding {
    Binding {
        relay_origin: "https://sync.invalid".into(),
        management_origin: "https://control.invalid".into(),
        public_origin: "https://public.invalid".into(),
        handle: "7".repeat(64),
        slot: "8".repeat(32),
        account: "9".repeat(32),
    }
}
fn private() -> TempDir {
    tempfile::Builder::new()
        .permissions(std::fs::Permissions::from_mode(0o700))
        .tempdir()
        .unwrap()
}
fn command(s: &mut State, n: usize, m: &str, mut p: Value) {
    p["op"] = json!(id(n));
    p["incarnation"] = json!(s.incarnation());
    s.apply(&Context::local(&id(2000 + n), START), m, &p)
        .unwrap();
}
fn state(enabled: bool) -> State {
    let mut s = State::new(&id(1), "Hidden workspace", &id(2), &id(3), &id(4)).unwrap();
    let settings = s
        .query(&Context::local("", 0), "workspace.settings", &json!({}))
        .unwrap();
    if enabled {
        command(
            &mut s,
            100,
            "workspace.update",
            json!({"expected":settings["revision"],"patch":{"publishing":true}}),
        );
    }
    command(
        &mut s,
        101,
        "issue.create",
        json!({"issue":id(5),"fields":{"title":"نص <tag>","body":"Line 1\nLine 2","priority":"high","assignee":id(2),"due":"2030-01-01","labels":["B","A"]}}),
    );
    command(
        &mut s,
        102,
        "issue.create",
        json!({"issue":id(6),"fields":{"title":"Child","body":"private child body","parent":id(5),"rank":"0"}}),
    );
    command(
        &mut s,
        103,
        "comment.create",
        json!({"issue":id(5),"comment":id(7),"expected":id(2101),"body":"Private discussion"}),
    );
    s.bind(&id(2), &id(3), "Me", 0).unwrap();
    s
}

/// Synthetic boundaries. Simulate a consumed single-use permit and reply
/// loss independently of the production journal. No HTTP requests are made.
struct Service {
    now: u64,
    receipts: BTreeMap<String, Value>,
    posts: Vec<Value>,
    permit: Option<Value>,
    lose: bool,
    reject: bool,
    cancel_after_permit: bool,
    time_jump: u64,
    disable_during_permit: Option<Workspace>,
    stop_during_permit: Option<(Client, String)>,
    no_delivery: bool,
}
impl Service {
    fn new() -> Self {
        Self {
            now: START,
            receipts: BTreeMap::new(),
            posts: Vec::new(),
            permit: None,
            lose: false,
            reject: false,
            cancel_after_permit: false,
            time_jump: 0,
            disable_during_permit: None,
            stop_during_permit: None,
            no_delivery: false,
        }
    }
}
impl Transport for Service {
    fn now(&self) -> Result<u64> {
        Ok(self.now)
    }
    fn cancelled(&self) -> bool {
        self.cancel_after_permit && self.permit.is_some()
    }
    fn post(&mut self, origin: &str, route: Route, body: &Value) -> Result<Value> {
        if route.relay() {
            assert_eq!(origin, binding().relay_origin);
            assert!(body.get("copy").is_none());
            assert!(!body.to_string().contains("Child"));
        } else {
            assert_eq!(origin, binding().management_origin);
            for f in [
                "slot", "account", "policy", "key", "session", "device", "token",
            ] {
                assert!(body.get(f).is_none());
            }
        }
        match route {
            Route::Policy => {
                assert_eq!(body.as_object().unwrap().len(), 6);
                Ok(json!({"revision":body["revision"]}))
            }
            Route::Permit => {
                assert_eq!(body.as_object().unwrap().len(), 8);
                assert_eq!(body["op"].as_str().unwrap().len(), 32);
                assert_eq!(body["ref"].as_str().unwrap().len(), 64);
                if let Some(mut ws) = self.disable_during_permit.take() {
                    let settings = ws
                        .query("workspace.settings", &json!({}), &|| false)
                        .unwrap();
                    ws.execute(
                        "workspace.update",
                        &json!({"op":id(904),"incarnation":ws.incarnation(),
                        "expected":settings["revision"],"patch":{"publishing":false}}),
                        &|| false,
                    )
                    .unwrap();
                }
                if let Some((mut client, reference)) = self.stop_during_permit.take() {
                    client.stop_automatic_refresh(&reference)?;
                }
                self.permit = Some(body.clone());
                let deadline = self.now + 30;
                self.now += self.time_jump;
                Ok(json!({"permit":"1".repeat(64),"expires":deadline}))
            }
            Route::Write => {
                assert_eq!(body.as_object().unwrap().len(), 8);
                let permit = self.permit.take().unwrap();
                for k in ["handle", "ref", "edition", "projection", "action", "op"] {
                    assert_eq!(body[k], permit[k]);
                }
                if self.no_delivery {
                    return Err(Error::Unknown);
                }
                if self.reject {
                    return Err(Error::Rejected);
                }
                let copy = body["copy"].as_str().unwrap();
                assert_eq!(
                    body["projection"],
                    hex::encode(Sha256::digest(copy.as_bytes()))
                );
                let fields: Value = serde_json::from_str(copy).unwrap();
                let op = body["op"].as_str().unwrap().to_owned();
                let reply = json!({"op":op,"edition":body["edition"].as_u64().unwrap()+1,
                    "link":"a".repeat(64),"withdrawn":body["action"]=="withdraw",
                    "expires":if body["action"]=="update"&&fields.get("ttl").is_none(){Some(START+604800)}else{fields["ttl"].as_u64().map(|n|self.now+n*86400)}});
                self.posts.push(body.clone());
                self.receipts.insert(op, reply.clone());
                if self.lose {
                    self.lose = false;
                    return Err(Error::Unknown);
                }
                Ok(reply)
            }
            Route::Status => {
                assert_eq!(body.as_object().unwrap().len(), 2);
                Ok(json!({"receipt":self.receipts.get(body["op"].as_str().unwrap())}))
            }
        }
    }
}
struct Harness {
    ws: Workspace,
    auth: VerifiedSession,
    t: Service,
    c: Client,
    dir: TempDir,
}
impl Harness {
    fn open(s: State) -> Self {
        let dir = private();
        let ws = Workspace::join(&dir.path().join("workspace"), s, b"test-only").unwrap();
        let mut c = Client::open(&dir.path().join("published"), &ws, binding()).unwrap();
        let b = binding();
        let mut auth = VerifiedSession {
            account: b.account,
            handle: b.handle,
            slot: b.slot,
            sync_generation: ws.sync_record().unwrap().0,
            synchronized_head: ws.state().unwrap().head(),
            session_deadline: START + 120 * 86400,
            policy: None,
        };
        let mut t = Service::new();
        auth.policy = Some(c.synchronize_policy(&ws, &auth, &mut t).unwrap());
        Self {
            ws,
            auth,
            t,
            c,
            dir,
        }
    }
    fn preview(
        &self,
        selection: &Selection,
        reference: Option<&str>,
        expiry: Expiry,
    ) -> Result<Preview> {
        self.c.preview(
            &self.ws,
            &self.auth,
            self.t.now,
            IssueCopy {
                issue: &id(5),
                reference,
                selection,
                expiry,
            },
        )
    }
    fn accept(&mut self, p: &Preview, d: Decision) -> Result<Receipt> {
        self.c.confirm(
            &self.ws,
            &self.auth,
            p,
            p.confirmation_digest(),
            d,
            &mut self.t,
        )
    }
    fn commit(&mut self, n: usize, m: &str, mut args: Value) {
        args["op"] = json!(id(n));
        args["incarnation"] = json!(self.ws.incarnation());
        self.ws.execute(m, &args, &|| false).unwrap();
    }
    fn status(&mut self, n: usize, status: &str) {
        let rev = self
            .ws
            .query("issue.get", &json!({"issue":id(6)}), &|| false)
            .unwrap()["revision"]
            .clone();
        self.commit(
            n,
            "issue.update",
            json!({"issue":id(6),"expected":rev,"patch":{"status":status}}),
        );
    }
    fn synced(&mut self) {
        let acked = self
            .ws
            .sync_outbox()
            .unwrap()
            .iter()
            .map(|e| e.op().to_owned())
            .collect::<Vec<_>>();
        self.auth.sync_generation = self
            .ws
            .sync_apply(self.auth.sync_generation, b"test-only", &acked, |_| Ok(()))
            .unwrap();
        self.auth.synchronized_head = self.ws.state().unwrap().head();
    }
}
#[test]
fn exact_minimal_projection_and_every_expiry() {
    let mut h = Harness::open(state(true));
    let empty = Selection::default();
    for (expiry, ttl) in [
        (Expiry::OneDay, "1"),
        (Expiry::SevenDays, "7"),
        (Expiry::ThirtyDays, "30"),
        (Expiry::Never, "null"),
    ] {
        let p = h.preview(&empty, None, expiry).unwrap();
        assert_eq!(
            p.plaintext(),
            format!(r#"{{"fields":{{"title":"نص <tag>"}},"ttl":{ttl}}}"#)
        );
    }
    assert_eq!(
        h.preview(&empty, None, Expiry::Preserve).err(),
        Some(Error::Invalid)
    );
    let all = Selection {
        display_key: true,
        status: true,
        priority: true,
        description: true,
        labels: true,
        due: true,
        plan: true,
        ..Selection::default()
    };
    let p = h.preview(&all, None, Expiry::SevenDays).unwrap();
    assert_eq!(
        p.plaintext(),
        r#"{"fields":{"title":"نص <tag>","displayKey":"HID-1","status":"todo","priority":"high","description":"Line 1\nLine 2","labels":["A","B"],"due":"2030-01-01","plan":[{"title":"Child","status":"todo"}]},"ttl":7}"#
    );
    assert_eq!(
        h.c.confirm(&h.ws, &h.auth, &p, "wrong", Decision::PublishOnce, &mut h.t)
            .err(),
        Some(Error::Review)
    );
    assert!(h.t.posts.is_empty());
    let receipt = h.accept(&p, Decision::PublishOnce).unwrap();
    assert_eq!(receipt.expires, Some(START + 604800));
    assert_eq!(h.accept(&p, Decision::PublishOnce).unwrap().edition, 1);
    assert_eq!(h.t.posts.len(), 1);
    let published = h.c.copies().unwrap().pop().unwrap();
    let q = h
        .preview(&empty, Some(&published.reference), Expiry::Preserve)
        .unwrap();
    assert_eq!(q.plaintext(), r#"{"fields":{"title":"نص <tag>"}}"#);
    assert_eq!(h.accept(&q, Decision::PublishOnce).unwrap().edition, 2);
    let ledger = std::fs::read(h.dir.path().join("published")).unwrap();
    let text = String::from_utf8_lossy(&ledger);
    for excluded in [
        "Child",
        "Line 1",
        "Private discussion",
        "<tag>",
        "1".repeat(64).as_str(),
    ] {
        assert!(!text.contains(excluded));
    }
}

#[test]
fn disabled_cancelled_stale_and_confirmed_rejection() {
    let disabled = Harness::open(state(false));
    assert_eq!(
        disabled
            .preview(&Selection::default(), None, Expiry::SevenDays)
            .err(),
        Some(Error::Denied)
    );
    let mut h = Harness::open(state(true));
    let p = h
        .preview(&Selection::default(), None, Expiry::Never)
        .unwrap();
    h.t.cancel_after_permit = true;
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Cancelled)
    );
    h.t.cancel_after_permit = false;
    h.t.time_jump = 30;
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Denied)
    );
    h.t.time_jump = 0;
    h.t.reject = true;
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Rejected)
    );
    assert!(h.c.unresolved().unwrap().is_empty());
    h.status(200, "review");
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Stale)
    );
    assert!(h.t.posts.is_empty());
}
#[test]
fn lost_reply_restart_withdraw_even_after_disabling() {
    let mut h = Harness::open(state(true));
    let p = h
        .preview(&Selection::default(), None, Expiry::Never)
        .unwrap();
    h.t.lose = true;
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Unknown)
    );
    h.c = Client::open(&h.dir.path().join("published"), &h.ws, binding()).unwrap();
    assert_eq!(h.c.unresolved().unwrap(), [p.op().to_owned()]);
    let receipt = h.c.reconcile(p.op(), &mut h.t).unwrap().unwrap();
    assert_eq!(receipt.edition, 1);
    assert_eq!(h.t.posts.len(), 1);
    let reference = h.c.copies().unwrap().pop().unwrap().reference;
    let settings =
        h.ws.query("workspace.settings", &json!({}), &|| false)
            .unwrap();
    h.commit(
        300,
        "workspace.update",
        json!({"expected":settings["revision"],"patch":{"publishing":false}}),
    );
    assert_eq!(
        h.preview(&Selection::default(), Some(&reference), Expiry::Preserve)
            .err(),
        Some(Error::Denied)
    );
    let withdraw = h.c.withdrawal(&h.ws, &h.auth, h.t.now, &reference).unwrap();
    assert_eq!(withdraw.plaintext(), "{}");
    assert!(h.accept(&withdraw, Decision::Withdraw).unwrap().withdrawn);
    assert!(h.c.copies().unwrap()[0].withdrawn);
    assert_eq!(
        h.c.withdrawal(&h.ws, &h.auth, h.t.now, &reference).err(),
        Some(Error::Stale)
    );
    assert!(h.c.unresolved().unwrap().is_empty());
}
#[test]
fn badge_is_separate_counts_plan_and_coalesces_at_verified_sync() {
    let mut h = Harness::open(state(true));
    let p = h.c.badge(&h.ws, &h.auth, h.t.now, None, true).unwrap();
    assert_eq!(
        p.plaintext(),
        format!(r#"{{"count":2,"observed":{START},"seq":4}}"#)
    );
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Review)
    );
    h.accept(&p, Decision::EnableCountRefresh).unwrap();
    let reference = h.c.copies().unwrap()[0].reference.clone();
    h.status(300, "done");
    assert_eq!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t).err(),
        Some(Error::Stale)
    );
    h.synced();
    assert!(matches!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t),
        Ok(Refresh::Deferred)
    ));
    h.t.now += 3600;
    assert!(matches!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t),
        Ok(Refresh::Published(_))
    ));
    assert_eq!(h.c.copies().unwrap()[0].count, Some(1));
    h.synced();
    assert!(matches!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t),
        Ok(Refresh::Unchanged)
    ));
    h.c.stop_automatic_refresh(&reference).unwrap();
    assert_eq!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t).err(),
        Some(Error::Denied)
    );
}

#[test]
fn stop_from_another_controller_during_a_refresh_permit_prevents_dispatch() {
    let mut h = Harness::open(state(true));
    let p = h.c.badge(&h.ws, &h.auth, h.t.now, None, true).unwrap();
    h.accept(&p, Decision::EnableCountRefresh).unwrap();
    let reference = h.c.copies().unwrap()[0].reference.clone();
    h.status(300, "done");
    h.synced();
    h.t.now += 3600;
    let other = Client::open(&h.dir.path().join("published"), &h.ws, binding()).unwrap();
    h.t.stop_during_permit = Some((other, reference.clone()));
    assert_eq!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t).err(),
        Some(Error::Denied)
    );
    assert!(h.t.stop_during_permit.is_none());
    assert_eq!(h.t.posts.len(), 1);
    assert!(h.c.unresolved().unwrap().is_empty());
    let copy = &h.c.copies().unwrap()[0];
    assert!(!copy.automatic);
    assert_eq!(copy.count, Some(2));
}

#[test]
fn no_projection_from_unresolved_title_or_hidden_text() {
    let mut a = state(true);
    a.bind(&id(8), &id(9), "Other", 1).unwrap();
    let mut b = State::join(&a.checkpoint(), &id(9), &id(10)).unwrap();
    for (s, op, title) in [
        (&mut a, 500, "Chosen title"),
        (&mut b, 501, "Private alternative"),
    ] {
        let revision = s
            .query(&Context::local("", 0), "issue.get", &json!({"issue":id(5)}))
            .unwrap()["revision"]
            .clone();
        command(
            s,
            op,
            "issue.update",
            json!({"issue":id(5),"expected":revision,"patch":{"title":title}}),
        );
    }
    a.replay(
        &Context::local(&id(1000), START).authenticated(&id(8), &id(9)),
        &b.event(&id(501)).unwrap(),
    )
    .unwrap();
    let h = Harness::open(a);
    let mut selection = Selection::default();
    assert_eq!(
        h.preview(&selection, None, Expiry::Never).err(),
        Some(Error::Conflict)
    );
    selection.choices.insert((id(5), "title".into()), id(500));
    let p = h.preview(&selection, None, Expiry::Never).unwrap();
    assert_eq!(
        p.plaintext(),
        r#"{"fields":{"title":"Chosen title"},"ttl":null}"#
    );
    selection.choices.insert((id(5), "title".into()), id(502));
    assert_eq!(
        h.preview(&selection, None, Expiry::Never).err(),
        Some(Error::Stale)
    );
}

#[test]
fn size_limit_denies_whole_projection_and_never_truncates() {
    let mut a = state(true);
    for i in 1..=70 {
        command(
            &mut a,
            300 + i,
            "issue.create",
            json!({"issue":id(500+i),"fields":{
                "title":"🧩".repeat(240),"parent":id(5),"rank":i.to_string()
            }}),
        );
    }
    let h = Harness::open(a);
    let choices = Selection {
        plan: true,
        ..Selection::default()
    };
    assert_eq!(
        h.preview(&choices, None, Expiry::Never).err(),
        Some(Error::Limit)
    );
    assert!(h.t.posts.is_empty());
}

#[test]
fn delegated_fact_followed_by_human_edit_still_holds_automatic_counts() {
    let mut h = Harness::open(state(true));
    let initial = h.c.badge(&h.ws, &h.auth, h.t.now, None, true).unwrap();
    h.accept(&initial, Decision::EnableCountRefresh).unwrap();
    let reference = h.c.copies().unwrap()[0].reference.clone();
    h.auth.sync_generation =
        h.ws.sync_apply(h.auth.sync_generation, b"next", &[], |s| {
            let revision =
                s.query(&Context::local("", 0), "issue.get", &json!({"issue":id(5)}))?["revision"]
                    .clone();
            s.apply(
                &Context::delegated(&id(450), START),
                "issue.update",
                &json!({
                    "op":id(451),"incarnation":s.incarnation(),"issue":id(5),"expected":revision,
                    "patch":{"status":"review"}
                }),
            )?;
            Ok(())
        })
        .unwrap();
    h.status(301, "done");
    h.synced();
    h.t.now += 3600;
    assert_eq!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t).err(),
        Some(Error::Review)
    );
    assert_eq!(h.t.posts.len(), 1);
    let reviewed =
        h.c.badge(&h.ws, &h.auth, h.t.now, Some(&reference), true)
            .unwrap();
    h.accept(&reviewed, Decision::EnableCountRefresh).unwrap();
    assert_eq!(h.c.copies().unwrap()[0].count, Some(1));
}

#[test]
fn epoch_session_account_and_ledger_binding() {
    let mut h = Harness::open(state(true));
    let original = h
        .preview(&Selection::default(), None, Expiry::Never)
        .unwrap();
    h.synced();
    assert_eq!(
        h.accept(&original, Decision::PublishOnce).err(),
        Some(Error::Stale)
    );
    h.auth.account = "a".repeat(32);
    assert_eq!(
        h.preview(&Selection::default(), None, Expiry::Never).err(),
        Some(Error::Denied)
    );
    h.auth.account = binding().account;
    h.auth.session_deadline = START;
    assert_eq!(
        h.preview(&Selection::default(), None, Expiry::Never).err(),
        Some(Error::Denied)
    );
    let mut other = binding();
    other.account = "a".repeat(32);
    assert_eq!(
        Client::open(&h.dir.path().join("published"), &h.ws, other).err(),
        Some(Error::Denied)
    );
    let mut origin = binding();
    origin.management_origin = origin.public_origin.clone();
    assert_eq!(
        Client::open(&h.dir.path().join("new"), &h.ws, origin).err(),
        Some(Error::Invalid)
    );
    assert_eq!(
        Client::open(&h.dir.path().join("workspace"), &h.ws, binding()).err(),
        Some(Error::Denied)
    );
    h.ws.verify().unwrap();
}
#[test]
fn daily_badge_limit_and_next_day_refresh() {
    let mut h = Harness::open(state(true));
    let p = h.c.badge(&h.ws, &h.auth, START, None, true).unwrap();
    h.accept(&p, Decision::EnableCountRefresh).unwrap();
    let reference = h.c.copies().unwrap()[0].reference.clone();
    for i in 1..=12 {
        h.status(900 + i, if i % 2 == 1 { "done" } else { "todo" });
        h.synced();
        h.t.now += 3600;
        let result = h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t).unwrap();
        if i == 12 {
            assert!(matches!(result, Refresh::Deferred))
        } else {
            assert!(matches!(result, Refresh::Published(_)))
        }
    }
    assert_eq!(h.t.posts.len(), 12);
    h.t.now += 86400;
    h.synced();
    assert!(matches!(
        h.c.refresh(&h.ws, &h.auth, &reference, &mut h.t),
        Ok(Refresh::Published(_))
    ));
}

#[test]
fn disable_between_permit_and_disclosure_stops_plaintext() {
    let mut h = Harness::open(state(true));
    let preview = h
        .preview(&Selection::default(), None, Expiry::Never)
        .unwrap();
    h.t.disable_during_permit =
        Some(Workspace::open(&h.dir.path().join("workspace"), h.ws.workspace()).unwrap());
    assert_eq!(
        h.accept(&preview, Decision::PublishOnce).err(),
        Some(Error::Denied)
    );
    assert!(h.t.posts.is_empty());
    assert!(h.c.unresolved().unwrap().is_empty());
}

#[test]
fn ambiguous_send_must_reuse_exact_frozen_intent_or_wait_out_the_fence() {
    let mut h = Harness::open(state(true));
    let p = h
        .preview(&Selection::default(), None, Expiry::Never)
        .unwrap();
    h.t.no_delivery = true;
    assert_eq!(
        h.accept(&p, Decision::PublishOnce).err(),
        Some(Error::Unknown)
    );
    let op = p.op().to_owned();
    assert!(h.c.reconcile(&op, &mut h.t).unwrap().is_none());
    assert_eq!(h.c.close_missing(&op, &mut h.t), Err(Error::Pending));
    h.t.now += 10;
    let altered = h
        .preview(&Selection::default(), None, Expiry::OneDay)
        .unwrap();
    assert_eq!(h.c.resume(&op, &altered).err(), Some(Error::Stale));
    let same = h
        .preview(&Selection::default(), None, Expiry::Never)
        .unwrap();
    let saved = h.c.resume(&op, &same).unwrap();
    assert_eq!(saved.confirmation_digest(), p.confirmation_digest());
    h.t.no_delivery = false;
    let r = h.accept(&saved, Decision::PublishOnce).unwrap();
    assert_eq!(r.op, op);
    let reference = h.c.copies().unwrap()[0].reference.clone();
    let withdraw = h.c.withdrawal(&h.ws, &h.auth, h.t.now, &reference).unwrap();
    h.accept(&withdraw, Decision::Withdraw).unwrap();
    assert_eq!(h.c.prune_local(h.t.now + 29 * 86400).unwrap(), 0);
    assert_eq!(h.c.prune_local(h.t.now + 30 * 86400).unwrap(), 1);
    assert!(h.c.copies().unwrap().is_empty());
}

#[test]
fn device_loss_removal_reveals_only_two_opaque_references() {
    struct Recovery;
    impl RecoveryAccount for Recovery {
        fn remove(&mut self, path: &str, v: &Value) -> Result<Value> {
            assert_eq!(path, "/v1/remove");
            assert_eq!(*v, json!({"handle":"1".repeat(64),"ref":"2".repeat(64)}));
            Ok(json!({"removed":true}))
        }
    }
    let removal = || Removal::new(&"1".repeat(64), &"2".repeat(64)).unwrap();
    assert_eq!(
        removal().confirm("not reviewed", &mut Recovery),
        Err(Error::Review)
    );
    let code = removal().confirmation_digest().to_owned();
    removal().confirm(&code, &mut Recovery).unwrap();
}
#[test]
fn permission_is_a_hosted_owner_decision_and_never_includes_member_badges() {
    for allow in [false, true] {
        let mut source = state(true);
        if allow {
            let settings = source
                .query(&Context::local("", 0), "workspace.settings", &json!({}))
                .unwrap();
            command(
                &mut source,
                504,
                "workspace.update",
                json!({"expected":settings["revision"],"patch":{"membersMayPublish":true}}),
            );
        }
        source.bind(&id(8), &id(9), "Member", 1).unwrap();
        let peer = State::join(&source.checkpoint(), &id(9), &id(10)).unwrap();
        let mut h = Harness::open(source);
        let dir = private();
        let member = Workspace::join(&dir.path().join("member"), peer, b"test").unwrap();
        let mut b = binding();
        b.slot = "f".repeat(32);
        b.account = "e".repeat(32);
        h.auth.account = b.account.clone();
        h.auth.slot = b.slot.clone();
        let mut c = Client::open(&dir.path().join("ledger"), &member, b).unwrap();
        assert_eq!(
            c.synchronize_policy(&member, &h.auth, &mut h.t),
            Err(Error::Denied)
        );
        let review = c.preview(
            &member,
            &h.auth,
            START,
            IssueCopy {
                issue: &id(5),
                reference: None,
                selection: &Selection::default(),
                expiry: Expiry::Never,
            },
        );
        assert_eq!(review.is_ok(), allow);
        assert_eq!(
            c.badge(&member, &h.auth, START, None, true).err(),
            Some(Error::Denied)
        );
    }
}

#[test]
fn competing_initial_badges_cannot_dispatch_a_second_copy() {
    let mut h = Harness::open(state(true));
    let a = h.c.badge(&h.ws, &h.auth, h.t.now, None, true).unwrap();
    let b = h.c.badge(&h.ws, &h.auth, h.t.now, None, true).unwrap();
    h.accept(&a, Decision::EnableCountRefresh).unwrap();
    assert!(h.accept(&b, Decision::EnableCountRefresh).is_err());
    assert_eq!(h.t.posts.len(), 1);
    assert_eq!(h.c.copies().unwrap().len(), 1);
}

#[test]
fn enrollment_change_between_permit_and_send_requires_fresh_review() {
    struct Raced {
        inner: Service,
        other: Workspace,
        generation: u64,
    }
    impl Transport for Raced {
        fn now(&self) -> Result<u64> {
            self.inner.now()
        }
        fn post(&mut self, origin: &str, route: Route, body: &Value) -> Result<Value> {
            let result = self.inner.post(origin, route, body)?;
            if route == Route::Permit {
                self.other
                    .sync_cas(self.generation, b"new enrollment proof")
                    .unwrap();
            }
            Ok(result)
        }
    }
    let mut h = Harness::open(state(true));
    let p = h
        .preview(&Selection::default(), None, Expiry::OneDay)
        .unwrap();
    let mut transport = Raced {
        inner: h.t,
        other: Workspace::open(&h.dir.path().join("workspace"), h.ws.workspace()).unwrap(),
        generation: h.auth.sync_generation,
    };
    let result = h.c.confirm(
        &h.ws,
        &h.auth,
        &p,
        p.confirmation_digest(),
        Decision::PublishOnce,
        &mut transport,
    );
    assert_eq!(result.err(), Some(Error::Stale));
    assert!(transport.inner.posts.is_empty());
    assert!(h.c.unresolved().unwrap().is_empty());
}
