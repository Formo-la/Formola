#![forbid(unsafe_code)]
//! Disposable consumer for the local in-memory relay integration fixture only.
//! The parent supplies synthetic account and relay facts over private pipes.
//! There is no socket, HTTP fallback, inherited service URL or file argument.
#[cfg(not(unix))]
fn main() {
    panic!("private Unix fixture required")
}
#[cfg(unix)]
fn main() -> formola_publication::Result<()> {
    fixture::run()
}
#[cfg(unix)]
mod fixture {
    use formola_core::{Context, State};
    use formola_publication::https::*;
    use formola_publication::*;
    use formola_store::Workspace;
    use serde_json::{Value, json};
    use sha2::{Digest, Sha256};
    use std::io::{IsTerminal, Write};
    use std::{collections::BTreeMap, os::unix::fs::PermissionsExt};
    use tempfile::TempDir;
    use ureq::http::{Request, Response};

    const START: u64 = 1_800_000_000;
    fn id(n: usize) -> String {
        format!("00000000-0000-4000-8000-{n:012x}")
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
    fn state() -> State {
        let mut s = State::new(&id(1), "Hidden workspace", &id(2), &id(3), &id(4)).unwrap();
        let settings = s
            .query(&Context::local("", 0), "workspace.settings", &json!({}))
            .unwrap();
        {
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

    fn next() -> Value {
        let mut s = String::new();
        std::io::stdin().read_line(&mut s).unwrap();
        serde_json::from_str(&s).unwrap()
    }
    struct Bridge(bool);
    impl Exchange for Bridge {
        fn exchange(&mut self, r: Request<Vec<u8>>) -> Result<Response<Vec<u8>>> {
            let break_reply = self.0 && r.uri().path() == "/v1/write";
            assert_eq!(r.method(), "POST");
            let host = r.uri().host();
            assert!(
                r.uri().scheme_str() == Some("https")
                    && r.uri().query().is_none()
                    && matches!(
                        (host, r.uri().path()),
                        (Some("relay.invalid"), "/v1/policy" | "/v1/permit")
                            | (Some("publish.invalid"), "/v1/write" | "/v1/status")
                            | (Some("accounts.invalid"), "/v1/remove")
                    )
            );
            // Verify the exact header bytes on both sides without echoing credentials.
            let headers = r
                .headers()
                .iter()
                .map(|(k, v)| {
                    let value = if v.is_sensitive() {
                        hex::encode(Sha256::digest(v.as_bytes()))
                    } else {
                        assert!(!matches!(k.as_str(), "authorization" | "x-formola-session"));
                        v.to_str().unwrap().to_owned()
                    };
                    (k.as_str(), value)
                })
                .collect::<BTreeMap<_, _>>();
            println!(
                "{}",
                json!({"uri":r.uri().to_string(),"headers":headers,"body":std::str::from_utf8(r.body()).unwrap()})
            );
            std::io::stdout().flush().unwrap();
            let m = next();
            if break_reply {
                self.0 = false;
                return Err(Error::Unknown);
            }
            Ok(Response::builder()
                .status(m["status"].as_u64().unwrap() as u16)
                .header("content-type", m["type"].as_str().unwrap())
                .header("cache-control", m["cache"].as_str().unwrap())
                .body(m["body"].as_str().unwrap().as_bytes().to_vec())
                .unwrap())
        }
    }
    pub fn run() -> Result<()> {
        assert_eq!(std::env::args().nth(1).as_deref(), Some("--synthetic-pipe"));
        assert!(!std::io::stdin().is_terminal() && !std::io::stdout().is_terminal());
        let data = next();
        assert_eq!(data["fixture"].as_str(), Some("miniflare.synthetic.v1"));
        let field = |k: &str| data[k].as_str().unwrap().to_owned();
        let b = Binding {
            relay_origin: "https://relay.invalid".into(),
            management_origin: "https://publish.invalid".into(),
            public_origin: "https://public.invalid".into(),
            account: field("account"),
            slot: field("slot"),
            handle: field("handle"),
        };
        let dir = private();
        let ws = Workspace::join(&dir.path().join("workspace"), state(), b"test-only").unwrap();
        let mut t = HostedHttp::new(&b, field("session"), field("bearer"), Bridge(true))?;
        let mut auth = VerifiedSession {
            account: b.account.clone(),
            handle: b.handle.clone(),
            slot: b.slot.clone(),
            sync_generation: ws.sync_record().unwrap().0,
            synchronized_head: ws.state().unwrap().head(),
            session_deadline: t.now()? + 300,
            policy: None,
        };
        let mut c = Client::open(&dir.path().join("list"), &ws, b)?;
        auth.policy = Some(c.synchronize_policy(&ws, &auth, &mut t)?);
        let p = c.preview(
            &ws,
            &auth,
            t.now()?,
            IssueCopy {
                reference: None,
                issue: &id(5),
                selection: &Selection::default(),
                expiry: Expiry::OneDay,
            },
        )?;
        assert!(matches!(
            c.confirm(
                &ws,
                &auth,
                &p,
                p.confirmation_digest(),
                Decision::PublishOnce,
                &mut t
            ),
            Err(Error::Unknown)
        ));
        let r = c.reconcile(p.op(), &mut t)?.unwrap();
        assert_eq!(r.edition, 1);
        let reference = c.copies()?[0].reference.clone();
        let p = c.preview(
            &ws,
            &auth,
            t.now()?,
            IssueCopy {
                reference: Some(&reference),
                issue: &id(5),
                selection: &Selection {
                    description: true,
                    ..Default::default()
                },
                expiry: Expiry::Preserve,
            },
        )?;
        let s = c.confirm(
            &ws,
            &auth,
            &p,
            p.confirmation_digest(),
            Decision::PublishOnce,
            &mut t,
        )?;
        assert_eq!(r.link, s.link);
        assert_eq!(r.expires, s.expires);
        let p = c.withdrawal(&ws, &auth, t.now()?, &reference)?;
        let s = c.confirm(
            &ws,
            &auth,
            &p,
            p.confirmation_digest(),
            Decision::Withdraw,
            &mut t,
        )?;
        assert!(s.withdrawn);
        let p = c.badge(&ws, &auth, t.now()?, None, false)?;
        let badge = c.confirm(
            &ws,
            &auth,
            &p,
            p.confirmation_digest(),
            Decision::PublishOnce,
            &mut t,
        )?;
        let record = c
            .copies()?
            .into_iter()
            .find(|r| r.link == badge.link)
            .unwrap();
        assert_eq!(record.count, Some(2));
        let mut account =
            AccountHttp::new("https://accounts.invalid", field("session"), Bridge(false))?;
        let remove = Removal::new(&auth.handle, &record.reference)?;
        let review = remove.confirmation_digest().to_owned();
        remove.confirm(&review, &mut account)?;
        Ok(())
    }
}
