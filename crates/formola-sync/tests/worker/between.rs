//! What becomes of a change when the connection, a person or whatever stands
//! in front of the server gives up in the middle of it.
use super::*;
use std::sync::{Mutex, MutexGuard, atomic::AtomicU8};

/// What happens to one request on its way.
pub enum Act {
    Pass,
    /// It never gets there. Something else answers.
    Refuse(u16, &'static str),
    /// It gets there, and the answer is lost.
    Lose,
    /// The answer arrives with one changed byte.
    Spoil,
    /// It takes this long.
    Take(Duration),
    /// The answer doesn't say what its frames follow.
    Older,
}
type Rule = Box<dyn FnMut(&str) -> Act + Send>;
#[derive(Clone)]
pub struct Way(Arc<Mutex<Rule>>);
impl Way {
    pub fn new() -> Self {
        Self(Arc::new(Mutex::new(Box::new(|_| Act::Pass))))
    }
    fn rule(&self) -> MutexGuard<'_, Rule> {
        self.0.lock().unwrap()
    }
    pub fn set(&self, rule: impl FnMut(&str) -> Act + Send + 'static) {
        *self.rule() = Box::new(rule);
    }
    pub fn clear(&self) {
        self.set(|_| Act::Pass);
    }
    /// The first request for `op` meets this, all others pass.
    pub fn once(&self, op: &'static str, act: Act) {
        let mut act = Some(act);
        self.set(move |now| {
            if now == op {
                act.take().unwrap_or(Act::Pass)
            } else {
                Act::Pass
            }
        });
    }
    /// Stand between every device and the server at `port`.
    pub fn open(&self, port: u16) -> u16 {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let shown = listener.local_addr().unwrap().port();
        let way = self.clone();
        std::thread::spawn(move || {
            for peer in listener.incoming() {
                let way = way.clone();
                std::thread::spawn(move || way.carry(peer.unwrap(), port));
            }
        });
        shown
    }
    fn carry(&self, mut peer: TcpStream, port: u16) -> Option<()> {
        let (line, rest) = request(&mut peer)?;
        let op = line.split(' ').nth(1)?.strip_prefix("/v1/")?.to_owned();
        let act = (self.rule())(&op);
        let ask = || {
            let mut server = TcpStream::connect(("127.0.0.1", port)).ok()?;
            write!(server, "{line}\r\nConnection: close\r\n").ok()?;
            server.write_all(&rest).ok()?;
            let mut reply = Vec::new();
            server.read_to_end(&mut reply).ok()?;
            Some(reply)
        };
        let reply = match act {
            Act::Pass => ask()?,
            Act::Lose => {
                ask()?;
                return None;
            }
            Act::Spoil => {
                let mut reply = ask()?;
                *reply.last_mut()? ^= 1;
                reply
            }
            Act::Take(time) => {
                std::thread::sleep(time);
                ask()?
            }
            Act::Older => {
                let (mut reply, field) = (ask()?, b"\"after\":");
                let at = reply.windows(field.len()).position(|w| w == field)? + field.len();
                // A digest in quotes, and none in its place.
                reply[at..at + 66].fill(b' ');
                reply[at..at + 4].copy_from_slice(b"null");
                reply
            }
            Act::Refuse(status, body) => format!(
                "HTTP/1.1 {status} No\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes(),
        };
        peer.write_all(&reply).ok()
    }
}
/// The request line, and everything after it. Nothing for an empty connection.
fn request(peer: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut head = Vec::new();
    while !head.ends_with(b"\r\n\r\n") {
        let mut byte = [0];
        peer.read_exact(&mut byte).ok()?;
        head.push(byte[0]);
    }
    let text = String::from_utf8(head).ok()?;
    let (line, headers) = text.split_once("\r\n")?;
    let size = headers.lines().find_map(|h| {
        let (name, value) = h.split_once(": ")?;
        name.eq_ignore_ascii_case("content-length")
            .then(|| value.parse().ok())?
    });
    let mut body = vec![0; size.unwrap_or(0)];
    peer.read_exact(&mut body).ok()?;
    Some((line.into(), [headers.as_bytes(), &body].concat()))
}

/// Two people with one device each, and a server that tests can disturb.
pub struct Pair {
    pub relay: Operator,
    pub desk: App,
    pub laptop: App,
    pub workspace: String,
    /// The laptop, as the group knows it.
    pub device: String,
    /// The first recovery key.
    pub kit: Vec<u8>,
}
impl Pair {
    pub fn new() -> Self {
        let relay = Operator::start();
        let (mut desk, mut laptop) = (App::new(), App::new());
        let workspace = desk.create("Synthetic");
        let kit = desk.started(&workspace, &relay);
        let done = pair(
            (&mut desk, &workspace),
            &mut laptop,
            &relay,
            (None, "Someone else"),
            (false, People::Agree),
        );
        let joined = &done.guest["result"]["joined"];
        laptop.adopt(&done.slot, joined);
        Self {
            kit,
            device: joined["device"].as_str().unwrap().into(),
            relay,
            desk,
            laptop,
            workspace,
        }
    }
    pub fn status(&mut self) -> Value {
        self.desk.quiet(&self.workspace, json!("status"))["result"].clone()
    }
    /// Remove the laptop. `stop` says at which step the person gives up.
    pub fn remove(&mut self, stop: impl Fn(&Value) -> &'static [u8]) -> Value {
        let scope = self.desk.scope(&self.workspace);
        let action = json!({"remove":{"devices":[self.device],"rotate":false}});
        self.desk.run(&scope, None, action, |ask| match ask {
            Ask::Step(step) => stop(&step).to_vec(),
            other => panic!("{other:?}"),
        })
    }
    /// The same, given up as soon as `begun` is set.
    pub fn remove_until(&mut self, begun: &AtomicBool) -> Value {
        self.remove(|_| if begun.load(Relaxed) { STOP } else { YES })
    }
    /// The same, and the server never hears of it. The person gives up or not.
    pub fn remove_unheard(&mut self, stopped: bool) {
        let begun = Arc::new(AtomicBool::new(false));
        let seen = begun.clone();
        self.relay.way.set(move |op| {
            if !seen.load(Relaxed) && op != "pause" {
                return Act::Pass;
            }
            seen.store(stopped, Relaxed);
            refused()
        });
        self.remove_until(&begun);
        self.relay.way.clear();
        self.removal_waits(stopped);
    }
    pub fn removal_waits(&mut self, stopped: bool) {
        let status = self.status();
        assert_eq!(status["change"]["removes"][0]["device"], self.device);
        assert_eq!(status["stopped"], stopped);
    }
    /// A person starts something on the desk that needs the file of a key.
    pub fn with_key(&mut self, action: &str, key: &[u8]) -> Value {
        let scope = self.desk.scope(&self.workspace);
        (self.desk).run(&scope, None, json!(action), |ask| match ask {
            Ask::Kit(again) => if again { STOP } else { key }.to_vec(),
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        })
    }
    pub fn write_on_laptop(&mut self, title: &str) -> String {
        issue(&mut self.laptop.open(&self.workspace), title)
    }
    pub fn on_desk(&mut self, issue: &str) -> bool {
        let query = json!({"issue":issue});
        (self.desk.open(&self.workspace))
            .query("issue.get", &query, &|| false)
            .is_ok()
    }
}
pub fn members(status: &Value) -> usize {
    status["members"].as_array().unwrap().len()
}
/// Something in front of the server answers in its place.
pub fn refused() -> Act {
    Act::Refuse(502, "<html>")
}
/// The server has had enough of this device for today. It isn't asked again.
pub fn enough() -> Act {
    Act::Refuse(429, r#"{"v":1,"error":"throttled"}"#)
}
const SLOW: Duration = Duration::from_secs(1);

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn only_the_owner_makes_room_on_a_full_server() {
    let mut p = Pair::new();
    // Full until a new encrypted copy has replaced everything before it.
    let mut full = true;
    p.relay.way.set(move |op| {
        full &= op != "publish";
        if full && op == "append" {
            Act::Refuse(413, r#"{"v":1,"error":"capacity"}"#)
        } else {
            Act::Pass
        }
    });
    let theirs = p.write_on_laptop("Written on the laptop");
    let held = p.laptop.sync(&p.workspace)["result"].clone();
    assert_eq!(held["progress"], json!({"state":"held"}));
    assert_eq!(held["pending"], 1);

    let mine = issue(&mut p.desk.open(&p.workspace), "Written on the desk");
    p.desk.synced(&p.workspace);
    p.laptop.synced(&p.workspace);
    p.desk.synced(&p.workspace);
    assert!(p.on_desk(&theirs));
    get(&mut p.laptop.open(&p.workspace), &mine);
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_changed_byte_changes_nothing_here() {
    let mut p = Pair::new();
    let theirs = p.write_on_laptop("Written on the laptop");
    p.laptop.synced(&p.workspace);
    p.relay.way.once("read", Act::Spoil);
    let refused = p.desk.sync(&p.workspace);
    assert_eq!(refused, json!({"error":"unverified"}));
    assert!(!p.on_desk(&theirs));
    p.desk.synced(&p.workspace);
    assert!(p.on_desk(&theirs));

    // The whole copy after a change to the group is checked the same way.
    let (done, _) = p.desk.rekey(&p.workspace, json!("rotateKit"));
    assert_eq!(done["result"]["publishedGeneration"], 3, "{done}");
    p.relay.way.once("checkpoint", Act::Spoil);
    let refused = p.laptop.sync(&p.workspace);
    assert_eq!(refused, json!({"error":"unverified"}));
    p.laptop.synced(&p.workspace);
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn stop_takes_a_removal_back_until_the_server_has_it() {
    let mut p = Pair::new();
    // The first request that takes a while is where the person stops.
    p.relay.way.once("pause", Act::Take(SLOW));
    let done = p.remove(|step| if step["step"] == "working" { STOP } else { YES });
    assert_eq!(done, json!({"error":"cancelled"}));
    let status = p.status();
    assert_eq!((members(&status), &status["change"]), (2, &Value::Null));
    assert_eq!(status["checkpointPending"], false);
    p.write_on_laptop("Nobody has to wait");
    p.laptop.synced(&p.workspace);
    p.desk.synced(&p.workspace);

    p.relay.way.once("transition", Act::Take(SLOW));
    let done = p.remove(|step| if step["step"] == "working" { STOP } else { YES });
    assert_eq!(done, json!({"error":"cancelled"}));
    let status = p.status();
    assert_eq!(status["change"]["removes"][0]["device"], p.device);
    assert_eq!(status["checkpointPending"], true);
    // The next ordinary run does what is left.
    p.desk.synced(&p.workspace);
    let status = p.status();
    assert_eq!((members(&status), &status["change"]), (1, &Value::Null));
    assert_eq!(p.laptop.sync(&p.workspace), json!({"error":"revoked"}));
}

/// A Stop counts from the moment it is pressed, however long the server says
/// nothing. Only a change it already had goes on.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_stop_is_heeded_once_the_server_answers() {
    // Nothing after `pause` arrives, the answer to taking it back gets lost,
    // or the server took the change and nobody hears of it.
    for (last, late) in [("pause", false), ("void", false), ("transition", true)] {
        let mut p = Pair::new();
        let begun = Arc::new(AtomicBool::new(false));
        let seen = begun.clone();
        p.relay.way.set(move |op| {
            let after = seen.load(Relaxed);
            seen.fetch_or(op == last || last == "void" && op == "pause", Relaxed);
            match (op, last) {
                ("transition", "transition") => Act::Lose,
                ("pause", _) if last != "transition" && !after => Act::Take(SLOW),
                ("pause", "void") => Act::Lose,
                _ if after && last != "void" => refused(),
                _ => Act::Pass,
            }
        });
        let done = p.remove_until(&begun);
        assert_eq!(done, json!({"error":"cancelled"}), "{last}");
        let status = p.status();
        assert_eq!(status["stopped"], true, "{last} {status}");
        assert_eq!(status["change"]["removes"][0]["device"], p.device);
        p.relay.way.clear();
        p.desk.synced(&p.workspace);
        let status = p.status();
        assert_eq!(status["stopped"], false, "{last}");
        assert_eq!(status["checkpointPending"], false);
        assert_eq!(members(&status), if late { 1 } else { 2 }, "{last}");
        if !late {
            p.write_on_laptop("Nothing happened");
            p.laptop.synced(&p.workspace);
        }
    }
}
/// The same for a new key. Nobody is asked for a file that opens nothing, not
/// even when they choose to finish it.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_stopped_new_key_needs_no_file() {
    for next in [json!({"sync":{"once":false}}), json!("finish")] {
        let mut p = Pair::new();
        let begun = Arc::new(AtomicBool::new(false));
        let seen = begun.clone();
        p.relay.way.set(move |op| {
            if seen.load(Relaxed) {
                return refused();
            }
            seen.store(op == "pause", Relaxed);
            if op == "pause" {
                Act::Take(SLOW)
            } else {
                Act::Pass
            }
        });
        let scope = p.desk.scope(&p.workspace);
        let mut key = vec![];
        let done = (p.desk).run(&scope, None, json!("rotateKit"), |ask| match ask {
            Ask::Save(bytes) => {
                key = bytes.clone();
                bytes
            }
            Ask::Step(_) if begun.load(Relaxed) => STOP.to_vec(),
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        });
        assert_eq!(done, json!({"error":"cancelled"}));
        let status = p.status();
        assert_eq!(
            (&status["stopped"], &status["rotationPending"]),
            (&json!(true), &json!(true))
        );
        p.relay.way.clear();
        let done = p.desk.quiet(&p.workspace, next)["result"].clone();
        assert_eq!(done["rotationPending"], false, "{done}");
        assert_eq!(done["keyVersion"], 1);
        assert_eq!(p.with_key("checkKit", &key), json!({"error":"unverified"}));
        let mine = p.kit.clone();
        assert_eq!(
            p.with_key("checkKit", &mine)["result"]["verifiedKitFloor"],
            1
        );
    }
}

/// A key is always compared, whatever else waits. Only the one that opens the
/// copy on the server fits.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn only_the_key_in_use_fits() {
    let mut p = Pair::new();
    let mut other = App::new();
    let elsewhere = other.create("Another");
    let (_, foreign) = other.enroll(&elsewhere, p.relay.own(), false);
    let (first, wrong) = (p.kit.clone(), json!({"error":"unverified"}));
    assert_eq!(p.with_key("checkKit", &foreign), wrong);

    p.relay.way.set(|op| {
        if op == "transition" {
            enough()
        } else {
            Act::Pass
        }
    });
    let action = json!({"remove":{"devices":[p.device],"rotate":true}});
    let (_, next) = p.desk.rekey(&p.workspace, action);
    // The server has the change, and then the change without its copy.
    for last in ["transition", "stage"] {
        p.relay
            .way
            .set(move |op| if op == last { enough() } else { Act::Pass });
        assert_eq!(p.with_key("finish", &next)["error"], "throttled");
        let status = p.status();
        assert_eq!(
            (&status["rotationPending"], &status["keyVersion"]),
            (&json!(true), &json!(1))
        );
        assert_eq!(p.with_key("checkKit", &foreign), wrong, "{last}");
        assert_eq!(p.with_key("checkKit", &first), json!({"error":"conflict"}));
        assert_eq!(p.with_key("checkKit", &next), json!({"error":"waiting"}));
    }
    p.relay.way.clear();
    // Whoever picks another file by mistake gets to choose again.
    assert_eq!(p.with_key("finish", &first), json!({"error":"cancelled"}));
    let mut files = vec![next.clone(), first.clone(), b"no key".to_vec(), foreign];
    let scope = p.desk.scope(&p.workspace);
    let done = p.desk.run(&scope, None, json!("finish"), |ask| match ask {
        Ask::Kit(again) => {
            assert_eq!(again, files.len() < 4);
            files.pop().unwrap()
        }
        Ask::Step(_) => YES.to_vec(),
        other => panic!("{other:?}"),
    });
    let done = &done["result"];
    assert_eq!((members(done), &done["keyVersion"]), (1, &json!(2)));
    assert_eq!(p.with_key("checkKit", &first), wrong);
    assert_eq!(p.with_key("checkKit", &next)["result"]["keyVersion"], 2);
}

/// Somebody's devices all go in one change, together with the key that none of
/// them has seen a copy for. It gets through as a whole or not at all.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_person_leaves_with_every_device_at_once() {
    let mut p = Pair::new();
    let person = p.laptop.open(&p.workspace).person().to_owned();
    let mut tablet = App::new();
    let done = pair(
        (&mut p.desk, &p.workspace),
        &mut tablet,
        &p.relay,
        (Some(&person), "Someone else"),
        (false, People::Agree),
    );
    let joined = &done.guest["result"]["joined"];
    tablet.adopt(&done.slot, joined);
    let both = [json!(p.device), joined["device"].clone()];
    let nobody = json!({"remove":{"devices":[],"rotate":true}});
    let refused_at_once = json!({"error":"invalid"});
    assert_eq!(p.desk.quiet(&p.workspace, nobody), refused_at_once);
    // The server never hears of it at first, so that they can still write.
    p.relay.way.set(|op| match op {
        "pause" => refused(),
        _ => Act::Pass,
    });
    let action = json!({"remove":{"devices":both,"rotate":true}});
    let (_, key) = p.desk.rekey(&p.workspace, action.clone());
    p.relay.way.clear();
    let status = p.status();
    assert_eq!((members(&status), &status["keyVersion"]), (3, &json!(1)));
    let going = status["change"]["removes"].as_array().unwrap();
    let going = going.iter().map(|m| m["device"].clone());
    assert_eq!(going.collect::<Vec<_>>(), both);

    // Work of theirs that got there first is kept, and holds nothing up.
    let last = issue(&mut tablet.open(&p.workspace), "Their last words");
    tablet.synced(&p.workspace);
    let done = p.with_key("finish", &key)["result"].clone();
    assert_eq!((members(&done), &done["keyVersion"]), (1, &json!(2)));
    assert!(p.on_desk(&last));
    for app in [&mut p.laptop, &mut tablet] {
        assert_eq!(app.sync(&p.workspace), json!({"error":"revoked"}));
    }
    // Asked once more, only the key is left to do.
    let (again, _) = p.desk.rekey(&p.workspace, action);
    assert_eq!(again["result"]["keyVersion"], 3, "{again}");
}

/// Someone types on while the owner's new copy arrives. A run that nobody
/// watches takes that along. One that asked about it asks again.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn writing_while_a_new_copy_arrives_is_no_fault() {
    let mut p = Pair::new();
    let write = |app: &App, workspace: &str| {
        let path = app.home.join(format!("{}.sqlite", app.stores[workspace]));
        let workspace = workspace.to_owned();
        move || {
            issue(
                &mut Workspace::open(&path, &workspace).unwrap(),
                "Meanwhile",
            )
        }
    };
    p.desk.rekey(&p.workspace, json!("rotateKit"));
    let meanwhile = write(&p.laptop, &p.workspace);
    p.relay.way.set(move |op| {
        if op == "checkpoint" {
            meanwhile();
        }
        Act::Pass
    });
    let run = p.laptop.sync(&p.workspace)["result"].clone();
    assert_eq!(
        (&run["progress"]["state"], &run["pending"]),
        (&json!("current"), &json!(0))
    );
    p.relay.way.clear();

