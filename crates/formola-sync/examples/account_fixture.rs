//! In-process test accounts only. The relay integration harness provides both pipes.
#![forbid(unsafe_code)]
use formola_store::Workspace;
use formola_sync::{
    Error, MemoryProtector, Result,
    accounts::{Boundary, Delivery, DeviceFlow, Request, Response},
};
use serde::Serialize;
use std::{
    io::{self, BufRead, IsTerminal, Read, Write},
    process::ExitCode,
    thread::sleep,
    time::{Duration, SystemTime, UNIX_EPOCH},
};
use zeroize::Zeroizing;

#[derive(Serialize)]
struct Packet<'a> {
    path: &'static str,
    content_type: &'static str,
    credential: Option<(&'static str, &'a str)>,
    body: &'a str,
}
struct Pipe {
    lost: bool,
}
impl Boundary for Pipe {
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs())
    }
    fn post(
        &mut self,
        r: Request<'_>,
        cancel: &dyn Fn() -> bool,
    ) -> std::result::Result<Response, Delivery> {
        if cancel() {
            return Err(Delivery::CancelledBeforeSend);
        }
        let packet = Packet {
            path: r.path,
            content_type: r.content_type,
            credential: r.credential,
            body: std::str::from_utf8(r.body).map_err(|_| Delivery::NotSent)?,
        };
        let mut out = io::stdout().lock();
        serde_json::to_writer(&mut out, &packet).map_err(|_| Delivery::Indeterminate)?;
        out.write_all(b"\n")
            .and_then(|()| out.flush())
            .map_err(|_| Delivery::Indeterminate)?;
        let mut bytes = Zeroizing::new(String::new());
        io::stdin()
            .lock()
            .take(65537)
            .read_line(&mut bytes)
            .map_err(|_| Delivery::Indeterminate)?;
        if bytes.len() > 65536 || !bytes.ends_with('\n') {
            return Err(Delivery::Indeterminate);
        }
        let (status, body): (u16, String) =
            serde_json::from_str(&bytes).map_err(|_| Delivery::Indeterminate)?;
        let body = Zeroizing::new(body.into_bytes());
        if r.path == "/v1/reserve" && !self.lost && status == 200 {
            self.lost = true;
            return Err(Delivery::Indeterminate);
        }
        if body.len() > 32768 {
            return Err(Delivery::Indeterminate);
        }
        Ok(Response { status, body })
    }
}
fn require(ok: bool) -> Result<()> {
    if ok { Ok(()) } else { Err(Error::Invalid) }
}
fn run() -> Result<()> {
    require(!io::stdin().is_terminal() && !io::stdout().is_terminal())?;
    let mut hello = String::new();
    io::stdin()
        .lock()
        .take(32)
        .read_line(&mut hello)
        .map_err(|_| Error::Offline)?;
    require(hello == "account-fixture-v1\n")?;
    let dir = tempfile::tempdir().map_err(|_| Error::Storage)?;
    let mut w = Workspace::create(&dir.path().join("disposable.db"), "Synthetic W12")?;
    let c = &|| false;
    let mut flow = DeviceFlow::start(Pipe { lost: false }, 1234, c)?;
    require(
        flow.challenge().0 == "https://github.com/login/device" && flow.challenge().1 == "test",
    )?;
    sleep(Duration::from_millis(1250));
    let p = flow.poll(c)?;
    require(p.account == "234" && p.revoked)?;
    let mut hosted = flow.confirm("234", c)?;
    require(hosted.discover(c)?.is_empty())?;
    require(matches!(hosted.reserve(&w, c), Err(Error::Unknown)))?;
    let (enrollment, kit) = hosted.reserve(&w, c)?;
    require(matches!(
        hosted.recovery_info(&kit, c),
        Err(Error::Authentication)
    ))?;
    let mut d = enrollment.confirm(&mut w, &kit.export()?, Box::new(MemoryProtector::default()))?;
    let ticket = hosted.initialize(&w, &mut d, c)?;
    // This fixture must never issue a network request to the relay.
    require(matches!(
        hosted.activate(&mut w, &mut d, ticket, &|| true),
        Err(Error::Cancelled)
    ))?;
    require(matches!(
        hosted.recovery_info(&kit, c),
        Err(Error::Authentication)
    ))?;
    require(hosted.discover(c)?.is_empty())?;
    hosted.sign_out(c)
}
fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
