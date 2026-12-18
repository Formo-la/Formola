#![forbid(unsafe_code)]
use formola_github::{device::*, *};
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    cell::RefCell,
    rc::Rc,
    time::{Duration, Instant},
};
use uuid::Uuid;
use zeroize::Zeroizing;
fn uid() -> String {
    Uuid::new_v4().to_string()
}
fn sha() -> String {
    "a".repeat(40)
}
fn expiry() -> Instant {
    Instant::now() + Duration::from_secs(300)
}
#[derive(Default)]
struct Repo {
    states: Vec<&'static str>,
    denied: Option<Error>,
    missing: bool,
    writes: Vec<Value>,
    calls: usize,
    lost: bool,
    edited: bool,
    comment: Value,
}
#[derive(Clone, Default)]
struct Mock(Rc<RefCell<Repo>>);
impl Transport for Mock {
    fn request(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        _: &str,
        _: Duration,
    ) -> Result<Value> {
        let mut r = self.0.borrow_mut();
        r.calls += 1;
        if let Some(e) = r.denied {
            return Err(e);
        }
        if path == "/user" {
            return Ok(json!({"id":17}));
        }
        if path.contains("/installations/") {
            return Ok(
                json!({"total_count":1,"repositories":[{"id":55,"full_name":"org/test","private":true}]}),
            );
        }
        let path = path.strip_prefix("/repos/org/test").unwrap();
        if !matches!(method, Method::Get) {
            let b = body.unwrap().clone();
            r.writes.push(b.clone());
            if r.lost {
                return Err(Error::Unavailable);
            }
            return Ok(match path {
                "/git/refs" => json!({"ref":b["ref"],"object":{"sha":b["sha"]}}),
                "/pulls" => {
                    r.states = vec!["open"];
                    json!({"number":1,"id":101})
                }
                "/issues/1/comments" | "/issues/comments/600" => {
                    r.comment = json!({"id":600,"user":{"type":"Bot"},"performed_via_github_app":{"id":9},"issue_url":"https://api.github.com/repos/org/test/issues/1","body":b["body"]});
                    r.comment.clone()
                }
                "/check-runs" => {
                    let mut v = b;
                    v["id"] = json!(61);
                    v["app"] = json!({"id":9});
                    v
                }
                _ => panic!("unexpected write"),
            });
        }
        let card = |n: usize| {
            let status = r.states[n - 1];
            json!({"id":100+n,"number":n,"draft":true,"title":"Reviewed","state":if matches!(status,"open"|"reopened"){"open"}else{"closed"},"merged":status=="merged",
 "head":{"ref":"dev/cor-1","repo":{"id":55},"sha":if r.edited{"b".repeat(40)}else{sha()}},"base":{"ref":"main","repo":{"id":55}},"additions":7,"deletions":2})
        };
        Ok(match path {
            "" => json!({"id":55,"full_name":"org/test","private":true}),
            "/git/ref/heads/main" | "/git/ref/heads/dev/cor-1" => {
                json!({"ref":format!("refs/heads/{}",path.split("heads/").nth(1).unwrap()),"object":{"sha":sha()}})
            }
            "/issues/comments/600" => r.comment.clone(),
            s if s.starts_with("/pulls?") => {
                json!((1..=r.states.len()).map(card).collect::<Vec<_>>())
            }
            s if s.starts_with("/pulls/") => card(s[7..].parse().unwrap()),
            s if s.starts_with("/issues/") => {
                if r.missing {
                    return Err(Error::Incomplete);
                }
                let n: usize = s.split('/').nth(2).unwrap().parse().unwrap();
                match r.states[n - 1] {
                    "open" => json!([]),
                    "reopened" => json!([{"event":"closed","id":2},{"event":"reopened","id":3}]),
                    state => json!([{"event":state,"id":2}]),
                }
            }
            s if s.contains("/check-runs?") => {
                json!({"total_count":1,"check_runs":[{"conclusion":"success","head_sha":s.split('/').nth(2).unwrap()}]})
            }
            _ => panic!("unexpected read {path}"),
        })
    }
}
struct Lab {
    _dir: tempfile::TempDir,
    db: Workspace,
    ledger: Ledger,
    b: Binding,
    repo: Mock,
    issue: String,
}
impl Lab {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(dir.path(), std::fs::Permissions::from_mode(0o700)).unwrap();
        }
        let mut db = Workspace::create(&dir.path().join("sample"), "Core").unwrap();
        let ledger = Ledger::open(&dir.path().join("ledger")).unwrap();
        let b = Binding {
            generation: uid(),
            account: 17,
            repository: 55,
            owner: "org".into(),
            name: "test".into(),
            private: true,
            base: "main".into(),
            workspace: db.workspace().into(),
            device: db.device().into(),
            posting_device: Some(db.device().into()),
            installation: 2,
            review_on_open: true,
            done_on_merge: true,
        };
        let issue = uid();
        db.execute("issue.create",&json!({"issue":issue,"op":uid(),"incarnation":db.incarnation(),"fields":{"title":"@everyone [a](b)","body":"excluded"}}),&||false).unwrap();
        Self {
            _dir: dir,
            db,
            ledger,
            b,
            repo: Mock::default(),
            issue,
        }
    }
    fn get(&mut self) -> Value {
        self.db
            .query("issue.get", &json!({"issue":self.issue}), &|| false)
            .unwrap()
    }
    fn intent(&mut self, action: Action) -> Intent {
        Intent {
            grant: uid(),
            op: uid(),
            issue: self.issue.clone(),
            generation: self.b.generation.clone(),
            action,
            expected: self.get()["revision"].as_str().unwrap().into(),
            expires: expiry(),
        }
    }
    fn start(&mut self) -> Intent {
        self.intent(Action::Start {
            branch: "dev/cor-1".into(),
            base_sha: sha(),
        })
    }
    fn client(&self) -> Client<Mock> {
        Client::new(
            self.repo.clone(),
            "synthetic".into(),
            expiry(),
            self.b.clone(),
        )
        .unwrap()
    }
    fn run(&mut self) -> Result<Value> {
        let i = self.intent(Action::Refresh);
        self.client().refresh(&mut self.db, &i, &|| false)
    }
    fn linked(&mut self) {
        let i = self.start();
        let mut c = self.client();
        assert_eq!(c.repositories(&|| false).unwrap().len(), 1);
        c.start(&mut self.db, &self.ledger, &i, &|| false).unwrap();
        assert!(self.ledger.receipt(&i.generation, &i.op).unwrap().is_some());
        assert_eq!(self.get()["status"], "progress");
        self.repo.0.borrow_mut().states = vec!["open"];
    }
    fn manual(&mut self) {
        let revision = self.get()["revision"].clone();
        self.db.execute("issue.update",&json!({"issue":self.issue,"expected":revision,"op":uid(),"incarnation":self.db.incarnation(),"patch":{"status":"progress"}}),&||false).unwrap();
    }
}
#[test]
fn observations_are_conditional() {
    let mut l = Lab::new();
    l.linked();
    let old = l.intent(Action::Refresh);
    l.run().unwrap();
    assert_eq!(l.get()["status"], "review");
    assert_eq!(
        l.client().refresh(&mut l.db, &old, &|| false),
        Err(Error::Stale)
    );
    assert_eq!(l.run().unwrap()["unchanged"], true);
    l.manual();
    l.repo.0.borrow_mut().edited = true;
    l.run().unwrap();
    assert_eq!(l.get()["status"], "progress");
    l.repo.0.borrow_mut().states.push("open");
    l.run().unwrap();
    l.repo.0.borrow_mut().states[0] = "merged";
    l.run().unwrap();
    assert_ne!(l.get()["status"], "done");
    l.repo.0.borrow_mut().states[1] = "closed";
    l.run().unwrap();
    assert_ne!(l.get()["status"], "done");
    l.repo.0.borrow_mut().states[1] = "reopened";
    l.run().unwrap();
    assert_eq!(l.get()["status"], "review");
}
#[test]
fn lost_pages_do_not_complete() {
    let mut l = Lab::new();
    l.linked();
    l.run().unwrap();
    l.manual();
    l.repo.0.borrow_mut().states[0] = "merged";
    l.repo.0.borrow_mut().missing = true;
    assert_eq!(l.run(), Err(Error::Incomplete));
    assert_eq!(l.get()["status"], "progress");
    l.repo.0.borrow_mut().missing = false;
    l.run().unwrap();
    assert_eq!(l.get()["status"], "done");
}
#[test]
fn uncertain_ref_is_never_repeated() {
    assert_eq!(
        branch(" Dev ", "COR-128", Some("Sync conflicts now")).unwrap(),
        "dev/cor-128-sync-conflicts"
    );
    let mut l = Lab::new();
    let i = l.start();
    l.repo.0.borrow_mut().lost = true;
    assert_eq!(
        l.client().start(&mut l.db, &l.ledger, &i, &|| false),
        Err(Error::Unknown)
    );
    assert_eq!(l.ledger.receipt(&i.generation, &i.op), Err(Error::Unknown));
    assert!(l.client().inspect_branch(&mut l.db, &i, &|| false).unwrap());
    assert_eq!(
        l.client().start(&mut l.db, &l.ledger, &i, &|| false),
        Err(Error::Ambiguous)
    );
    assert_eq!(l.repo.0.borrow().writes.len(), 1);
    assert!(l.get()["github"].is_null());
}
#[test]
fn cancelled_revoked_limited() {
    let mut l = Lab::new();
    let mut c = l.client();
    let i = l.start();
    assert_eq!(
        c.start(&mut l.db, &l.ledger, &i, &|| true),
        Err(Error::Cancelled)
    );
    assert_eq!(l.repo.0.borrow().calls, 0);
    for fault in [Error::Denied, Error::Revoked, Error::RateLimited(120)] {
        let mut c = l.client();
        l.repo.0.borrow_mut().denied = Some(fault);
        let i = l.start();
        assert_eq!(c.start(&mut l.db, &l.ledger, &i, &|| false), Err(fault));
        l.repo.0.borrow_mut().denied = None;
        if fault != Error::Denied {
            assert!(c.start(&mut l.db, &l.ledger, &i, &|| false).is_err())
        }
    }
    assert!(l.repo.0.borrow().writes.is_empty());
}
#[test]
fn independent_bot_and_draft_grants() {
    let mut l = Lab::new();
    l.linked();
    l.repo.0.borrow_mut().states.clear();
    let i = l.intent(Action::Draft {
        head: "dev/cor-1".into(),
        sha: sha(),
        title: "Reviewed".into(),
    });
    assert_eq!(
        l.client()
            .draft(&mut l.db, &l.ledger, &i, &|| false)
            .unwrap()["draft"],
        true
    );
    l.run().unwrap();
    let issue = l.get();
    let text = comment(&mut l.db, &issue, &|| false).unwrap();
    assert!(!text.contains(['@', '[', '(']) && !text.contains("excluded"));
    let i = l.intent(Action::Comment {
        number: 1,
        approved: text.clone(),
    });
    assert_eq!(
        l.client().publish(&mut l.db, &l.ledger, &i, &|| false),
        Err(Error::Denied)
    );
    let post = |l: &mut Lab, i: &Intent| {
        l.client()
            .as_installation(9, false)
            .unwrap()
            .publish(&mut l.db, &l.ledger, i, &|| false)
    };
    let first = post(&mut l, &i).unwrap();
    let second = l.intent(Action::Comment {
        number: 1,
        approved: text,
    });
    assert_eq!(post(&mut l, &second).unwrap(), first);
    let check = l.intent(Action::Check {
        sha: sha(),
        key: "COR-1".into(),
        status: "review".into(),
    });
    l.client()
        .as_installation(9, true)
        .unwrap()
        .publish(&mut l.db, &l.ledger, &check, &|| false)
        .unwrap();
    assert_eq!(
        l.repo.0.borrow().writes.last().unwrap()["conclusion"],
        "neutral"
    );
}
#[derive(Default)]
struct Device(u64);
impl OAuth for Device {
    fn code(&mut self, _: &str) -> Result<Value> {
        Ok(
            json!({"device_code":"demo","user_code":"TEST","interval":5,"verification_uri":VERIFICATION,"expires_in":60}),
        )
    }
    fn subject(&mut self, _: &str) -> Result<u64> {
        Ok(17)
    }
    fn poll(&mut self, _: &str, _: &str) -> Result<Value> {
        self.0 += 1;
        if self.0 == 1 {
            Ok(json!({"error":"slow_down"}))
        } else {
            Ok(pair())
        }
    }
}
fn pair() -> Value {
    json!({"access_token":"demo","refresh_token":"demo2","expires_in":60,"refresh_token_expires_in":1000})
}
impl Vault for Device {
    fn replace(
        &mut self,
        n: u64,
        _: Zeroizing<String>,
        _: Zeroizing<String>,
        _: Duration,
        _: Duration,
    ) -> Result<()> {
        self.0 = n;
        Ok(())
    }
    fn revoke_local(&mut self) {
        self.0 = 0;
    }
}
#[test]
fn rotation_is_fail_closed() {
    let mut api = Device::default();
    let mut vault = Device::default();
    let start = Instant::now();
    let mut flow = DeviceFlow::begin(&mut api, "app", start).unwrap();
    assert_eq!(
        flow.poll(&mut api, &mut vault, start + Duration::from_secs(5))
            .unwrap(),
        None
    );
    assert_eq!(flow.next_poll().unwrap(), start + Duration::from_secs(15));
    assert_eq!(
        flow.poll(&mut api, &mut vault, flow.next_poll().unwrap())
            .unwrap(),
        Some(17)
    );
    assert_eq!(vault.0, 17);
    rotate(&mut api, &mut vault, 17, || Ok(pair())).unwrap();
    assert_eq!(
        rotate(&mut api, &mut vault, 18, || Ok(pair())),
        Err(Error::Revoked)
    );
    assert_eq!(vault.0, 0);
}

#[test]
fn bound_session_branch() {
    let mut l = Lab::new();
    let i = l.intent(Action::Draft {
        head: "dev/cor-1".into(),
        sha: sha(),
        title: "Reviewed".into(),
    });
    let b = json!({"grant":i.grant,"op":uid(),"workspace":l.b.workspace,"issue":l.issue,"expected":i.expected,"branch":"dev/cor-1","base":sha()});
    let s = sha();
    let mut c = l.client();
    let wrong = SessionEvidence {
        broker: &b,
        local_base: &s,
        local_head: "bad",
    };
    assert_eq!(
        c.session_draft(&mut l.db, &l.ledger, &i, wrong, &|| false),
        Err(Error::Denied)
    );
    assert_eq!(l.repo.0.borrow().calls, 0);
    let evidence = SessionEvidence {
        broker: &b,
        local_base: &s,
        local_head: &s,
    };
    assert_eq!(
        c.session_draft(&mut l.db, &l.ledger, &i, evidence, &|| false)
            .unwrap()["draft"],
        true
    );
    assert!(checkout("origin", "a;rm").is_err());
    assert!(checkout("-oProxy", "x").is_err());
}
