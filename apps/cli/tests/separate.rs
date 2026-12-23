#![forbid(unsafe_code)]
//! Keeping a copy that left its group, through the real program and across a
//! stop at every point where one can leave something behind.
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    fs,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use uuid::Uuid;

fn id() -> String {
    Uuid::new_v4().to_string()
}
fn call(home: &Path, args: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_formola"))
        .env("FORMOLA_HOME", home)
        .args(args)
        .arg("--json")
        .stdin(Stdio::null())
        .output()
        .unwrap();
    assert!(out.stderr.is_empty());
    let frame: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(frame.get("result").is_some(), out.status.success());
    frame
}
fn separate(home: &Path, workspace: &str) -> Value {
    call(home, &["workspace", "separate", "--workspace", workspace])
}
fn list(home: &Path) -> Value {
    call(home, &["workspace", "list"])["result"].clone()
}
fn names(home: &Path) -> Vec<String> {
    let mut found: Vec<_> = home
        .read_dir()
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    found.sort();
    found
}
fn slot(home: &Path, slot: &str) -> PathBuf {
    home.join(format!("{slot}.sqlite"))
}

/// One selected workspace that belongs to a group, with one unsent issue.
struct Shared {
    home: PathBuf,
    workspace: String,
    slot: String,
    issue: String,
}
impl Shared {
    fn new(dir: &Path) -> Self {
        let home = dir.canonicalize().unwrap().join("installation");
        call(&home, &["workspace", "list"]);
        let slot = id();
        let mut w = Workspace::create(&self::slot(&home, &slot), "Core").unwrap();
        let (workspace, person, device) = (
            w.workspace().to_owned(),
            w.person().to_owned(),
            w.device().to_owned(),
        );
        w.sync_apply(0, b"group", &[], |s| s.bind(&person, &device, "Owner", 0))
            .unwrap();
        let issue = id();
        let params = json!({"issue":issue,"op":id(),"incarnation":w.incarnation(),
            "fields":{"title":"Never sent","assignee":person}});
        w.execute("issue.create", &params, &|| false).unwrap();
        drop(w);
        let args = ["workspace", "register", &slot, "--workspace", &workspace];
        assert!(call(&home, &args)["result"].is_object());
        call(&home, &["workspace", "select", &workspace]);
        Self {
            home,
            workspace,
            slot,
            issue,
        }
    }
    fn path(&self) -> PathBuf {
        slot(&self.home, &self.slot)
    }
    fn marker(&self) -> PathBuf {
        self.home.join(format!(".separate-{}", self.workspace))
    }
    fn stores(&self) -> Value {
        let bytes = fs::read(self.home.join("registry.json")).unwrap();
        serde_json::from_slice::<Value>(&bytes).unwrap()["stores"].clone()
    }
    /// The kept copy took the place of the shared one and nothing else is left.
    fn settled(&self, kept: &Value) {
        let id = kept["workspace"].as_str().unwrap();
        assert_ne!(id, self.workspace);
        assert_eq!(kept["name"], "Core");
        let listed = list(&self.home);
        assert_eq!(listed["selected"], id);
        assert_eq!(listed["items"], json!([kept]));
        let stores = self.stores();
        let place = stores[id].as_str().unwrap();
        assert_eq!(stores.as_object().unwrap().len(), 1);
        let left = names(&self.home);
        for name in &left {
            let known = name == "registry.json"
                || name == "setup.lock"
                || name.starts_with(place)
                || name.ends_with(".lease")
                || name.ends_with(".sync")
                || name.starts_with(".drafts-");
            assert!(known, "{name} in {left:?}");
        }
        assert!(!self.path().exists() && !self.marker().exists());
        let mut w = Workspace::open(&slot(&self.home, place), id).unwrap();
        w.verify().unwrap();
        let issue = w
            .query("issue.get", &json!({"issue":self.issue}), &|| false)
            .unwrap();
        assert_eq!(issue["title"], "Never sent");
        assert_eq!(issue["assignee"], w.person());
    }
}

