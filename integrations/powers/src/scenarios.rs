//! Consumer tests deliberately inspect the underlying writer and receiver.
use super::*;
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    os::unix::net::UnixStream,
    time::Duration,
};
use tempfile::TempDir;

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn issue() -> (TempDir, Workspace, String) {
    let dir = tempfile::tempdir().unwrap();
    let mut w = Workspace::create(&dir.path().join("work.db"), "Core").unwrap();
    let issue = id();
    w.call(
        "issue.create",
        &json!({"op":id(),"issue":issue,"incarnation":w.incarnation(),
        "fields":{"title":"Reviewed title","body":"A 🔒 private","labels":["withheld"]}}),
        &|| false,
    )
    .unwrap();
    (dir, w, issue)
}
fn get(w: &mut Workspace, issue: &str) -> Value {
    w.call("issue.get", &json!({"issue":issue}), &|| false)
        .unwrap()
}
fn preview(w: &mut Workspace, issue: &str, profile: Profile) -> Broker {
    let rights = matches!(profile, Profile::Machine | Profile::Command);
    Preview::prepare(
        w,
        profile,
        "offline test",
        issue,
        Disclosure {
            status: rights,
            progress: rights,
            review: rights,
            ..Default::default()
        },
    )
    .unwrap()
    .approve(Duration::from_secs(120))
    .unwrap()
}
#[derive(Default)]
struct Control {
    disclose: bool,
    approve: bool,
    drafts: Vec<Value>,
    decisions: Vec<Result<Value>>,
    wait_for_cancel: Option<std::sync::mpsc::SyncSender<()>>,
}
impl Channel for Control {
    fn confirm_read(&mut self, p: &Value, cancel: &dyn Fn() -> bool) -> bool {
        assert_eq!(p["snapshot"]["title"], "Reviewed title");
        if let Some(tx) = self.wait_for_cancel.take() {
            tx.send(()).unwrap();
            while !cancel() {
                std::thread::sleep(Duration::from_millis(5))
            }
        }
        self.disclose
    }
    fn inspect(&mut self, b: &Broker) -> Option<String> {
        if self.approve {
            Some(b.proposal()?.review()["id"].as_str()?.to_owned())
        } else {
            None
        }
    }
    fn decision(&mut self, _: &str, r: Result<Value>) {
        self.decisions.push(r)
    }
    fn draft_pr(&mut self, v: &Value, _: &dyn Fn() -> bool) -> Result<()> {
        self.drafts.push(v.clone());
        Err(Error::Uncertain)
    }
}
fn ask(b: &mut Broker, w: &mut Workspace, m: &str, p: Value, c: &mut Control) -> Result<Value> {
    let request =
        json!({"id":uuid::Uuid::new_v4().simple().to_string(),"v":1,"method":m,"params":p});
    let reply = broker::dispatch(Some((b, w)), &mut mcp::Mcp::default(), &request, c, &|| {
        false
    })?
    .unwrap();
    match reply["error"]["code"].as_str() {
        None => Ok(reply["result"].clone()),
        Some(e) => Err([
            Error::Invalid,
            Error::Denied,
            Error::Absent,
            Error::OpReused,
            Error::Incompatible,
            Error::Stale,
            Error::Uncertain,
            Error::CursorReset,
        ]
        .into_iter()
        .find(|code| code.code() == e)
        .unwrap_or_else(|| panic!("unexpected {e}"))),
    }
}

#[test]
fn narrow_selection_and_local_owner() {
    let (dir, mut w, i) = issue();
    let scope = Disclosure {
        selection: Some(2..6),
        ..Default::default()
    };
    let p = Preview::prepare(&mut w, Profile::Machine, "peer", &i, scope.clone()).unwrap();
    let d = p.disclosure();
    assert_eq!(d["snapshot"]["selection"], "🔒");
    for text in ["private", "withheld", "Reviewed title"] {
        assert!(!d.to_string().contains(text))
    }
    assert!(p.approve(Duration::from_secs(901)).is_err());
    for s in [
        Disclosure {
            selection: Some(3..6),
            ..Default::default()
        },
        Disclosure {
            review: true,
            ..Default::default()
        },
        Disclosure {
            status: true,
            ..scope
        },
    ] {
        assert!(Preview::prepare(&mut w, Profile::Machine, "peer", &i, s).is_err());
    }
    let mut sample = Workspace::sample(&dir.path().join("sample.db")).unwrap();
    assert!(
        Preview::prepare(
            &mut sample,
            Profile::Machine,
            "x",
            &i,
            Disclosure::default()
        )
        .is_err()
    );
    let mut b = preview(&mut w, &i, Profile::Assistant);
    assert!(b.permit_draft().is_err());
    assert_eq!(b.check(&mut sample), Err(Error::Denied));
    assert!(!b.active());
}

