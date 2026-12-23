//! Trusted command line and private process adapter. No network listener.
#![forbid(unsafe_code)]
mod evaluate;
mod registry;
mod session;
use formola_protocol as wire;
use registry::Registry;
use serde_json::{Map, Value, json};
use std::{
    env,
    io::{self, Read, Write},
    path::Path,
    process::ExitCode,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::Instant,
};

#[derive(Debug)]
struct Fault {
    code: &'static str,
    unknown: bool,
}
type Result<T> = std::result::Result<T, Fault>;
impl Fault {
    fn new(code: &'static str) -> Self {
        Self {
            code,
            unknown: false,
        }
    }
}
impl From<io::Error> for Fault {
    fn from(_: io::Error) -> Self {
        Self::new("storage")
    }
}
impl From<formola_store::Error> for Fault {
    fn from(e: formola_store::Error) -> Self {
        Self {
            code: e.code(),
            unknown: e.unknown(),
        }
    }
}
impl From<wire::Error> for Fault {
    fn from(e: wire::Error) -> Self {
        Self::new(e.code())
    }
}
fn invalid() -> Fault {
    Fault::new("invalid")
}
fn new_id() -> String {
    uuid::Uuid::new_v4().to_string()
}
fn channel_id() -> String {
    uuid::Uuid::new_v4().simple().to_string()
}

fn read_one() -> Result<Value> {
    let mut buf = Vec::new();
    io::stdin()
        .take(wire::MAX_FRAME as u64 + 1)
        .read_to_end(&mut buf)?;
    if buf.len() > wire::MAX_FRAME {
        return Err(Fault::new("limit"));
    }
    if buf.last() != Some(&b'\n') {
        return Err(invalid());
    }
    Ok(wire::decode(&buf)?)
}

