//! Two devices, two people looking at them, and one workspace that moves.
use crate::{channel::Host, group::Group, home::Request, link::Link};
use formola_sync::{
    ChannelProtector, Error, Invitation, Mailbox, Pairing, Relay, Result,
    accounts::{Hosted, Service},
};
use serde_json::{Value, json};
use std::time::{Duration, Instant};

/// How long a joining device waits until its owner lets it in, a little longer
/// than the owner's device keeps trying. Once the other side has closed the
/// channel, the server needs only a moment to say what that meant.
const ADMISSION: Duration = Duration::from_secs(11 * 60);
const NOTICE: Duration = Duration::from_secs(8);
/// How long the next change to the group leaves a new device to get its copy,
/// which goes with that change. It asks every five seconds at least.
pub const ARRIVAL: Duration = Duration::from_secs(8);
type Cancel<'a> = &'a dyn Fn() -> bool;

/// One open invitation, wherever its messages are left.
trait Line {
    fn relay(&self) -> Result<&Relay>;
    fn advance(&mut self, p: &mut Pairing, cancel: Cancel<'_>) -> Result<()>;
    /// Give the place back. It expires by itself if this cannot be sent.
    fn end(&mut self, p: Pairing) -> Result<()>;
    /// Whether the other side closed this channel before its time was up.
    fn closed(&mut self, p: &mut Pairing, cancel: Cancel<'_>) -> bool {
        p.remaining() > Duration::from_secs(5) && self.advance(p, cancel) == Err(Error::Revoked)
    }
}
struct Own<'a>(&'a Relay, Option<Mailbox<'a>>);
impl Line for Own<'_> {
    fn relay(&self) -> Result<&Relay> {
        Ok(self.0)
    }
    fn advance(&mut self, p: &mut Pairing, cancel: Cancel<'_>) -> Result<()> {
        if cancel() {
            return Err(Error::Cancelled);
        }
        self.1.as_mut().ok_or(Error::Cancelled)?.advance(p)
    }
    fn end(&mut self, _: Pairing) -> Result<()> {
        self.1.take().map_or(Ok(()), Mailbox::abort)
    }
}
impl Line for Hosted<Service> {
    fn relay(&self) -> Result<&Relay> {
        Hosted::relay(self)
    }
    fn advance(&mut self, p: &mut Pairing, cancel: Cancel<'_>) -> Result<()> {
        self.advance_pairing(p, cancel)
    }
    fn end(&mut self, p: Pairing) -> Result<()> {
        self.abort_pairing(p, &|| false)
    }
}

/// Look often while the other side is answering and rarely once it is not.
/// Every look costs the workspace a little of its daily allowance.
#[derive(Default)]
struct Pace(u32);
impl Pace {
    fn next(&mut self, error: Error) -> Result<Duration> {
        let wait = match self.0 {
            0..=4 => 1,
            5..=14 => 2,
            _ => 5,
        };
        self.0 += 1;
        match error {
            Error::Waiting | Error::Offline | Error::Unknown => Ok(Duration::from_secs(wait)),
            Error::Throttled(n) if n <= 60 => Ok(Duration::from_secs(n.max(wait))),
            other => Err(other),
        }
    }
}
/// Exchange messages until `done`.
fn pump(
    host: &Host,
    line: &mut dyn Line,
    p: &mut Pairing,
    view: &dyn Fn(u64) -> Value,
    done: &dyn Fn(&Pairing) -> Result<bool>,
) -> Result<()> {
    let mut pace = Pace::default();
    while !done(p)? {
        match line.advance(p, &|| host.stopped()) {
            Ok(()) => pace = Pace::default(),
            Err(e) => host.wait(pace.next(e)?, &view(p.remaining().as_secs()))?,
        }
    }
    Ok(())
}
fn comparable(p: &Pairing) -> Result<bool> {
    match p.compare() {
        Ok(_) => Ok(true),
        Err(Error::Review) => Ok(false),
        Err(e) => Err(e),
    }
}
/// Show the six words and who and what they are for. Only a person can say
/// that both screens agree.
fn compare(host: &Host, p: &mut Pairing) -> Result<()> {
    let c = p.compare()?;
    host.confirm(
        &json!({"review":"words","words":c.words,"label":c.label,"person":c.person,
            "name":c.name,"workspace":c.workspace,"origin":c.origin,"handle":c.handle,
            "seconds":p.remaining().as_secs()}),
        Some(p.remaining()),
    )?;
    p.confirm(&c.words)
}