    p.desk.rekey(&p.workspace, json!("rotateKit"));
    let scope = p.laptop.scope(&p.workspace);
    let meanwhile = write(&p.laptop, &p.workspace);
    let mut look = |busy: bool| {
        let action = json!({"adopt":{"generation":4}});
        p.laptop.run(&scope, None, action, |ask| match ask {
            Ask::Confirm(_) => {
                if busy {
                    meanwhile();
                }
                YES.to_vec()
            }
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        })
    };
    assert_eq!(look(true), json!({"error":"domain","code":"stale"}));
    assert_eq!(look(false)["result"]["publishedGeneration"], 4);

    // The same when that copy has arrived and takes its place here.
    p.desk.rekey(&p.workspace, json!("rotateKit"));
    let moment = p.laptop.writes_after_anchor.clone();
    p.relay.way.set(move |op| {
        moment.fetch_or(op == "checkpoint", Relaxed);
        Act::Pass
    });
    let run = p.laptop.sync(&p.workspace);
    assert_eq!(run["result"]["progress"]["state"], "more", "{run}");
    p.relay.way.clear();
    p.laptop.synced(&p.workspace);
}

/// The server gives out before it has the change, or in the middle of its copy.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_new_key_can_get_lost_before_it_is_in_use() {
    for (last, lost) in [("transition", false), ("stage", true)] {
        let mut p = Pair::new();
        let kept = issue(&mut p.desk.open(&p.workspace), "Everything is in the copy");
        p.relay.way.set(move |op| match op {
            _ if op == last => enough(),
            _ => Act::Pass,
        });
        let action = json!({"remove":{"devices":[p.device],"rotate":true}});
        let (left, first) = p.desk.rekey(&p.workspace, action);
        assert_eq!(left, json!({"error":"throttled","seconds":0}));
        let status = p.status();
        assert_eq!(status["rotationPending"], true);
        assert_eq!(status["keyLost"], false);
        p.relay.way.clear();

        // Its file is gone. The removal must not wait for it, and stopping
        // before another key is saved says what is missing.
        let scope = p.desk.scope(&p.workspace);
        let action = json!("rotateKit");
        let stopped = (p.desk).run(&scope, None, action.clone(), |ask| match ask {
            Ask::Save(_) => STOP.to_vec(),
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        });
        assert_eq!(stopped, json!({"error":"cancelled"}));
        let status = p.status();
        assert_eq!(members(&status), 1);
        assert_eq!(status["checkpointPending"], false);
        assert_eq!(status["rotationPending"], false);
        assert_eq!(status["keyLost"], lost);

        let (done, second) = p.desk.rekey(&p.workspace, action);
        assert_eq!(done["result"]["keyLost"], false, "{done}");
        assert_eq!(done["result"]["rotationPending"], false);
        assert_ne!(first, second);
        let mut fresh = App::new();
        let copy = fresh.recover(&p.relay, &second);
        get(&mut fresh.open(&copy), &kept);
    }
}

