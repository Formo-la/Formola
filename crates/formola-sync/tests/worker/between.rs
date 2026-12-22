//! What becomes of a change when the connection, a person or whatever stands
//! in front of the server gives up in the middle of it.
use super::*;
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, AtomicU8, Ordering::Relaxed},
};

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
struct Pair {
    relay: Operator,
    desk: App,
    laptop: App,
    workspace: String,
    /// The laptop, as the group knows it.
    device: String,
}
impl Pair {
    fn new() -> Self {
        let relay = Operator::start();
        let (mut desk, mut laptop) = (App::new(), App::new());
        let workspace = desk.create("Synthetic");
        desk.started(&workspace, &relay);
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
            device: joined["device"].as_str().unwrap().into(),
            relay,
            desk,
            laptop,
            workspace,
        }
    }
    fn status(&mut self) -> Value {
        self.desk.quiet(&self.workspace, json!("status"))["result"].clone()
    }
    /// Remove the laptop. `stop` says at which step the person gives up.
    fn remove(&mut self, stop: impl Fn(&Value) -> &'static [u8]) -> Value {
        let scope = self.desk.scope(&self.workspace);
        let action = json!({"remove":{"device":self.device,"rotate":false}});
        self.desk.run(&scope, None, action, |ask| match ask {
            Ask::Step(step) => stop(&step).to_vec(),
            other => panic!("{other:?}"),
        })
    }
    fn write_on_laptop(&mut self, title: &str) -> String {
        issue(&mut self.laptop.open(&self.workspace), title)
    }
    fn on_desk(&mut self, issue: &str) -> bool {
        let query = json!({"issue":issue});
        (self.desk.open(&self.workspace))
            .query("issue.get", &query, &|| false)
            .is_ok()
    }
}
fn members(status: &Value) -> usize {
    status["members"].as_array().unwrap().len()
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
    assert_eq!(status["change"]["removes"]["device"], p.device);
    assert_eq!(status["checkpointPending"], true);
    // The next ordinary run does what is left.
    p.desk.synced(&p.workspace);
    let status = p.status();
    assert_eq!((members(&status), &status["change"]), (1, &Value::Null));
    assert_eq!(p.laptop.sync(&p.workspace), json!({"error":"revoked"}));
}

/// The server gives out before it has the change, or in the middle of its copy.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_new_key_can_get_lost_before_it_is_in_use() {
    for (last, lost) in [("transition", false), ("stage", true)] {
        let mut p = Pair::new();
        let kept = issue(&mut p.desk.open(&p.workspace), "Everything is in the copy");
        p.relay.way.set(move |op| match op {
            _ if op == last => Act::Refuse(429, r#"{"v":1,"error":"throttled"}"#),
            _ => Act::Pass,
        });
        let action = json!({"remove":{"device":p.device,"rotate":true}});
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
    let (action, scope) = (json!("rotateKit"), p.desk.scope(&p.workspace));
    p.relay.way.once("pause", Act::Lose);
    let (done, first) = p.desk.rekey(&p.workspace, action.clone());
    assert_eq!(done["result"]["publishedGeneration"], 3, "{done}");

    p.relay.way.set(|op| match op {
        "pause" => Act::Refuse(502, "<html>"),
        _ => Act::Pass,
    });
    let (left, second) = p.desk.rekey(&p.workspace, action);
    assert_eq!(left, json!({"error":"unknown"}));
    assert_eq!(p.status()["rotationPending"], true);
    p.relay.way.clear();
    let done = (p.desk).run(&scope, None, json!("finish"), |ask| match ask {
        Ask::Kit => second.clone(),
        Ask::Step(_) => YES.to_vec(),
        other => panic!("{other:?}"),
    });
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
    assert_eq!(status["change"]["removes"]["device"], p.device);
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

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn turning_sync_off_reads_what_others_wrote_first() {
    for damaged in [false, true] {
        let mut p = Pair::new();
        let theirs = p.write_on_laptop("Not read on the desk yet");
        p.laptop.synced(&p.workspace);
        let pause = json!({"pause":{"value":true}});
        p.desk.quiet(&p.workspace, pause);
        // No answer is no reason to leave their work behind.
        p.relay.way.set(|op| match op {
            "read" => Act::Refuse(502, "<html>"),
            _ => Act::Pass,
        });
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off, json!({"error":"unknown"}));
        assert_eq!(p.status()["retired"], false);
        // Something nobody can read must not keep sync on for ever.
        p.relay.way.set(move |op| match op {
            "read" if damaged => Act::Spoil,
            _ => Act::Pass,
        });
        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["result"]["retired"], true, "{off}");
        assert_eq!(p.on_desk(&theirs), !damaged);
    }
}

#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn turning_sync_off_knows_when_only_the_answer_is_missing() {
    let mut p = Pair::new();
    // It asks again by itself, and says so when no answer ever comes.
    let way = &p.relay.way;
    way.set(|op| match op {
        "retire" => Act::Lose,
        _ => Act::Pass,
    });
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off, json!({"error":"unknown"}));
    assert_eq!(p.status()["retired"], false);
    p.relay.way.once("retire", Act::Lose);
    let off = p.desk.quiet(&p.workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
}

/// A server that lost the group, or came back from a backup, has no say in
/// whether the owner can turn sync off, whatever change still waits here.
#[test]
#[ignore = "Requires the local W9 executable in FORMOLA_SELF_HOST"]
fn a_server_without_its_data_keeps_nobody_on_it() {
    #[derive(PartialEq, Debug)]
    enum Has {
        Nothing,
        OldEdits,
        OldDevices,
    }
    for has in [Has::Nothing, Has::OldEdits, Has::OldDevices] {
        let mut p = Pair::new();
        let copy = (has != Has::Nothing).then(|| p.relay.backup());
        issue(&mut p.desk.open(&p.workspace), "After the backup");
        p.desk.synced(&p.workspace);
        if has == Has::OldDevices {
            let (done, _) = p.desk.rekey(&p.workspace, json!("rotateKit"));
            assert_eq!(done["result"]["publishedGeneration"], 3, "{done}");
        }
        // The laptop is lost, and the server never takes its removal.
        p.relay.way.set(|op| match op {
            "transition" => Act::Refuse(502, "<html>"),
            _ => Act::Pass,
        });
        p.remove(|_| YES);
        p.relay.way.clear();
        assert_eq!(p.status()["checkpointPending"], true);
        p.relay.lose_data(copy);

        let off = p.desk.quiet(&p.workspace, json!("retire"));
        assert_eq!(off["result"]["retired"], true, "{has:?} {off}");
        assert_eq!(off["result"]["checkpointPending"], false);
        assert_eq!(off["result"]["change"], Value::Null);
        // Nobody goes on there, and a new set-up can.
        let theirs = p.laptop.sync(&p.workspace);
        assert_eq!(theirs, json!({"error":"revoked"}), "{has:?}");
        p.desk.enroll(&p.workspace, p.relay.own(), true);
        let live = p.desk.activate(&p.workspace, &p.relay);
        assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");
        p.desk.synced(&p.workspace);
    }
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
        owner,
    );
    (done.owner, done.guest)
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
