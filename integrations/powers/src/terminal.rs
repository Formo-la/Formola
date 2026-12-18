//! Foreground Unix controller. Connection setup never delegates terminal input.
use crate::{
    Broker, Channel, Disclosure, Error, Preview, Profile, Result, Stop, serve, transport::discovery,
};
use formola_store::Workspace;
use serde_json::Value;
use std::{
    fs,
    io::{self, BufRead, BufReader, IsTerminal, Read, Write},
    net::Shutdown,
    os::unix::{
        fs::{DirBuilderExt, MetadataExt},
        net::{UnixListener, UnixStream},
    },
    path::PathBuf,
    sync::mpsc::{self, Receiver},
    thread,
    time::Duration,
};

fn socket(profile: Profile, create: bool) -> Result<PathBuf> {
    let base = std::env::var_os("XDG_RUNTIME_DIR")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(PathBuf::from))
        .filter(|p| p.is_absolute())
        .ok_or(Error::Denied)?;
    let private = base.join(".formola-pipes");
    for path in [&base, &private] {
        if path == &private && create && !path.exists() {
            fs::DirBuilder::new().mode(0o700).create(path)?;
        }
        let info = fs::symlink_metadata(path)?;
        let forbidden = if path == &private { 0o077 } else { 0o022 };
        if !info.is_dir()
            || info.uid() != rustix::process::geteuid().as_raw()
            || info.mode() & forbidden != 0
        {
            return Err(Error::Denied);
        }
    }
    Ok(private.join(if profile == Profile::Machine {
        "agent.sock"
    } else {
        "assistant.sock"
    }))
}

// Explicit reads and writes avoid splice deadlock on interactive pipes.
fn relay(mut source: impl Read, mut destination: impl Write) -> io::Result<()> {
    let mut data = [0u8; 8192];
    loop {
        let n = source.read(&mut data)?;
        if n == 0 {
            return Ok(());
        }
        destination.write_all(&data[..n])?;
        destination.flush()?;
    }
}

/// An ungranted MCP client may only negotiate, list tools and receive denials.
fn connect(profile: Profile) -> Result<()> {
    let result = socket(profile, false).and_then(|p| Ok(UnixStream::connect(p)?));
    let Ok(mut rx) = result else {
        if profile == Profile::Assistant {
            return discovery(&mut BufReader::new(io::stdin()), &mut io::stdout());
        }
        return Err(Error::Denied);
    };
    let mut tx = rx.try_clone()?;
    thread::spawn(move || {
        let _ = relay(io::stdin().take(524289), &mut tx);
        let _ = tx.shutdown(Shutdown::Write);
    });
    let mut output = io::stdout().lock();
    relay((&mut rx).take(524289), &mut output)?;
    Ok(())
}

struct SocketGuard(PathBuf);
impl Drop for SocketGuard {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}

struct Terminal {
    commands: Receiver<String>,
    stop: Stop,
    seen: usize,
    proposal: Option<String>,
}

fn trusted_line(input: &mut impl BufRead) -> Result<String> {
    let mut text = String::new();
    input.take(256).read_line(&mut text)?;
    if !text.ends_with('\n') {
        return Err(Error::Denied);
    }
    Ok(text.trim().to_owned())
}

fn consent(preview: Preview) -> Result<Broker> {
    eprintln!(
        "Check the tool and onward recipients. The process has your OS access. Review this 15-minute grant and type ALLOW or cancel."
    );
    eprintln!("{:?}", preview.disclosure().to_string());
    if trusted_line(&mut io::stdin().lock())? != "ALLOW" {
        return Err(Error::Denied);
    }
    preview.approve(Duration::from_secs(900))
}

impl Terminal {
    fn watch(stop: Stop) -> Self {
        let (tx, commands) = mpsc::sync_channel(2);
        let signal = stop.clone();
        thread::spawn(move || {
            let mut input = io::stdin().lock();
            while let Ok(line) = trusted_line(&mut input) {
                if line.eq_ignore_ascii_case("stop") || tx.try_send(line).is_err() {
                    break;
                }
            }
            signal.revoke();
        });
        Self {
            commands,
            stop,
            seen: 0,
            proposal: None,
        }
    }
}

