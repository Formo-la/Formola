//! The same worker with an account, against the built account and relay
//! Workers. `services/relay/journeys.mjs` runs these and invents GitHub.
use super::*;
use between::{Act, Way};

#[derive(Clone)]
struct Cloud {
    accounts: String,
    relay: String,
    github: String,
}
impl Cloud {
    fn here() -> Self {
        let at = |name| std::env::var(name).unwrap();
        Self {
            accounts: at("TEST_ACCOUNTS"),
            relay: at("TEST_RELAY"),
            github: at("TEST_GITHUB"),
        }
    }
    /// The same services, with `way` between them and this computer.
    fn behind(way: &Way) -> Self {
        let here = Self::here();
        let shown = |origin: &str| {
            let port = origin.rsplit(':').next().unwrap().parse().unwrap();
            format!("http://127.0.0.1:{}", way.open(port))
        };
        Self {
            accounts: shown(&here.accounts),
            relay: shown(&here.relay),
            ..here
        }
    }
    fn outside(&self, input: Value) {
        let reply = ureq::post(&self.github).send(input.to_string()).unwrap();
        assert_eq!(reply.status(), 204);
    }
    /// What a person does in a browser with the code they were shown.
    fn approve(&self, code: &str, someone: &Someone) {
        self.outside(
            json!({"code":code,"id":someone.id,"login":someone.login,"name":someone.name}),
        );
    }
    fn anyone<'a>(&'a self, account: &'a str) -> Invited<'a> {
        Invited(self, Some(account))
    }
}
/// The invitation of one's own account, or of the account that is named.
struct Invited<'a>(&'a Cloud, Option<&'a str>);
impl Meeting for Invited<'_> {
    fn server(&self) -> Value {
        json!({"hosted":{"accounts":self.0.accounts,"relay":self.0.relay}})
    }
    fn origin(&self) -> String {
        self.0.relay.clone()
    }
    fn recipient(&self) -> Option<&str> {
        self.1
    }
}
impl Meeting for Cloud {
    fn server(&self) -> Value {
        Invited(self, None).server()
    }
    fn origin(&self) -> String {
        self.relay.clone()
    }
}

struct Someone {
    id: u64,
    login: &'static str,
    name: &'static str,
}
const ADA: &str = "Ada Example";

