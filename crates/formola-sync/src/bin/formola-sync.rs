//! One foreground request on inherited, unnamed stdin. No service endpoint,
//! subprocess, key file, command arguments or environment-based configuration.
#![forbid(unsafe_code)]

use formola_core::valid_id;
use formola_store::Workspace;
use formola_sync::{
    Change, ChannelProtector, Device, Enrollment, Error, LocalStatus, Outcome, RecoveryKit, Relay,
    Result,
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    fs::{File, Metadata},
    io::{self, Read, Write},
    os::{
        fd::AsFd,
        unix::{fs::MetadataExt, net::UnixStream},
    },
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

// v1 remains exclusively the read/replace protocol. v2 is a separate,
// half-duplex control exchange on the same *private* socketpair.
const REQUEST: u8 = 0;
const RESPONSE: u8 = 1;
const SAVE: u8 = 2;
const CONFIRM: u8 = 3;
const KIT: u8 = 4;
const TICKET: u8 = 5;
const LIMIT: usize = 8192;
const REGISTRY: u64 = 8 * 1024 * 1024;

fn lost(_: io::Error) -> Error {
    Error::Unknown
}

struct Channel(UnixStream);
impl Channel {
    fn send(&mut self, kind: u8, bytes: &[u8]) -> Result<()> {
        let [hi, lo] = u16::try_from(bytes.len())
            .map_err(|_| Error::Limit)?
            .to_be_bytes();
        self.0.write_all(&[2, kind, hi, lo]).map_err(lost)?;
        self.0.write_all(bytes).map_err(lost)
    }
    fn read(&mut self, kind: u8) -> Result<Zeroizing<Vec<u8>>> {
        let mut header = [0; 4];
        self.0
            .set_read_timeout(Some(Duration::from_secs(60)))
            .map_err(lost)?;
        self.0.read_exact(&mut header).map_err(lost)?;
        let size = usize::from(u16::from_be_bytes([header[2], header[3]]));
        if header[..2] != [2, kind] || size > LIMIT {
            return Err(Error::Invalid);
        }
        let mut bytes = Zeroizing::new(vec![0; size]);
        self.0.read_exact(&mut bytes).map_err(lost)?;
        Ok(bytes)
    }
    fn ask(&mut self, kind: u8, bytes: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        self.send(kind, bytes)?;
        let answer = self.read(kind)?;
        if answer.is_empty() {
            return Err(Error::Cancelled);
        }
        Ok(answer)
    }
    fn save(&mut self, kit: &RecoveryKit) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = kit.export()?;
        let saved = self.ask(SAVE, &bytes)?;
        if saved != bytes {
            return Err(Error::Review);
        }
        Ok(saved)
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Request {
    home: PathBuf,
    binding: String,
    port: u16,
    action: Action,
}
#[derive(Deserialize)]
#[serde(tag = "method", rename_all = "camelCase", deny_unknown_fields)]
enum Action {
    Enroll,
    EnrollTeam,
    CheckKit,
    Status,
    Pause {
        value: bool,
    },
    SignOut,
    Relink,
    ConfirmRecipients {
        generation: u32,
        head: u64,
    },
    Sync {
        once: bool,
    },
    Adopt {
        generation: u32,
    },
    Prepare {
        remove: Option<String>,
        rotate: bool,
    },
    Publish {
        bootstrap: bool,
        rotated: bool,
    },
    UpdateKit,
    Retire,
    Recover {
        generation: u32,
        staging: String,
    },
}

fn private(path: &Path, uid: u32, directory: bool) -> Result<Metadata> {
    let meta = path.symlink_metadata().map_err(|_| Error::Storage)?;
    if meta.uid() != uid
        || meta.mode() & 0o077 != 0
        || if directory {
            !meta.is_dir()
        } else {
            !meta.is_file() || meta.nlink() != 1
        }
    {
        return Err(Error::Continuity);
    }
    Ok(meta)
}

impl Request {
    fn directory(&self) -> Result<(u32, &str)> {
        if self.port == 0
            || !self.home.is_absolute()
            || self
                .home
                .canonicalize()
                .map_err(|_| Error::Storage)?
                .as_os_str()
                != self.home.as_os_str()
        {
            return Err(Error::Invalid);
        }
        let meta = self.home.symlink_metadata().map_err(|_| Error::Storage)?;
        let uid = meta.uid();
        let meta = private(&self.home, uid, true)?;
        let prefix = format!("formola.custody.v1/{uid}/{}/{}/", meta.dev(), meta.ino());
        let suffix = self
            .binding
            .strip_prefix(&prefix)
            .ok_or(Error::Continuity)?;
        Ok((uid, suffix))
    }

    // Accept the CLI's own compact, unique-key manifest only. Neither a
    // caller-selected database path nor a stale incarnation may pick a slot.
    fn workspace(&self) -> Result<Workspace> {
        let (uid, suffix) = self.directory()?;
        let ids = suffix.split('/').collect::<Vec<_>>();
        let [workspace, incarnation, person, device] = ids[..] else {
            return Err(Error::Continuity);
        };
        if !ids.iter().all(|s| valid_id(s)) {
            return Err(Error::Continuity);
        }
        let path = self.home.join("registry.json");
        private(&path, uid, false)?;
        let mut bytes = Vec::new();
        File::open(path)
            .and_then(|f| f.take(REGISTRY + 1).read_to_end(&mut bytes))
            .map_err(|_| Error::Storage)?;
        if bytes.len() as u64 > REGISTRY {
            return Err(Error::Limit);
        }
        let doc: Value = serde_json::from_slice(&bytes).map_err(|_| Error::Storage)?;
        let stores = doc["stores"].as_object().ok_or(Error::Storage)?;
        if serde_json::to_vec(&doc).map_err(|_| Error::Storage)? != bytes
            || !doc["generation"].as_str().is_some_and(valid_id)
            || doc
                .get("default")
                .is_some_and(|d| !d.as_str().is_some_and(|id| stores.contains_key(id)))
            || doc.as_object().is_none_or(|o| {
                o.keys()
                    .any(|k| !matches!(k.as_str(), "generation" | "default" | "stores"))
            })
            || stores
                .iter()
                .any(|(k, v)| !valid_id(k) || !v.as_str().is_some_and(valid_id))
        {
            return Err(Error::Storage);
        }
        let slot = doc["stores"][workspace].as_str().ok_or(Error::Continuity)?;
        let path = self.home.join(format!("{slot}.sqlite"));
        private(&path, uid, false)?;
        let w = Workspace::open(&path, workspace)?;
        if (w.incarnation(), w.person(), w.device()) != (incarnation, person, device) {
            return Err(Error::Continuity);
        }
        Ok(w)
    }
}

fn status(s: LocalStatus, outcome: Option<Outcome>) -> Value {
    let progress = match outcome {
        None => Value::Null,
        Some(Outcome::Current {
            generation,
            position,
            owner_cut_requested,
        }) => {
            json!({"state":"current","generation":generation,"position":position,"cutRequested":owner_cut_requested})
        }
        Some(Outcome::More) => json!({"state":"more"}),
        Some(Outcome::Checkpoint { generation }) => {
            json!({"state":"checkpoint","generation":generation})
        }
    };
    let members = s
        .members
        .iter()
        .map(|m| json!({"device":m.device,"person":m.person,"owner":m.owner}))
        .collect::<Vec<_>>();
    json!({"handle":s.handle,"origin":s.origin,"owner":s.owner,"members":members,
        "deviceLimit":s.device_limit,"tailFrames":s.tail_frames,
        "paused":s.paused,"unlinked":s.unlinked,"retired":s.retired,"pending":s.pending,
        "recipientReviewHead":s.recipient_review_head,
        "preparedAppend":s.prepared_append,"checkpointPending":s.checkpoint_pending,
        "publishedGeneration":s.published_generation,"publishedSeconds":s.published_seconds,
        "eligibleTrash":s.eligible_trash,"progress":progress})
}

fn ticket(bytes: &[u8]) -> Result<&str> {
    std::str::from_utf8(bytes).map_err(|_| Error::Invalid)
}

fn recover(
    req: &Request,
    c: &mut Channel,
    relay: &Relay,
    generation: u32,
    staging: &str,
) -> Result<Value> {
    let (uid, suffix) = req.directory()?;
    if suffix != "recovery" || !valid_id(staging) || generation == 0 {
        return Err(Error::Invalid);
    }
    let target = req.home.join(format!(".recovery-{staging}"));
    private(&target, uid, true)?;
    let kit = RecoveryKit::import(&c.ask(KIT, &[])?)?;
    let token = c.ask(TICKET, &[])?;
    let view = kit.retrieve_view(relay, generation, ticket(&token)?, &|| false)?;
    let review = json!({"generation":view.generation,"seconds":view.seconds,"name":view.name(),"gap":view.gap,
        "handle":kit.handle(),"includesTail":false});
    if c.ask(CONFIRM, &encode(&review)?)?.as_slice() != [1] {
        return Err(Error::Review);
    }
    let mut fresh = view.fork(&target.join("workspace.sqlite"))?;
    fresh.verify()?;
    Ok(json!({"forked":true}))
}

fn run(req: Request, c: &mut Channel, protector: ChannelProtector) -> Result<Value> {
    let mut relay = Relay::loopback(req.port);
    if let Action::Recover {
        generation,
        ref staging,
    } = req.action
    {
        return recover(&req, c, &relay, generation, staging);
    }
    let mut w = req.workspace()?;
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Invalid)?
        .as_secs();
    if matches!(req.action, Action::Enroll | Action::EnrollTeam) {
        let (pending, kit) = if matches!(req.action, Action::EnrollTeam) {
            Enrollment::prepare_team(&w, &relay, seconds)?
        } else {
            Enrollment::prepare(&w, &relay, None, seconds)?
        };
        let saved = c.save(&kit)?;
        let mut d = pending.confirm(&mut w, &saved, Box::new(protector))?;
        return Ok(status(
            d.status(&w, seconds).map_err(|_| Error::Unknown)?,
            None,
        ));
    }
    let mut d = Device::resume(&w, Box::new(protector))?;
    let mut progress = None;
    match req.action {
        Action::Status => return Ok(status(d.status(&w, seconds)?, None)),
        Action::Pause { value } => d.pause(&mut w, value)?,
        Action::SignOut => d.sign_out(&mut w, &mut relay)?,
        Action::Relink => d.relink(&mut w, &relay)?,
        Action::ConfirmRecipients { generation, head } =>
           d.confirm_recipients(&mut w, generation, head)?,
        Action::Sync { once } => progress = Some(d.sync(&mut w, &relay, seconds, once, &|| false)?),
        Action::Adopt { generation } => d.adopt_checked(&mut w, &relay, generation, &|| false, |v| {
            let members = v.members.iter().map(|m| json!({"device":m.device,"person":m.person,"owner":m.owner})).collect::<Vec<_>>();
            let review = json!({"generation":v.generation,"previous":v.previous,"seconds":v.seconds,
                "handle":v.handle,"localHead":v.local_head,"unsent":v.unsent,
                "acknowledged":v.acknowledged,"members":members});
            if c.ask(CONFIRM, &encode(&review)?)?.as_slice() != [1] {
                return Err(Error::Review);
            }
            Ok(())
        })?,
        Action::Prepare { remove, rotate } => {
            let change = match remove {
                Some(device) if valid_id(&device) => Change::Remove(device),
                None => Change::Refresh,
                _ => return Err(Error::Invalid),
            };
            d.prepare_checked(&mut w, &relay, change, seconds, rotate, |kit| {
                c.save(kit).map(drop)
            })?;
        }
        Action::Publish { bootstrap, rotated } => {
            let saved = if rotated {
                Some(c.ask(KIT, &[])?)
            } else {
                None
            };
            let token = if bootstrap {
                Some(c.ask(TICKET, &[])?)
            } else {
                None
            };
            d.publish(
                &mut w,
                &relay,
                token.as_ref().map(|b| ticket(b)).transpose()?,
                saved.as_ref().map(|b| b.as_slice()),
                &|| false,
            )?;
        }
        Action::CheckKit => {
            let mut kit = RecoveryKit::import(&c.ask(KIT, &[])?)?;
            let saved=kit.floor();
            d.check_kit(&w, &mut kit)?;
            let facts=d.status(&w,seconds)?;
            if facts.published_generation!=kit.floor() || facts.checkpoint_pending || facts.retired {
                return Err(Error::Conflict);
            }
            let mut result=status(facts,None);
            result["verifiedKitFloor"]=json!(saved);
            return Ok(result);
        }
        Action::UpdateKit => {
            let mut kit = RecoveryKit::import(&c.ask(KIT, &[])?)?;
            d.check_kit(&w,&mut kit)?;
            c.save(&kit)?;
        }
        Action::Retire => d.retire(&mut w, &relay)?,
        Action::Enroll | Action::EnrollTeam | Action::Recover { .. } => return Err(Error::Invalid),
    }
    Ok(status(
        d.status(&w, seconds).map_err(|_| Error::Unknown)?,
        progress,
    ))
}

fn encode(value: &Value) -> Result<Vec<u8>> {
    serde_json::to_vec(value).map_err(|_| Error::Invalid)
}
fn serve() -> Result<()> {
    if std::env::args_os().len() != 1 {
        return Err(Error::Invalid);
    }
    let socket = UnixStream::from(io::stdin().as_fd().try_clone_to_owned().map_err(lost)?);
    let protector = ChannelProtector::new(socket.try_clone().map_err(lost)?)?;
    socket
        .set_write_timeout(Some(Duration::from_secs(5)))
        .map_err(lost)?;
    let mut c = Channel(socket);
    let bytes = c.read(REQUEST)?;
    let req = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
    let result = match run(req, &mut c, protector) {
        Ok(value) => json!({"result":value}),
        Err(Error::Throttled(seconds)) => json!({"error":"throttled","seconds":seconds}),
        Err(Error::Domain(code)) => json!({"error":"domain","code":code}),
        Err(e) => json!({"error":e.to_string().to_ascii_lowercase()}),
    };
    c.send(RESPONSE, &encode(&result)?)
}
fn main() -> std::process::ExitCode {
    if serve().is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
