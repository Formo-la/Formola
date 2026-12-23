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
    transfer_after_base: bool,
    transfer_during_scan: bool,
    transferred: bool,
    invalid_name: bool,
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
            let name = if r.invalid_name {
                json!({"unapproved":"nested"})
            } else {
                json!("org/test")
            };
            return Ok(
                json!({"total_count":1,"repositories":[{"id":55,"full_name":name,"private":true}]}),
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
            json!({"id":100+n,"number":n,"draft":true,"title":"Reviewed","body":null,"state":if matches!(status,"open"|"reopened"){"open"}else{"closed"},"merged":status=="merged",
 "head":{"ref":"dev/cor-1","repo":{"id":55},"sha":if r.edited{"b".repeat(40)}else{sha()}},"base":{"ref":"main","repo":{"id":55}},"additions":7,"deletions":2})
        };
        Ok(match path {
            "" => json!({"id":55,"full_name":"org/test","private":!r.transferred}),
            "/git/ref/heads/main" | "/git/ref/heads/dev/cor-1" => {
                r.transferred = r.transfer_after_base;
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
                if r.transfer_during_scan {
                    r.transferred = true;
                }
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

#[test]
fn expired_device_flow_cannot_install_a_late_grant() {
    let mut api = Device(1);
    let mut vault = Device::default();
    // Poll was queued in time but controller execution resumed after expiry.
    let start = Instant::now() - Duration::from_secs(120);
    let mut flow = DeviceFlow::begin(&mut api, "app", start).unwrap();
    assert_eq!(
        flow.poll(&mut api, &mut vault, start + Duration::from_secs(5)),
        Err(Error::Denied)
    );
    assert_eq!(vault.0, 0);
    assert!(flow.next_poll().is_none());
}

#[test]
fn unresolved_device_identity_cannot_change_a_vault() {
    let mut api = Device::default();
    for reply in [
        json!({"error":"denied"}),
        json!({"refresh_token":"demo"}),
        json!({"token_type":"basic"}),
        json!({"scope":"repo,workflow"}),
    ] {
        let mut bad = pair();
        bad.as_object_mut()
            .unwrap()
            .extend(reply.as_object().unwrap().clone());
        let mut vault = Device(17);
        assert_eq!(
            rotate(&mut api, &mut vault, 17, || Ok(bad)),
            Err(Error::Revoked)
        );
        assert_eq!(vault.0, 0);
    }
}

#[test]
fn repository_read_cannot_return_success_after_stop() {
    let l = Lab::new();
    let mut c = l.client();
    assert_eq!(
        c.repositories(&|| l.repo.0.borrow().calls >= 2),
        Err(Error::Cancelled)
    );
}

#[test]
fn repository_inventory_does_not_forward_untrusted_subtrees() {
    let l = Lab::new();
    l.repo.0.borrow_mut().invalid_name = true;
    assert_eq!(l.client().repositories(&|| false), Err(Error::Incomplete));
}

#[test]
fn ledger_rejects_public_files_and_other_databases() {
    let l = Lab::new();
    let path = l._dir.path().join("foreign");
    rusqlite::Connection::open(&path)
        .unwrap()
        .execute_batch("CREATE TABLE unowned(value TEXT);")
        .unwrap();
    assert!(Ledger::open(&path).is_err());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let second = l._dir.path().join("shared");
        std::fs::File::create(&second).unwrap();
        std::fs::set_permissions(&second, std::fs::Permissions::from_mode(0o644)).unwrap();
        assert!(Ledger::open(&second).is_err());
        let target = l._dir.path().join("ledger");
        let alias = l._dir.path().join("alias");
        std::os::unix::fs::symlink(&target, &alias).unwrap();
        assert!(matches!(Ledger::open(&alias), Err(Error::Denied)));
        std::fs::hard_link(&target, l._dir.path().join("copy")).unwrap();
        assert!(matches!(Ledger::open(&target), Err(Error::Denied)));
    }
}

#[test]
fn reviewed_branch_and_base_must_match_before_any_remote_effect() {
    for branch in [
        "dev/cor-1-",
        "dev/cor-1/other",
        "Other/cor-1",
        "dev/cor-1-Private",
    ] {
        let mut l = Lab::new();
        let i = l.intent(Action::Start {
            branch: branch.into(),
            base_sha: sha(),
        });
        assert!(
            l.client()
                .start(&mut l.db, &l.ledger, &i, &|| false)
                .is_err()
        );
        assert!(l.repo.0.borrow().writes.is_empty());
    }
    let mut l = Lab::new();
    let rev = l.get()["revision"].clone();
    l.db.execute("issue.update",&json!({"op":uid(),"incarnation":l.db.incarnation(),"expected":rev,"issue":l.issue,"patch":{"status":"done"}}),&||false).unwrap();
    let i = l.start();
    assert!(
        l.client()
            .start(&mut l.db, &l.ledger, &i, &|| false)
            .is_err()
    );
    assert!(l.repo.0.borrow().writes.is_empty());
}

#[test]
fn first_catch_up_cannot_move_a_manual_choice_without_a_baseline() {
    let mut l = Lab::new();
    l.linked();
    let rev = l.get()["revision"].clone();
    l.db.execute("issue.update",&json!({"op":uid(),"incarnation":l.db.incarnation(),"expected":rev,"issue":l.issue,"patch":{"status":"backlog"}}),&||false).unwrap();
    l.run().unwrap();
    assert_eq!(l.get()["status"], "backlog");
    assert_eq!(l.get()["github"]["events"], json!(["101:opened"]));
    l.repo.0.borrow_mut().states[0] = "reopened";
    l.run().unwrap();
    assert_eq!(l.get()["status"], "review");
}
#[test]
fn changed_audience_during_refresh_cannot_install_private_metadata() {
    let mut l = Lab::new();
    l.linked();
    let initial = l.get();
    l.repo.0.borrow_mut().transfer_during_scan = true;
    assert_eq!(l.run(), Err(Error::Denied));
    assert_eq!(l.get(), initial);
}

#[test]
fn changed_audience_during_preflight_blocks_branch_dispatch() {
    let mut l = Lab::new();
    l.repo.0.borrow_mut().transfer_after_base = true;
    let i = l.start();
    assert_eq!(
        l.client().start(&mut l.db, &l.ledger, &i, &|| false),
        Err(Error::Denied)
    );
    assert!(l.repo.0.borrow().writes.is_empty());
}

#[test]
fn denial_before_dispatch_does_not_permanently_lock_a_post() {
    let mut l = Lab::new();
    l.linked();
    l.run().unwrap();
    let issue = l.get();
    let text = comment(&mut l.db, &issue, &|| false).unwrap();
    let post = |l: &mut Lab| {
        let i = l.intent(Action::Comment {
            number: 1,
            approved: text.clone(),
        });
        l.client()
            .as_installation(9, false)
            .unwrap()
            .publish(&mut l.db, &l.ledger, &i, &|| false)
    };
    l.repo.0.borrow_mut().denied = Some(Error::Denied);
    assert_eq!(post(&mut l), Err(Error::Denied));
    l.repo.0.borrow_mut().denied = None;
    assert!(post(&mut l).is_ok());
    l.repo.0.borrow_mut().lost = true;
    assert_eq!(post(&mut l), Err(Error::Unknown));
    l.repo.0.borrow_mut().lost = false;
    assert_eq!(post(&mut l), Err(Error::Ambiguous));
    assert_eq!(l.repo.0.borrow().writes.len(), 3);
}

#[test]
fn controller_cancellation_after_provider_poll_discards_tokens() {
    struct Cancel(bool);
    impl OAuth for Cancel {
        fn code(&mut self, client: &str) -> Result<Value> {
            Device::default().code(client)
        }
        fn poll(&mut self, _: &str, _: &str) -> Result<Value> {
            self.0 = true;
            Ok(pair())
        }
        fn subject(&mut self, _: &str) -> Result<u64> {
            panic!("no second request after cancellation")
        }
        fn cancelled(&self) -> bool {
            self.0
        }
    }
    let mut api = Cancel(false);
    let mut vault = Device::default();
    let mut flow = DeviceFlow::begin(&mut api, "app", Instant::now()).unwrap();
    let now = flow.next_poll().unwrap();
    assert_eq!(flow.poll(&mut api, &mut vault, now), Err(Error::Cancelled));
    assert_eq!(vault.0, 0);
    assert!(flow.next_poll().is_none());
}

#[test]
fn reopening_an_unstamped_ledger_preserves_unknown_dispatches() {
    let mut l = Lab::new();
    let i = l.start();
    l.repo.0.borrow_mut().lost = true;
    assert_eq!(
        l.client().start(&mut l.db, &l.ledger, &i, &|| false),
        Err(Error::Unknown)
    );
    let path = l._dir.path().join("ledger");
    drop(l.ledger);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA application_id=0; PRAGMA user_version=0;")
        .unwrap();
    drop(db);
    l.ledger = Ledger::open(&path).unwrap();
    assert_eq!(l.ledger.receipt(&i.generation, &i.op), Err(Error::Unknown));
    assert_eq!(
        l.client().start(&mut l.db, &l.ledger, &i, &|| false),
        Err(Error::Ambiguous)
    );
    assert_eq!(l.repo.0.borrow().writes.len(), 1);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("PRAGMA user_version=2;").unwrap();
    assert!(Ledger::open(&path).is_err());
}

#[test]
fn a_ledger_with_missing_uniqueness_constraints_is_rejected() {
    let l = Lab::new();
    let path = l._dir.path().join("ledger");
    drop(l.ledger);
    let db = rusqlite::Connection::open(&path).unwrap();
    db.execute_batch("DROP TABLE drafts; CREATE TABLE drafts(grant_id TEXT, op TEXT);")
        .unwrap();
    drop(db);
    assert!(matches!(Ledger::open(&path), Err(Error::Denied)));
}

#[test]
fn stop_during_protected_install_revokes_the_late_pair() {
    use std::cell::Cell;
    struct BlockingVault<'a> {
        stop: &'a Cell<bool>,
        installed: bool,
    }
    impl Vault for BlockingVault<'_> {
        fn replace(
            &mut self,
            _: u64,
            _: Zeroizing<String>,
            _: Zeroizing<String>,
            _: Duration,
            _: Duration,
        ) -> Result<()> {
            self.installed = true;
            self.stop.set(true);
            Ok(())
        }
        fn revoke_local(&mut self) {
            self.installed = false;
        }
    }
    let stop = Cell::new(false);
    let mut vault = BlockingVault {
        stop: &stop,
        installed: false,
    };
    let mut provider = Device(1);
    let stopped = || stop.get();
    let mut api = Supervised::new(&mut provider, &stopped);
    let mut flow = DeviceFlow::begin(&mut api, "app", Instant::now()).unwrap();
    let at = flow.next_poll().unwrap();
    assert_eq!(flow.poll(&mut api, &mut vault, at), Err(Error::Cancelled));
    assert!(stop.get() && !vault.installed);
    assert!(flow.user_code.is_empty() && flow.next_poll().is_none());
    assert!(matches!(
        DeviceFlow::begin(&mut api, "app", at),
        Err(Error::Cancelled)
    ));
}

#[test]
fn mixed_pending_and_token_response_cannot_continue_or_install() {
    struct Mixed;
    impl OAuth for Mixed {
        fn code(&mut self, client: &str) -> Result<Value> {
            Device::default().code(client)
        }
        fn poll(&mut self, _: &str, _: &str) -> Result<Value> {
            let mut v = pair();
            v["error"] = json!("authorization_pending");
            Ok(v)
        }
        fn subject(&mut self, _: &str) -> Result<u64> {
            panic!("ambiguous token response must not authorize an account lookup")
        }
    }
    let mut vault = Device::default();
    let mut api = Mixed;
    let mut flow = DeviceFlow::begin(&mut api, "app", Instant::now()).unwrap();
    let at = flow.next_poll().unwrap();
    assert_eq!(flow.poll(&mut api, &mut vault, at), Err(Error::Denied));
    assert_eq!(vault.0, 0);
    assert!(flow.next_poll().is_none());
}
