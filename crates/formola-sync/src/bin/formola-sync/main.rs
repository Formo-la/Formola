//! One foreground request on inherited, unnamed stdin. No service endpoint,
//! subprocess, key file, command arguments or environment-based configuration.
#![forbid(unsafe_code)]
mod account;
mod channel;
mod group;
mod home;
mod link;
mod pair;

use channel::Host;
use formola_store::Workspace;
use formola_sync::{ChannelProtector, Error, Invitation, RecoveryKit, Relay, Result};
use group::Group;
use home::{Action, Request, Server};
use link::Link;
use serde_json::{Value, json};
use std::{
    io,
    os::{fd::AsFd, unix::net::UnixStream},
    time::{SystemTime, UNIX_EPOCH},
};

fn now() -> Result<u64> {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|t| t.as_secs())
        .map_err(|_| Error::Invalid)
}

/// Read one finalized copy into an unused slot, as a new workspace of the person
/// who holds its key. The original group is neither joined nor changed.
fn recover(host: &Host, req: &Request, vacant: &str) -> Result<Value> {
    let path = req.vacant("recovery", vacant)?;
    let kit = RecoveryKit::import(&host.kit(false)?)?;
    let relay = kit.relay()?;
    host.step(
        &json!({"step":"kit","handle":kit.handle(),"origin":relay.origin(),
        "generation":kit.floor()}),
    )?;
    let stop = || host.stopped();
    // The kit pins its server. The account opens only a copy on that service.
    // Everything else needs a code from whoever runs the server.
    let view = match &req.server {
        Some(server @ Server::Hosted { relay: at, .. }) if at == relay.origin() => {
            let Link::Hosted(mut signed) = Link::reviewed(host, server)? else {
                return Err(Error::Invalid);
            };
            let generation = signed.recovery_info(&kit, &stop)?;
            kit.inspect(&signed.retrieve(&kit, generation, &stop)?)?
        }
        Some(Server::Own(_)) => return Err(Error::Invalid),
        _ => kit.retrieve_view(&relay, &host.ticket()?, &stop)?,
    };
    host.confirm(
        &json!({"review":"recovery","generation":view.generation,"seconds":view.seconds,
            "name":view.name(),"gap":view.gap,"handle":kit.handle(),"includesTail":false}),
        None,
    )?;
    let checked = view
        .fork(&path, |state| host.named(state).map(drop))?
        .verify();
    if let Err(e) = checked {
        // The app registers whatever this slot holds.
        Workspace::discard(&path)?;
        return Err(e.into());
    }
    Ok(json!({"recovered":true}))
}

