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
    #[serde(skip_serializing_if = "Option::is_none")]
    authorization: Option<&'a str>,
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
        self.request(r, None, cancel)
    }
    fn invite(
        &mut self,
        r: Request<'_>,
        auth: &str,
        cancel: &dyn Fn() -> bool,
    ) -> std::result::Result<Response, Delivery> {
        if r.path != "/v1/invite" {
            return Err(Delivery::NotSent);
        }
        self.request(r, Some(auth), cancel)
    }
}
impl Pipe {
    fn request(
        &mut self,
        r: Request<'_>,
        authorization: Option<&str>,
        cancel: &dyn Fn() -> bool,
    ) -> std::result::Result<Response, Delivery> {
        if cancel() {
            return Err(Delivery::CancelledBeforeSend);
        }
        let packet = Packet {
            path: r.path,
            content_type: r.content_type,
            credential: r.credential,
            authorization,
            body: std::str::from_utf8(r.body).map_err(|_| Delivery::NotSent)?,
        };
        let mut out = io::stdout().lock();
        serde_json::to_writer(&mut out, &packet).map_err(|_| Delivery::Indeterminate)?;
        out.write_all(b"\n")
            .and_then(|()| out.flush())
            .map_err(|_| Delivery::Indeterminate)?;
        let limit = if r.path == "/v1/receive" {
            24 * 33 * 1024
        } else {
            32768
        };
        let mut bytes = Zeroizing::new(String::new());
        io::stdin()
            .lock()
            .take((2 * limit + 1) as u64)
            .read_line(&mut bytes)
            .map_err(|_| Delivery::Indeterminate)?;
        if bytes.len() > 2 * limit || !bytes.ends_with('\n') {
            return Err(Delivery::Indeterminate);
        }
        let (status, body): (u16, String) =
            serde_json::from_str(&bytes).map_err(|_| Delivery::Indeterminate)?;
        let body = Zeroizing::new(body.into_bytes());
        if r.path == "/v1/reserve" && !self.lost && status == 200 {
            self.lost = true;
            return Err(Delivery::Indeterminate);
        }
        if body.len() > limit {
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
    let pairing = hello.starts_with("account-v3 ");
    let port = hello
        .strip_prefix(if pairing {
            "account-v3 "
        } else {
            "account-v2 "
        })
        .and_then(|s| s.strip_suffix('\n'))
        .and_then(|s| s.parse::<u16>().ok())
        .filter(|p| *p >= 1024)
        .ok_or(Error::Invalid)?;
    let dir = tempfile::tempdir().map_err(|_| Error::Storage)?;
    let mut w = Workspace::create(&dir.path().join("disposable.db"), "Synthetic W12")?;
    let c = &|| false;
    let issue = uuid::Uuid::new_v4().to_string();
    let canary = "checkpoint sky orchard";
    w.call("issue.create",&serde_json::json!({"incarnation":w.incarnation(),"op":uuid::Uuid::new_v4().to_string(),"issue":issue,"fields":{"title":canary}}),c)?;
    let mut flow = DeviceFlow::start(Pipe { lost: false }, port, c)?;
    require(
        flow.challenge().0 == "https://github.com/login/device" && flow.challenge().1 == "test",
    )?;
    sleep(Duration::from_millis(1250));
    let p = flow.poll(c)?;
    require(p.account == "234" && p.revoked)?;
    let mut hosted = flow.confirm("234", c)?;
    require(hosted.discover(c)?.is_empty())?;
    require(matches!(hosted.reserve(&w, c), Err(Error::Unknown)))?;
    let (enrollment, mut kit) = hosted.reserve(&w, c)?;
    require(matches!(
        hosted.recovery_info(&kit, c),
        Err(Error::Authentication)
    ))?;
    let mut d = enrollment.confirm(&mut w, &kit.export()?, Box::new(MemoryProtector::default()))?;
    let ticket = hosted.initialize(&w, &mut d, c)?;
    // A cancelled attempt must not reach the loopback relay.
    require(matches!(
        hosted.activate(&mut w, &mut d, ticket, &|| true),
        Err(Error::Cancelled)
    ))?;
    require(matches!(
        hosted.recovery_info(&kit, c),
        Err(Error::Authentication)
    ))?;
    require(hosted.discover(c)?.is_empty())?;
    let fresh = hosted.initialize(&w, &mut d, c)?;
    kit.advance(&hosted.activate(&mut w, &mut d, fresh, c)?)?;
    let linked = hosted.discover(c)?;
    require(
        linked.len() == 1
            && linked[0].handle == kit.handle()
            && linked[0].slots.len() == 1
            && linked[0].slots[0].owner,
    )?;
    let g = hosted.recovery_info(&kit, c)?;
    require(g == 1 && kit.floor() == g)?;
    require(matches!(
        hosted.retrieve(&kit, g, &|| true),
        Err(Error::Cancelled)
    ))?;
    require(matches!(
        kit.retrieve(hosted.relay()?, g, &"00".repeat(32), c),
        Err(Error::Authentication)
    ))?;
    let bytes = hosted.retrieve(&kit, g, c)?;
    let recovered = kit.inspect(&bytes)?;
    require(recovered.generation == g && !recovered.gap)?;
    let mut fork = recovered.fork(&dir.path().join("fork.db"))?;
    require(fork.workspace() != w.workspace() && fork.sync_record()?.1.is_empty())?;
    require(fork.query("issue.get", &serde_json::json!({"issue":issue}), c)?["title"] == canary)?;
    if pairing {
        // Second device, same verified account and person. Stop after mutual
        // TLS confirmation to test cancellation before any membership effect.
        let person = w.person().to_owned();
        let recipient = hosted.account().to_owned();
        let invitation = d.invite(&w, Some(&person), "Second device")?;
        let code = invitation.code();
        let reference = formola_sync::Pairing::reference(&code)?;
        let mut owner = hosted.invite(&w, &mut d, &recipient, invitation, c)?;
        let mut guest = hosted.pair(&kit.handle(), &reference, &code, c)?;
        for _ in 0..2 {
            hosted.advance_pairing(&mut guest, c)?;
            hosted.advance_pairing(&mut owner, c)?;
        }
        hosted.advance_pairing(&mut guest, c)?;
        let left = owner.compare()?;
        let right = guest.compare()?;
        require(
            left.person == person
                && right.person == person
                && left.member_alias == right.member_alias
                && left.member_alias == left.owner_alias,
        )?;
        owner.confirm(&right.words)?;
        hosted.advance_pairing(&mut owner, c)?;
        hosted.advance_pairing(&mut guest, c)?;
        guest.confirm(&left.words)?;
        hosted.advance_pairing(&mut guest, c)?;
        hosted.advance_pairing(&mut owner, c)?;
        owner.admission()?;
        hosted.abort_pairing(guest, c)?;
        require(d.status(&w, 10)?.members.len() == 1)?;
    }
    hosted.sign_out(c)
}
fn main() -> ExitCode {
    if run().is_ok() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
