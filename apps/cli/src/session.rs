//! One trusted workspace, one pending operation and one bounded export per pipe.
use crate::{Fault, Result, invalid, new_id, registry::Registry, response, serialize, wire};
use base64::{Engine, engine::general_purpose::STANDARD};
use formola_store::Workspace;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::File,
    io::{self, BufRead, Read, Write},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

fn hello(ws: &mut Workspace, params: &Value) -> Result<Value> {
    let mut base = ws.capabilities()?;
    let methods = base["operations"]
        .as_array_mut()
        .ok_or(Fault::new("internal"))?;
    for name in ["workspace.export", "job.get", "job.stop", "cancel"] {
        if !methods.contains(&Value::from(name)) {
            methods.push(name.into())
        }
    }
    Ok(wire::hello(base, params)?)
}

/// The CLI and the signed parent use the same trusted local operations.
/// These are never negotiated, forwarded or accepted as local/v2 methods.
pub fn device(
    ws: &mut Workspace,
    action: &str,
    input: &Value,
    cancel: &dyn Fn() -> bool,
) -> Result<Value> {
    if cancel() {
        return Err(Fault::new("cancelled"));
    }
    match action {
        "draft" => Ok(ws.edit_draft(input)?),
        "prepare-undo" => Ok(ws.prepare_undo(input)?),
        "copy-preview" => Ok(ws.copy_preview(input)?),
        "kept" => Ok(ws.kept(input)?),
        "commit" => {
            if input.as_object().is_none_or(|o| o.len() != 4) {
                return Err(invalid());
            }
            let field = |k: &str| input[k].as_str().ok_or_else(invalid);
            let issue = formola_core::IssueId::parse(field("issue")?).map_err(|_| invalid())?;
            let op = formola_core::OperationId::parse(field("op")?).map_err(|_| invalid())?;
            let generation = field("generation")?;
            if field("incarnation")? != ws.incarnation() {
                return Err(Fault::new("stale"));
            }
            // Rust alone reads and dispatches the stored intent under the
            // draft lease. Never accept a replacement patch from the caller.
            let commit = match ws.commit_pending(&issue, generation, &op, cancel) {
                Ok(commit) => commit,
                Err(e) => {
                    // Whatever the reason, a save that certainly didn't happen
                    // is text that waits again. Otherwise it would be sent
                    // later, over what its writer has done since.
                    if !e.unknown() {
                        // Clear a rejected edit only if the exact intent is
                        // still pending and no matching receipt won the race.
                        let mut rejected = input.clone();
                        rejected["v"] = 1.into();
                        rejected["action"] = "rejected".into();
                        let _ = ws.edit_draft(&rejected);
                    }
                    return Err(e.into());
                }
            };
            let mut view = commit.recovery.map_err(|e| Fault {
                code: e.code(),
                unknown: true,
            })?;
            let mut result = commit.receipt;
            result["generation"] = view["generation"].take();
            result["draft"] = view["draft"].take();
            Ok(result)
        }
        _ => Err(Fault::new("unsupported")),
    }
}

pub fn execute(
    ws: &mut Workspace,
    r: &wire::Request,
    start: Instant,
    cancel: impl Fn() -> bool,
) -> Result<Value> {
    let deadline = start + Duration::from_millis(r.timeout_ms);
    let interrupted = || cancel() || Instant::now() >= deadline;
    if interrupted() {
        return Err(Fault::new(if cancel() { "cancelled" } else { "timeout" }));
    }
    ws.call(&r.method, &r.params, &interrupted)
        .map_err(|e| timed(e.into(), Instant::now() >= deadline))
}

fn timed(fault: Fault, expired: bool) -> Fault {
    if expired && fault.code == "cancelled" && !fault.unknown {
        Fault::new("timeout")
    } else {
        fault
    }
}