impl App {
    fn ask(&mut self, cloud: &Cloud, action: Value) -> Value {
        self.run("account", Some(cloud.server()), action, |ask| match ask {
            Ask::Step(_) => YES.to_vec(),
            other => panic!("{other:?}"),
        })
    }
    /// The account code that this installation shows afterwards.
    fn sign_in(&mut self, cloud: &Cloud, someone: &Someone) -> String {
        let reply = self.identify(cloud, someone, YES, |_| STOP.to_vec());
        let account = &reply["result"]["account"];
        assert_eq!(account["login"], someone.login, "{reply}");
        assert_eq!(account["accounts"], cloud.accounts);
        assert_eq!(account["relay"], cloud.relay);
        account["id"].as_str().unwrap().to_owned()
    }
    fn identify(
        &mut self,
        cloud: &Cloud,
        someone: &Someone,
        is_me: &[u8],
        choose: impl Fn(Value) -> Vec<u8>,
    ) -> Value {
        let mut approved = false;
        self.run(
            "account",
            Some(cloud.server()),
            json!("signIn"),
            |ask| match ask {
                Ask::Step(step) => {
                    if step["step"] == "code" && !std::mem::replace(&mut approved, true) {
                        assert_eq!(step["url"], "https://github.com/login/device");
                        cloud.approve(step["code"].as_str().unwrap(), someone);
                    }
                    YES.to_vec()
                }
                Ask::Confirm(view) => {
                    let expected = json!({"review":"account","account":someone.id.to_string(),
                        "login":someone.login,"name":someone.name,"revoked":true});
                    assert_eq!(view, expected);
                    is_me.to_vec()
                }
                Ask::Choose(view) => choose(view),
                other => panic!("{other:?}"),
            },
        )
    }
    fn found(&mut self, cloud: &Cloud) -> Value {
        self.ask(cloud, json!({"account":{"ask":true}}))["result"].clone()
    }
    /// Turn sync on with the account alone. No operator hands out a code.
    fn publish(&mut self, workspace: &str, cloud: &Cloud) -> (String, Vec<u8>) {
        let (prepared, kit) = self.enroll(workspace, cloud.server(), false);
        assert_eq!(prepared["origin"], cloud.relay);
        let account = &self.found(cloud)["account"]["id"];
        assert_eq!(&prepared["account"], account);
        let live = self.quiet(workspace, json!("activate"));
        assert_eq!(live["result"]["publishedGeneration"], 1, "{live}");
        (prepared["handle"].as_str().unwrap().to_owned(), kit)
    }
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn linking_an_account_changes_nobody_and_uploads_nothing() {
    let cloud = Cloud::here();
    let ada = Someone {
        id: 7001,
        login: "octo-ada",
        name: ADA,
    };
    let mut desk = App::new();
    let workspace = desk.create("Synthetic");
    let mine = desk.scope(&workspace);
    let kept = issue(&mut desk.open(&workspace), "Before any account");
    let before = get(&mut desk.open(&workspace), &kept);
    assert_eq!(desk.found(&cloud), json!({"account":null,"available":true}));

    // GitHub names someone else, or the person changed their mind.
    let refused = desk.identify(&cloud, &ada, STOP, |_| STOP.to_vec());
    assert_eq!(refused, json!({"error":"cancelled"}));
    assert!(desk.account.is_none());

    desk.sign_in(&cloud, &ada);
    let found = desk.found(&cloud);
    assert_eq!(found["workspaces"], json!([]));
    assert_eq!(found["invitations"], json!([]));
    assert_eq!(found["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(found["sessions"][0]["current"], true);
    // Signing in told the workspace nothing and the service nothing about it.
    assert_eq!(desk.open(&workspace).sync_record().unwrap().0, 0);
    assert!(desk.slots.is_empty());

    let (handle, _) = desk.publish(&workspace, &cloud);
    let shared = json!([{"handle":handle,"owner":true,"devices":1}]);
    assert_eq!(desk.found(&cloud)["workspaces"], shared);
    desk.synced(&workspace);
    assert_eq!(desk.scope(&workspace), mine);
    assert_eq!(get(&mut desk.open(&workspace), &kept), before);
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn an_account_brings_a_second_device_and_a_second_person() {
    let cloud = Cloud::here();
    let ada = Someone {
        id: 7011,
        login: "octo-ada",
        name: ADA,
    };
    let grace = Someone {
        id: 7012,
        login: "octo-grace",
        name: "Grace Example",
    };
    let (mut desk, mut laptop, mut other) = (App::new(), App::new(), App::new());
    let workspace = desk.create("Synthetic");
    let person = desk.open(&workspace).person().to_owned();
    let first = issue(&mut desk.open(&workspace), "Before sync");
    desk.sign_in(&cloud, &ada);
    let (handle, _) = desk.publish(&workspace, &cloud);

    // The account shows where the workspace is. Only the owner lets it in.
    laptop.sign_in(&cloud, &ada);
    assert_eq!(laptop.found(&cloud)["workspaces"][0]["handle"], handle);
    let done = pair(
        (&mut desk, &workspace),
        &mut laptop,
        &cloud,
        (Some(&person), "Me"),
        (true, People::Agree),
    );
    let joined = &done.guest["result"]["joined"];
    assert_eq!(joined["person"], person, "{}", done.guest);
    laptop.adopt(&done.slot, joined);

    let code = other.sign_in(&cloud, &grace);
    let done = pair(
        (&mut desk, &workspace),
        &mut other,
        &cloud.anyone(&code),
        (None, "Grace"),
        (false, People::Agree),
    );
    let joined = done.guest["result"]["joined"].clone();
    assert_ne!(joined["person"], person, "{}", done.guest);
    let copy = other.adopt(&done.slot, &joined);
    let found = other.found(&cloud);
    let theirs = json!([{"handle":handle,"owner":false,"devices":1}]);
    assert_eq!(found["workspaces"], theirs);
    let made = issue(&mut other.open(&copy), "From someone else");
    other.synced(&copy);
    laptop.synced(&workspace);
    desk.synced(&workspace);
    for app in [&desk, &laptop] {
        let here = get(&mut app.open(&workspace), &made);
        assert_eq!(here["title"], "From someone else");
    }

    // Removing them ends it at the service too. Their copy stays theirs.
    let remove = json!({"remove":{"devices":[joined["device"]],"rotate":false}});
    let gone = desk.quiet(&workspace, remove);
    assert_eq!(gone["result"]["members"].as_array().unwrap().len(), 2);
    assert_eq!(other.sync(&copy), json!({"error":"revoked"}));
    assert_eq!(other.found(&cloud)["workspaces"], json!([]));
    let copied = get(&mut other.open(&copy), &first);
    assert_eq!(copied["title"], "Before sync");
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn an_invitation_opens_for_the_account_it_names() {
    let way = Way::new();
    let cloud = Cloud::behind(&way);
    let [ada, grace, eve] = [
        (7021, "octo-ada", ADA),
        (7022, "octo-grace", "Grace Example"),
        (7023, "octo-eve", "Eve Example"),
    ]
    .map(|(id, login, name)| Someone { id, login, name });
    let (mut desk, mut other, mut stranger) = (App::new(), App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.sign_in(&cloud, &ada);
    let (handle, _) = desk.publish(&workspace, &cloud);
    let code = other.sign_in(&cloud, &grace);
    stranger.sign_in(&cloud, &eve);
    let scope = desk.scope(&workspace);
    let action = json!({"invite":{"name":"Grace","recipient":code}});
    let mut tried = false;
    let stopped = desk.run(&scope, None, action, |ask| match ask {
        Ask::Step(step) if step["step"] == "invited" && !tried => {
            tried = true;
            assert_eq!(other.found(&cloud)["invitations"][0]["handle"], handle);
            assert_eq!(stranger.found(&cloud)["invitations"], json!([]));
            let join = json!({"join":{"slot":id(),"invitation":step["invitation"],"label":"Eve"}});
            let refused = stranger.run("join", Some(cloud.server()), join, |ask| match ask {
                Ask::Step(_) => YES.to_vec(),
                other => panic!("{other:?}"),
            });
            assert_eq!(refused, json!({"error":"revoked"}));
            STOP.to_vec()
        }
        Ask::Step(_) => YES.to_vec(),
        other => panic!("{other:?}"),
    });
    assert!(tried);
    assert_eq!(stopped, json!({"error":"cancelled"}));
    assert_eq!(other.found(&cloud)["invitations"], json!([]));
    assert_eq!(fs::read_dir(&stranger.home).unwrap().count(), 0);

    // A code that nobody has is one thing, a group that is gone is another.
    let mut refused = |code: &str| {
        let action = json!({"invite":{"name":"Grace","recipient":code}});
        desk.quiet(&workspace, action)["error"].clone()
    };
    let last = if code.ends_with('0') { "1" } else { "0" };
    let nobody = format!("{}{last}", &code[..code.len() - 1]);
    assert_eq!(refused(&nobody), "recipient");
    way.set(|op| match op {
        "head" | "read" => Act::Refuse(403, r#"{"v":1,"error":"denied"}"#),
        _ => Act::Pass,
    });
    assert_eq!(refused(&code), "revoked");
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn signing_out_keeps_the_work_and_the_same_account_goes_on() {
    let cloud = Cloud::here();
    let ada = Someone {
        id: 7031,
        login: "octo-ada",
        name: ADA,
    };
    let eve = Someone {
        id: 7032,
        login: "octo-eve",
        name: "Eve Example",
    };
    let (mut desk, mut phone) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    desk.sign_in(&cloud, &ada);
    desk.publish(&workspace, &cloud);
    phone.sign_in(&cloud, &ada);
    // Signing in again leaves no session behind that nobody can use.
    desk.sign_in(&cloud, &ada);
    assert_eq!(desk.found(&cloud)["sessions"].as_array().unwrap().len(), 2);

    let out = desk.ask(&cloud, json!("endSession"));
    assert_eq!(out, json!({"result":{"signedOut":true,"confirmed":true}}));
    assert!(desk.account.is_none());
    let written = issue(&mut desk.open(&workspace), "Written while signed out");
    let nobody = json!({"error":"authentication"});
    assert_eq!(desk.sync(&workspace), nobody);
    let status = desk.quiet(&workspace, json!("status"));
    assert_eq!(status["result"]["pending"], 1);

    // Someone else signs in on this computer. Nothing goes to them, and
    // nothing suggests that this device was removed.
    let other = desk.sign_in(&cloud, &eve);
    assert_eq!(desk.found(&cloud)["workspaces"], json!([]));
    assert_eq!(desk.sync(&workspace), nobody);
    let status = desk.quiet(&workspace, json!("status"));
    assert_eq!(status["result"]["pending"], 1);
    assert_ne!(status["result"]["account"], other);

    desk.sign_in(&cloud, &ada);
    desk.synced(&workspace);
    let kept = get(&mut desk.open(&workspace), &written);
    assert_eq!(kept["title"], "Written while signed out");

    // Another computer ends this one's session. It can't end its own that way.
    let sessions = phone.found(&cloud)["sessions"].clone();
    let sessions = sessions.as_array().unwrap();
    let (own, others): (Vec<_>, Vec<_>) = sessions.iter().partition(|s| s["current"] == true);
    assert_eq!((own.len(), others.len()), (1, 1));
    let end = |id: &Value| json!({"revokeSession":{"id":id}});
    assert!(phone.ask(&cloud, end(&own[0]["id"]))["error"].is_string());
    let left = phone.ask(&cloud, end(&others[0]["id"]));
    assert_eq!(left["result"]["sessions"].as_array().unwrap().len(), 1);
    assert_eq!(desk.sync(&workspace), nobody);
    // The service has nothing left to end, so signing out here is certain too.
    let out = desk.ask(&cloud, json!("endSession"));
    assert_eq!(out, json!({"result":{"signedOut":true,"confirmed":true}}));
    assert!(desk.account.is_none());
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn a_full_account_ends_the_session_a_person_picks() {
    let cloud = Cloud::here();
    let ada = Someone {
        id: 7041,
        login: "octo-ada",
        name: ADA,
    };
    let mut places: Vec<App> = (0..9).map(|_| App::new()).collect();
    let (last, others) = places.split_last_mut().unwrap();
    for app in others.iter_mut() {
        app.sign_in(&cloud, &ada);
    }
    let taken = others[0].found(&cloud)["sessions"].clone();
    let mine = taken
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["current"] == true)
        .unwrap()["id"]
        .clone();
    // Closing the question signs nobody in and nobody out.
    let kept = last.identify(&cloud, &ada, YES, |_| STOP.to_vec());
    assert_eq!(kept, json!({"error":"cancelled"}));
    let reply = last.identify(&cloud, &ada, YES, |view| {
        assert_eq!(view["places"].as_array().unwrap().len(), 8);
        mine.as_str().unwrap().into()
    });
    assert_eq!(reply["result"]["account"]["login"], "octo-ada", "{reply}");
    let ended = others[0].ask(&cloud, json!({"account":{"ask":true}}));
    assert_eq!(ended, json!({"error":"authentication"}));
    assert_eq!(last.found(&cloud)["sessions"].as_array().unwrap().len(), 8);

    // Signing in again takes this installation's own place and asks nothing.
    let earlier = last.found(&cloud)["sessions"].clone();
    last.sign_in(&cloud, &ada);
    let now = last.found(&cloud)["sessions"].clone();
    let ids = |all: &Value| -> std::collections::BTreeSet<String> {
        let all = all.as_array().unwrap();
        all.iter().map(|s| s["id"].to_string()).collect()
    };
    assert_eq!(ids(&now).len(), 8);
    let gone: Vec<_> = ids(&earlier).difference(&ids(&now)).cloned().collect();
    let own = earlier.as_array().unwrap().iter();
    let own = own
        .filter(|s| s["current"] == true)
        .map(|s| s["id"].to_string());
    assert_eq!(gone, own.collect::<Vec<_>>());
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn recovery_needs_the_key_and_the_owners_account() {
    let cloud = Cloud::here();
    let ada = Someone {
        id: 7051,
        login: "octo-ada",
        name: ADA,
    };
    let eve = Someone {
        id: 7052,
        login: "octo-eve",
        name: "Eve Example",
    };
    let mut desk = App::new();
    let workspace = desk.create("Synthetic");
    let person = desk.open(&workspace).person().to_owned();
    let kept = issue(&mut desk.open(&workspace), "In the encrypted copy");
    desk.sign_in(&cloud, &ada);
    let (_, kit) = desk.publish(&workspace, &cloud);

    let open = |app: &mut App, kit: &[u8]| {
        let slot = id();
        let mut named = Value::Null;
        let action = json!({"recover":{"slot":slot}});
        let server = Some(cloud.server());
        let reply = app.run("recovery", server, action, |ask| match ask {
            Ask::Kit(false) => kit.to_vec(),
            Ask::Step(_) => YES.to_vec(),
            Ask::Confirm(view) => {
                assert_eq!(view["review"], "recovery");
                YES.to_vec()
            }
            Ask::Named(ids) => {
                named = ids;
                YES.to_vec()
            }
            other => panic!("{other:?}"),
        });
        (reply, slot, named)
    };
    // A stolen key doesn't make its finder the owner.
    let mut thief = App::new();
    thief.sign_in(&cloud, &eve);
    let (refused, ..) = open(&mut thief, &kit);
    assert_eq!(refused, json!({"error":"revoked"}));
    assert_eq!(fs::read_dir(&thief.home).unwrap().count(), 0);

    let mut fresh = App::new();
    fresh.sign_in(&cloud, &ada);
    let (back, slot, named) = open(&mut fresh, &kit);
    assert_eq!(back, json!({"result":{"recovered":true}}));
    let copy = fresh.adopt(&slot, &named);
    assert_eq!(fresh.open(&copy).person(), person);
    let there = get(&mut fresh.open(&copy), &kept);
    assert_eq!(there["title"], "In the encrypted copy");
    // The copy is a workspace of its own and can be shared again.
    let (handle, _) = fresh.publish(&copy, &cloud);
    let all = fresh.found(&cloud)["workspaces"].clone();
    assert_eq!(all.as_array().unwrap().len(), 2);
    assert!(
        all.as_array()
            .unwrap()
            .iter()
            .any(|w| w["handle"] == handle)
    );
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn closing_an_account_first_needs_its_workspaces_turned_off() {
    let cloud = Cloud::here();
    let ada = Someone {
        id: 7061,
        login: "octo-ada",
        name: ADA,
    };
    let mut desk = App::new();
    let workspace = desk.create("Synthetic");
    let kept = issue(&mut desk.open(&workspace), "Still here afterwards");
    desk.sign_in(&cloud, &ada);
    desk.publish(&workspace, &cloud);
    let close = json!("closeAccount");
    let open = json!({"result":{"closed":false,"owned":1,"copies":false,"fresh":true}});
    assert_eq!(desk.ask(&cloud, close.clone()), open);
    assert!(desk.account.is_some());
    let off = desk.quiet(&workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    assert_eq!(desk.ask(&cloud, close)["result"]["closed"], true);
    assert!(desk.account.is_none());
    let here = get(&mut desk.open(&workspace), &kept);
    assert_eq!(here["title"], "Still here afterwards");
    // Its number stays taken until the service has erased the workspace.
    let again = desk.identify(&cloud, &ada, YES, |_| STOP.to_vec());
    assert_eq!(again, json!({"error":"conflict"}));
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn lost_answers_leave_neither_half_a_set_up_nor_half_an_account() {
    let way = Way::new();
    let cloud = Cloud::behind(&way);
    let ada = Someone {
        id: 7071,
        login: "octo-ada",
        name: ADA,
    };
    let mut desk = App::new();
    let workspace = desk.create("Synthetic");
    desk.sign_in(&cloud, &ada);
    let (prepared, _) = desk.enroll(&workspace, cloud.server(), false);
    // The relay has the copy, and from then on no answer comes back.
    let mut there = false;
    way.set(move |op| {
        there |= op == "publish";
        if there { Act::Lose } else { Act::Pass }
    });
    let lost = desk.quiet(&workspace, json!("activate"));
    assert_eq!(lost, json!({"error":"offline"}));
    way.clear();
    // Looking tells the service that the workspace is live. It gives out no
    // more tickets for it, and the device needs none.
    let live = json!([{"handle":prepared["handle"],"owner":true,"devices":1}]);
    assert_eq!(desk.found(&cloud)["workspaces"], live);
    let done = desk.quiet(&workspace, json!("activate"));
    assert_eq!(done["result"]["publishedGeneration"], 1, "{done}");
    desk.synced(&workspace);

    let off = desk.quiet(&workspace, json!("retire"));
    assert_eq!(off["result"]["retired"], true, "{off}");
    way.once("close", Act::Lose);
    let closed = desk.ask(&cloud, json!("closeAccount"));
    assert_eq!(closed["result"]["closed"], true, "{closed}");
    assert!(desk.account.is_none());
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn an_admission_that_comes_too_late_is_taken_back() {
    let way = Way::new();
    let cloud = Cloud::behind(&way);
    let ada = Someone {
        id: 7081,
        login: "octo-ada",
        name: ADA,
    };
    let (mut desk, mut laptop) = (App::new(), App::new());
    let workspace = desk.create("Synthetic");
    let person = desk.open(&workspace).person().to_owned();
    desk.sign_in(&cloud, &ada);
    let (handle, _) = desk.publish(&workspace, &cloud);
    laptop.sign_in(&cloud, &ada);
    let mut meet = |desk: &mut App, late: u64| {
        let (outside, handle) = (cloud.clone(), handle.clone());
        way.set(move |op| {
            if op == "transition" {
                outside.outside(json!({"handle":handle,"seconds":late}));
            }
            Act::Pass
        });
        pair(
            (desk, &workspace),
            &mut laptop,
            &cloud,
            (Some(&person), "Me"),
            (false, People::Agree),
        )
    };
    // Both said yes a quarter of an hour ago, and only now the relay hears of it.
    let done = meet(&mut desk, 901);
    assert_eq!(done.owner, json!({"error":"expired"}));
    assert_eq!(done.guest, json!({"error":"revoked"}));
    let status = desk.quiet(&workspace, json!("status"))["result"].clone();
    assert_eq!(status["members"].as_array().unwrap().len(), 1);
    assert_eq!(status["change"], Value::Null);
    assert_eq!(status["checkpointPending"], false);
    issue(&mut desk.open(&workspace), "Nothing is stuck");
    desk.synced(&workspace);

    // The invitation has ended, but the yes counts a little longer.
    let done = meet(&mut desk, 301);
    let joined = &done.guest["result"]["joined"];
    assert_eq!(joined["person"], person, "{} {}", done.owner, done.guest);
    let copy = laptop.adopt(&done.slot, joined);
    laptop.synced(&copy);
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn private_invitation_uses_a_signed_in_request() {
    let cloud = Cloud::here();
    let mut owner = App::new();
    let mut other = App::new();
    let workspace = owner.create("Synthetic");
    owner.sign_in(
        &cloud,
        &Someone {
            id: 7921,
            login: "owner",
            name: "Owner",
        },
    );
    owner.publish(&workspace, &cloud);
    other.sign_in(
        &cloud,
        &Someone {
            id: 7922,
            login: "guest",
            name: "Guest",
        },
    );
    delayed(owner, other, &workspace, cloud.server());
}

#[test]
#[ignore = "Run by services/relay/journeys.mjs"]
fn ordinary_link_across_accounts() {
    let cloud = Cloud::here();
    let mut owner = App::new();
    let mut guest = App::new();
    let workspace = owner.create("Synthetic");
    owner.sign_in(
        &cloud,
        &Someone {
            id: 7931,
            login: "desk",
            name: "Desk",
        },
    );
    owner.publish(&workspace, &cloud);
    let person = Someone {
        id: 7932,
        login: "visitor",
        name: "Visitor",
    };
    guest.sign_in(&cloud, &person);
    ordinary(owner, guest, &workspace, cloud.server(), None, |app| {
        app.ask(&cloud, json!("endSession"));
        assert!(app.account.is_none());
        app.sign_in(&cloud, &person);
    });
}