impl Channel for Terminal {
    fn confirm_read(&mut self, record: &Value, cancel: &dyn Fn() -> bool) -> bool {
        let nonce = uuid::Uuid::new_v4().simple().to_string();
        let challenge = &nonce[..6];
        eprintln!(
            "Disclosure request {:?}. Type {challenge} to allow once.",
            record.to_string()
        );
        while !cancel() && !self.stop.stopped() {
            match self.commands.recv_timeout(Duration::from_millis(50)) {
                Ok(line) => return line == challenge,
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(_) => return false,
            }
        }
        false
    }
    fn inspect(&mut self, b: &Broker) -> Option<String> {
        for event in &b.events()[self.seen..] {
            eprintln!("Receipt {event}")
        }
        self.seen = b.events().len();
        if let Some(proposal) = b.proposal() {
            let data = proposal.review();
            let id = data["id"].as_str()?;
            if self.proposal.as_deref() != Some(id) {
                eprintln!(
                    "Proposed local edit {:?}. Type APPLY {id} to commit this change or STOP to discard.",
                    data.to_string()
                );
                self.proposal = Some(id.into());
            }
            if self
                .commands
                .try_recv()
                .is_ok_and(|s| s == format!("APPLY {id}"))
            {
                return Some(id.into());
            }
        }
        None
    }
    fn decision(&mut self, op: &str, outcome: Result<Value>) {
        match outcome {
            Ok(_) => eprintln!("Saved locally. Operation {op}"),
            Err(e) => eprintln!("Operation {op} returned {}. Verify the receipt.", e.code()),
        }
    }
}

fn scope(
    args: &[String],
    mut mode: Option<Profile>,
) -> Result<(Profile, &str, &str, &str, Disclosure)> {
    let mut workspace = None;
    let mut issue = None;
    let mut peer = None;
    let mut fields = None;
    let mut scope = Disclosure::default();
    let mut iter = args.iter().map(String::as_str);
    while let Some(a) = iter.next() {
        match a {
            "--mode" if mode.is_none() => {
                mode = Some(match iter.next() {
                    Some("assistant") => Profile::Assistant,
                    Some("machine") => Profile::Machine,
                    _ => return Err(Error::Invalid),
                })
            }
            "--workspace" if workspace.is_none() => {
                workspace = Some(iter.next().ok_or(Error::Invalid)?)
            }
            "--issue" if issue.is_none() => issue = Some(iter.next().ok_or(Error::Invalid)?),
            "--peer" if peer.is_none() => peer = Some(iter.next().ok_or(Error::Invalid)?),
            "--fields" if fields.is_none() && scope.selection.is_none() => {
                fields = Some(iter.next().ok_or(Error::Invalid)?)
            }
            "--selection" if scope.selection.is_none() && fields.is_none() => {
                let (start, end) = iter
                    .next()
                    .and_then(|s| s.split_once(".."))
                    .ok_or(Error::Invalid)?;
                scope.selection = Some(
                    start.parse().map_err(|_| Error::Invalid)?
                        ..end.parse().map_err(|_| Error::Invalid)?,
                );
            }
            "--plan" if !scope.plan => scope.plan = true,
            "--progress" if !scope.progress => scope.progress = true,
            "--review" if !scope.review => scope.review = true,
            _ => return Err(Error::Invalid),
        }
    }
    for field in fields.unwrap_or("title").split(',') {
        match field {
            "title" => {}
            "status" => scope.status = true,
            "priority" => scope.priority = true,
            "body" => scope.body = true,
            _ => return Err(Error::Invalid),
        }
    }
    Ok((
        mode.ok_or(Error::Invalid)?,
        workspace.ok_or(Error::Invalid)?,
        issue.ok_or(Error::Invalid)?,
        peer.ok_or(Error::Invalid)?,
        scope,
    ))
}