/// Bring one device in, for this person or for someone new.
pub fn invite(
    group: &mut Group<'_>,
    link: &mut Link,
    (person, name, recipient): (Option<&str>, &str, Option<&str>),
) -> Result<()> {
    group.settle(link.relay()?)?;
    let mut p = group.d.invite(&group.w, person, name)?;
    match link {
        Link::Own(_) if recipient.is_some() => Err(Error::Invalid),
        Link::Own(relay) => {
            let mail = group.d.mailbox(&group.w, relay, &mut p)?;
            admit(group, &mut Own(relay, Some(mail)), p)
        }
        Link::Hosted(hosted) => {
            let host = group.host;
            let mine = hosted.grant().account().to_owned();
            let who = recipient.unwrap_or(&mine);
            let p = hosted
                .invite(&group.w, &mut group.d, who, p, &|| host.stopped())
                .map_err(|e| match e {
                    // The relay has just let this owner in, so the service can
                    // only mean the code of whoever is invited.
                    Error::Revoked if recipient.is_some() => Error::Recipient,
                    other => other,
                })?;
            admit(group, &mut **hosted, p)
        }
    }
}
fn admit(group: &mut Group<'_>, line: &mut dyn Line, mut p: Pairing) -> Result<()> {
    let done = welcome(group, line, &mut p).and_then(|()| {
        group.host.step(&json!({"step":"adding"}))?;
        let done = group.cut(line.relay()?, p.admission()?.into(), false);
        group.unless_stopped(line.relay()?, done)
    });
    // A prepared admission is finished by a later run, and the other device is
    // still waiting for it. Otherwise nothing was added, so make room.
    if done.is_err() && group.status().is_ok_and(|s| !s.checkpoint_pending) {
        let _ = line.end(p);
    }
    done
}
fn welcome(group: &mut Group<'_>, line: &mut dyn Line, p: &mut Pairing) -> Result<()> {
    let host = group.host;
    let (invitation, code) = (p.invitation()?, p.code());
    pump(
        host,
        line,
        p,
        &|left| json!({"step":"invited","invitation":invitation,"code":code,"seconds":left}),
        &|p| Ok(p.arrived()),
    )?;
    // Both people confirm one exact position. Take it now rather than when
    // the invitation was made, so edits in between do not spoil it.
    for last in [false, false, true] {
        let relay = line.relay()?;
        group.patiently(|g| g.settle(relay))?;
        match group.d.refresh(&group.w, p) {
            Err(Error::Conflict) if !last => {}
            other => {
                other?;
                break;
            }
        }
    }
    pump(
        host,
        line,
        p,
        &|left| json!({"step":"arrived","seconds":left}),
        &comparable,
    )?;
    compare(host, p)?;
    pump(
        host,
        line,
        p,
        &|left| json!({"step":"answered","seconds":left}),
        &|p| Ok(p.agreed()),
    )
}