fn run(req: &Request, host: &Host, slot: ChannelProtector) -> Result<Value> {
    // Runs without a workspace first. None of them can reach a protected slot
    // except a join, which writes one the app reserves for its new identity.
    match &req.action {
        Action::Check => {
            req.only("setup")?;
            let relay = Relay::at(req.own()?.ok_or(Error::Invalid)?)?;
            relay.verify()?;
            let team = relay.require_team().is_ok();
            return Ok(json!({"origin":relay.origin(),"team":team}));
        }
        Action::Apply {
            invitation,
            label,
            replace,
        } => {
            req.only("setup")?;
            return pair::apply(host, req, invitation, label, *replace);
        }
        Action::PendingInvite | Action::CancelInvite => {
            req.only("setup")?;
            return pair::pending(host, matches!(req.action, Action::CancelInvite));
        }
        Action::RequestDevice { label, replace } => {
            req.only("setup")?;
            return pair::request(host, req, label, *replace);
        }
        Action::Read { invitation } => {
            req.only("setup")?;
            if formola_sync::AccessLink::matches(invitation) {
                return Ok(formola_sync::AccessLink::read(invitation)?.destination());
            }
            if formola_sync::PrivateInvite::matches(invitation) {
                let read = pair::read(host, invitation)?;
                return Ok(
                    json!({"origin":read.origin(),"handle":read.handle(),"title":read.title(),"name":read.name()}),
                );
            }
            let read = Invitation::read(invitation)?;
            return Ok(json!({"origin":read.origin,"handle":read.handle}));
        }
        Action::Join {
            slot: vacant,
            invitation,
            label,
        } => return pair::join(host, req, (vacant, invitation, label), slot),
        Action::Recover { slot: vacant } => return recover(host, req, vacant),
        Action::SignIn
        | Action::Account { .. }
        | Action::RevokeSession { .. }
        | Action::EndSession
        | Action::CloseAccount => {
            req.only("account")?;
            return match &req.action {
                Action::SignIn => account::sign_in(host, req),
                Action::RevokeSession { id } => account::revoke(host, req, id),
                Action::EndSession => account::sign_out(host, req),
                Action::CloseAccount => account::close(host, req),
                Action::Account { ask: true } => account::show(host, req),
                _ => account::known(host),
            };
        }
        _ => {}
    }
    let w = req.workspace()?;
    if let Action::Enroll { label, team, again } = &req.action {
        let mut link = Link::reviewed(host, req.server.as_ref().ok_or(Error::Invalid)?)?;
        return Group::enroll(host, &mut link, w, slot, (label, *team, *again))?.done(None);
    }
    let mut group = Group::open(host, w, slot)?;
    match &req.action {
        // Local facts and local switches. No connection and no account.
        Action::Status => {}
        Action::Pause { value } => group.d.pause(&mut group.w, *value)?,
        Action::SignOut => {
            let mut relay = group.d.relay(&group.w)?;
            group.d.sign_out(&mut group.w, &mut relay)?;
        }
        Action::ConfirmRecipients { generation, head } => {
            group
                .d
                .confirm_recipients(&mut group.w, *generation, *head)?;
        }
        Action::CheckKit => return group.check_kit(),
        Action::UpdateKit => group.update_kit()?,
        action => {
            let mut link = group.link(req)?;
            match action {
                Action::Activate => group.activate(&mut link)?,
                Action::Offer { person, name } => {
                    group
                        .d
                        .start_offer(&mut group.w, &link.mail(), person.as_deref(), name)?;
                    pair::refresh(&mut group, &mut link, false)?;
                }
                Action::RefreshOffer | Action::ReviewOffer => {
                    pair::refresh(&mut group, &mut link, matches!(action, Action::ReviewOffer))?
                }
                Action::CloseOffer => {
                    group
                        .d
                        .close_offer(&mut group.w, &mut link.mail(), &|| host.stopped())?
                }
                Action::Approve {
                    request,
                    person,
                    name,
                } => pair::approve(&mut group, &mut link, request, person.as_deref(), name)?,
                Action::Invite {
                    person,
                    name,
                    recipient,
                } => pair::invite(
                    &mut group,
                    &mut link,
                    (person.as_deref(), name, recipient.as_deref()),
                )?,
                Action::Relink => group.d.relink(&mut group.w, link.relay()?)?,
                Action::Sync { once } => {
                    let progress = group.sync(link.relay()?, *once)?;
                    return group.done(Some((&progress, &mut link)));
                }
                Action::Adopt { generation } => group.adopt_reviewed(link.relay()?, *generation)?,
                Action::Finish => {
                    group.finish(link.relay()?)?;
                    if group
                        .status()?
                        .offer
                        .as_ref()
                        .is_some_and(|o| o.awaiting_delivery())
                    {
                        pair::refresh(&mut group, &mut link, false)?;
                    }
                }
                Action::Remove { devices, rotate } => {
                    group.remove(link.relay()?, devices, *rotate)?;
                }
                Action::RotateKit => group.rotate(link.relay()?)?,
                Action::Retire => group.retire(link.relay()?)?,
                _ => return Err(Error::Invalid),
            }
        }
    }
    group.done(None)
}

fn serve() -> Result<()> {
    if std::env::args_os().len() != 1 {
        return Err(Error::Invalid);
    }
    let copy = |socket: &UnixStream| socket.try_clone().map_err(|_| Error::Unknown);
    let socket = UnixStream::from(
        io::stdin()
            .as_fd()
            .try_clone_to_owned()
            .map_err(|_| Error::Unknown)?,
    );
    let slot = ChannelProtector::new(copy(&socket)?)?;
    let host = Host::new(socket);
    let bytes = host.request()?;
    let request = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid);
    let result = match request.and_then(|req| run(&req, &host, slot)) {
        Ok(value) => json!({"result":value}),
        Err(Error::Throttled(seconds)) => json!({"error":"throttled","seconds":seconds}),
        Err(Error::Domain(code)) => json!({"error":"domain","code":code}),
        Err(e) => json!({"error":e.to_string().to_ascii_lowercase()}),
    };
    host.respond(&result)
}
fn main() -> std::process::ExitCode {
    if serve().is_ok() {
        std::process::ExitCode::SUCCESS
    } else {
        std::process::ExitCode::FAILURE
    }
}