/// A person saves a key once. What the server doesn't answer afterwards goes on
/// with that key, by itself or as soon as it answers.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn nobody_saves_a_second_key_because_a_server_is_silent() {
    let mut p = Pair::new();
    let action = json!("rotateKit");
    p.relay.way.once("pause", Act::Lose);
    let (done, first) = p.desk.rekey(&p.workspace, action.clone());
    assert_eq!(done["result"]["publishedGeneration"], 3, "{done}");

    p.relay.way.set(|op| match op {
        "pause" => refused(),
        _ => Act::Pass,
    });
    let (left, second) = p.desk.rekey(&p.workspace, action);
    assert_eq!(left, json!({"error":"unknown"}));
    assert_eq!(p.status()["rotationPending"], true);
    p.relay.way.clear();
    let done = p.with_key("finish", &second);
    assert_eq!(done["result"]["publishedGeneration"], 4, "{done}");
    assert_ne!(first, second);
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_lost_app_or_answer_leaves_the_decision_standing() {
    let mut p = Pair::new();
    // The app goes away. Nobody has taken anything back, here or there.
    let pauses = Arc::new(AtomicU8::new(0));
    let seen = pauses.clone();
    p.relay.way.set(move |op| match op {
        "pause" if seen.fetch_add(1, Relaxed) == 0 => Act::Take(SLOW),
        _ => Act::Pass,
    });
    let done = p.remove(|step| if step["step"] == "working" { GONE } else { YES });
    assert_eq!(done, Value::Null);
    assert_eq!(pauses.load(Relaxed), 1);
    let status = p.status();
    assert_eq!(status["change"]["removes"][0]["device"], p.device);
    // The answer that the server has it gets lost, and the next three as well.
    let mut lost = 3;
    p.relay.way.set(move |op| {
        if op == "head" || lost == 0 {
            return Act::Pass;
        }
        lost -= 1;
        Act::Lose
    });
    let failed = p.desk.sync(&p.workspace);
    assert_eq!(failed, json!({"error":"offline"}));
    p.relay.way.clear();
    p.desk.synced(&p.workspace);
    assert_eq!(members(&p.status()), 1);
    // Asking for the same removal again is no mistake.
    let again = p.remove(|_| YES);
    assert_eq!(members(&again["result"]), 1, "{again}");
}