struct Export {
    id: String,
    file: File,
    _dir: tempfile::TempDir,
    opened: Instant,
    touched: Instant,
    ordinal: u64,
    hash: Sha256,
    size: u64,
}
impl Export {
    fn read(&mut self) -> Result<Value> {
        let mut buffer = vec![0; 128 * 1024];
        let mut size = 0;
        while size < buffer.len() {
            let n = self.file.read(&mut buffer[size..])?;
            if n == 0 {
                break;
            }
            size += n;
        }
        let ordinal = self.ordinal.to_string();
        self.ordinal += 1;
        self.touched = Instant::now();
        let done = size < buffer.len();
        self.hash.update(&buffer[..size]);
        self.size += size as u64;
        let mut page = json!({"job":self.id,"ordinal":ordinal,"data":STANDARD.encode(&buffer[..size]),
             "done":done,"phase":if done{"complete"}else{"streaming"}});
        if done {
            page["integrity"] = json!({"sha256":hex::encode(self.hash.clone().finalize()),"bytes":self.size.to_string()});
        }
        Ok(page)
    }
}

struct Session {
    ws: Option<Workspace>,
    export: Option<Export>,
}
impl Session {
    fn expire(&mut self) {
        if self.export.as_ref().is_some_and(|e| {
            e.opened.elapsed() >= Duration::from_secs(600)
                || e.touched.elapsed() >= Duration::from_secs(30)
        }) {
            self.export = None
        }
    }
    fn call(&mut self, p: &Pending) -> Result<Value> {
        let timeout = match &p.req {
            Request::Local(req) => req.timeout_ms,
            Request::Device { .. } => wire::MAX_TIMEOUT_MS,
        };
        let cancelled = || p.cancel.load(Ordering::Acquire);
        let expired = || p.started.elapsed() >= Duration::from_millis(timeout);
        if expired() {
            return Err(Fault::new("timeout"));
        }
        if cancelled() {
            return Err(Fault::new("cancelled"));
        }
        let req = match &p.req {
            Request::Local(req) => req,
            Request::Device { action, input } => {
                let ws = self.ws.as_mut().ok_or(Fault::new("incompatible"))?;
                return device(ws, action, input, &|| expired() || cancelled())
                    .map_err(|e| timed(e, expired()));
            }
        };
        let v = &req.params;
        if self.ws.is_none() {
            if req.method != "hello" {
                return Err(Fault::new("incompatible"));
            }
            let id = v["workspace"].as_str().ok_or_else(invalid)?;
            let mut ws = Registry::open()?.workspace(Some(id))?;
            let hello = hello(&mut ws, v)?;
            if expired() {
                return Err(Fault::new("timeout"));
            }
            if cancelled() {
                return Err(Fault::new("cancelled"));
            }
            self.ws = Some(ws);
            return Ok(hello);
        }
        let ws = self.ws.as_mut().ok_or(Fault::new("incompatible"))?;
        match req.method.as_str() {
            "hello" => Err(Fault::new("incompatible")),
            "workspace.export" => {
                if self.export.is_some() {
                    return Err(Fault::new("busy"));
                }
                let mut builder = tempfile::Builder::new();
                #[cfg(unix)]
                {
                    use std::os::unix::fs::PermissionsExt;
                    builder.permissions(std::fs::Permissions::from_mode(0o700));
                }
                let dir = builder.tempdir()?;
                let path = dir.path().join("snapshot");
                ws.export_cancellable(&path, &|| expired() || cancelled())
                    .map_err(|e| timed(e.into(), expired()))?;
                if expired() {
                    return Err(Fault::new("timeout"));
                }
                if cancelled() {
                    return Err(Fault::new("cancelled"));
                }
                let file = File::open(&path)?;
                #[cfg(unix)]
                std::fs::remove_file(path)?;
                let id = new_id();
                self.export = Some(Export {
                    id: id.clone(),
                    file,
                    _dir: dir,
                    opened: p.started,
                    touched: Instant::now(),
                    ordinal: 0,
                    size: 0,
                    hash: Sha256::new(),
                });
                Ok(json!({"job":id,"phase":"ready"}))
            }
            "job.get" | "job.stop" => {
                let job = self
                    .export
                    .as_mut()
                    .filter(|e| v["job"] == e.id)
                    .ok_or(Fault::new("absent"))?;
                if req.method == "job.stop" {
                    self.export = None;
                    return Ok(json!({"job":v["job"],"phase":"cancelled"}));
                }
                if v.get("ordinal").is_some_and(|ordinal| {
                    ordinal.as_str() != Some(job.ordinal.to_string().as_str())
                }) {
                    return Err(Fault::new("cursor_reset"));
                }
                let page = job.read();
                if expired() || cancelled() {
                    // The file cursor may already have advanced. Never return
                    // a later ordinal as though the discarded page was sent.
                    self.export = None;
                    return Err(Fault::new(if expired() { "timeout" } else { "cancelled" }));
                }
                if !page.as_ref().is_ok_and(|value| value["done"] != true) {
                    self.export = None
                }
                page
            }
            _ => execute(ws, req, p.started, cancelled),
        }
    }
}

