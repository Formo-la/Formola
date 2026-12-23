//! The worker as an app runs it: a separate program with one unnamed socket,
//! no arguments and no environment. Disposable homes and a local server only.
#![cfg(unix)]
use formola_store::Workspace;
use serde_json::{Value, json};
use std::{
    cell::Cell,
    collections::BTreeMap,
    fs,
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    os::{
        fd::OwnedFd,
        unix::{
            fs::{DirBuilderExt, MetadataExt},
            net::UnixStream,
        },
    },
    path::PathBuf,
    process::{Child, Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc,
    },
    time::{Duration, Instant},
};

mod between;
mod ending;
mod hosted;
mod restored;

fn id() -> String {
    uuid::Uuid::new_v4().to_string()
}

/// What the worker may ask. Every other frame belongs to a protected store.
#[derive(Debug)]
enum Ask {
    Save(Vec<u8>),
    Confirm(Value),
    /// The file of a key, again if the last one held another key.
    Kit(bool),
    Ticket,
    Step(Value),
    Named(Value),
    Choose(Value),
}
const YES: &[u8] = &[1];
const STOP: &[u8] = &[];
/// Not an answer: the app itself is gone.
const GONE: &[u8] = b"gone";

/// One installation: a private home, its protected slots and its registry.
struct App {
    _dir: tempfile::TempDir,
    home: PathBuf,
    slots: BTreeMap<String, Vec<u8>>,
    account: Option<Vec<u8>>,
    pending: Option<Vec<u8>>,
    stores: BTreeMap<String, String>,
    /// End the worker once its next anchor is kept, before the database is.
    dies_after_anchor: bool,
    /// Once this is set, someone writes an issue in that same moment.
    writes_after_anchor: Arc<AtomicBool>,
}
impl App {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let home = dir.path().canonicalize().unwrap().join("home");
        fs::DirBuilder::new().mode(0o700).create(&home).unwrap();
        Self {
            _dir: dir,
            home,
            slots: BTreeMap::new(),
            account: None,
            pending: None,
            stores: BTreeMap::new(),
            dies_after_anchor: false,
            writes_after_anchor: Arc::default(),
        }
    }
    fn register(&mut self, workspace: &str, slot: &str) {
        self.stores.insert(workspace.into(), slot.into());
        let doc = json!({"generation":id(),"stores":self.stores});
        let path = self.home.join("registry.json");
        fs::write(&path, serde_json::to_vec(&doc).unwrap()).unwrap();
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(0o600)).unwrap();
    }
    fn create(&mut self, name: &str) -> String {
        let slot = id();
        let w = Workspace::create(&self.home.join(format!("{slot}.sqlite")), name).unwrap();
        let workspace = w.workspace().to_owned();
        self.register(&workspace, &slot);
        workspace
    }
    fn open(&self, workspace: &str) -> Workspace {
        let path = self.home.join(format!("{}.sqlite", self.stores[workspace]));
        Workspace::open(&path, workspace).unwrap()
    }
    fn prefix(&self) -> String {
        let meta = self.home.metadata().unwrap();
        format!(
            "formola.custody.v1/{}/{}/{}/",
            meta.uid(),
            meta.dev(),
            meta.ino()
        )
    }
    fn scope(&self, workspace: &str) -> String {
        let w = self.open(workspace);
        [w.workspace(), w.incarnation(), w.person(), w.device()].join("/")
    }
    /// One complete run. `answer` stands in for the app and its person.
    fn run(
        &mut self,
        scope: &str,
        server: Option<Value>,
        action: Value,
        mut answer: impl FnMut(Ask) -> Vec<u8>,
    ) -> Value {
        let (mut mine, theirs) = UnixStream::pair().unwrap();
        mine.set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let mut child = Command::new(env!("CARGO_BIN_EXE_formola-sync"))
            .env_clear()
            .stdin(Stdio::from(OwnedFd::from(theirs)))
            .stdout(Stdio::null())
            .spawn()
            .unwrap();
        let mut request = json!({"home":self.home,"binding":self.prefix() + scope,"action":action});
        if let Some(server) = server {
            request["server"] = server;
        }
        send(&mut mine, 2, 0, &serde_json::to_vec(&request).unwrap());
        let mut slot = scope.to_owned();
        let result = loop {
            let (version, kind, body) = receive(&mut mine);
            let value = || serde_json::from_slice::<Value>(&body).unwrap();
            let ask = match (version, kind) {
                (1, 1) => {
                    match self.slots.get(&slot) {
                        Some(anchor) => send(&mut mine, 1, 0, anchor),
                        None => send(&mut mine, 1, 1, &[]),
                    }
                    continue;
                }
                (1, 2) => {
                    self.slots.insert(slot.clone(), body);
                    if std::mem::take(&mut self.dies_after_anchor) {
                        child.kill().unwrap();
                        child.wait().unwrap();
                        return Value::Null;
                    }
                    if self.writes_after_anchor.swap(false, Relaxed) {
                        let workspace = scope.split('/').next().unwrap();
                        issue(&mut self.open(workspace), "At that very moment");
                    }
                    send(&mut mine, 1, 0, &[]);
                    continue;
                }
                (4, 1) => {
                    match &self.pending {
                        Some(bytes) => send(&mut mine, 4, 0, bytes),
                        None => send(&mut mine, 4, 1, &[]),
                    }
                    continue;
                }
                (4, 2 | 3) => {
                    assert!(body.len() <= 1024);
                    self.pending = (kind == 2).then_some(body);
                    send(&mut mine, 4, 0, &[]);
                    continue;
                }
                (3, 1) => {
                    match &self.account {
                        Some(grant) => send(&mut mine, 3, 0, grant),
                        None => send(&mut mine, 3, 1, &[]),
                    }
                    continue;
                }
                (3, 2 | 3) => {
                    self.account = (kind == 2).then_some(body);
                    send(&mut mine, 3, 0, &[]);
                    continue;
                }
                (2, 1) => break value(),
                (2, 2) => Ask::Save(body),
                (2, 3) => Ask::Confirm(value()),
                (2, 4) => Ask::Kit(!body.is_empty()),
                (2, 5) => Ask::Ticket,
                (2, 6) => Ask::Step(value()),
                (2, 7) => {
                    let ids = value();
                    let named = ["workspace", "incarnation", "person", "device"]
                        .map(|k| ids[k].as_str().unwrap().to_owned())
                        .join("/");
                    assert!(!self.slots.contains_key(&named));
                    // Only a join gets a protected slot. Recovery has no group.
                    if scope == "join" {
                        slot = named;
                    }
                    Ask::Named(ids)
                }
                (2, 8) => Ask::Choose(value()),
                _ => panic!("unknown frame {version} {kind}"),
            };
            let answer = answer(ask);
            if answer == GONE {
                drop(mine);
                child.wait().unwrap();
                return Value::Null;
            }
            send(&mut mine, 2, kind, &answer);
        };
        assert!(child.wait().unwrap().success());
        result
    }
    fn quiet(&mut self, workspace: &str, action: Value) -> Value {
        let scope = self.scope(workspace);
        self.run(&scope, None, action, |ask| match ask {
            Ask::Step(_) => YES.to_vec(),
            other => panic!("a quiet run asked {other:?}"),
        })
    }
    fn sync(&mut self, workspace: &str) -> Value {
        self.quiet(workspace, json!({"sync":{"once":false}}))
    }
    fn synced(&mut self, workspace: &str) {
        let reply = self.sync(workspace);
        assert_eq!(reply["result"]["progress"]["state"], "current", "{reply}");
        assert_eq!(reply["result"]["pending"], 0);
    }

    /// Set up sync, as far as saving the kit.
    fn enroll(&mut self, workspace: &str, server: Value, again: bool) -> (Value, Vec<u8>) {
        let scope = self.scope(workspace);
        let mut kit = vec![];
        let action = json!({"enroll":{"label":"Desk","again":again}});
        let reply = self.run(&scope, Some(server), action, |ask| match ask {
            Ask::Save(bytes) => {
                kit = bytes.clone();
                bytes
            }
            other => panic!("{other:?}"),
        });
        assert_eq!(reply["result"]["publishedGeneration"], 0, "{reply}");
        (reply["result"].clone(), kit)
    }
    fn activate(&mut self, workspace: &str, relay: &Operator) -> Value {
        let scope = self.scope(workspace);
        let status = self.quiet(workspace, json!("status"));
        let handle = status["result"]["handle"]
            .as_str()
            .unwrap_or_else(|| panic!("{status}"))
            .to_owned();
        self.run(&scope, None, json!("activate"), |ask| match ask {
            Ask::Ticket => relay.secret("ticket", &handle),
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        })
    }
    fn started(&mut self, workspace: &str, relay: &Operator) -> Vec<u8> {
        let (_, kit) = self.enroll(workspace, relay.own(), false);
        let live = self.activate(workspace, relay);
        assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");
        assert_eq!(live["result"]["checkpointPending"], false);
        kit
    }
    /// A change that comes with one new recovery key, and the file of it.
    fn rekey(&mut self, workspace: &str, action: Value) -> (Value, Vec<u8>) {
        let scope = self.scope(workspace);
        let mut kit = vec![];
        let done = self.run(&scope, None, action, |ask| match ask {
            Ask::Save(bytes) => {
                assert!(kit.is_empty());
                kit = bytes.clone();
                bytes
            }
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        });
        (done, kit)
    }
    /// Bring back what the key opens, as a workspace of its own.
    fn recover(&mut self, relay: &Operator, kit: &[u8]) -> String {
        let (back, slot, named) = self.look_for(relay, kit);
        assert_eq!(back, json!({"result":{"recovered":true}}));
        // It is still the person whose key it was, in a workspace of its own.
        assert!(!self.slots.contains_key("recovery"));
        self.adopt(&slot, &named)
    }
    /// The answer, the slot it was for, and what came to be there.
    fn look_for(&mut self, relay: &Operator, kit: &[u8]) -> (Value, String, Value) {
        let (slot, mut handle, mut named) = (id(), String::new(), Value::Null);
        let action = json!({"recover":{"slot":slot}});
        let back = self.run("recovery", None, action, |ask| match ask {
            Ask::Kit(false) => kit.to_vec(),
            Ask::Step(step) => {
                if step["step"] == "kit" {
                    handle = step["handle"].as_str().unwrap().into();
                    assert_eq!(step["origin"], relay.origin());
                }
                YES.to_vec()
            }
            Ask::Ticket => relay.secret("recovery", &handle),
            Ask::Confirm(view) => {
                assert_eq!(view["review"], "recovery");
                assert_eq!(view["name"], "Synthetic");
                YES.to_vec()
            }
            Ask::Named(ids) => {
                named = ids;
                YES.to_vec()
            }
            other => panic!("{other:?}"),
        });
        (back, slot, named)
    }
    /// What the command-line helper does with a store that arrived complete.
    fn adopt(&mut self, slot: &str, joined: &Value) -> String {
        let workspace = joined["workspace"].as_str().unwrap();
        self.register(workspace, slot);
        workspace.into()
    }
}
fn send(socket: &mut UnixStream, version: u8, kind: u8, body: &[u8]) {
    let [hi, lo] = u16::try_from(body.len()).unwrap().to_be_bytes();
    socket.write_all(&[version, kind, hi, lo]).unwrap();
    socket.write_all(body).unwrap();
}
fn receive(socket: &mut UnixStream) -> (u8, u8, Vec<u8>) {
    let mut header = [0; 4];
    socket.read_exact(&mut header).unwrap();
    let [version, kind, hi, lo] = header;
    let mut body = vec![0; usize::from(u16::from_be_bytes([hi, lo]))];
    socket.read_exact(&mut body).unwrap();
    (version, kind, body)
}