#[test]
fn a_shared_copy_becomes_an_own_workspace_in_the_same_place() {
    let dir = tempfile::tempdir().unwrap();
    let s = Shared::new(dir.path());
    let bad = call(&s.home, &["workspace", "separate"]);
    assert_eq!(bad["error"]["code"], "invalid");
    assert_eq!(separate(&s.home, &id())["error"]["code"], "absent");

    // Refused while in use, and a refusal leaves no trace.
    let before = s.stores();
    let open = Workspace::open(&s.path(), &s.workspace).unwrap();
    assert_eq!(separate(&s.home, &s.workspace)["error"]["code"], "busy");
    drop(open);
    assert_eq!(s.stores(), before);
    assert!(!s.marker().exists());

    let kept = separate(&s.home, &s.workspace)["result"].clone();
    s.settled(&kept);
    assert_eq!(separate(&s.home, &s.workspace)["error"]["code"], "absent");
    // It is an ordinary workspace now.
    let own = kept["workspace"].as_str().unwrap();
    assert_eq!(separate(&s.home, own)["error"]["code"], "denied");
    assert_eq!(list(&s.home)["items"], json!([kept]));
}

#[test]
fn asking_again_finishes_an_attempt_that_stopped_anywhere() {
    // Stopped after the copy was built and before the list changed.
    let dir = tempfile::tempdir().unwrap();
    let s = Shared::new(dir.path());
    let next = id();
    let intent = json!({"workspace":s.workspace,"slot":s.slot,"next":next});
    fs::write(s.marker(), intent.to_string()).unwrap();
    private(&s.marker());
    let built = Workspace::separate(&s.path(), &s.workspace, &slot(&s.home, &next)).unwrap();
    let unseen = built.0.workspace().to_owned();
    drop(built);
    assert_eq!(list(&s.home)["items"][0]["workspace"], s.workspace.as_str());
    let kept = separate(&s.home, &s.workspace)["result"].clone();
    assert_ne!(kept["workspace"], unseen.as_str());
    assert!(!slot(&s.home, &next).exists());
    s.settled(&kept);

    // Stopped after the list changed and before the old content went.
    let dir = tempfile::tempdir().unwrap();
    let s = Shared::new(dir.path());
    let next = id();
    let (built, removal) =
        Workspace::separate(&s.path(), &s.workspace, &slot(&s.home, &next)).unwrap();
    let own = built.workspace().to_owned();
    drop((built, removal));
    let intent = json!({"workspace":s.workspace,"slot":s.slot,"next":next});
    fs::write(s.marker(), intent.to_string()).unwrap();
    private(&s.marker());
    let registry = s.home.join("registry.json");
    let list = json!({"generation":id(),"default":own,"stores":{&own:next}});
    fs::write(&registry, list.to_string()).unwrap();
    let kept = separate(&s.home, &s.workspace)["result"].clone();
    assert_eq!(kept["workspace"], own.as_str());
    s.settled(&kept);
    assert_eq!(separate(&s.home, &s.workspace)["error"]["code"], "absent");

    // The same, and an invitation brought the workspace back before anybody
    // asked again. Now it leaves for the second time.
    let dir = tempfile::tempdir().unwrap();
    let s = Shared::new(dir.path());
    let (old, first) = (id(), id());
    drop(Workspace::create(&slot(&s.home, &old), "Core").unwrap());
    let own = Workspace::create(&slot(&s.home, &first), "Core")
        .unwrap()
        .workspace()
        .to_owned();
    let intent = json!({"workspace":s.workspace,"slot":old,"next":first});
    fs::write(s.marker(), intent.to_string()).unwrap();
    private(&s.marker());
    let stores = json!({&own:first,&s.workspace:s.slot});
    let list = json!({"generation":id(),"default":own,"stores":stores});
    fs::write(s.home.join("registry.json"), list.to_string()).unwrap();
    let kept = separate(&s.home, &s.workspace)["result"].clone();
    let twice = kept["workspace"].as_str().unwrap();
    assert!(twice != own && twice != s.workspace);
    assert_eq!(s.stores().as_object().unwrap().len(), 2);
    assert_eq!(s.stores()[&own], first.as_str());
    assert!(slot(&s.home, &first).exists() && !slot(&s.home, &old).exists());
    assert!(!s.path().exists() && !s.marker().exists());

    // A marker that names somebody else's store removes nothing.
    let dir = tempfile::tempdir().unwrap();
    let s = Shared::new(dir.path());
    let wrong = json!({"workspace":s.workspace,"slot":s.slot,"next":s.slot});
    fs::write(s.marker(), wrong.to_string()).unwrap();
    private(&s.marker());
    assert_eq!(separate(&s.home, &s.workspace)["error"]["code"], "denied");
    assert!(s.path().exists());
}

fn private(path: &Path) {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
    }
}
