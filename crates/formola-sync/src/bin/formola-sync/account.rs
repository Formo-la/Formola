//! The optional Formola account of this installation. Signing in shows which
//! encrypted workspaces it may reach. It opens none and uploads nothing.
use crate::{channel::Host, home::Request, home::Server, link::Link, now};
use formola_sync::{
    Error, Relay, Result,
    accounts::{Closure, DeviceFlow, Grant, Hosted, Service, Session, SignIn, capacity},
};
use serde_json::{Value, json};
use std::time::Duration;

fn places(all: &[Session]) -> Value {
    all.iter()
        .map(|s| json!({"id":s.id,"issued":s.issued,"expires":s.expires,"current":s.current}))
        .collect()
}
fn hosted(host: &Host, req: &Request) -> Result<Box<Hosted<Service>>> {
    match Link::reviewed(host, req.server.as_ref().ok_or(Error::Invalid)?)? {
        Link::Hosted(hosted) => Ok(hosted),
        Link::Own(_) => Err(Error::Invalid),
    }
}

/// GitHub proves who is asking. The person checks that name here before this
/// installation keeps anything.
pub fn sign_in(host: &Host, req: &Request) -> Result<Value> {
    let Some(Server::Hosted { accounts, relay }) = &req.server else {
        return Err(Error::Invalid);
    };
    let stop = || host.stopped();
    // A locked store could not keep the new sign-in. Say so before GitHub.
    let earlier = match host.account() {
        Err(Error::Paused) => return Err(Error::Paused),
        kept => kept.ok().flatten(),
    };
    let mut flow = DeviceFlow::start(Service::at(accounts)?, Relay::at(relay)?, &stop)?;
    let (url, code, expires) = flow.challenge();
    let shown = json!({"step":"code","url":url,"code":code,"expires":expires});
    let reviewed = loop {
        let wait = flow.next_poll().saturating_sub(now()?).clamp(1, 60);
        if let Err(e) = host.wait(Duration::from_secs(wait), &shown) {
            let _ = flow.cancel(&|| false);
            return Err(e);
        }
        match flow.poll(&stop) {
            Ok(p) => {
                let view = json!({"review":"account","account":p.account,"login":p.login,
                    "name":p.name,"revoked":p.revoked});
                let account = p.account.clone();
                if let Err(e) = host.confirm(&view, None) {
                    let _ = flow.cancel(&|| false);
                    return Err(e);
                }
                break account;
            }
            Err(Error::Waiting | Error::Offline | Error::Unknown) => {}
            Err(e) => return Err(e),
        }
    };
    // The place this installation had makes way before anyone else's. Someone
    // else can take the chosen one first, so this can ask again.
    let mut own = earlier.as_ref().and_then(|grant| grant.place().ok());
    let mut replaced: Option<String> = None;
    let signed = loop {
        match flow.confirm(&reviewed, replaced.as_deref(), &stop)? {
            SignIn::Done(signed) => break signed,
            SignIn::Full(kept, taken) => {
                flow = *kept;
                let own = own.take();
                if own
                    .as_ref()
                    .is_some_and(|id| taken.iter().any(|s| &s.id == id))
                {
                    replaced = own;
                    continue;
                }
                match host.choose(&json!({"places":places(&taken)})) {
                    Ok(id) => replaced = Some(id),
                    Err(e) => {
                        let _ = flow.cancel(&|| false);
                        return Err(e);
                    }
                }
            }
        }
    };
    if let Err(e) = host.keep_account(signed.grant()) {
        // A session nobody can use again should not stay open.
        let _ = signed.sign_out(&|| false);
        return Err(e);
    }
    // Neither can the one it takes the place of.
    if let Some(grant) = earlier.filter(|g| g.origins() == signed.grant().origins()) {
        let _ = Hosted::resume(Service::at(accounts)?, Relay::at(relay)?, grant)
            .and_then(|old| old.sign_out(&stop));
    }
    Ok(identity(Some(signed.grant())))
}
/// Who is signed in, from this computer alone.
pub fn known(host: &Host) -> Result<Value> {
    Ok(identity(host.account()?.as_ref()))
}
fn identity(grant: Option<&Grant>) -> Value {
    json!({"account":grant.map(|g| {
        let (accounts, relay) = g.origins();
        json!({"id":g.account(),"login":g.login(),"expires":g.expires(),
            "accounts":accounts,"relay":relay})
    })})
}
/// What the service knows about this account, asked only when someone looks.
pub fn show(host: &Host, req: &Request) -> Result<Value> {
    match hosted(host, req) {
        Ok(signed) => describe(host, signed),
        // Nobody is signed in. Say whether the service takes new workspaces.
        Err(Error::Authentication) if host.account()?.is_none() => {
            let Some(Server::Hosted { accounts, .. }) = &req.server else {
                return Err(Error::Invalid);
            };
            let mut view = identity(None);
            view["available"] = json!(open(host, accounts)?);
            Ok(view)
        }
        Err(e) => Err(e),
    }
}
/// Whether the service itself has room. The account's own limit shows in its
/// workspaces, and an interrupted setup makes way for a new one.
fn open(host: &Host, accounts: &str) -> Result<bool> {
    capacity(&mut Service::at(accounts)?, &|| host.stopped())
}
fn describe(host: &Host, mut signed: Box<Hosted<Service>>) -> Result<Value> {
    let stop = || host.stopped();
    let found = signed.discover(&stop)?;
    let sessions = signed.sessions(&stop)?;
    let available = open(host, signed.grant().origins().0)?;
    let workspaces = found
        .workspaces
        .iter()
        .map(|w| {
            json!({"handle":w.handle,"owner":w.slots.iter().any(|s| s.owner),
                "devices":w.slots.len()})
        })
        .collect();
    let invitations = found
        .invitations
        .iter()
        .map(|i| json!({"handle":i.handle,"expires":i.expires}))
        .collect();
    let mut view = identity(Some(signed.grant()));
    view["workspaces"] = workspaces;
    view["invitations"] = invitations;
    view["sessions"] = places(&sessions);
    view["available"] = json!(available);
    Ok(view)
}
pub fn revoke(host: &Host, req: &Request, id: &str) -> Result<Value> {
    let mut signed = hosted(host, req)?;
    signed.revoke(id, &|| host.stopped())?;
    describe(host, signed)
}
/// This installation forgets the session either way. Say whether the service
/// has confirmed that it ended too.
pub fn sign_out(host: &Host, req: &Request) -> Result<Value> {
    let ended = match hosted(host, req) {
        // Refusing the session says the same as ending it.
        Ok(signed) => matches!(
            signed.sign_out(&|| host.stopped()),
            Ok(()) | Err(Error::Authentication)
        ),
        Err(Error::Expired) => true,
        Err(Error::Authentication) => host.account()?.is_none(),
        Err(e) => return Err(e),
    };
    host.forget_account()?;
    Ok(json!({"signedOut":true,"confirmed":ended}))
}
/// Closing also ends this sign-in. Ask with it first, so that its end says what
/// became of a request whose answer got lost.
pub fn close(host: &Host, req: &Request) -> Result<Value> {
    let mut signed = hosted(host, req)?;
    let stop = || host.stopped();
    signed.sessions(&stop)?;
    let answer = match signed.close(&stop) {
        Err(Error::Offline | Error::Unknown) => match signed.close(&stop) {
            Err(Error::Authentication) => Closure {
                closed: true,
                owned: 0,
                copies: false,
                fresh: true,
            },
            again => again?,
        },
        answer => answer?,
    };
    if answer.closed {
        host.forget_account()?;
    }
    Ok(
        json!({"closed":answer.closed,"owned":answer.owned,"copies":answer.copies,
        "fresh":answer.fresh}),
    )
}
