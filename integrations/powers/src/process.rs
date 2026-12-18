//! Supervise reviewed local tools. Process groups control lifetime and do
//! not sandbox an executable. The embedding host owns trust in Git and OS access.
use crate::{Broker, Channel, Error, Profile, Result, Stop, broker::now, serve, wire};
use formola_store::Workspace;
use rustix::process::{Pid, Signal, WaitIdOptions, kill_process_group, waitid};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{Read, Write},
    net::Shutdown,
    os::{
        fd::OwnedFd,
        unix::{fs::MetadataExt, net::UnixStream, process::CommandExt},
    },
    path::{Path, PathBuf},
    process::{Child, Command, ExitStatus, Stdio},
    sync::atomic::{AtomicUsize, Ordering},
    thread,
    time::Duration,
};

/// Install records are supplied by a trusted host. Validate publisher and
/// license evidence out of band before approving a digest. No discovery.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Installation {
    pub path: PathBuf,
    pub sha256: String,
    pub publisher: String,
    pub license: String,
    pub version: String,
    pub major: u8,
    pub operations: Vec<String>,
}

impl Installation {
    pub fn check(&self) -> Result<()> {
        if self.major != 1
            || self.operations != ["plugin.propose"]
            || [&self.publisher, &self.license, &self.version]
                .iter()
                .any(|s| s.trim().is_empty() || s.len() > 256 || s.chars().any(char::is_control))
        {
            return Err(Error::Denied);
        }
        executable(&self.path, &self.sha256)
    }
}

fn executable(path: &Path, digest: &str) -> Result<()> {
    if !path.is_absolute() || path.canonicalize()? != path {
        return Err(Error::Denied);
    }
    if !path.symlink_metadata()?.is_file() {
        return Err(Error::Denied);
    }
    let file = File::open(path)?;
    let meta = file.metadata()?;
    if !meta.is_file()
        || meta.mode() & 0o6022 != 0
        || meta.mode() & 0o111 == 0
        || meta.len() > 512 * 1024 * 1024
    {
        return Err(Error::Denied);
    }
    let mut hasher = Sha256::new();
    let mut bytes = [0u8; 16384];
    let mut bounded = file.take(meta.len() + 1);
    loop {
        let read = bounded.read(&mut bytes)?;
        if read == 0 {
            break;
        }
        hasher.update(&bytes[..read]);
    }
    if wire::hex(&hasher.finalize()) != digest {
        return Err(Error::Denied);
    }
    Ok(())
}

// The host must open unrelated descriptors atomically with CLOEXEC. Refuse
// inherited exceptions before launching Git or a reviewed tool. This does
// not sandbox a same-account process or control races with a hostile host.
#[cfg(target_os = "linux")]
fn check_descriptors() -> Result<()> {
    for entry in std::fs::read_dir("/proc/self/fdinfo")? {
        let entry = entry?;
        let n = entry
            .file_name()
            .to_str()
            .and_then(|s| s.parse::<u32>().ok())
            .ok_or(Error::Denied)?;
        if n <= 2 {
            continue;
        }
        let info = match File::open(entry.path()) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => continue,
            Err(e) => return Err(e.into()),
        };
        let mut prefix = String::new();
        info.take(256).read_to_string(&mut prefix)?;
        let flags = prefix
            .lines()
            .find_map(|line| line.strip_prefix("flags:"))
            .and_then(|s| u32::from_str_radix(s.trim(), 8).ok())
            .ok_or(Error::Denied)?;
        if flags & rustix::fs::OFlags::CLOEXEC.bits() == 0 {
            return Err(Error::Denied);
        }
    }
    Ok(())
}

