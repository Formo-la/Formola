#![cfg(feature = "https")]
#![forbid(unsafe_code)]
use formola_publication::{https::*, *};
use serde_json::{Value, json};
use ureq::http::{Request, Response};
const RELAY: &str = "https://relay.invalid";
const MANAGER: &str = "https://publish.invalid";
fn binding() -> Binding {
    Binding {
        relay_origin: RELAY.into(),
        management_origin: MANAGER.into(),
        public_origin: "https://public.invalid".into(),
        handle: "7".repeat(64),
        slot: "8".repeat(32),
        account: "9".repeat(32),
    }
}
fn status() -> Value {
    json!({"op":"a".repeat(32),"ref":"c".repeat(64)})
}
fn policy() -> Value {
    json!({"slot":binding().slot,"handle":binding().handle,"revision":"1".repeat(64),"expected":null,"enabled":true,"members":false})
}
fn reply(code: u16, text: &str) -> Response<Vec<u8>> {
    Response::builder()
        .status(code)
        .header("content-type", "application/json; charset=utf-8")
        .header("cache-control", "no-store")
        .body(text.as_bytes().to_vec())
        .unwrap()
}
struct Inspect;
impl Exchange for Inspect {
    fn exchange(&mut self, r: Request<Vec<u8>>) -> Result<Response<Vec<u8>>> {
        let h = r.headers();
        assert_eq!(r.method(), "POST");
        assert_eq!(r.uri().scheme_str(), Some("https"));
        assert!(r.uri().query().is_none());
        assert_eq!(h["content-type"], "application/json");
        assert_eq!(h["cache-control"], "no-store");
        let body = std::str::from_utf8(r.body()).unwrap();
        for s in ["a".repeat(64), "b".repeat(64)] {
            assert!(!body.contains(&s));
            assert!(!format!("{r:?}").contains(&s));
        }
        match (r.uri().host().unwrap(), r.uri().path()) {
            ("relay.invalid", "/v1/policy" | "/v1/permit") => {
                assert_eq!(h.len(), 5);
                assert!(h["x-formola-session"].is_sensitive() && h["authorization"].is_sensitive());
                assert_eq!(h["x-formola-session"], "a".repeat(64));
                assert_eq!(h["authorization"], format!("Bearer {}", "b".repeat(64)));
                assert!(!body.contains("copy"));
            }
            ("publish.invalid", "/v1/write" | "/v1/status") => {
                assert_eq!(h.len(), 3);
                assert!(!h.contains_key("x-formola-session") && !h.contains_key("authorization"));
            }
            ("accounts.invalid", "/v1/remove") => {
                assert_eq!(h.len(), 4);
                assert!(h["x-formola-session"].is_sensitive());
                assert_eq!(h["x-formola-session"], "a".repeat(64));
                assert!(!h.contains_key("authorization"));
            }
            _ => panic!("unknown endpoint"),
        }
        let result = match r.uri().path() {
            "/v1/policy" => json!({"revision":"1".repeat(32)}),
            "/v1/permit" => json!({"permit":"e".repeat(64),"expires":30}),
            "/v1/write" => {
                json!({"op":"a".repeat(32),"edition":1,"link":"d".repeat(64),"expires":null,"withdrawn":false})
            }
            "/v1/status" => json!({"receipt":null}),
            "/v1/remove" => json!({"removed":true}),
            _ => panic!("unknown endpoint"),
        };
        Ok(reply(200, &result.to_string()))
    }
}
fn hosted<X: Exchange>(x: X) -> HostedHttp<X> {
    HostedHttp::new(&binding(), "a".repeat(64), "b".repeat(64), x).unwrap()
}
#[test]
fn only_relay_receives_both_secrets() {
    let mut t = hosted(Inspect);
    t.post(RELAY, Route::Policy, &policy()).unwrap();
    let mut message = status();
    message["handle"] = json!(binding().handle);
    message["projection"] = json!("3".repeat(64));
    message["edition"] = json!(0);
    message["action"] = json!("create");
    let mut permit = message.clone();
    permit["slot"] = json!(binding().slot);
    permit["policy"] = json!("d".repeat(64));
    t.post(RELAY, Route::Permit, &permit).unwrap();
    message["copy"] = json!("{}");
    message["permit"] = json!("e".repeat(64));
    t.post(MANAGER, Route::Write, &message).unwrap();
    t.post(MANAGER, Route::Status, &status()).unwrap();
    let mut a = AccountHttp::new("https://accounts.invalid", "a".repeat(64), Inspect).unwrap();
    a.remove(
        "/v1/remove",
        &json!({"handle":binding().handle,"ref":status()["ref"]}),
    )
    .unwrap();
}
#[test]
fn release_closed_and_routes_confined() {
    let mut t = hosted(Inspect);
    for origin in [
        MANAGER,
        "https://relay.invalid@host.invalid",
        "http://relay.invalid",
        "https://relay.invalid:443",
    ] {
        assert_eq!(t.post(origin, Route::Policy, &policy()), Err(Error::Denied));
    }
    let mut malicious = policy();
    malicious["slot"] = json!("4".repeat(32));
    assert_eq!(t.post(RELAY, Route::Policy, &malicious), Err(Error::Denied));
    let mut extra = status();
    extra["token"] = json!("sensitive");
    assert!(t.post(MANAGER, Route::Status, &extra).is_err());
    assert!(HostedHttp::new(&binding(), "a".repeat(64), "a".repeat(64), Inspect).is_err());
    assert_eq!(
        hosted(Rustls).post(RELAY, Route::Policy, &policy()),
        Err(Error::Denied)
    );
    assert!(AccountHttp::new("https://accounts.invalid/evil", "a".repeat(64), Inspect).is_err());
}
struct Reply(Option<Response<Vec<u8>>>);
impl Exchange for Reply {
    fn exchange(&mut self, _: Request<Vec<u8>>) -> Result<Response<Vec<u8>>> {
        Ok(self.0.take().unwrap())
    }
}
#[test]
fn redirects_malformed_and_unbounded_replies_cannot_settle_intent() {
    let send = |r| hosted(Reply(Some(r))).post(MANAGER, Route::Status, &status());
    let stale = r#"{"v":1,"error":"stale"}"#;
    assert_eq!(send(reply(409, stale)), Err(Error::Rejected));
    let session = r#"{"v":1,"error":"session"}"#;
    assert_eq!(send(reply(401, session)), Err(Error::Rejected));
    assert_eq!(send(reply(401, stale)), Err(Error::Unknown));
    for r in [
        reply(302, "{}"),
        reply(400, stale),
        reply(200, "[]"),
        reply(200, "[null]"),
        reply(200, r#"{"receipt":["id",1,"ref",null,false]}"#),
        reply(200, "{}"),
        reply(200, r#"{"receipt":null,"receipt":null}"#),
        reply(
            200,
            r#"{"receipt":{"op":"x","edition":1,"edition":2,"link":"a","withdrawn":false,"expires":null}}"#,
        ),
        reply(
            200,
            r#"{"receipt":{"op":"x","edition":1,"link":"a","withdrawn":false}}"#,
        ),
        reply(200, &" ".repeat(9000)),
        reply(500, "{}"),
    ] {
        assert_eq!(send(r), Err(Error::Unknown));
    }
}

#[test]
fn ambiguous_or_overspecified_rejections_do_not_release_the_fence() {
    for text in [
        r#"[1,"stale",null]"#,
        r#"{"v":1,"error":"busy","error":"stale"}"#,
        r#"{"v":1,"error":"stale","receipt":null}"#,
        r#"{"v":1,"error":"stale","code":42}"#,
    ] {
        let mut t = hosted(Reply(Some(reply(409, text))));
        assert_eq!(
            t.post(MANAGER, Route::Status, &status()),
            Err(Error::Unknown)
        );
    }
}