enum Request {
    Local(wire::Request),
    Device { action: String, input: Value },
}
impl Request {
    fn parse(mut packet: Value, device_enabled: bool) -> Result<Self> {
        if packet.get("v").is_some() || packet.get("device").is_none() {
            return Ok(Self::Local(wire::request(packet)?));
        }
        if !device_enabled {
            return Err(Fault::new("denied"));
        }
        if packet["device"].as_u64() != Some(1) {
            return Err(Fault::new("incompatible"));
        }
        if packet.as_object().is_none_or(|o| o.len() != 4)
            || !wire::valid_id(&packet["id"])
            || !packet["input"].is_object()
        {
            return Err(invalid());
        }
        let action = packet["action"].as_str().ok_or_else(invalid)?.to_owned();
        Ok(Self::Device {
            action,
            input: packet["input"].take(),
        })
    }
}
struct Pending {
    id: Value,
    req: Request,
    cancel: Arc<AtomicBool>,
    started: Instant,
}
type Active = Arc<Mutex<Option<(Value, Arc<AtomicBool>)>>>;
enum Incoming {
    Call(Pending),
    Bad(Value, Fault, bool),
}
fn read_input(tx: mpsc::SyncSender<Incoming>, active: Active, device_enabled: bool) {
    let input = io::stdin();
    let mut reader = input.lock();
    let mut seen = HashSet::new();
    loop {
        let mut bytes = vec![];
        match reader
            .by_ref()
            .take(wire::MAX_FRAME as u64 + 1)
            .read_until(b'\n', &mut bytes)
        {
            Ok(0) | Err(_) => break,
            _ => {}
        }
        if bytes.len() > wire::MAX_FRAME || bytes.last() != Some(&b'\n') {
            let code = if bytes.len() > wire::MAX_FRAME {
                "limit"
            } else {
                "invalid"
            };
            let _ = tx.send(Incoming::Bad(Value::Null, Fault::new(code), true));
            break;
        }
        let started = Instant::now();
        let packet = match wire::decode(&bytes) {
            Ok(v) => v,
            Err(e) => {
                let _ = tx.send(Incoming::Bad(Value::Null, e.into(), true));
                break;
            }
        };
        let first = seen.is_empty();
        let id = packet["id"].clone();
        if seen.len() >= 65536
            || (wire::valid_id(&id) && !seen.insert(id.as_str().unwrap_or_default().to_owned()))
        {
            let _ = tx.send(Incoming::Bad(id, invalid(), true));
            break;
        }
        let req = match Request::parse(packet, device_enabled) {
            Ok(r) => r,
            Err(e) => {
                if tx.send(Incoming::Bad(id, e, false)).is_err() {
                    break;
                }
                continue;
            }
        };
        if first && !matches!(&req, Request::Local(r) if r.method == "hello") {
            let _ = tx.send(Incoming::Bad(id, Fault::new("incompatible"), true));
            break;
        }
        let Ok(mut guard) = active.lock() else { break };
        if let Request::Local(req) = &req
            && req.method == "cancel"
        {
            if let Some((name, flag)) = guard.as_ref()
                && req.params["requestId"] == *name
            {
                flag.store(true, Ordering::Release)
            }
            continue;
        }
        if guard.is_some() {
            drop(guard);
            let _ = tx.send(Incoming::Bad(id, Fault::new("busy"), true));
            break;
        }
        let cancel = Arc::new(AtomicBool::new(false));
        *guard = Some((id.clone(), cancel.clone()));
        drop(guard);
        if tx
            .send(Incoming::Call(Pending {
                id,
                req,
                cancel,
                started,
            }))
            .is_err()
        {
            break;
        }
    }
}