#[test]
fn grant_scoped_atomic_debits_receipts_and_post_commit_loss() {
    let (dir, mut w, i) = issue();
    let mut b = preview(&mut w, &i, Profile::Machine);
    let grant = b.grant_id().to_owned();
    let mut c = Control::default();
    let hello = json!({"maxMinor":0,"required":["access.review","access.progress"]});
    assert_eq!(
        ask(&mut b, &mut w, "access.read", json!({}), &mut c),
        Err(Error::Denied)
    );
    let h = ask(&mut b, &mut w, "access.hello", hello, &mut c).unwrap();
    assert_eq!(h["schema"]["sha256"], wire::hash(wire::SCHEMA));
    let read = ask(&mut b, &mut w, "access.read", json!({}), &mut c).unwrap();
    assert_eq!(read["issue"], i);
    assert!(!read.to_string().contains("private"));
    assert_eq!(
        ask(&mut b, &mut w, "access.read", json!({"issue":i}), &mut c),
        Err(Error::Invalid)
    );
    assert_eq!(
        ask(&mut b, &mut w, "issue.update", json!({}), &mut c),
        Err(Error::Denied)
    );
    let op = id();
    let move_issue = json!({"op":op,"expected":read["revision"]});
    let receipt = ask(&mut b, &mut w, "access.review", move_issue.clone(), &mut c).unwrap();
    assert_eq!(get(&mut w, &i)["status"], "review");
    assert!(w.receipt(&op).is_err());
    let mut revision = receipt["revision"].clone();
    let mut first = None;
    for n in 0..4 {
        let comment = id();
        let p =
            json!({"op":id(),"expected":revision,"body":"Untrusted $(command)","comment":comment});
        let result = ask(&mut b, &mut w, "access.progress", p.clone(), &mut c);
        if n == 3 {
            assert_eq!(result, Err(Error::Denied));
            break;
        }
        let success = result.unwrap();
        if n == 0 {
            first = Some((p.clone(), success.clone()))
        }
        let mut changed = p;
        changed["body"] = json!("different");
        assert_eq!(
            ask(&mut b, &mut w, "access.progress", changed, &mut c),
            Err(Error::OpReused)
        );
        revision = success["revision"].clone();
        assert_eq!(get(&mut w, &i)["revision"], revision);
    }
    let (first, first_result) = first.unwrap();
    assert_eq!(
        ask(&mut b, &mut w, "access.progress", first, &mut c).unwrap(),
        first_result
    );
    assert_eq!(
        ask(&mut b, &mut w, "access.review", move_issue, &mut c).unwrap(),
        receipt
    );
    assert_eq!(
        ask(
            &mut b,
            &mut w,
            "access.review",
            json!({"op":id(),"expected":revision}),
            &mut c
        ),
        Err(Error::Denied)
    );
    assert_eq!(
        ask(&mut b, &mut w, "access.receipt", json!({"op":op}), &mut c).unwrap(),
        receipt
    );
    assert_eq!(
        ask(&mut b, &mut w, "access.read", json!({}), &mut c),
        Err(Error::Stale)
    );
    assert_eq!(
        ask(
            &mut b,
            &mut w,
            "access.observe",
            json!({"after":"5"}),
            &mut c
        ),
        Err(Error::CursorReset)
    );
    let log = ask(
        &mut b,
        &mut w,
        "access.observe",
        json!({"after":"0"}),
        &mut c,
    )
    .unwrap();
    assert_eq!(log["events"].as_array().unwrap().len(), 4);
    assert!(!log.to_string().contains("Untrusted"));
    let comments = w
        .call("comment.list", &json!({"issue":i}), &|| false)
        .unwrap();
    assert_eq!(comments["items"].as_array().unwrap().len(), 3);
    assert_eq!(comments["items"][0]["source"], "agent");
    b.stop_handle().revoke();
    assert_eq!(
        ask(&mut b, &mut w, "access.receipt", json!({"op":op}), &mut c),
        Err(Error::Denied)
    );
    let ws = w.workspace().to_string();
    drop(w);
    let mut w = Workspace::open(&dir.path().join("work.db"), &ws).unwrap();
    assert_eq!(
        w.delegated_receipt(&grant, &op).unwrap()["revision"],
        receipt["revision"]
    );
    assert!(w.delegated_receipt(&id(), &op).is_err());
    w.verify().unwrap();
}