/// A pause holds a change back like everything else, until someone asks.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_change_waits_with_paused_sync() {
    let mut p = Pair::new();
    p.relay.way.set(|op| {
        if op == "transition" {
            enough()
        } else {
            Act::Pass
        }
    });
    p.remove(|_| YES);
    p.relay.way.clear();
    let pause = json!({"pause":{"value":true}});
    p.desk.quiet(&p.workspace, pause);
    assert_eq!(p.desk.sync(&p.workspace), json!({"error":"paused"}));
    assert_eq!(members(&p.status()), 2);
    let run = p.desk.quiet(&p.workspace, json!({"sync":{"once":true}}));
    assert_eq!(run["result"]["progress"]["state"], "current", "{run}");
    assert_eq!(
        (members(&run["result"]), &run["result"]["paused"]),
        (1, &json!(true))
    );
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn starting_over_first_ends_what_the_server_may_hold() {
    let relay = Operator::start();
    let mut desk = App::new();
    let workspace = desk.create("Synthetic");
    let (first, _) = desk.enroll(&workspace, relay.own(), false);
    // The server admits it and takes the copy, and no answer comes back.
    let mut asked = false;
    relay.way.set(move |op| {
        asked |= op == "activate";
        if asked { Act::Lose } else { Act::Pass }
    });
    let lost = desk.activate(&workspace, &relay);
    assert_eq!(lost, json!({"error":"offline"}));

    let scope = desk.scope(&workspace);
    let again = |desk: &mut App| {
        let mut said = vec![];
        let action = json!({"enroll":{"label":"Desk","again":true}});
        let done = desk.run(&scope, Some(relay.own()), action, |ask| match ask {
            Ask::Save(bytes) => bytes,
            Ask::Step(step) => {
                said.push(name(&step));
                YES.to_vec()
            }
            other => panic!("{other:?}"),
        });
        (done, said)
    };
    let (refused, said) = again(&mut desk);
    assert!(refused["error"].is_string());
    assert_eq!(said, ["ending"]);
    let kept = desk.quiet(&workspace, json!("status"))["result"].clone();
    assert_eq!(kept["handle"], first["handle"]);
    relay.way.clear();
    let (fresh, said) = again(&mut desk);
    let fresh = fresh["result"].clone();
    assert_ne!(fresh["handle"], first["handle"]);
    assert_eq!(said, ["ending", "working"]);
    // Only a group that has ended can be emptied by the operator.
    relay.secret("purge", first["handle"].as_str().unwrap());
    let live = desk.activate(&workspace, &relay);
    assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");
    desk.synced(&workspace);
}