fn take_option(a: &mut Vec<String>, option: &str) -> Result<Option<String>> {
    if let Some(i) = a.iter().position(|s| s == option) {
        if i + 1 >= a.len() {
            return Err(invalid());
        }
        a.remove(i);
        return Ok(Some(a.remove(i)));
    }
    Ok(None)
}
fn flag(a: &mut Vec<String>, option: &str) -> bool {
    if let Some(i) = a.iter().position(|s| s == option) {
        a.remove(i);
        true
    } else {
        false
    }
}
fn filters(args: &mut Vec<String>) -> Result<Value> {
    let mut q = Map::new();
    if flag(args, "--show-done") {
        q.insert("showDone".into(), true.into());
    }
    for (k, name) in [
        ("--status", "status"),
        ("--priority", "priority"),
        ("--assignee", "assignee"),
        ("--cycle", "cycle"),
        ("--text", "text"),
        ("--label", "label"),
        ("--view", "view"),
        ("--group-by", "groupBy"),
        ("--sort-by", "sortBy"),
        ("--limit", "limit"),
        ("--cursor", "cursor"),
    ] {
        if let Some(s) = take_option(args, k)? {
            let v = match (name, s.as_str()) {
                ("cycle" | "assignee", "none") => Value::Null,
                ("limit" | "cycle", _) => s.parse::<u32>().map_err(|_| invalid())?.into(),
                _ => s.into(),
            };
            q.insert(name.into(), v);
        }
    }
    if !args.is_empty() {
        return Err(invalid());
    }
    Ok(Value::Object(q))
}
fn one(machine: bool, mut args: Vec<String>, id: &mut Value, cancel: &AtomicBool) -> Result<Value> {
    let start = Instant::now();
    let selected = take_option(&mut args, "--workspace")?;
    let args_ref: Vec<_> = args.iter().map(String::as_str).collect();
    if args_ref.as_slice() == ["schema", "views"] {
        return serde_json::from_str(wire::VIEWS).map_err(|_| Fault::new("internal"));
    }
    if args_ref.as_slice() == ["schema"] {
        return serde_json::from_str(wire::SCHEMA).map_err(|_| Fault::new("internal"));
    }
    if args_ref.as_slice() == ["access", "capabilities"] {
        if !machine || selected.is_some() {
            return Err(invalid());
        }
        #[cfg(feature = "powers")]
        return Ok(formola_powers::capabilities());
        #[cfg(not(feature = "powers"))]
        {
            let disabled = json!({"state":"disabled","reason":"not_compiled"});
            return Ok(
                json!({"machine":disabled,"assistant":disabled,"session":disabled,
                             "plugin":disabled,"remote":disabled}),
            );
        }
    }
    if let ["workspace", "evaluate", rest @ ..] = args_ref.as_slice() {
        if selected.is_some() || !machine {
            return Err(invalid());
        }
        return evaluate::run(rest, cancel);
    }
    let registry = Registry::open()?;
    let items = args_ref.as_slice();
    match items {
        ["workspace", "create"] if selected.is_none() => {
            let data = read_one()?;
            if data.as_object().is_none_or(|x| x.len() != 1) {
                return Err(invalid());
            }
            return registry.setup("create", data["name"].as_str().ok_or_else(invalid)?);
        }
        ["workspace", "sample", "--synthetic"] if selected.is_none() => {
            return registry.setup("sample", "");
        }
        ["workspace", "remove-sample"] if machine => {
            let workspace = selected.as_deref().ok_or_else(invalid)?;
            let input = read_one()?;
            if cancel.load(Ordering::Acquire) {
                return Err(Fault::new("cancelled"));
            }
            return registry.remove_sample(workspace, &input);
        }
        ["workspace", "register", slot] if machine => {
            return registry.register(selected.as_deref().ok_or_else(invalid)?, slot);
        }
        ["workspace", "separate"] if machine => {
            return registry.separate(selected.as_deref().ok_or_else(invalid)?);
        }
        ["workspace", "select", workspace] if selected.is_none() => {
            return registry.select(workspace);
        }
        ["workspace", "list", ..] if selected.is_none() => {
            let mut opts = args[2..].to_vec();
            let cursor = take_option(&mut opts, "--cursor")?;
            let limit = take_option(&mut opts, "--limit")?
                .unwrap_or_else(|| "50".to_string())
                .parse()
                .map_err(|_| invalid())?;
            if !opts.is_empty() {
                return Err(invalid());
            }
            return registry.list(limit, cursor.as_deref());
        }
        [
            "workspace",
            kind @ ("import" | "import-archive" | "restore" | "migrate-v1"),
            path,
        ] if selected.is_none() => return registry.setup(kind, path),
        _ => {}
    }
    let packet = match items {
        [action @ ("copy-preview" | "prepare-undo" | "draft" | "kept")]
            if machine && selected.is_some() =>
        {
            let input = read_one()?;
            if cancel.load(Ordering::Acquire) {
                return Err(Fault::new("cancelled"));
            }
            return session::device(
                &mut registry.workspace(selected.as_deref())?,
                action,
                &input,
                &|| cancel.load(Ordering::Acquire),
            );
        }
        ["view", "list"] => json!({"v":2,"method":"view.list","id":id,"params":{}}),
        ["view", action @ ("put" | "run" | "count")] if machine => {
            let method = match *action {
                "put" => "view.put",
                "count" => "issue.count",
                _ => "issue.list",
            };
            json!({"v":2,"method":method,"id":id,"params":read_one()?})
        }
        ["request"] => {
            let packet = read_one()?;
            *id = packet["id"].clone();
            packet
        }
        ["issue", "get", target] => {
            let params = if formola_core::valid_id(target) {
                json!({"issue":target})
            } else {
                json!({"key":target})
            };
            json!({"v":2,"method":"issue.get","id":id,"params":params})
        }
        ["issue", "list", ..] => {
            json!({"v":2,"method":"issue.list","id":id,"params":filters(&mut args[2..].to_vec())?})
        }
        ["workspace", "export-archive", path] if selected.is_some() => {
            let mut ws = registry.workspace(selected.as_deref())?;
            ws.export_archive_cancellable(Path::new(path), &|| cancel.load(Ordering::Acquire))?;
            return Ok(json!({"workspace":ws.workspace(),"completed":true}));
        }
        ["workspace", "upgrade", path] => {
            return registry.upgrade(selected.as_deref(), Path::new(path));
        }
        ["capabilities"] | ["workspace", "verify"] | ["workspace", "backup" | "export", _] => {
            let mut ws = registry.workspace(selected.as_deref())?;
            match items {
                ["capabilities"] => return Ok(wire::capabilities(ws.capabilities()?)),
                ["workspace", "verify"] => ws.verify()?,
                ["workspace", "backup", path] => ws.backup(Path::new(path))?,
                ["workspace", "export", path] => {
                    ws.export_cancellable(Path::new(path), &|| cancel.load(Ordering::Acquire))?
                }
                _ => return Err(invalid()),
            }
            return Ok(json!({"workspace":ws.workspace(),"completed":true}));
        }
        _ => return Err(invalid()),
    };
    let req = wire::request(packet)?;
    if req.method == "cancel" {
        return Err(invalid());
    }
    let mut ws = registry.workspace(selected.as_deref())?;
    if req.method == "hello" {
        let hello = wire::hello(ws.capabilities()?, &req.params)?;
        if cancel.load(Ordering::Acquire) {
            return Err(Fault::new("cancelled"));
        }
        if start.elapsed().as_millis() >= req.timeout_ms as u128 {
            return Err(Fault::new("timeout"));
        }
        return Ok(hello);
    }
    if matches!(
        req.method.as_str(),
        "workspace.export" | "job.get" | "job.stop"
    ) {
        return Err(Fault::new("unsupported"));
    }
    session::execute(&mut ws, &req, start, || cancel.load(Ordering::Acquire))
}