struct Group {
    child: Child,
    pid: Pid,
    reaped: bool,
}
impl Group {
    fn launch(path: &Path, dir: &Path, args: &[String]) -> Result<(Self, UnixStream, UnixStream)> {
        let (pipe, child) = UnixStream::pair()?;
        let (err, child_err) = UnixStream::pair()?;
        let input = Stdio::from(OwnedFd::from(child.try_clone()?));
        let output = Stdio::from(OwnedFd::from(child));
        let stderr = Stdio::from(OwnedFd::from(child_err));
        #[cfg(target_os = "linux")]
        check_descriptors()?;
        let child = Command::new(path)
            .current_dir(dir)
            .env_clear()
            .args(args)
            .process_group(0)
            .stdin(input)
            .stdout(output)
            .stderr(stderr)
            .spawn()?;
        let pid = Pid::from_child(&child);
        let mut g = Self {
            child,
            pid,
            reaped: false,
        };
        if g.pid == Pid::INIT {
            g.child.kill()?;
            g.reaped = true;
            g.child.wait()?;
            return Err(Error::Denied);
        }
        Ok((g, pipe, err))
    }
    fn exited(&self) -> Result<bool> {
        let flags = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
        waitid(rustix::process::WaitId::Pid(self.pid), flags)
            .map(|s| s.is_some())
            .map_err(|_| Error::Unavailable)
    }
    /// Keep the leader waitable until all signals have been sent so the
    /// numeric PID cannot be reassigned after reaping.
    fn end(&mut self) -> Result<ExitStatus> {
        if self.reaped || self.pid == Pid::INIT {
            return Err(Error::Denied);
        }
        if !self.exited()? {
            let _ = kill_process_group(self.pid, Signal::TERM);
            let deadline = now() + Duration::from_secs(2);
            while !self.exited()? && now() < deadline {
                thread::sleep(Duration::from_millis(20));
            }
        }
        let _ = kill_process_group(self.pid, Signal::KILL);
        self.reaped = true;
        Ok(self.child.wait()?)
    }
}
impl Drop for Group {
    fn drop(&mut self) {
        if !self.reaped {
            let _ = self.end();
        }
    }
}

fn drain(mut stream: UnixStream, cap: usize, stop: Stop) -> Result<usize> {
    let mut bytes = [0u8; 4096];
    let mut used = 0;
    loop {
        let read = stream.read(&mut bytes)?;
        if read == 0 {
            return Ok(used);
        }
        used += read;
        if used > cap {
            stop.revoke();
            return Err(Error::Limit);
        }
    }
}

/// Exact worktree and command facts reviewed by the human before launch.
#[derive(serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CommandPlan {
    pub repository: PathBuf,
    pub base: String,
    pub destination: PathBuf,
    pub branch: String,
    pub executable: PathBuf,
    pub digest: String,
    /// Literal arguments. Only complete `{id}` and `{branch}` slots are replaced.
    pub args: Vec<String>,
    pub plain: bool,
}

fn git(repo: &Path, args: &[&str]) -> Command {
    let mut c = Command::new("/usr/bin/git");
    c.current_dir(repo)
        .env_clear()
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "core.hooksPath=/dev/null",
            "-c",
            "protocol.allow=never",
            "-c",
            "core.fsmonitor=false",
        ])
        .args(args)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::null());
    c
}

fn run_git(command: Command) -> Result<bool> {
    Ok(run_git_status(command)?.success())
}
fn run_git_status(mut command: Command) -> Result<ExitStatus> {
    #[cfg(target_os = "linux")]
    check_descriptors()?;
    let child = command.process_group(0).spawn()?;
    let mut group = Group {
        pid: Pid::from_child(&child),
        child,
        reaped: false,
    };
    let until = now() + Duration::from_secs(5);
    while !group.exited()? {
        if now() >= until {
            return Err(Error::Timeout);
        }
        thread::sleep(Duration::from_millis(20));
    }
    group.end()
}

impl CommandPlan {
    fn worktree(&self, broker: &Broker) -> Result<()> {
        let key = broker.snapshot()["key"]
            .as_str()
            .ok_or(Error::Invalid)?
            .to_ascii_lowercase();
        let prefix = format!("agent/{key}");
        if (self.branch != prefix && !self.branch.starts_with(&format!("{prefix}-")))
            || self.branch.len() > 60
            || !self
                .branch
                .bytes()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || b"-/".contains(&c))
            || !self.repository.is_absolute()
            || !self.destination.is_absolute()
            || self.destination.try_exists()?
            || !matches!(self.base.len(), 40 | 64)
            || !self.base.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(Error::Invalid);
        }
        let target = self.destination.to_str().ok_or(Error::Invalid)?;
        let local = format!("refs/heads/{}", self.branch);
        let remote = format!("refs/remotes/origin/{}", self.branch);
        if !run_git(git(&self.repository, &["check-ref-format", &local]))?
            || run_git_status(git(&self.repository, &["show-ref", "--exists", &remote]))?.code()
                != Some(2)
            || !run_git(git(
                &self.repository,
                &["cat-file", "-e", &format!("{}^{{commit}}", self.base)],
            ))?
            || !broker.active()
        {
            return Err(Error::Denied);
        }
        if !run_git(git(
            &self.repository,
            &[
                "worktree",
                "add",
                "-b",
                &self.branch,
                "--",
                target,
                &self.base,
            ],
        ))? {
            return Err(Error::Conflict);
        }
        Ok(())
    }
}