#[test]
fn preauthorization_stale_and_unknown_external_effect() {
    let (_dir, mut w, i) = issue();
    let mut b = preview(&mut w, &i, Profile::Command);
    let expected = get(&mut w, &i)["revision"].clone();
    let mut c = Control::default();
    let p = json!({"op":id(),"expected":expected});
    assert_eq!(
        ask(&mut b, &mut w, "session.draftPr", p.clone(), &mut c),
        Err(Error::Denied)
    );
    b.permit_draft().unwrap();
    b.bind_worktree("agent/cor-1", &"a".repeat(40));
    for _ in 0..2 {
        assert_eq!(
            ask(&mut b, &mut w, "session.draftPr", p.clone(), &mut c),
            Err(Error::Uncertain)
        )
    }
    assert_eq!(c.drafts.len(), 1);
    assert_eq!(c.drafts[0]["branch"], "agent/cor-1");
    assert_eq!(
        ask(
            &mut b,
            &mut w,
            "session.draftPr",
            json!({"op":id(),"expected":expected}),
            &mut c
        ),
        Err(Error::Denied)
    );
    w.call("issue.update",&json!({"incarnation":w.incarnation(),"op":id(),"issue":i,"expected":expected,"patch":{"title":"Changed"}}),&||false).unwrap();
    assert_eq!(
        ask(
            &mut b,
            &mut w,
            "session.review",
            json!({"op":id(),"expected":expected}),
            &mut c
        ),
        Err(Error::Stale)
    );
    assert_eq!(get(&mut w, &i)["status"], "todo");
}