/// Come into someone's workspace, or into one's own from another computer.
/// Leaves a complete store in the chosen slot and its identity in the reply.
pub fn join(
    host: &Host,
    req: &Request,
    (vacant, invitation, label): (&str, &str, &str),
    slot: ChannelProtector,
) -> Result<Value> {
    let path = req.vacant("join", vacant)?;
    let routed = formola_sync::AccessLink::matches(invitation);
    if routed || formola_sync::PrivateInvite::matches(invitation) {
        let mut link = Link::reviewed(host, req.server.as_ref().ok_or(Error::Invalid)?)?;
        let invite = if routed {
            host.pending()?
                .ok_or(Error::Expired)?
                .collect(invitation, &mut link.mail(), &|| host.stopped())?
        } else {
            read(host, invitation)?
        };
        let relay = link.relay()?;
        if relay.origin() != invite.origin() {
            return Err(Error::Invalid);
        }
        host.confirm(&json!({"review":"admission","workspace":invite.workspace(),"title":invite.title(),"name":invite.name(),"origin":invite.origin()}),None)?;
        let claim = invite.claim()?;
        let joiner = invite.join(account(&link))?;
        return install(host, relay, joiner, path, slot, Some(&claim));
    }
    let invitation = Invitation::read(invitation)?;
    let server = req.server.as_ref().ok_or(Error::Invalid)?;
    let link = Link::reviewed(host, server)?;
    // A copied invitation names its server. The person reviewed that one.
    if invitation
        .origin
        .as_ref()
        .is_some_and(|o| link.relay().is_ok_and(|r| r.origin() != o))
    {
        return Err(Error::Invalid);
    }
    let handle = invitation.handle.as_deref();
    match link {
        Link::Own(relay) => {
            relay.verify()?;
            let mut p = Pairing::join(&invitation.code, &relay, None)?;
            p.name_device(label)?;
            let mail = p.mailbox_join(&relay, handle)?;
            enter(host, &mut Own(&relay, Some(mail)), p, path, slot)
        }
        Link::Hosted(mut hosted) => {
            let reference = Pairing::reference(&invitation.code)?;
            let stop = || host.stopped();
            let mut p = hosted.pair(handle, &reference, &invitation.code, &stop)?;
            p.name_device(label)?;
            enter(host, &mut *hosted, p, path, slot)
        }
    }
}
fn enter(
    host: &Host,
    line: &mut dyn Line,
    mut p: Pairing,
    path: std::path::PathBuf,
    slot: ChannelProtector,
) -> Result<Value> {
    let waiting = |left: u64| json!({"step":"answered","seconds":left});
    let met = pump(
        host,
        line,
        &mut p,
        &|left| json!({"step":"greeting","seconds":left}),
        &comparable,
    )
    .and_then(|()| compare(host, &mut p))
    .and_then(|()| pump(host, line, &mut p, &waiting, &|p| Ok(p.agreed())));
    // Adding this device closes the channel, and so does a no. Only the
    // server's own answer to this device tells the two apart.
    let start = Instant::now();
    let mut closed = match met {
        Ok(()) => None,
        Err(Error::Revoked | Error::Expired) if p.answered() => Some(start),
        Err(e) => {
            let _ = line.end(p);
            return Err(e);
        }
    };
    let mut joiner = p.finish()?;
    let mut pace = Pace::default();
    let stop = || host.stopped();
    while let Err(mut e) = joiner.fetch(line.relay()?, &stop) {
        // From the moment its owner let this device in, the server says to
        // wait, and sending the copy may take long. Before that it knows
        // nothing of this device.
        if e == Error::Revoked {
            if closed.is_none() && line.closed(&mut p, &stop) {
                closed = Some(Instant::now());
            }
            if start.elapsed() >= ADMISSION || closed.is_some_and(|t| t.elapsed() >= NOTICE) {
                return Err(e);
            }
            e = Error::Waiting;
        }
        host.wait(pace.next(e)?, &json!({"step":"admitting"}))?;
    }
    install(host, line.relay()?, joiner, path, slot, None)
}
fn install(
    host: &Host,
    relay: &Relay,
    joiner: formola_sync::Joiner,
    path: std::path::PathBuf,
    slot: ChannelProtector,
    claim: Option<&[u8]>,
) -> Result<Value> {
    host.step(&json!({"step":"opening"}))?;
    let mut identity = Value::Null;
    let (device, workspace) = joiner.install(
        &path,
        relay,
        |state| {
            identity = host.named(state)?;
            if let Some(claim) = claim {
                host.claim(claim)?;
            }
            Ok(Box::new(slot))
        },
        &|| host.stopped(),
    )?;
    if claim.is_some() {
        host.save_pending(None)?;
    }
    let mut group = Group::new(host, workspace, device);
    let status = group.done(None)?;
    Ok(json!({"joined":identity,"status":status}))
}

