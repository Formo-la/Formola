//! The service a workspace talks to: the person's own server, or Formola's
//! relay with the account that is signed in on this computer.
use crate::{channel::Host, home::Request, home::Server};
use formola_store::Workspace;
use formola_sync::{
    Device, Error, Relay, Result,
    accounts::{Hosted, Service},
};

pub enum Link {
    Own(Relay),
    Hosted(Box<Hosted<Service>>),
}
impl Link {
    /// Exactly what this workspace pinned when it was set up. A session for
    /// another service or account, or a request that names one, is refused
    /// before anything is sent.
    pub fn of(host: &Host, req: &Request, w: &Workspace, d: &mut Device) -> Result<Self> {
        if req.server.is_some() {
            return Err(Error::Invalid);
        }
        Self::kept(host, w, d)
    }
    pub fn kept(host: &Host, w: &Workspace, d: &mut Device) -> Result<Self> {
        let relay = d.relay(w)?;
        let Some(account) = d.account(w)? else {
            return Ok(Self::Own(relay));
        };
        match Self::signed_in(host, relay)? {
            Self::Hosted(h) if h.grant().account() != account => Err(Error::Authentication),
            link => Ok(link),
        }
    }
    /// The service a person just reviewed, for something new.
    pub fn reviewed(host: &Host, server: &Server) -> Result<Self> {
        match server {
            Server::Own(origin) => Ok(Self::Own(Relay::at(origin)?)),
            Server::Hosted { accounts, relay } => {
                let link = Self::signed_in(host, Relay::at(relay)?)?;
                match &link {
                    Self::Hosted(h) if h.grant().origins().0 == accounts => Ok(link),
                    _ => Err(Error::Authentication),
                }
            }
        }
    }
    fn signed_in(host: &Host, relay: Relay) -> Result<Self> {
        let grant = host.account()?.ok_or(Error::Authentication)?;
        let service = Service::at(grant.origins().0)?;
        Hosted::resume(service, relay, grant).map(|h| Self::Hosted(Box::new(h)))
    }
    pub fn mail(&mut self) -> formola_sync::Mail<'_> {
        match self {
            Self::Own(r) => formola_sync::Mail::Independent(r),
            Self::Hosted(h) => formola_sync::Mail::Hosted(h),
        }
    }
    pub fn relay(&self) -> Result<&Relay> {
        match self {
            Self::Own(relay) => Ok(relay),
            Self::Hosted(hosted) => hosted.relay(),
        }
    }
}