fn supervise(args: &[String], locate: impl Fn(&str) -> Option<PathBuf>) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(Error::Denied);
    }
    let (profile, id, issue, peer, scope) = scope(args, None)?;
    crate::wire::uuid(&Value::String(id.to_string()))?;
    let mut workspace = Workspace::open(&locate(id).ok_or(Error::Absent)?, id)?;
    let preview = Preview::prepare(&mut workspace, profile, peer, issue, scope)?;
    let broker = consent(preview)?;
    let endpoint = socket(profile, true)?;
    let listener = UnixListener::bind(&endpoint)?;
    let guard = SocketGuard(endpoint);
    listener.set_nonblocking(true)?;
    let mut controller = Terminal::watch(broker.stop_handle());
    eprintln!(
        "Waiting for one local connection. Grant {} expires at Unix second {}. Type STOP to revoke.",
        broker.grant_id(),
        broker.expires_at()
    );
    while broker.active() {
        match listener.accept() {
            Ok((stream, _)) => {
                drop(listener);
                drop(guard);
                #[cfg(target_os = "linux")]
                {
                    let cred = rustix::net::sockopt::socket_peercred(&stream)
                        .map_err(|_| Error::Denied)?;
                    if cred.uid != rustix::process::geteuid() {
                        return Err(Error::Denied);
                    }
                    eprintln!(
                        "Connected local bridge PID {}. Confirm this process and its parent are the intended client.",
                        cred.pid.as_raw_nonzero()
                    );
                }
                let nonce = uuid::Uuid::new_v4().simple().to_string();
                eprintln!(
                    "Type {} to bind this channel or STOP to revoke.",
                    &nonce[..6]
                );
                while broker.active() {
                    if let Ok(line) = controller.commands.recv_timeout(Duration::from_millis(100)) {
                        if line != nonce[..6] {
                            return Err(Error::Denied);
                        }
                        return serve(&mut workspace, broker, stream, &mut controller);
                    }
                }
                return Err(Error::Denied);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                thread::sleep(Duration::from_millis(200))
            }
            Err(e) => return Err(e.into()),
        }
    }
    Err(Error::Denied)
}