fn name(step: &Value) -> String {
    step["step"].as_str().unwrap().into()
}
/// An edit in the very moment an invitation ends doesn't undo it. The edit
/// waits until its writer has looked at who gets it now.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn writing_at_the_last_moment_costs_no_invitation() {
    let relay = Operator::start();
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.started(&workspace, &relay);
    let now = desk.writes_after_anchor.clone();
    relay.way.set(move |op| {
        now.fetch_or(op == "publish", Relaxed);
        Act::Pass
    });
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (None, "Someone else"),
        (true, People::Agree),
    );
    let mine = &done.owner["result"];
    assert_eq!((members(mine), &mine["pending"]), (2, &json!(1)), "{mine}");
    assert!(mine["recipientReviewHead"].is_u64(), "{mine}");
    assert!(done.guest["result"]["joined"].is_object());
}
/// Two devices meet while one of them, or the way to the server, has its moods.
fn meet(mood: impl FnOnce(&Way), owner: impl Fn(&Value) -> &'static [u8] + Send) -> (Value, Value) {
    let relay = Operator::start();
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.started(&workspace, &relay);
    mood(&relay.way);
    let done = pair_with(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (None, "Someone else"),
        (true, People::Agree),
        (owner, |_| ()),
    );
    (done.owner, done.guest)
}
/// The server keeps the newest copy only. An owner who changes the group again
/// first leaves a new device time to get the one it came in with. A device that
/// was away for longer hears that it needs another invitation.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_new_device_gets_its_copy_or_hears_that_it_is_gone() {
    std::thread::scope(|both| {
        both.spawn(|| copy_goes_with_the_next_change(false));
        both.spawn(|| copy_goes_with_the_next_change(true));
    });
}
fn copy_goes_with_the_next_change(away: bool) {
    let relay = Operator::start();
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.started(&workspace, &relay);
    // The words match. Then the owner's device can't reach the server, or the
    // new one can't.
    let lost = if away { "checkpoint" } else { "pause" };
    relay
        .way
        .set(move |op| if op == lost { refused() } else { Act::Pass });
    let way = relay.way.clone();
    let next = |desk: &mut App| {
        if !away {
            // Until the new device asks only every five seconds.
            std::thread::sleep(Duration::from_secs(25));
            way.clear();
        }
        let (changed, _) = desk.rekey(&workspace, json!("rotateKit"));
        let status = &changed["result"];
        assert_eq!((members(status), &status["keyVersion"]), (2, &json!(2)));
        way.clear();
    };
    let done = pair_with(
        (&mut desk, &workspace),
        &mut laptop,
        &relay,
        (None, "Someone else"),
        (true, People::Agree),
        (|_| YES, next),
    );
    if away {
        assert_eq!(done.guest, json!({"error":"missed"}));
    } else {
        assert_eq!(done.owner, json!({"error":"unknown"}));
        laptop.adopt(&done.slot, &done.guest["result"]["joined"]);
        laptop.synced(&workspace);
    }
}
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_new_device_waits_while_its_copy_is_on_the_way() {
    let said = Mutex::new(vec![]);
    // Longer than it takes to find out that the owner has said no.
    let slow = Act::Take(Duration::from_secs(11));
    let (owner, guest) = meet(
        |way| way.once("stage", slow),
        |step| {
            said.lock().unwrap().push(name(step));
            YES
        },
    );
    assert_eq!(members(&owner["result"]), 2, "{owner}");
    // All that time the owner's app hears what is going on, and nothing else.
    let said = said.into_inner().unwrap();
    let since = said.iter().position(|s| s == "adding").unwrap();
    assert!(said.len() > since + 1, "{said:?}");
    assert!(said[since..].iter().all(|s| s == "adding"), "{said:?}");
    assert!(guest["result"]["joined"].is_object(), "{guest}");
}
/// From the moment two people meet, one request that gets no answer must not
/// send them back to a new invitation and other words.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn one_lost_answer_keeps_no_new_device_out() {
    std::thread::scope(|all| {
        for (since, lost) in [
            ("invited", "head"),
            ("adding", "head"),
            ("adding", "pause"),
            ("adding", "transition"),
            ("adding", "stage"),
            ("adding", "publish"),
        ] {
            all.spawn(move || {
                let begun = Arc::new(AtomicBool::new(false));
                let (seen, hit) = (begun.clone(), Arc::new(AtomicU8::new(0)));
                let hits = hit.clone();
                let (owner, guest) = meet(
                    |way| {
                        way.set(move |op| {
                            let now = op == lost && begun.load(Relaxed);
                            match now && hits.fetch_add(1, Relaxed) == 0 {
                                true => Act::Lose,
                                false => Act::Pass,
                            }
                        });
                    },
                    |step| {
                        seen.fetch_or(step["step"] == since, Relaxed);
                        YES
                    },
                );
                assert!(hit.load(Relaxed) > 0, "{since} {lost}");
                assert_eq!(members(&owner["result"]), 2, "{since} {lost} {owner}");
                assert!(guest["result"]["joined"].is_object(), "{lost} {guest}");
            });
        }
    });
}
/// `after` this long, which the other device spends on its way in.
fn stopped_while_adding(after: Duration) {
    let start = Instant::now();
    let (owner, guest) = meet(
        |_| (),
        |step| {
            if step["step"] != "adding" {
                return YES;
            }
            std::thread::sleep(after);
            STOP
        },
    );
    assert_eq!(owner, json!({"error":"cancelled"}));
    assert_eq!(guest, json!({"error":"revoked"}));
    assert!(start.elapsed() < Duration::from_secs(40));
}
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_new_device_hears_at_once_that_its_owner_stopped() {
    stopped_while_adding(Duration::ZERO);
}
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_new_device_on_its_way_in_hears_that_its_owner_stopped() {
    stopped_while_adding(Duration::from_secs(4));
}