struct Operator {
    child: Option<Child>,
    exe: PathBuf,
    db: PathBuf,
    port: u16,
    /// What lies between the devices and this server, and its address.
    way: between::Way,
    shown: u16,
    _dir: tempfile::TempDir,
}
impl Operator {
    fn start() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let port = TcpListener::bind("127.0.0.1:0")
            .unwrap()
            .local_addr()
            .unwrap()
            .port();
        let way = between::Way::new();
        let mut server = Self {
            child: None,
            exe: std::env::var_os("FORMOLA_SELF_HOST").unwrap().into(),
            db: dir.path().join("operator"),
            port,
            shown: way.open(port),
            way,
            _dir: dir,
        };
        server.up();
        server
    }
    fn up(&mut self) {
        let address = format!("127.0.0.1:{}", self.port);
        let child = Command::new(&self.exe)
            .arg("serve")
            .arg(&self.db)
            .arg(&address)
            .spawn();
        self.child = Some(child.unwrap());
        let start = Instant::now();
        while TcpStream::connect(&address).is_err() {
            assert!(start.elapsed() < Duration::from_secs(10));
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    fn down(&mut self) {
        if let Some(mut child) = self.child.take() {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
    fn backup(&self) -> PathBuf {
        let copy = self.db.with_file_name(id());
        let mut tool = Command::new(&self.exe);
        let done = tool.arg("backup").arg(&self.db).arg(&copy).status();
        assert!(done.unwrap().success());
        copy
    }
    /// Its disk is gone. It goes on with a copy of the database, or without.
    fn lose_data(&mut self, copy: Option<PathBuf>) {
        self.down();
        for end in ["", "-wal", "-shm"] {
            let mut file = self.db.clone().into_os_string();
            file.push(end);
            let _ = fs::remove_file(file);
        }
        if let Some(copy) = copy {
            fs::copy(copy, &self.db).unwrap();
        }
        self.up();
    }
    fn origin(&self) -> String {
        format!("http://127.0.0.1:{}", self.shown)
    }
    fn own(&self) -> Value {
        json!({"own":self.origin()})
    }
    fn secret(&self, mode: &str, handle: &str) -> Vec<u8> {
        let out = Command::new(&self.exe)
            .arg(mode)
            .arg(&self.db)
            .arg(handle)
            .output()
            .unwrap();
        assert!(out.status.success());
        out.stdout
    }
}
impl Drop for Operator {
    fn drop(&mut self) {
        self.down();
    }
}

fn issue(w: &mut Workspace, title: &str) -> String {
    let issue = id();
    let fields = json!({"title":title});
    w.call(
        "issue.create",
        &json!({"incarnation":w.incarnation(),"op":id(),"issue":issue,"fields":fields}),
        &|| false,
    )
    .unwrap();
    issue
}
fn get(w: &mut Workspace, issue: &str) -> Value {
    w.query("issue.get", &json!({"issue":issue}), &|| false)
        .unwrap()
}
fn rename(w: &mut Workspace, issue: &str, title: &str) {
    let expected = get(w, issue)["revision"].clone();
    w.call(
        "issue.update",
        &json!({"incarnation":w.incarnation(),"op":id(),"issue":issue,
            "expected":expected,"patch":{"title":title}}),
        &|| false,
    )
    .unwrap();
}

/// Where two devices meet.
trait Meeting {
    fn server(&self) -> Value;
    fn origin(&self) -> String;
    /// The account that the invitation is for, if it isn't one's own.
    fn recipient(&self) -> Option<&str> {
        None
    }
}
impl Meeting for Operator {
    fn server(&self) -> Value {
        self.own()
    }
    fn origin(&self) -> String {
        Operator::origin(self)
    }
}

/// How the two people behave while they compare the words.
#[derive(Clone, Copy, PartialEq)]
enum People {
    Agree,
    OwnerRefuses,
}
struct Outcome {
    owner: Value,
    guest: Value,
    slot: String,
}
fn pair(
    left: (&mut App, &str),
    right: &mut App,
    relay: &dyn Meeting,
    whom: (Option<&str>, &str),
    how: (bool, People),
) -> Outcome {
    pair_with(left, right, relay, whom, how, (|_| YES, |_| ()))
}
/// Both devices at once, each driven by its own person. Only the invitation
/// travels between them, and each checks the words the other one reads out.
/// `step` answers what the owner's device says it is doing, and `next` is what
/// its person does afterwards, whether or not the other device is in by then.
fn pair_with(
    (left, workspace): (&mut App, &str),
    right: &mut App,
    relay: &dyn Meeting,
    (person, name): (Option<&str>, &str),
    (typed, people): (bool, People),
    (step, next): (
        impl Fn(&Value) -> &'static [u8] + Send,
        impl FnOnce(&mut App) + Send,
    ),
) -> Outcome {
    let (invite, invited) = mpsc::channel::<Value>();
    let (say, heard) = mpsc::channel::<Value>();
    let (answer, answered) = mpsc::channel::<Value>();
    let slot = id();
    let scope = left.scope(workspace);
    // The guest learns which workspace this is before anybody agrees.
    let shared = json!(workspace);
    let recipient = relay.recipient().map(str::to_owned);
    std::thread::scope(|both| {
        let owner = both.spawn(move || {
            let sent = Cell::new(false);
            let mut whom = json!({"name":name});
            if let Some(person) = person {
                whom["person"] = person.into();
            }
            if let Some(recipient) = recipient {
                whom["recipient"] = recipient.into();
            }
            let done = left.run(&scope, None, json!({"invite":whom}), |ask| match ask {
                Ask::Step(now) => {
                    let answer = step(&now).to_vec();
                    if now["step"] == "invited" && !sent.replace(true) {
                        invite.send(now).unwrap();
                    }
                    answer
                }
                Ask::Confirm(view) => {
                    assert_eq!(view["review"], "words");
                    assert_eq!(view["label"], "Laptop");
                    assert_eq!(view["name"], name);
                    say.send(view["words"].clone()).unwrap();
                    assert_eq!(answered.recv().unwrap(), view["words"]);
                    if people == People::Agree {
                        YES.to_vec()
                    } else {
                        STOP.to_vec()
                    }
                }
                other => panic!("{other:?}"),
            });
            next(left);
            done
        });
        let Ok(step) = invited.recv_timeout(Duration::from_secs(20)) else {
            panic!("no invitation: {}", owner.join().unwrap());
        };
        let text = step[if typed { "code" } else { "invitation" }].clone();
        let known = right.run("setup", None, json!({"read":{"invitation":text}}), |ask| {
            panic!("{ask:?}")
        });
        let origin = json!(relay.origin());
        let named = if typed { &Value::Null } else { &origin };
        assert_eq!(&known["result"]["origin"], named);
        let action = json!({"join":{"slot":slot,"invitation":text,"label":"Laptop"}});
        let guest = right.run("join", Some(relay.server()), action, |ask| match ask {
            Ask::Step(_) => YES.to_vec(),
            Ask::Confirm(view) => {
                assert_eq!(view["origin"], origin);
                assert_eq!(view["workspace"], shared);
                assert_eq!(heard.recv().unwrap(), view["words"]);
                answer.send(view["words"].clone()).unwrap();
                if people == People::OwnerRefuses {
                    // Long enough for the other person to have said no.
                    std::thread::sleep(Duration::from_secs(1));
                }
                YES.to_vec()
            }
            Ask::Named(ids) => {
                assert_eq!(ids["name"], "Synthetic");
                YES.to_vec()
            }
            other => panic!("{other:?}"),
        });
        Outcome {
            owner: owner.join().unwrap(),
            guest,
            slot: slot.clone(),
        }
    })
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_first_set_up_that_stopped_halfway_starts_again() {
    let relay = Operator::start();
    let mut desk = App::new();
    let workspace = desk.create("Synthetic");
    let mut w = desk.open(&workspace);
    let kept = issue(&mut w, "Before");
    drop(w);
    let scope = desk.scope(&workspace);
    let start = |desk: &mut App, again: bool| {
        let action = json!({"enroll":{"label":"Desk","again":again}});
        desk.run(&scope, Some(relay.own()), action, |ask| match ask {
            Ask::Save(bytes) => bytes,
            other => panic!("{other:?}"),
        })
    };
    // The anchor is kept, the database never heard of it.
    desk.dies_after_anchor = true;
    assert_eq!(start(&mut desk, false), Value::Null);
    let orphan = desk.slots[&scope].clone();
    assert_eq!(desk.open(&workspace).sync_record().unwrap().0, 0);
    assert_eq!(
        desk.quiet(&workspace, json!("status")),
        json!({"error":"waiting"})
    );
    // Work goes on, and only an explicit second try takes the place over.
    let mut w = desk.open(&workspace);
    let later = issue(&mut w, "In between");
    drop(w);
    assert_eq!(start(&mut desk, false), json!({"error":"continuity"}));
    assert_eq!(desk.slots[&scope], orphan);
    let (status, _) = desk.enroll(&workspace, relay.own(), true);
    assert_eq!(status["checkpointPending"], true);
    let live = desk.activate(&workspace, &relay);
    assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");
    desk.synced(&workspace);
    let mut w = desk.open(&workspace);
    assert_eq!(get(&mut w, &kept)["title"], "Before");
    assert_eq!(get(&mut w, &later)["title"], "In between");
    drop(w);

    // An anchor from a group that ran proves this database is an old copy.
    let mut other = App::new();
    let older = other.create("Older");
    let wrong = other.scope(&older);
    other
        .slots
        .insert(wrong.clone(), desk.slots[&scope].clone());
    let action = json!({"enroll":{"label":"Desk","again":true}});
    let refused = other.run(&wrong, Some(relay.own()), action, |ask| match ask {
        Ask::Save(bytes) => bytes,
        other => panic!("{other:?}"),
    });
    assert_eq!(refused, json!({"error":"continuity"}));
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn two_devices_and_two_people_share_one_workspace() {
    let relay = Operator::start();
    let mut desk = App::new();
    let mut laptop = App::new();
    let workspace = desk.create("Synthetic");
    let first = issue(&mut desk.open(&workspace), "Before sync");
    let person = desk.open(&workspace).person().to_owned();

    // The address is checked on its own, before anything is set up.
    let found = desk.run("setup", Some(relay.own()), json!("check"), |ask| {
        panic!("{ask:?}")
    });
    assert_eq!(found["result"]["origin"], relay.origin());

    // The person sees the kit first. The server hears nothing until then.
    let (prepared, _) = desk.enroll(&workspace, relay.own(), false);
    assert_eq!(prepared["checkpointPending"], true);
    assert_eq!(prepared["members"][0]["label"], "Desk");
    let unfinished = desk.sync(&workspace);
    assert_eq!(unfinished["result"]["progress"]["state"], "unfinished");
    let during = issue(&mut desk.open(&workspace), "While setting up");
    assert_eq!(
        desk.activate(&workspace, &relay)["result"]["publishedGeneration"],
        1
    );
    desk.synced(&workspace);

    // The same person on another computer keeps one identity.
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (Some(&person), "Me"),
        (true, People::Agree),
    );
    assert_eq!(
        done.owner["result"]["members"][1]["label"], "Laptop",
        "{}",
        done.owner
    );
    assert_eq!(
        done.guest["result"]["joined"]["person"], person,
        "{}",
        done.guest
    );
    let copy = laptop.adopt(&done.slot, &done.guest["result"]["joined"]);
    assert_eq!(copy, workspace);
    for item in [&first, &during] {
        let here = get(&mut desk.open(&workspace), item);
        let there = get(&mut laptop.open(&workspace), item);
        assert_eq!(here["title"], there["title"]);
        assert_eq!(here["key"], there["key"]);
    }

    // Two edits of one field while apart. Both survive on both devices.
    rename(&mut desk.open(&workspace), &first, "From the desk");
    rename(&mut laptop.open(&workspace), &first, "From the laptop");
    let made = issue(&mut laptop.open(&workspace), "Only on the laptop");
    laptop.synced(&workspace);
    desk.synced(&workspace);
    laptop.synced(&workspace);
    let mine = get(&mut desk.open(&workspace), &first);
    let theirs = get(&mut laptop.open(&workspace), &first);
    assert_eq!(mine["title"], theirs["title"]);
    assert_eq!(mine["conflicts"], theirs["conflicts"]);
    assert_ne!(mine["conflicts"], json!([]));
    let key = get(&mut desk.open(&workspace), &made)["key"].clone();
    assert_eq!(key, get(&mut laptop.open(&workspace), &made)["key"]);

    // Someone new gets their own identity. The joiner's own work waits there.
    let mut other = App::new();
    let done = pair(
        (&mut desk, &workspace),
        &mut other,
        &relay,
        (None, "Someone else"),
        (false, People::Agree),
    );
    assert_ne!(done.guest["result"]["joined"]["person"], person);
    let copy = other.adopt(&done.slot, &done.guest["result"]["joined"]);
    let theirs = issue(&mut other.open(&copy), "From someone else");
    other.synced(&copy);
    // The laptop follows the owner's new roster by itself, with nothing unsent.
    laptop.synced(&workspace);
    assert_eq!(
        get(&mut laptop.open(&workspace), &theirs)["title"],
        "From someone else"
    );
    let status = laptop.quiet(&workspace, json!("status"));
    assert_eq!(status["result"]["members"].as_array().unwrap().len(), 3);
    assert_eq!(status["result"]["owner"], false);
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn unsent_work_waits_for_a_look_at_new_recipients() {
    let relay = Operator::start();
    let (mut desk, mut laptop, mut other) = (App::new(), App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.started(&workspace, &relay);
    let person = desk.open(&workspace).person().to_owned();
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (Some(&person), "Me"),
        (false, People::Agree),
    );
    laptop.adopt(&done.slot, &done.guest["result"]["joined"]);
    let done = pair(
        (&mut desk, &workspace),
        &mut other,
        &relay,
        (None, "Someone else"),
        (false, People::Agree),
    );
    other.adopt(&done.slot, &done.guest["result"]["joined"]);

    let private = issue(&mut laptop.open(&workspace), "Written before they joined");
    let held = laptop.sync(&workspace)["result"].clone();
    assert_eq!(held["progress"], json!({"state":"review","generation":3}));
    assert_eq!(held["pending"], 1);
    let scope = laptop.scope(&workspace);
    let adopt = json!({"adopt":{"generation":3}});
    // A no changes nothing. The work stays here, unsent.
    let no = laptop.run(&scope, None, adopt.clone(), |ask| match ask {
        Ask::Confirm(view) => {
            assert_eq!(view["review"], "recipients");
            assert_eq!(view["unsent"], 1);
            assert_eq!(view["members"].as_array().unwrap().len(), 3);
            STOP.to_vec()
        }
        _ => YES.to_vec(),
    });
    assert_eq!(no, json!({"error":"cancelled"}));
    assert_eq!(laptop.sync(&workspace)["result"]["pending"], 1);
    let yes = laptop.run(&scope, None, adopt, |_| YES.to_vec());
    assert_eq!(yes["result"]["publishedGeneration"], 3);
    laptop.synced(&workspace);
    other.synced(&workspace);
    assert_eq!(
        get(&mut other.open(&workspace), &private)["title"],
        "Written before they joined"
    );
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_removed_device_keeps_its_copy_and_hears_nothing_new() {
    let relay = Operator::start();
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    let old = desk.started(&workspace, &relay);
    let kept = issue(&mut desk.open(&workspace), "Seen by both");
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (None, "Someone else"),
        (true, People::Agree),
    );
    laptop.adopt(&done.slot, &done.guest["result"]["joined"]);
    let device = done.guest["result"]["joined"]["device"].clone();

    // Removing with a new recovery key, saved before anything depends on it.
    let scope = desk.scope(&workspace);
    let action = json!({"remove":{"devices":[device],"rotate":true}});
    let (gone, kit) = desk.rekey(&workspace, action);
    assert_eq!(gone["result"]["members"].as_array().unwrap().len(), 1);
    assert!(!kit.is_empty() && kit != old);
    let later = issue(&mut desk.open(&workspace), "After they left");
    desk.synced(&workspace);
    let refused = laptop.sync(&workspace);
    assert_eq!(refused, json!({"error":"revoked"}));
    let mut copy = laptop.open(&workspace);
    assert_eq!(get(&mut copy, &kept)["title"], "Seen by both");
    assert!(
        copy.query("issue.get", &json!({"issue":later}), &|| false)
            .is_err()
    );
    issue(&mut copy, "Still a working local copy");

    // Only the newer key opens the newer copy.
    let check = json!("checkKit");
    let with = |app: &mut App, kit: &[u8]| {
        app.run(&scope, None, check.clone(), |ask| match ask {
            Ask::Kit(false) => kit.to_vec(),
            other => panic!("{other:?}"),
        })
    };
    assert_eq!(with(&mut desk, &kit)["result"]["verifiedKitFloor"], 2);
    assert!(with(&mut desk, &old)["error"].is_string());

    // Every device is gone. The key alone brings the synced copy back as a
    // separate workspace, after a look at what it holds.
    let mut fresh = App::new();
    let copy = fresh.recover(&relay, &kit);
    assert_ne!(copy, workspace);
    let mut copy = fresh.open(&copy);
    assert_eq!(copy.person(), desk.open(&workspace).person());
    assert_eq!(get(&mut copy, &kept)["title"], "Seen by both");
    // The review said so: edits after that finished copy are not in it.
    assert!(
        copy.query("issue.get", &json!({"issue":later}), &|| false)
            .is_err()
    );
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn every_interruption_can_be_continued() {
    let mut relay = Operator::start();
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    let scope = desk.scope(&workspace);
    let person = desk.open(&workspace).person().to_owned();

    // Closing the sheet before the kit is saved leaves no trace at all.
    let action = json!({"enroll":{"label":"Desk"}});
    let stopped = desk.run(&scope, Some(relay.own()), action.clone(), |ask| match ask {
        Ask::Save(_) => STOP.to_vec(),
        other => panic!("{other:?}"),
    });
    assert_eq!(stopped, json!({"error":"cancelled"}));
    assert!(desk.slots.is_empty());
    assert_eq!(desk.open(&workspace).sync_record().unwrap().0, 0);
    // A file that does not match what was shown is not a saved kit.
    let wrong = desk.run(&scope, Some(relay.own()), action, |ask| match ask {
        Ask::Save(mut bytes) => {
            bytes.push(0);
            bytes
        }
        other => panic!("{other:?}"),
    });
    assert_eq!(wrong, json!({"error":"review"}));
    assert!(desk.slots.is_empty());

    // The server goes away in the middle. The same setup continues later.
    let (prepared, _) = desk.enroll(&workspace, relay.own(), false);
    let handle = prepared["handle"].as_str().unwrap().to_owned();
    relay.down();
    let offline = desk.quiet(&workspace, json!("activate"));
    assert_eq!(offline, json!({"error":"offline"}));
    relay.up();
    // Someone pastes a code that belongs to another setup.
    let activate = json!("activate");
    let bad = desk.run(&scope, None, activate.clone(), |ask| match ask {
        Ask::Ticket => "0".repeat(64).into_bytes(),
        _ => YES.to_vec(),
    });
    assert!(bad["error"].is_string(), "{bad}");
    let live = desk.run(&scope, None, activate.clone(), |ask| match ask {
        Ask::Ticket => relay.secret("ticket", &handle),
        _ => YES.to_vec(),
    });
    assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");

    // The owner says the words differ. Nobody was added and the next try works.
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (Some(&person), "Me"),
        (true, People::OwnerRefuses),
    );
    assert_eq!(done.owner, json!({"error":"cancelled"}));
    assert!(done.guest["error"].is_string(), "{}", done.guest);
    assert!(laptop.slots.is_empty());
    assert_eq!(fs::read_dir(&laptop.home).unwrap().count(), 0);
    let status = desk.quiet(&workspace, json!("status"));
    assert_eq!(status["result"]["members"].as_array().unwrap().len(), 1);
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (Some(&person), "Me"),
        (true, People::Agree),
    );
    laptop.adopt(&done.slot, &done.guest["result"]["joined"]);

    // Pausing, signing out and starting again all keep the local work.
    let kept = issue(&mut laptop.open(&workspace), "Written while paused");
    let pause = |value: bool| json!({"pause":{"value":value}});
    assert_eq!(
        laptop.quiet(&workspace, pause(true))["result"]["paused"],
        true
    );
    assert_eq!(laptop.sync(&workspace), json!({"error":"paused"}));
    let once = laptop.quiet(&workspace, json!({"sync":{"once":true}}));
    assert_eq!(once["result"]["progress"]["state"], "current");
    assert_eq!(once["result"]["paused"], true);
    laptop.quiet(&workspace, pause(false));
    let out = laptop.quiet(&workspace, json!("signOut"));
    assert_eq!(out["result"]["unlinked"], true);
    assert!(laptop.sync(&workspace)["error"].is_string());
    let again = laptop.quiet(&workspace, json!("relink"));
    assert_eq!(again["result"]["unlinked"], false);
    desk.synced(&workspace);
    assert_eq!(
        get(&mut desk.open(&workspace), &kept)["title"],
        "Written while paused"
    );

    // Turning sync off for everyone, then on again, keeps who everyone is.
    let before = desk.scope(&workspace);
    let off = desk.quiet(&workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true);
    assert_eq!(laptop.sync(&workspace), json!({"error":"revoked"}));
    let (fresh, _) = desk.enroll(&workspace, relay.own(), true);
    assert_ne!(fresh["handle"], json!(handle));
    assert_eq!(
        desk.activate(&workspace, &relay)["result"]["publishedGeneration"],
        1
    );
    desk.synced(&workspace);
    assert_eq!(desk.scope(&workspace), before);
    assert_eq!(
        get(&mut desk.open(&workspace), &kept)["title"],
        "Written while paused"
    );
}

#[test]
fn a_run_touches_only_what_its_app_named() {
    let mut app = App::new();
    let workspace = app.create("Synthetic");
    let scope = app.scope(&workspace);
    let never = |ask: Ask| -> Vec<u8> { panic!("{ask:?}") };
    let status = json!("status");
    // Another identity, a scope that does not fit and an unknown action.
    let stranger = [workspace.as_str(), &id(), &id(), &id()].join("/");
    for (scope, action, error) in [
        (stranger.as_str(), status.clone(), "continuity"),
        ("setup", status.clone(), "continuity"),
        ("account", json!("check"), "continuity"),
        (scope.as_str(), json!("unknown"), "invalid"),
        (scope.as_str(), json!({"status":{"path":"/"}}), "invalid"),
        ("setup", json!("check"), "invalid"),
        (
            "join",
            json!({"join":{"slot":"../out","invitation":"","label":"Laptop"}}),
            "invalid",
        ),
    ] {
        assert_eq!(
            app.run(scope, None, action, never),
            json!({"error":error}),
            "{scope}"
        );
    }
    // An address that nobody reviewed in its final spelling is refused.
    for origin in ["http://192.0.2.1", "HTTPS://Sync.example.com", "nas"] {
        let reply = app.run("setup", Some(json!({"own":origin})), json!("check"), never);
        assert_eq!(reply, json!({"error":"invalid"}));
    }
    // Reading who is signed in asks nobody.
    let known = app.run("account", None, json!({"account":{"ask":false}}), never);
    assert_eq!(known, json!({"result":{"account":null}}));
    // Others on this computer could read this home.
    fs::set_permissions(
        &app.home,
        std::os::unix::fs::PermissionsExt::from_mode(0o755),
    )
    .unwrap();
    assert_eq!(
        app.run(&scope, None, status, never),
        json!({"error":"continuity"})
    );
}

#[test]
fn private_invitation_survives_separate_runs() {
    let relay = Operator::start();
    let mut owner = App::new();
    let workspace = owner.create("Synthetic");
    owner.started(&workspace, &relay);
    delayed(owner, App::new(), &workspace, relay.own());
}

fn delayed(mut owner: App, mut other: App, workspace: &str, server: Value) {
    let never = |ask: Ask| -> Vec<u8> { panic!("{ask:?}") };
    let first = issue(&mut owner.open(workspace), "Across a restart");
    let setup = server.get("hosted").map(|_| server.clone());
    let ask = json!({"requestDevice":{"label":"Travel","replace":false}});
    let made = other.run("setup", setup.clone(), ask.clone(), never);
    assert!(made["result"]["link"].is_string(), "{made}");
    let again = other.run("setup", setup, ask, never);
    assert_eq!(made, again);
    let action = json!({"approve":{"name":"Guest","request":made["result"]["link"]}});
    let scope = owner.scope(workspace);
    let declined = owner.run(&scope, None, action.clone(), |q| match q {
        Ask::Confirm(_) => STOP.to_vec(),
        unexpected => panic!("{unexpected:?}"),
    });
    assert_eq!(declined["error"], "cancelled");
    let cancelled = owner.run(&scope, None, action.clone(), |q| match q {
        Ask::Step(v) if v["step"] == "adding" => STOP.to_vec(),
        Ask::Confirm(_) | Ask::Step(_) => YES.to_vec(),
        unexpected => panic!("{unexpected:?}"),
    });
    assert_eq!(cancelled["error"], "cancelled");
    let approved = owner.run(&scope, None, action, |q| match q {
        Ask::Confirm(v) => {
            assert_eq!(v["label"], "Travel");
            YES.to_vec()
        }
        Ask::Step(_) => YES.to_vec(),
        unexpected => panic!("{unexpected:?}"),
    });
    let reply = &approved["result"]["privateInvitation"];
    assert!(reply.is_string(), "{}", approved["error"]);
    assert_eq!(
        owner.quiet(workspace, json!("status"))["result"]["privateInvitation"],
        *reply
    );
    drop(owner);
    let inspect = json!({"read":{"invitation":reply}});
    let mut stranger = App::new();
    stranger.run(
        "setup",
        None,
        json!({"requestDevice":{"label":"Other","replace":false}}),
        never,
    );
    assert_eq!(
        stranger.run("setup", None, inspect.clone(), never)["error"],
        "unverified"
    );
    assert_eq!(
        other.run("setup", None, inspect.clone(), never)["result"]["title"],
        "Synthetic"
    );
    let vacant = id();
    let join = json!({"join":{"invitation":reply,"slot":vacant,"label":"Travel"}});
    let denied = other.run("join", Some(server.clone()), join.clone(), |_| {
        STOP.to_vec()
    });
    assert_eq!(denied["error"], "cancelled");
    let paused = other.run("join", Some(server.clone()), join.clone(), |q| match q {
        Ask::Step(v) if v["step"] == "opening" => STOP.to_vec(),
        Ask::Confirm(_) | Ask::Step(_) => YES.to_vec(),
        unexpected => panic!("{unexpected:?}"),
    });
    assert_eq!(paused["error"], "cancelled");
    let result = other.run("join", Some(server), join, |q| match q {
        Ask::Confirm(v) => {
            assert_eq!(v["workspace"], workspace);
            YES.to_vec()
        }
        Ask::Step(_) | Ask::Named(_) => YES.to_vec(),
        unexpected => panic!("{unexpected:?}"),
    });
    assert_eq!(
        result["result"]["joined"]["workspace"], workspace,
        "{}",
        result["error"]
    );
    other.adopt(&vacant, &result["result"]["joined"]);
    assert_eq!(
        get(&mut other.open(workspace), &first)["title"],
        "Across a restart"
    );
    assert_eq!(other.run("setup", None, inspect, never)["error"], "expired");
}

#[test]
fn ordinary_link_needs_no_return_message() {
    let relay = Operator::start();
    let mut owner = App::new();
    let workspace = owner.create("Synthetic");
    owner.started(&workspace, &relay);
    ordinary(
        owner,
        App::new(),
        &workspace,
        relay.own(),
        Some(&relay.way),
        |_| {},
    );
}

// Each call launches a new worker. Only the owner's first link crosses between apps.
// Use a lost delivery acknowledgement on the independent host and a signed-out
// applicant while the owner is away on the hosted path.
fn ordinary(
    mut owner: App,
    mut guest: App,
    workspace: &str,
    server: Value,
    way: Option<&between::Way>,
    away: impl FnOnce(&mut App),
) {
    let never = |q: Ask| -> Vec<u8> { panic!("{q:?}") };
    let issue_id = issue(&mut owner.open(workspace), "At home");
    let scope = owner.scope(workspace);
    let start = json!({"offer":{"name":"Colleague"}});
    let first = owner.quiet(workspace, start.clone());
    assert_eq!(
        first["result"]["offer"]["state"], "waiting",
        "{}",
        first["error"]
    );
    let withdrawn = &first["result"]["offer"]["link"];
    assert_eq!(owner.quiet(workspace, start.clone())["error"], "conflict");
    assert!(owner.quiet(workspace, json!("closeOffer"))["result"]["offer"].is_null());
    let started = owner.quiet(workspace, start);
    let link = &started["result"]["offer"]["link"];
    assert!(link.is_string() && link != withdrawn);
    let read = guest.run("setup", None, json!({"read":{"invitation":link}}), never);
    assert_eq!(read["result"]["handle"], started["result"]["handle"]);
    let apply =
        |link: &Value| json!({"apply":{"invitation":link,"label":"Travel","replace":false}});
    if way.is_some() {
        let mut late = App::new();
        assert!(
            late.run("setup", Some(server.clone()), apply(withdrawn), never)["error"].is_string()
        );
        assert_eq!(
            late.run("setup", Some(server.clone()), apply(link), never)["error"],
            "conflict"
        );
        late.run("setup", None, json!("cancelInvite"), never);
        assert!(late.pending.is_none());
    }
    let applied = guest.run("setup", Some(server.clone()), apply(link), never);
    assert_eq!(applied["result"]["ready"], false, "{}", applied["error"]);
    let pending = guest.run("setup", None, json!("pendingInvite"), never);
    let saved = &pending["result"]["invitation"];
    assert!(link == saved);
    let check = guest.run("setup", Some(server.clone()), apply(saved), never);
    assert_eq!(check["result"]["ready"], false, "{}", check["error"]);
    if way.is_some() {
        let mut bystander = App::new();
        let second = bystander.run("setup", Some(server.clone()), apply(link), never);
        assert!(second["error"].is_string());
    }
    let review = owner.quiet(workspace, json!("refreshOffer"));
    assert_eq!(
        review["result"]["offer"]["state"], "review",
        "{}",
        review["error"]
    );
    assert_eq!(review["result"]["offer"]["label"], "Travel");
    let decision = json!("reviewOffer");
    let no = owner.run(&scope, None, decision.clone(), |_| STOP.to_vec());
    assert_eq!(no["error"], "cancelled");
    assert_eq!(
        owner.quiet(workspace, json!("status"))["result"]["members"]
            .as_array()
            .unwrap()
            .len(),
        1
    );
    let held = guest.account.take();
    if held.is_some() {
        assert_eq!(
            guest.run("setup", None, json!("pendingInvite"), never)["result"],
            json!({})
        );
    }
    let approved = owner.run(&scope, None, decision, |q| match q {
        Ask::Confirm(v) => {
            assert_eq!(v["label"], "Travel");
            assert_eq!(v["name"], "Colleague");
            if let Some(way) = way {
                way.once("enroll", between::Act::Lose);
            }
            YES.to_vec()
        }
        Ask::Step(_) => YES.to_vec(),
        _ => panic!("{q:?}"),
    });
    if way.is_some() {
        assert!(approved["error"].is_string());
        assert_eq!(
            owner.quiet(workspace, json!("status"))["result"]["offer"]["state"],
            "delivery"
        );
    } else {
        assert_eq!(
            approved["result"]["offer"]["state"], "sent",
            "{}",
            approved["error"]
        );
    }
    let sent = owner.quiet(workspace, json!("refreshOffer"));
    assert_eq!(
        sent["result"]["offer"]["state"], "sent",
        "{}",
        sent["error"]
    );
    assert!(sent["result"]["privateInvitation"].is_null());
    assert_eq!(sent["result"]["members"].as_array().unwrap().len(), 2);
    drop(owner);
    guest.account = held;
    away(&mut guest);
    let checked = guest.run("setup", Some(server.clone()), apply(saved), never);
    assert_eq!(checked["result"]["ready"], true, "{}", checked["error"]);
    let slot = id();
    let join = json!({"join":{"slot":slot,"invitation":saved,"label":"Travel"}});
    assert_eq!(
        guest.run("join", Some(server.clone()), join.clone(), |_| STOP
            .to_vec())["error"],
        "cancelled"
    );
    let accepted = guest.run("join", Some(server), join, |q| match q {
        Ask::Confirm(v) => {
            assert_eq!(v["workspace"], workspace);
            YES.to_vec()
        }
        Ask::Step(_) | Ask::Named(_) => YES.to_vec(),
        _ => panic!("{q:?}"),
    });
    assert_eq!(
        accepted["result"]["joined"]["workspace"], workspace,
        "{}",
        accepted["error"]
    );
    guest.adopt(&slot, &accepted["result"]["joined"]);
    assert!(guest.pending.is_none());
    assert_eq!(
        get(&mut guest.open(workspace), &issue_id)["title"],
        "At home"
    );
}
