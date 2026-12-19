//! Foreground Unix controller. Connection setup never delegates terminal input.
use crate::{
    Broker, Channel, Disclosure, Error, Preview, Profile, Result, Stop, serve, transport::discovery,
};
use formola_store::Workspace;
use serde_json::Value;
use std::{
    fs,
    io::{self, BufRead, IsTerminal, Read, Seek, Write},
    net::Shutdown,
    os::unix::{
        fs::{DirBuilderExt, FileTypeExt, MetadataExt, OpenOptionsExt},
        net::{UnixListener, UnixStream},
    },
    path::{Path, PathBuf},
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
            return discovery(&mut io::stdin().lock(), &mut io::stdout().lock());
        }
        return Err(Error::Denied);
    };
    let mut tx = rx.try_clone()?;
    let limit = profile.total_limit() as u64 + 1;
    thread::spawn(move || {
        let _ = relay(io::stdin().take(limit), &mut tx);
        let _ = tx.shutdown(Shutdown::Write);
    });
    let mut output = io::stdout().lock();
    relay((&mut rx).take(limit), &mut output)?;
    Ok(())
}

// Check opened descriptors, so validation and reading refer to the same
// owner-only file. Refuse symlinks, special files and hard-linked aliases.
fn private_file(path: &Path, writable: bool) -> Result<fs::File> {
    let flags = rustix::fs::OFlags::NOFOLLOW | rustix::fs::OFlags::NONBLOCK;
    let file = fs::OpenOptions::new()
        .read(true)
        .write(writable)
        .create(writable)
        .mode(0o600)
        .custom_flags(flags.bits() as i32)
        .open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != rustix::process::geteuid().as_raw()
        || meta.mode() & 0o077 != 0
    {
        return Err(Error::Denied);
    }
    Ok(file)
}

fn socket_identity(path: &Path) -> Result<Option<String>> {
    match fs::symlink_metadata(path) {
        Ok(meta)
            if meta.file_type().is_socket()
                && meta.nlink() == 1
                && meta.uid() == rustix::process::geteuid().as_raw() =>
        {
            Ok(Some(format!("formola-v1 {} {}", meta.dev(), meta.ino())))
        }
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(None),
        _ => Err(Error::Denied),
    }
}

// The lock protects admission only. A restart can reclaim a stale socket
// created by this controller. No grant or peer identity survives a restart.
struct SocketGuard {
    path: PathBuf,
    identity: String,
    lease: fs::File,
}
impl SocketGuard {
    fn bind(path: PathBuf) -> Result<(UnixListener, Self)> {
        let lease = private_file(&path.with_extension("lease"), true)?;
        lease.try_lock().map_err(|_| Error::Denied)?;
        let mut previous = String::new();
        (&lease).take(81).read_to_string(&mut previous)?;
        if !previous.is_empty() && (previous.len() > 80 || !previous.starts_with("formola-v1 ")) {
            return Err(Error::Denied);
        }
        if let Some(old) = socket_identity(&path)? {
            if old != previous {
                return Err(Error::Denied);
            }
            fs::remove_file(&path)?;
        }
        let listener = UnixListener::bind(&path)?;
        let identity = socket_identity(&path)?.ok_or(Error::Denied)?;
        let mut guard = Self {
            path,
            identity,
            lease,
        };
        guard.lease.rewind()?;
        guard.lease.set_len(0)?;
        guard.lease.write_all(guard.identity.as_bytes())?;
        guard.lease.sync_data()?;
        Ok((listener, guard))
    }
}
impl Drop for SocketGuard {
    fn drop(&mut self) {
        if socket_identity(&self.path).is_ok_and(|id| id.as_ref() == Some(&self.identity))
            && fs::remove_file(&self.path).is_ok()
        {
            let _ = self.lease.set_len(0);
        }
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
    preview.approve(crate::broker::GRANT_DURATION)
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
    // Explicit lists describe the entire content projection. Never add an
    // unrequested title because the API's default projection contains it.
    let mut title = false;
    for field in fields.unwrap_or("title").split(',') {
        match field {
            "title" if !title => title = true,
            "status" if !scope.status => scope.status = true,
            "priority" if !scope.priority => scope.priority = true,
            "body" if !scope.body => scope.body = true,
            _ => return Err(Error::Invalid),
        }
    }
    if !title {
        return Err(Error::Invalid);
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
    let (listener, guard) = SocketGuard::bind(endpoint)?;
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
    let mut bytes = Vec::new();
    private_file(&path, false)?
        .take(16385)
        .read_to_end(&mut bytes)?;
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
    let mut session = preview.approve(crate::broker::COMMAND_DURATION)?;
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{PermissionsExt, symlink};

    #[test]
    fn lease_does_not_steal_an_endpoint_or_unlink_replacements() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("agent.sock");
        let (listener, guard) = SocketGuard::bind(path.clone()).unwrap();
        assert!(SocketGuard::bind(path.clone()).is_err());
        assert!(UnixStream::connect(&path).is_ok());
        fs::remove_file(&path).unwrap();
        fs::write(&path, b"unrelated").unwrap();
        drop(listener);
        drop(guard);
        assert!(SocketGuard::bind(path.clone()).is_err());
        assert_eq!(fs::read(path).unwrap(), b"unrelated");
    }

    #[test]
    fn unmanaged_sockets_and_aliased_configuration_are_refused() {
        let temp = tempfile::tempdir().unwrap();
        let path = temp.path().join("assistant.sock");
        let _listener = UnixListener::bind(&path).unwrap();
        assert!(SocketGuard::bind(path.clone()).is_err());
        assert!(UnixStream::connect(path).is_ok());
        let config = temp.path().join("config");
        let alias = temp.path().join("alias");
        fs::write(&config, b"{}").unwrap();
        fs::set_permissions(&config, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(private_file(&config, false).is_ok());
        symlink(&config, &alias).unwrap();
        assert!(private_file(&alias, false).is_err());
        fs::remove_file(&alias).unwrap();
        fs::hard_link(&config, &alias).unwrap();
        assert!(private_file(&alias, false).is_err());
        assert!(private_file(&config, false).is_err());
    }

    #[test]
    fn explicit_content_does_not_expand_silently() {
        let fields = |value: &str| {
            let args = [
                "--workspace",
                "ws",
                "--issue",
                "issue",
                "--peer",
                "peer",
                "--fields",
                value,
            ]
            .map(String::from);
            scope(&args, Some(Profile::Machine)).is_ok()
        };
        assert!(fields("title,status"));
        assert!(!fields("status"));
        assert!(!fields("title,status,status"));
    }
}