fn configured(path: &str) -> Result<Value> {
    let path = PathBuf::from(path);
    if !path.is_absolute() || path.canonicalize()? != path {
        return Err(Error::Denied);
    }
    let meta = fs::symlink_metadata(&path)?;
    if !meta.is_file()
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
        || meta.len() > 16384
    {
        return Err(Error::Denied);
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(16385).read_to_end(&mut bytes)?;
    if bytes.len() > 16384 {
        return Err(Error::Limit);
    }
    formola_protocol::decode(&bytes).map_err(|_| Error::Invalid)
}

fn local_tool(
    args: &[String],
    path: &str,
    profile: Profile,
    locate: impl Fn(&str) -> Option<PathBuf>,
) -> Result<()> {
    if !io::stdin().is_terminal() || !io::stderr().is_terminal() {
        return Err(Error::Denied);
    }
    let (_, workspace, issue, peer, scope) = scope(args, Some(profile))?;
    crate::wire::uuid(&Value::String(workspace.into()))?;
    let mut w = Workspace::open(&locate(workspace).ok_or(Error::Absent)?, workspace)?;
    let local = configured(path)?;
    if profile == Profile::Plugin {
        let install: crate::process::Installation =
            serde_json::from_value(local.clone()).map_err(|_| Error::Invalid)?;
        install.check()?;
        let preview = Preview::prepare(&mut w, Profile::Plugin, &install.sha256, issue, scope)?;
        eprintln!(
            "One invocation for {peer:?}. Review publisher, license and executable {:?}.",
            local.to_string()
        );
        let grant = consent(preview)?;
        let expires = grant.expires_at();
        let terminal = Terminal::watch(grant.stop_handle());
        eprintln!(
            "Grant {} expires at Unix second {expires}. Type STOP to revoke.",
            grant.grant_id()
        );
        let suggestion = crate::process::plugin(&mut w, vec![grant], &install)?
            .pop()
            .ok_or(Error::Denied)?;
        let review = suggestion.review().ok_or(Error::Denied)?;
        let id = review["id"].as_str().ok_or(Error::Invalid)?;
        eprintln!(
            "Proposed change {:?}. Type APPLY {id} or STOP.",
            review.to_string()
        );
        while !terminal.stop.stopped()
            && std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .is_ok_and(|t| t.as_secs() < expires)
        {
            if let Ok(line) = terminal.commands.recv_timeout(Duration::from_millis(100)) {
                if line != format!("APPLY {id}") {
                    break;
                }
                suggestion.approve(&mut w, id)?;
                eprintln!("Saved locally. Operation {id}");
                return Ok(());
            }
        }
        return Err(Error::Denied);
    }
    let plan: crate::process::CommandPlan =
        serde_json::from_value(local).map_err(|_| Error::Invalid)?;
    let preview = crate::sessions::CommandPreview::prepare(w, peer, issue, scope, plan)?;
    let d = preview.disclosure();
    eprintln!("Review this 30-minute command grant and all recipients. Type ALLOW or cancel.");
    eprintln!("{:?}", d.to_string());
    if trusted_line(&mut io::stdin().lock())? != "ALLOW" {
        return Err(Error::Denied);
    }
    let mut session = preview.approve(Duration::from_secs(1800))?;
    let terminal = Terminal::watch(session.stop_handle());
    eprintln!(
        "Grant {} expires at Unix second {}. Type STOP to revoke.",
        session.grant_id(),
        session.expires_at()
    );
    let start = serde_json::json!({"grant":session.grant_id(),"issue":issue,"expected":d["snapshot"]["revision"],
        "incarnation":d["incarnation"],"op":uuid::Uuid::new_v4().to_string()});
    let id = session.start(&start, terminal)?;
    let mut phase = Value::Null;
    loop {
        let state = session.get(&id)?;
        if state["phase"] != phase {
            phase = state["phase"].clone();
            eprintln!("Session {id} {phase}")
        }
        if phase == "ended" || phase == "unknown" {
            eprintln!(
                "Check the worktree, local receipts and any independent remote activity. {state}"
            );
            return if state["exit"]["code"] == 0 && state["exit"]["channelError"].is_null() {
                Ok(())
            } else {
                Err(Error::Unavailable)
            };
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Trusted local terminal audit. No disclosure to the peer on a failed
/// or interrupted grant.
fn receipts(workspace: &str, grant: &str, locate: impl Fn(&str) -> Option<PathBuf>) -> Result<()> {
    crate::wire::uuid(&Value::String(workspace.into()))?;
    crate::wire::uuid(&Value::String(grant.into()))?;
    let store = Workspace::open(&locate(workspace).ok_or(Error::Absent)?, workspace)?;
    println!("{}", store.delegation_log(grant)?);
    Ok(())
}

/// Main-process entry point. Terminal-owned subcommands alone prompt.
/// Once it returns the CLI must exit to release the stdin reader.
pub fn run(args: &[String], locate: impl Fn(&str) -> Option<PathBuf>) -> i32 {
    let result = match args {
        [cmd, flag] if cmd == "assistant" && flag == "--stdio" => connect(Profile::Assistant),
        [cmd, flag] if cmd == "access" && flag == "--stdio" => connect(Profile::Machine),
        [cmd, op, rest @ ..] if cmd == "access" && op == "supervise" => supervise(rest, locate),
        [cmd, op, flag, path, rest @ ..]
            if cmd == "session" && op == "start" && flag == "--command-file" =>
        {
            local_tool(rest, path, Profile::Command, locate)
        }
        [cmd, op, flag, path, rest @ ..]
            if cmd == "extension" && op == "run" && flag == "--installation-file" =>
        {
            local_tool(rest, path, Profile::Plugin, locate)
        }
        [cmd, op, workspace, id, flag, grant]
            if cmd == "access"
                && op == "receipts"
                && workspace == "--workspace"
                && flag == "--grant" =>
        {
            receipts(id, grant, locate)
        }
        _ => Err(Error::Invalid),
    };
    if let Err(e) = result {
        eprintln!(
            "Access ended. Check local receipts for unresolved effects. {}",
            e.code()
        );
        i32::from(formola_protocol::exit_code(e.code()))
    } else {
        0
    }
}