/// A process exit is distinct from either local or external verification.
pub struct Exit {
    pub code: Option<i32>,
    pub log_bytes_discarded: usize,
    pub channel: Result<()>,
    pub detached_processes_possible: bool,
}

/// Invoke after approval of the command, digest, repository, head, worktree,
/// exact arguments, recipients and grant. The fresh worktree is left for review.
/// Diagnostics are counted and discarded, including on an overrun.
pub fn command(
    w: &mut Workspace,
    mut b: Broker,
    plan: &CommandPlan,
    controller: &mut impl Channel,
) -> Result<Exit> {
    if b.profile() != Profile::Command
        || plan.args.len() > 64
        || plan.args.iter().any(|a| a.len() > 4096)
    {
        return Err(Error::Denied);
    }
    b.unchanged(w, &|| !b.active())?;
    executable(&plan.executable, &plan.digest)?;
    let id = b.snapshot()["issue"].as_str().ok_or(Error::Invalid)?;
    let args: Vec<String> = plan
        .args
        .iter()
        .map(|s| match s.as_str() {
            "{id}" => id.to_owned(),
            "{branch}" => plan.branch.clone(),
            _ => s.clone(),
        })
        .collect();
    plan.worktree(&b)?;
    b.bind_worktree(&plan.branch, &plan.base);
    executable(&plan.executable, &plan.digest)?;
    b.unchanged(w, &|| !b.active())?;
    if !b.active() {
        return Err(Error::Denied);
    }
    let (mut group, mut io, err) = Group::launch(&plan.executable, &plan.destination, &args)?;
    let interrupt = io.try_clone()?;
    let stderr = err.try_clone()?;
    let stop = b.stop_handle();
    let deadline = b.deadline();
    thread::scope(|threads| {
        let log = threads.spawn(|| drain(err, 262144, stop.clone()));
        let watch = threads.spawn(|| {
            while now() < deadline && !stop.stopped() && group.exited() == Ok(false) {
                thread::sleep(Duration::from_millis(50));
            }
            stop.revoke();
            let _ = interrupt.shutdown(Shutdown::Both);
            let _ = stderr.shutdown(Shutdown::Both);
            group.end()
        });
        controller.launched();
        let stdout = AtomicUsize::new(0);
        let channel = if plan.plain {
            (|| {
                io.set_write_timeout(Some(Duration::from_secs(5)))?;
                let mut input = serde_json::to_vec(b.snapshot()).map_err(|_| Error::Invalid)?;
                input.push(b'\n');
                b.unchanged(w, &|| !b.active())?;
                if !b.active() {
                    return Err(Error::Denied);
                }
                io.write_all(&input)?;
                io.shutdown(Shutdown::Write)?;
                stdout.store(drain(io, 262144, stop.clone())?, Ordering::Relaxed);
                Ok(())
            })()
        } else {
            serve(w, b, io, controller)
        };
        if channel.is_err() {
            stop.revoke()
        }
        let status = watch.join().map_err(|_| Error::Unavailable)??;
        let diagnostics = log.join().map_err(|_| Error::Unavailable)??;
        Ok(Exit {
            code: status.code(),
            log_bytes_discarded: diagnostics + stdout.load(Ordering::Relaxed),
            channel,
            detached_processes_possible: true,
        })
    })
}

fn packet(pipe: &mut UnixStream, v: &Value) -> Result<()> {
    let mut data = v.to_string().into_bytes();
    data.push(b'\n');
    if data.len() > 262144 {
        return Err(Error::Limit);
    }
    pipe.write_all(&data)?;
    Ok(())
}

/// Keep the suggested edit inert. Bind it to the original authority and
/// recheck the target at separate, explicit per-edit approval.
pub struct SuggestedChange {
    broker: Broker,
}
impl SuggestedChange {
    pub fn review(&self) -> Option<Value> {
        self.broker.proposal().map(|p| p.review())
    }
    pub fn approve(mut self, w: &mut Workspace, id: &str) -> Result<Value> {
        self.broker.approve_proposal(w, id)
    }
}