/// One thread reads the cancellation lane, one owns SQLite and one drains responses.
/// Backpressure cannot hold a transaction. An unresponsive parent loses its session.
pub fn serve(device_enabled: bool) -> u8 {
    let active: Active = Arc::default();
    let (tx, rx) = mpsc::sync_channel(1);
    let reader = active.clone();
    thread::spawn(move || read_input(tx, reader, device_enabled));
    let (out, receive) = mpsc::sync_channel::<Vec<u8>>(0);
    let (ack, ack_rx) = mpsc::sync_channel(0);
    thread::spawn(move || {
        let mut stdout = io::stdout().lock();
        for data in receive {
            if stdout
                .write_all(&data)
                .and_then(|()| stdout.flush())
                .is_err()
                || ack.send(()).is_err()
            {
                break;
            }
        }
    });
    let mut session = Session {
        ws: None,
        export: None,
    };
    loop {
        session.expire();
        let incoming = if let Some(job) = &session.export {
            let deadline =
                (job.opened + Duration::from_secs(600)).min(job.touched + Duration::from_secs(30));
            match rx.recv_timeout(deadline.saturating_duration_since(Instant::now())) {
                Ok(x) => x,
                Err(mpsc::RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        } else {
            match rx.recv() {
                Ok(x) => x,
                Err(_) => break,
            }
        };
        let (id, result, close) = match incoming {
            Incoming::Bad(id, fatal, close) => (id, Err(fatal), close),
            Incoming::Call(p) => {
                let result = session.call(&p);
                let Ok(mut guard) = active.lock() else {
                    return 7;
                };
                *guard = None;
                (p.id, result, false)
            }
        };
        let (frame, code) = response(id, result);
        if out.send(serialize(&frame).0).is_err()
            || ack_rx.recv_timeout(Duration::from_secs(5)).is_err()
        {
            return 6;
        }
        if close || session.ws.is_none() {
            return code;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn text_waits_again_after_any_save_that_certainly_did_not_happen() {
        let dir = tempfile::tempdir().unwrap();
        let mut ws = Workspace::create(&dir.path().join("db"), "Core").unwrap();
        let go = || false;
        let (issue, op) = (new_id(), new_id());
        let first = json!({"issue":issue,"op":new_id(),"incarnation":ws.incarnation(),
            "fields":{"title":"Initial"}});
        ws.execute("issue.create", &first, &go).unwrap();
        let key = json!({"incarnation":ws.incarnation(),"issue":issue});
        let draft = |ws: &mut Workspace, action: &str, mut input: Value| {
            input["v"] = json!(1);
            input["action"] = json!(action);
            for name in ["incarnation", "issue"] {
                input[name] = key[name].clone();
            }
            device(ws, "draft", &input, &go).unwrap()
        };
        let typed = json!({"generation":null,"over":"Initial","field":"title","text":"Mine",
            "composing":false,"editedAt":"0"});
        let typed = draft(&mut ws, "input", typed);
        let save = json!({"generation":typed["generation"],"field":"title","trigger":"blur",
            "now":"1","op":op});
        let sent = draft(&mut ws, "submit", save);
        assert_eq!(sent["draft"]["pending"]["op"], op);
        // Stopped after the first look and before anything is written.
        let looks = Cell::new(0);
        let stop = || looks.replace(looks.get() + 1) > 0;
        let commit = json!({"issue":issue,"incarnation":ws.incarnation(),"op":op,
            "generation":sent["generation"]});
        let e = device(&mut ws, "commit", &commit, &stop).unwrap_err();
        assert_eq!((e.code, e.unknown), ("cancelled", false));
        let left = draft(&mut ws, "read", json!({}))["draft"].take();
        assert_eq!(left["pending"], Value::Null);
        assert_eq!(left["unsaved"], json!(["title"]));
        assert_eq!(left["title"], "Mine");
    }
}