fn account(link: &Link) -> Option<&str> {
    match link {
        Link::Hosted(h) => Some(h.grant().account()),
        Link::Own(_) => None,
    }
}
pub fn request(host: &Host, req: &Request, label: &str, replace: bool) -> Result<Value> {
    use formola_sync::PendingRequest;
    let mut link = req
        .server
        .as_ref()
        .map(|server| Link::reviewed(host, server))
        .transpose()?;
    let account = link.as_ref().and_then(account);
    let pending = match host.pending() {
        Ok(Some(pending)) if !replace => {
            pending.for_account(account)?;
            pending
        }
        Ok(_) | Err(Error::Expired) => {
            let fresh = PendingRequest::create(label, account)?;
            host.save_pending(Some(&fresh))?;
            fresh
        }
        Err(e) => return Err(e),
    };
    let address = pending.address()?;
    if let Some(Link::Hosted(h)) = &mut link {
        h.request(&pending, &|| host.stopped())?;
    }
    Ok(json!({"link":address.link()?,"expires":address.expires(),"label":address.label()}))
}
pub fn read(host: &Host, text: &str) -> Result<formola_sync::PrivateInvite> {
    let pending = host.pending()?.ok_or(Error::Expired)?;
    if pending.hosted() {
        let grant = host.account()?.ok_or(Error::Authentication)?;
        if grant.expires() <= crate::now()? {
            return Err(Error::Authentication);
        }
        pending.for_account(Some(grant.account()))?;
    }
    pending.open(text)
}

pub fn approve(
    group: &mut Group<'_>,
    link: &mut Link,
    text: &str,
    person: Option<&str>,
    name: &str,
) -> Result<()> {
    let request = formola_sync::DeviceRequest::read(text)?;
    let label = request.label().to_owned();
    grant(group, link, &label, name, |group, link| {
        let host = group.host;
        match link {
            Link::Own(_) => group.d.approve(&group.w, request, person, name),
            Link::Hosted(h) => h.approve(&group.w, &mut group.d, request, person, name, &|| {
                host.stopped()
            }),
        }
    })
}
fn grant(
    group: &mut Group<'_>,
    link: &mut Link,
    label: &str,
    name: &str,
    admit: impl FnOnce(&mut Group<'_>, &mut Link) -> Result<formola_sync::Admission>,
) -> Result<()> {
    let host = group.host;
    let title = group.w.state()?.name().to_owned();
    host.confirm(
        &json!({"review":"admission","workspace":group.w.workspace(),"title":title,
        "name":name,"label":label,"origin":link.relay()?.origin()}),
        None,
    )?;
    group.settle(link.relay()?)?;
    let admission = admit(group, link)?;
    host.step(&json!({"step":"adding"}))?;
    let done = group.cut(link.relay()?, admission.into(), false);
    group.unless_stopped(link.relay()?, done)
}

pub fn refresh(group: &mut Group<'_>, link: &mut Link, approve: bool) -> Result<()> {
    let host = group.host;
    let stop = || host.stopped();
    let request = group
        .d
        .refresh_offer(&mut group.w, &mut link.mail(), &stop)?;
    if approve {
        let request = request.ok_or(Error::Waiting)?;
        let (label, name) = (request.label().to_owned(), request.name().to_owned());
        grant(group, link, &label, &name, |g, l| {
            request.approve(&mut g.d, &g.w, &mut l.mail(), &stop)
        })?;
        group
            .d
            .refresh_offer(&mut group.w, &mut link.mail(), &stop)?;
    }
    Ok(())
}
pub fn apply(host: &Host, req: &Request, text: &str, label: &str, replace: bool) -> Result<Value> {
    let mut link = Link::reviewed(host, req.server.as_ref().ok_or(Error::Invalid)?)?;
    let mut mail = link.mail();
    let pending = match host.pending() {
        Ok(Some(existing)) if !replace => existing,
        Ok(_) | Err(Error::Expired) => {
            let pending = formola_sync::PendingRequest::begin(text, label, &mail)?;
            host.save_pending(Some(&pending))?;
            pending
        }
        Err(e) => return Err(e),
    };
    pending.apply(text, &mut mail, &|| host.stopped())
}
pub fn pending(host: &Host, cancel: bool) -> Result<Value> {
    let pending = match host.pending() {
        Ok(None) | Err(Error::Expired) => return Ok(json!({})),
        Ok(Some(p)) => p,
        Err(e) => return Err(e),
    };
    if pending.hosted() {
        let now = crate::now()?;
        if host
            .account()?
            .is_none_or(|g| g.expires() <= now || pending.for_account(Some(g.account())).is_err())
        {
            return Ok(json!({}));
        }
    }
    let view = pending.pending()?;
    if cancel && view.get("invitation").is_some() {
        host.save_pending(None)?;
        return Ok(json!({}));
    }
    Ok(view)
}