/// One reviewed plugin invocation. The caller supplies distinct per-target
/// approvals and retains Stop handles for immediate revocation on uninstall.
pub fn plugin(
    w: &mut Workspace,
    mut grants: Vec<Broker>,
    install: &Installation,
) -> Result<Vec<SuggestedChange>> {
    if !(1..=10).contains(&grants.len()) {
        return Err(Error::Limit);
    }
    let mut items = Vec::new();
    for b in &grants {
        b.unchanged(w, &|| !b.active())?;
        if b.profile() != Profile::Plugin
            || b.peer() != install.sha256
            || items
                .iter()
                .any(|i: &Value| i["issue"] == b.snapshot()["issue"])
        {
            return Err(Error::Denied);
        }
        items.push(b.snapshot().clone());
    }
    let dir = tempfile::tempdir()?;
    install.check()?;
    if !grants.iter().all(Broker::active) {
        return Err(Error::Denied);
    }
    let (mut group, mut pipe, err) = Group::launch(&install.path, dir.path(), &[])?;
    let until = now() + Duration::from_secs(5);
    let kill_pipe = pipe.try_clone()?;
    let kill_err = err.try_clone()?;
    let stop = grants[0].stop_handle();
    let answer = thread::scope(|threads| {
        let log = threads.spawn(|| drain(err, 16384, stop.clone()));
        let control = threads.spawn(|| {
            while now() < until && grants.iter().all(Broker::active) && group.exited() == Ok(false)
            {
                thread::sleep(Duration::from_millis(20));
            }
            if group.exited() != Ok(true) || now() >= until || !grants.iter().all(Broker::active) {
                stop.revoke();
                let _ = kill_pipe.shutdown(Shutdown::Both);
            }
            let status = group.end();
            if !matches!(&status,Ok(s) if s.success()) {
                stop.revoke()
            }
            let _ = kill_err.shutdown(Shutdown::Read);
            status
        });
        let data = (|| {
            pipe.set_read_timeout(Some(Duration::from_secs(5)))?;
            pipe.set_write_timeout(Some(Duration::from_secs(5)))?;
            let hi = json!({"v":1,"method":"plugin.hello"});
            packet(&mut pipe, &hi)?;
            let mut reader = std::io::BufReader::new(pipe.try_clone()?);
            if crate::transport::frame(&mut reader, 262144)?.map(|x| x.0) != Some(hi) {
                return Err(Error::Incompatible);
            }
            for b in &grants {
                b.unchanged(w, &|| !b.active())?;
            }
            if !grants.iter().all(Broker::active) {
                return Err(Error::Denied);
            }
            packet(
                &mut pipe,
                &json!({"v":1,"method":"plugin.selection","items":items}),
            )?;
            pipe.shutdown(Shutdown::Write)?;
            let (reply, _) = crate::transport::frame(&mut reader, 262144)?.ok_or(Error::Invalid)?;
            if crate::transport::frame(&mut reader, 262144)?.is_some() {
                return Err(Error::Invalid);
            }
            Ok(reply)
        })();
        if data.is_err() {
            stop.revoke()
        }
        let status = control.join().map_err(|_| Error::Unavailable)??;
        log.join().map_err(|_| Error::Unavailable)??;
        if !status.success() || stop.stopped() {
            return Err(Error::Denied);
        }
        data
    })?;
    if !wire::fields(&answer, &["v", "method", "items"], &[])
        || answer["method"] != "plugin.propose"
        || answer["v"] != 1
    {
        return Err(Error::Invalid);
    }
    let edits = answer["items"].as_array().ok_or(Error::Invalid)?;
    if edits.is_empty() || edits.len() > grants.len() {
        return Err(Error::Limit);
    }
    let mut proposals = Vec::new();
    for edit in edits {
        if !wire::fields(edit, &["issue", "expected", "patch"], &[]) {
            return Err(Error::Invalid);
        }
        let index = grants
            .iter()
            .position(|g| g.snapshot()["issue"] == edit["issue"])
            .ok_or(Error::Denied)?;
        let mut broker = grants.swap_remove(index);
        let proposed = json!({"expected":edit["expected"],"patch":edit["patch"]});
        wire::patch(&proposed)?;
        broker.suggest(w, &proposed, &|| false)?;
        proposals.push(SuggestedChange { broker });
    }
    Ok(proposals)
}