fn response(id: Value, result: Result<Value>) -> (Value, u8) {
    match result {
        Ok(v) => (wire::success(id.as_str().unwrap_or("x"), v), 0),
        Err(e) => (
            wire::failure(id, e.code, e.unknown),
            wire::exit_code(e.code),
        ),
    }
}
fn serialize(output: &Value) -> (Vec<u8>, bool) {
    let mut bytes = output.to_string().into_bytes();
    let limited = bytes.len() >= wire::MAX_FRAME;
    if limited {
        bytes = wire::failure(
            output["id"].clone(),
            "limit",
            output["result"].get("op").is_some(),
        )
        .to_string()
        .into_bytes()
    }
    bytes.push(b'\n');
    (bytes, limited)
}

fn plain(out: &Value) -> String {
    if let Some(error) = out.get("error") {
        return format!(
            "{} ({}). Next step: {}.\n",
            error["code"].as_str().unwrap_or("error"),
            error["outcome"].as_str().unwrap_or("unknown"),
            error["recovery"].as_str().unwrap_or("check_status")
        );
    }
    fn row(v: &Value) -> String {
        format!(
            "{}  {}  {}\n",
            v["key"].as_str().unwrap_or(""),
            v["status"].as_str().unwrap_or(""),
            v["title"].as_str().unwrap_or("")
        )
    }
    let r = &out["result"];
    if let Some(items) = r["items"]
        .as_array()
        .filter(|a| a.first().is_none_or(|x| x["title"].is_string()))
    {
        let mut text = items.iter().map(row).collect::<String>();
        if let Some(next) = r["next"].as_str() {
            text.push_str(&format!("More results. Cursor: {next}\n"))
        } else if items.is_empty() {
            text.push_str("No results on this page.\n")
        }
        text
    } else if r["title"].is_string() {
        format!("{}{}\n", row(r), r["body"])
    } else {
        format!("{r:#}\n")
    }
}

fn main() -> ExitCode {
    let mut args = Vec::new();
    for raw in env::args_os().skip(1) {
        let Ok(arg) = raw.into_string() else {
            let _ =
                io::stdout().write_all(&serialize(&wire::failure(Value::Null, "invalid", false)).0);
            return ExitCode::from(2);
        };
        args.push(arg);
    }
    if args.is_empty() || args == ["--help"] {
        println!(
            "formola workspace create|list|select|verify|upgrade|backup|export|import|restore|remove-sample\nformola workspace register SLOT | workspace separate --workspace UUID --json\nformola workspace evaluate github|linear [--confirm DIGEST --archive ABSOLUTE_PATH] --json\nformola workspace export-archive PATH --workspace UUID | workspace import-archive PATH\nformola capabilities | issue list | issue get KEY | request | schema [views]\nformola view list|put|run|count --workspace UUID --json\nformola draft|copy-preview|prepare-undo|kept --workspace UUID --json\nformola serve --stdio\nformola access capabilities --json\nUse --json for machine output and --workspace UUID for a registered workspace."
        );
        #[cfg(all(feature = "powers", unix))]
        println!(
            "formola access supervise --mode machine|assistant --workspace UUID --issue UUID --peer NAME\nformola access|assistant --stdio\nformola access receipts --workspace UUID --grant UUID\nformola extension run --installation-file PATH | session start --command-file PATH"
        );
        return ExitCode::SUCCESS;
    }
    #[cfg(feature = "powers")]
    if !matches!(args.as_slice(), [access, capabilities, ..] if access == "access" && capabilities == "capabilities")
        && args
            .first()
            .is_some_and(|s| matches!(s.as_str(), "assistant" | "access" | "extension" | "session"))
    {
        return ExitCode::from(formola_powers::run(&args, |id| {
            Registry::open().ok()?.locate(id).ok()
        }) as u8);
    }
    if args == ["serve", "--stdio"] || args == ["serve", "--stdio", "--device-v1"] {
        return ExitCode::from(session::serve(args.len() == 3));
    }
    let machine = flag(&mut args, "--json");
    let cancel = Arc::new(AtomicBool::new(false));
    #[cfg(unix)]
    if signal_hook::flag::register(signal_hook::consts::SIGINT, cancel.clone()).is_err() {
        return ExitCode::from(7);
    }
    let mut id = Value::String(channel_id());
    let result = one(machine, args, &mut id, &cancel);
    let (out, code) = response(id, result);
    let (bytes, limited) = if machine {
        serialize(&out)
    } else {
        (plain(&out).into_bytes(), false)
    };
    if io::stdout().lock().write_all(&bytes).is_err() {
        return ExitCode::from(6);
    }
    ExitCode::from(if limited { 2 } else { code })
}