struct Peer(BufReader<UnixStream>);
impl Peer {
    fn send(&mut self, v: Value) {
        writeln!(self.0.get_mut(), "{v}").unwrap();
    }
    fn reply(&mut self) -> Value {
        let mut line = String::new();
        self.0.read_line(&mut line).unwrap();
        assert!(!line.contains("private") && !line.contains("withheld"));
        serde_json::from_str(&line).unwrap()
    }
    fn init(&mut self) {
        self.send(json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","clientInfo":{"name":"spoof","version":"1"},"capabilities":{}}}));
        assert_eq!(self.reply()["result"]["capabilities"], json!({"tools":{}}));
        self.send(json!({"jsonrpc":"2.0","method":"notifications/initialized"}));
    }
    fn call(&mut self, n: usize, tool: &str, args: Value) -> Value {
        self.send(json!({"jsonrpc":"2.0","id":n,"method":"tools/call","params":{"name":tool,"arguments":args}}));
        let reply = self.reply();
        serde_json::from_str(reply["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    }
}
#[test]
fn two_pipes_disclosure_cancellation_proposals_and_replay() {
    let (_dir, mut w, i) = issue();
    let revision = get(&mut w, &i)["revision"].clone();
    for approved in [false, true] {
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        let mut c = Control {
            disclose: approved,
            approve: approved,
            wait_for_cancel: Some(tx),
            ..Default::default()
        };
        let b = preview(&mut w, &i, Profile::Assistant);
        let stop = b.stop_handle();
        let (server, client) = UnixStream::pair().unwrap();
        client
            .set_read_timeout(Some(Duration::from_secs(10)))
            .unwrap();
        let issue_id = i.clone();
        let expected = revision.clone();
        std::thread::scope(|threads| {
            let client=threads.spawn(move ||{
                let mut p=Peer(BufReader::new(client));
                p.init();
                p.send(json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"issue.read"}}));
                rx.recv_timeout(Duration::from_secs(10)).unwrap();p.send(json!({"jsonrpc":"2.0","method":"notifications/cancelled","params":{"requestId":2}}));
                assert!(p.reply()["result"]["isError"].as_bool().unwrap());
                let result=p.call(3,"issue.read",json!({"issue":issue_id}));
                assert_eq!(result["code"],"denied");
                let result=p.call(4,"issue.read",json!({}));
                if approved{assert_eq!(result["title"],"Reviewed title")}else{assert_eq!(result["code"],"denied")}
                let stale=p.call(5,"issue.propose",json!({"expected":id(),"patch":{"title":"stale"}}));
                assert_eq!(stale["code"],"stale");
                let patch=json!({"expected":expected,"patch":{"title":"Revised"}});
                assert_eq!(p.call(6,"issue.propose",patch.clone())["outcome"],"proposal_only");
                let replay=p.call(7,"issue.propose",patch);
                assert_eq!(replay["code"],if approved{"stale"}else{"denied"});
            });
            serve(&mut w, b, server, &mut c).unwrap();
            client.join().unwrap();
        });
        assert!(stop.stopped());
        assert_eq!(c.decisions.len(), usize::from(approved));
        assert_eq!(
            get(&mut w, &i)["title"],
            if approved {
                "Revised"
            } else {
                "Reviewed title"
            }
        );
    }
}
#[cfg(feature = "remote")]
#[test]
#[ignore = "isolated loopback and Python cryptography required"]
fn mtls_device_proves_current_pair_and_ends_on_stop() {
    use remote::Pairing;
    use rustls::{
        crypto::aws_lc_rs::default_provider, pki_types::PrivateKeyDer, sign::CertifiedKey,
    };
    use std::{net::TcpListener, process::Command};
    let (dir, mut w, i) = issue();
    let certs = tempfile::tempdir_in(dir.path()).unwrap();
    assert!(
        Command::new("python3")
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/pair.py"))
            .current_dir(certs.path())
            .status()
            .unwrap()
            .success()
    );
    let read = |p: &str| std::fs::read(certs.path().join(p)).unwrap();
    let key = |label: &str| {
        CertifiedKey::from_der(
            vec![read(&format!("{label}.der")).into()],
            PrivateKeyDer::try_from(read(&format!("{label}.pk8"))).unwrap(),
            &default_provider(),
        )
        .unwrap()
    };
    let port = TcpListener::bind(("127.0.0.1", 0))
        .unwrap()
        .local_addr()
        .unwrap()
        .port();
    let address = std::net::SocketAddrV4::new(std::net::Ipv4Addr::LOCALHOST, port);
    let pairing = |dns: &str, crl: &str, client: &str| {
        Pairing::verify(
            address,
            dns.into(),
            read("root.der").into(),
            read(crl).into(),
            read("device.der").into(),
            read(client).into(),
        )
    };
    assert!(pairing("wrong.invalid", "valid.crl", "agent.der").is_err());
    for crl in ["expired.crl", "revoked.crl"] {
        assert!(pairing("device.invalid", crl, "agent.der").is_err());
    }
    let device = pairing("device.invalid", "valid.crl", "agent.der").unwrap();
    let trusted = device.clone();
    let other = pairing("device.invalid", "valid.crl", "substitute.der").unwrap();
    assert!(trusted.clone().connect(key("substitute")).is_err());
    assert!(TcpListener::bind(address).is_ok());
    let b = Preview::prepare(
        &mut w,
        Profile::Machine,
        &device.identity(),
        &i,
        Disclosure::default(),
    )
    .unwrap()
    .approve(Duration::from_secs(30))
    .unwrap();
    let stop = b.stop_handle();
    let hello = json!({"v":1,"id":"x","method":"access.hello","params":{"maxMinor":0,"required":["access.read"]}});
    std::thread::scope(|threads| {
        let peer = threads.spawn(|| {
            let mut alternate = None;
            for _ in 0..50 {
                if let Ok(connected) = other.clone().connect(key("substitute")) {
                    alternate = Some(connected);
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            if let Some(mut alternate) = alternate {
                assert!(alternate.request(&hello).is_err())
            }
            let mut client = trusted.connect(key("agent")).unwrap();
            assert_eq!(client.request(&hello).unwrap()["result"]["issue"], i);
            let request = json!({"v":1,"id":"x2","method":"access.read","params":{}});
            let data = client.request(&request).unwrap();
            assert_eq!(data["result"]["title"], "Reviewed title");
            assert!(data["result"].get("body").is_none());
            assert!(std::net::TcpStream::connect(address).is_err());
            stop.revoke();
            std::thread::sleep(Duration::from_millis(250));
            assert!(
                client
                    .request(&json!({"id":"x3","v":1,"method":"access.read","params":{}}))
                    .is_err()
            );
        });
        device
            .listen(key("device"), &mut w, b, &mut Control::default())
            .unwrap();
        peer.join().unwrap()
    });
}

fn script(dir: &TempDir, body: &str) -> (std::path::PathBuf, String) {
    use std::os::unix::fs::PermissionsExt;
    let file = dir.path().join("script");
    std::fs::write(&file, format!("#!/usr/bin/python3\n{body}\n")).unwrap();
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o700)).unwrap();
    let hash = wire::hash(&std::fs::read(&file).unwrap());
    (file, hash)
}

#[test]
fn plugin_rechecks_binary_and_never_infers_write_access() {
    use process::{Installation, plugin};
    let (dir, mut w, i) = issue();
    let body = r#"import json,sys
print(input(),flush=True)
item=json.loads(input())["items"][0]
assert "body" not in item
print(json.dumps({"v":1,"method":"plugin.propose","items":[{"issue":item["issue"],"expected":item["revision"],"patch":{"title":"Edit"}}]}))"#;
    let (path, sha256) = script(&dir, body);
    let mut install = Installation {
        path,
        sha256,
        publisher: "Reviewed fixture".into(),
        license: "MIT".into(),
        version: "1".into(),
        major: 1,
        operations: vec!["plugin.propose".into()],
    };
    let grant = |w: &mut Workspace, digest: &str| {
        Preview::prepare(w, Profile::Plugin, digest, &i, Disclosure::default())
            .unwrap()
            .approve(Duration::from_secs(30))
            .unwrap()
    };
    let first = grant(&mut w, &install.sha256);
    let mut proposed = plugin(&mut w, vec![first], &install).unwrap();
    assert_eq!(get(&mut w, &i)["title"], "Reviewed title");
    let change = proposed.remove(0);
    let edit_id = change.review().unwrap()["id"].as_str().unwrap().to_string();
    change.approve(&mut w, &edit_id).unwrap();
    assert_eq!(get(&mut w, &i)["title"], "Edit");
    // Two legal LF frames alone fill the total budget. The hello and
    // selection sent in the other direction must also be charged.
    let padded = format!(
        "import builtins\nprint = lambda s, **kw: builtins.print(s.ljust(262143), **kw)\n{body}"
    );
    for malicious in [
        padded,
        format!("{body}\nprint('{{}}')"),
        "print('x'*300000)".into(),
        "import sys\nsys.stderr.write('x'*40000)".into(),
    ] {
        let (_, hash) = script(&dir, &malicious);
        assert!(install.check().is_err());
        install.sha256 = hash;
        let g = grant(&mut w, &install.sha256);
        assert!(plugin(&mut w, vec![g], &install).is_err());
    }
}

#[test]
fn supervised_plain_command_owns_a_new_checkout_and_observes_stop() {
    use process::{CommandPlan, command};
    let (dir, mut w, i) = issue();
    let repo = dir.path().join("repo");
    std::fs::create_dir(&repo).unwrap();
    let git = |args: &[&str]| {
        let out = std::process::Command::new("/usr/bin/git")
            .env_clear()
            .current_dir(&repo)
            .args([
                "-c",
                "user.name=fixture",
                "-c",
                "user.email=fixture@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    };
    git(&["init", "-q"]);
    git(&["commit", "--allow-empty", "-m", "fixture"]);
    let base = git(&["rev-parse", "HEAD"]);
    let (executable, digest) = script(
        &dir,
        r#"import json,os,sys
item=json.loads(input())
assert item["selection"]=="🔒" and "title" not in item
assert sys.argv[1:]==["$(ignored)",item["issue"],"agent/cor-1"]
assert "HOME" not in os.environ
print("done")"#,
    );
    let mut plan = CommandPlan {
        repository: repo.clone(),
        destination: dir.path().join("new"),
        base,
        branch: "agent/cor-1".into(),
        executable,
        digest,
        args: vec!["$(ignored)".into(), "{id}".into(), "{branch}".into()],
        plain: true,
    };
    let b = Preview::prepare(
        &mut w,
        Profile::Command,
        "test",
        &i,
        Disclosure {
            selection: Some(2..6),
            ..Default::default()
        },
    )
    .unwrap()
    .approve(Duration::from_secs(30))
    .unwrap();
    let mut c = Control::default();
    let receipt = command(&mut w, b, &plan, &mut c).unwrap();
    assert_eq!(receipt.code, Some(0));
    assert!(plan.destination.join(".git").exists());
    plan.destination = dir.path().join("another");
    let b = preview(&mut w, &i, Profile::Command);
    assert!(command(&mut w, b, &plan, &mut c).is_err());
    assert!(!plan.destination.exists());
    plan.branch = "agent/cor-1-stop".into();
    plan.digest = script(&dir, "import time\ntime.sleep(15)").1;
    let b = preview(&mut w, &i, Profile::Command);
    let stop = b.stop_handle();
    std::thread::scope(|threads| {
        let end = threads.spawn(|| {
            for _ in 0..200 {
                if plan.destination.join(".git").exists() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            std::thread::sleep(Duration::from_millis(500));
            stop.revoke();
        });
        let status = command(&mut w, b, &plan, &mut c);
        end.join().unwrap();
        assert!(stop.stopped());
        if let Ok(r) = status {
            assert_ne!(r.code, Some(0))
        }
    });
    assert_eq!(get(&mut w, &i)["status"], "todo");
}
#[test]
#[ignore = "requires locked Python MCP consumer and separately built bridge"]
fn independent_sdk_against_temporary_writer() {
    use std::{
        os::unix::{fs::PermissionsExt, net::UnixListener},
        process::Command,
    };
    let (dir, mut w, i) = issue();
    let temp = dir.path().join(".formola-pipes");
    std::fs::create_dir(&temp).unwrap();
    std::fs::set_permissions(&temp, std::fs::Permissions::from_mode(0o700)).unwrap();
    let socket = UnixListener::bind(temp.join("assistant.sock")).unwrap();
    socket.set_nonblocking(true).unwrap();
    let b = preview(&mut w, &i, Profile::Assistant);
    let mut c = Control {
        disclose: true,
        approve: true,
        ..Default::default()
    };
    let mut peer = Command::new("timeout")
        .args(["60s", "python3"])
        .arg(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../contracts/extensions/probes/approved.py"
        ))
        .arg(
            std::env::var_os("FORMOLA_TEST_BRIDGE")
                .expect("set FORMOLA_TEST_BRIDGE to the discovery example"),
        )
        .arg(dir.path())
        .spawn()
        .unwrap();
    let connection = loop {
        match socket.accept() {
            Ok((s, _)) => break s,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                assert!(peer.try_wait().unwrap().is_none());
                std::thread::sleep(Duration::from_millis(50))
            }
            Err(e) => panic!("{e}"),
        }
    };
    drop(socket);
    serve(&mut w, b, connection, &mut c).unwrap();
    assert!(peer.wait().unwrap().success());
    assert_eq!(c.decisions.len(), 1);
    assert_eq!(get(&mut w, &i)["title"], "Confirmed edit");
    w.verify().unwrap();
}

#[test]
fn trusted_session_controls_verify_identity_and_commit_status() {
    use sessions::CommandPreview;
    let (dir, w, i) = issue();
    let (executable, digest) = script(&dir, "raise RuntimeError('unreachable')");
    let plan = process::CommandPlan {
        repository: dir.path().join("missing"),
        base: "a".repeat(40),
        destination: dir.path().join("new"),
        branch: "agent/cor-1".into(),
        executable,
        digest,
        args: vec![],
        plain: true,
    };
    let p = CommandPreview::prepare(w, "test", &i, Disclosure::default(), plan).unwrap();
    let d = p.disclosure();
    assert_eq!(d["command"]["branch"], "agent/cor-1");
    let mut s = p.approve(Duration::from_secs(10)).unwrap();
    let mut request = json!({"issue":id(),"expected":d["snapshot"]["revision"],"grant":s.grant_id(),"incarnation":d["incarnation"],"op":id()});
    assert_eq!(s.start(&request, Control::default()), Err(Error::Denied));
    request["issue"] = json!(i);
    let started = s.start(&request, Control::default()).unwrap();
    assert_eq!(s.start(&request, Control::default()).unwrap(), started);
    assert!(s.get(&json!({"session":id()})).is_err());
    let stop = json!({"session":started["session"],"op":id(),"incarnation":d["incarnation"]});
    assert_eq!(s.stop(&stop).unwrap()["stopped"], true);
    assert_eq!(s.get(&started).unwrap()["stopped"], true);
}
#[test]
fn selection_approval_cannot_overwrite_a_concurrent_edit_outside_the_range() {
    let (dir, mut w, i) = issue();
    let mut b = Preview::prepare(
        &mut w,
        Profile::Assistant,
        "selection",
        &i,
        Disclosure {
            selection: Some(2..6),
            ..Default::default()
        },
    )
    .unwrap()
    .approve(Duration::from_secs(30))
    .unwrap();
    let rev = b.snapshot()["revision"].clone();
    let edit = json!({"expected":rev,"patch":{"selection":"slice"}});
    b.suggest(&mut w, &edit, &|| false).unwrap();
    let proposal = b.proposal().unwrap().review();
    let mut other = Workspace::open(&dir.path().join("work.db"), w.workspace()).unwrap();
    other
        .execute(
            "issue.update",
            &json!({"op":id(),"incarnation":other.incarnation(),
        "issue":i,"expected":rev,"patch":{"body":"A 🔒 newer text"}}),
            &|| false,
        )
        .unwrap();
    assert_eq!(
        b.approve_proposal(&mut w, proposal["id"].as_str().unwrap()),
        Err(Error::Stale)
    );
    assert_eq!(get(&mut w, &i)["body"], "A 🔒 newer text");
    assert!(b.events().is_empty());
}
#[test]
fn selection_edits_retain_hidden_text_and_expired_sessions_cannot_write() {
    let (_dir, mut w, i) = issue();
    let scope = Disclosure {
        selection: Some(2..6),
        ..Default::default()
    };
    let mut b = Preview::prepare(&mut w, Profile::Assistant, "selection", &i, scope)
        .unwrap()
        .approve(Duration::from_secs(30))
        .unwrap();
    let rev = b.snapshot()["revision"].clone();
    let bad = json!({"expected":rev,"patch":{"body":"entire"}});
    assert_eq!(b.suggest(&mut w, &bad, &|| false), Err(Error::Denied));
    let edit = json!({"expected":rev,"patch":{"selection":"slice"}});
    b.suggest(&mut w, &edit, &|| false).unwrap();
    let proposal = b.proposal().unwrap().review();
    assert!(!proposal.to_string().contains("private"));
    b.approve_proposal(&mut w, proposal["id"].as_str().unwrap())
        .unwrap();
    let row = get(&mut w, &i);
    assert_eq!(row["body"], "A slice private");
    let mut b = Preview::prepare(
        &mut w,
        Profile::Command,
        "expired",
        &i,
        Disclosure {
            review: true,
            status: true,
            ..Default::default()
        },
    )
    .unwrap()
    .approve(Duration::from_secs(1))
    .unwrap();
    std::thread::sleep(Duration::from_millis(1050));
    let request = json!({"op":id(),"expected":row["revision"]});
    assert_eq!(
        ask(
            &mut b,
            &mut w,
            "session.review",
            request,
            &mut Control::default()
        ),
        Err(Error::Denied)
    );
    assert_eq!(get(&mut w, &i)["revision"], row["revision"]);
    assert_eq!(w.delegation_log(b.grant_id()).unwrap(), json!([]));
}
#[test]
fn writer_rolls_back_at_the_final_cancellation_checkpoint() {
    use std::cell::Cell;
    let (_dir, mut w, i) = issue();
    let b = preview(&mut w, &i, Profile::Command);
    let old = get(&mut w, &i);
    let op = id();
    let stop = b.stop_handle();
    let probes = Cell::new(0);
    let params = json!({"issue":i,"expected":old["revision"],"patch":{"status":"review"}});
    // The writer calls before entry, after beginning the transaction and
    // immediately before COMMIT. Revoke after staging the effect and debit.
    let interrupted = w.delegate(b.grant_id(), &op, "session.review", &params, &|| {
        probes.set(probes.get() + 1);
        if probes.get() == 3 {
            stop.revoke()
        }
        stop.stopped()
    });
    assert_eq!(interrupted.unwrap_err().code(), "cancelled");
    assert!(w.delegated_receipt(b.grant_id(), &op).is_err());
    assert_eq!(w.delegation_log(b.grant_id()).unwrap(), json!([]));
    assert_eq!(get(&mut w, &i)["revision"], old["revision"]);
    assert_eq!(get(&mut w, &i)["status"], "todo");
    w.verify().unwrap();
}

#[test]
fn stale_approval_cannot_disclose_target_identifiers_at_hello() {
    let (_dir, mut w, i) = issue();
    let mut b = preview(&mut w, &i, Profile::Machine);
    let old = get(&mut w, &i)["revision"].clone();
    w.call("issue.update",&json!({"incarnation":w.incarnation(),"op":id(),"issue":i,"expected":old,"patch":{"title":"Changed"}}),&||false).unwrap();
    assert_eq!(
        ask(
            &mut b,
            &mut w,
            "access.hello",
            json!({"maxMinor":0,"required":[]}),
            &mut Control::default()
        ),
        Err(Error::Stale)
    );
}

#[test]
fn canceled_proposal_cannot_be_applied_after_client_disconnect() {
    let (_dir, mut w, i) = issue();
    let mut b = preview(&mut w, &i, Profile::Assistant);
    let old = get(&mut w, &i)["revision"].clone();
    b.suggest(
        &mut w,
        &json!({"expected":old,"patch":{"title":"must not apply"}}),
        &|| false,
    )
    .unwrap();
    let op = b.proposal().unwrap().review()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    b.stop_handle().revoke();
    assert_eq!(b.approve_proposal(&mut w, &op), Err(Error::Denied));
    assert_eq!(get(&mut w, &i)["revision"], old);
}

#[test]
fn stop_shuts_the_attached_channel_without_waiting_for_the_reader() {
    use std::io::Read;
    let stop = Stop::default();
    let (mut writer, mut reader) = UnixStream::pair().unwrap();
    reader
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    stop.attach(&writer).unwrap();
    stop.revoke();
    assert!(writer.write_all(b"late").is_err());
    assert_eq!(reader.read(&mut [0u8; 1]).unwrap(), 0);
    assert!(stop.attach(&reader).is_err());
}

#[test]
fn v6_reconcile_progress_before_review_and_isolate_reused_peer_ids() {
    let (_dir, mut w, issue) = issue();
    let original = get(&mut w, &issue);
    w.execute("issue.update",&json!({"op":id(),"issue":issue,"expected":original["revision"],"incarnation":w.incarnation(),"patch":{"status":"progress"}}),&||false).unwrap();
    let mut c = Control::default();
    let hello = json!({"maxMinor":0,"required":["access.read"]});
    let mut title = Preview::prepare(
        &mut w,
        Profile::Machine,
        "reader",
        &issue,
        Disclosure::default(),
    )
    .unwrap()
    .approve(Duration::from_secs(120))
    .unwrap();
    let h = ask(&mut title, &mut w, "access.hello", hello.clone(), &mut c).unwrap();
    let op = id();
    let comment = id();
    let mut progress =
        json!({"op":op,"comment":comment,"body":"Synthetic progress","expected":h["revision"]});
    for (method, params) in [
        ("access.progress", progress.clone()),
        ("access.review", json!({"op":id(),"expected":h["revision"]})),
    ] {
        assert_eq!(
            ask(&mut title, &mut w, method, params, &mut c),
            Err(Error::Denied)
        );
    }
    let row = ask(&mut title, &mut w, "access.read", json!({}), &mut c).unwrap();
    assert_eq!(row.as_object().unwrap().len(), 4);
    assert!(row.get("body").is_none() && row.get("status").is_none());
    assert_eq!(get(&mut w, &issue)["revision"], h["revision"]);
    drop(title);
    let mut broker = preview(&mut w, &issue, Profile::Machine);
    let old = broker.grant_id().to_owned();
    ask(&mut broker, &mut w, "access.hello", hello.clone(), &mut c).unwrap();
    // Deliberately lose the response. Use only a separately retrieved receipt.
    ask(
        &mut broker,
        &mut w,
        "access.progress",
        progress.clone(),
        &mut c,
    )
    .unwrap();
    let receipt = ask(
        &mut broker,
        &mut w,
        "access.receipt",
        json!({"op":op}),
        &mut c,
    )
    .unwrap();
    assert_eq!(receipt["revision"], get(&mut w, &issue)["revision"]);
    assert_eq!(
        ask(
            &mut broker,
            &mut w,
            "access.progress",
            progress.clone(),
            &mut c
        )
        .unwrap(),
        receipt
    );
    let review = ask(
        &mut broker,
        &mut w,
        "access.review",
        json!({"op":id(),"expected":receipt["revision"]}),
        &mut c,
    )
    .unwrap();
    assert_eq!(get(&mut w, &issue)["status"], "review");
    let log = w.delegation_log(&old).unwrap();
    assert_eq!(log.as_array().unwrap().len(), 2);
    let prior = log
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["op"] == op)
        .unwrap();
    drop(broker);
    let mut next = Preview::prepare(
        &mut w,
        Profile::Machine,
        "another",
        &issue,
        Disclosure {
            progress: true,
            ..Default::default()
        },
    )
    .unwrap()
    .approve(Duration::from_secs(120))
    .unwrap();
    ask(&mut next, &mut w, "access.hello", hello, &mut c).unwrap();
    assert_eq!(
        ask(
            &mut next,
            &mut w,
            "access.receipt",
            json!({"op":op}),
            &mut c
        ),
        Err(Error::Absent)
    );
    progress["expected"] = review["revision"].clone();
    ask(&mut next, &mut w, "access.progress", progress, &mut c).unwrap();
    let other = w.delegation_log(next.grant_id()).unwrap();
    assert_ne!(other[0]["internal_op"], prior["internal_op"]);
    assert_ne!(other[0]["internal_op"], op);
    let rows = w
        .call("comment.list", &json!({"issue":issue}), &|| false)
        .unwrap();
    let rows = rows["items"].as_array().unwrap();
    assert_eq!(rows.len(), 2);
    assert_ne!(rows[0]["comment"], rows[1]["comment"]);
    assert!(
        rows.iter()
            .all(|v| v["comment"] != comment && v["source"] == "agent")
    );
}
