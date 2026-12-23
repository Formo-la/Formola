//! Account JSON mailbox. Only Pairing can produce the TLS bytes we forward.
use super::*;
use crate::{Hash, Id, pairing::Post};

pub(crate) struct Binding {
    session: Hash,
    pub alias: Id,
    transcript: Vec<Hash>,
}
impl Binding {
    pub fn new(session: &str, alias: Id) -> Self {
        Self {
            session: hash(session.as_bytes()),
            alias,
            transcript: vec![],
        }
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Invitation {
    alias: String,
    expires: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Packet {
    seq: usize,
    payload: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Messages {
    messages: Vec<Packet>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sent {
    seq: usize,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Ended {
    ended: bool,
}

/// The service returns the whole transcript every time. Hold it to every
/// position already seen, so it can neither rewrite nor shorten the past.
struct Directory<'a, B> {
    hosted: &'a mut Hosted<B>,
    reference: String,
    transcript: &'a mut Vec<Hash>,
    cancel: Cancel<'a>,
}
impl<B: Boundary> Post for Directory<'_, B> {
    fn put(&mut self, index: usize, flight: &[u8]) -> Result<()> {
        let sent: Sent = self.hosted.call(
            "/v1/send",
            json!({"ref":self.reference,"seq":index,"payload":hex::encode(flight)}),
            self.cancel,
        )?;
        check(index == sent.seq && index == self.transcript.len())?;
        self.transcript.push(hash(flight));
        Ok(())
    }
    fn get(&mut self, index: usize) -> Result<Vec<u8>> {
        check(index == self.transcript.len())?;
        let body = json!({"ref":self.reference});
        let reply: Messages = self.hosted.call("/v1/receive", body, self.cancel)?;
        if reply.messages.len() > 24 {
            return Err(Error::Limit);
        }
        check(reply.messages.len() >= index)?;
        let mut next = None;
        for (i, packet) in reply.messages.into_iter().enumerate() {
            let raw = packet.payload.as_bytes();
            check(
                packet.seq == i
                    && (2..=32768).contains(&raw.len())
                    && !raw.iter().any(u8::is_ascii_uppercase),
            )?;
            let bytes = hex::decode(raw).map_err(|_| Error::Invalid)?;
            if let Some(old) = self.transcript.get(i) {
                check(*old == hash(&bytes))?;
            } else if i == index {
                next = Some(bytes);
            }
        }
        let bytes = next.ok_or(Error::Waiting)?;
        self.transcript.push(hash(&bytes));
        Ok(bytes)
    }
}

impl<B: Boundary> Hosted<B> {
    /// Open a one-use account mailbox for an invitation from Device::invite.
    /// The recipient is their verified account identifier, separate from a person ID.
    pub fn invite(
        &mut self,
        w: &Workspace,
        d: &mut Device,
        recipient: &str,
        mut invitation: Pairing,
        cancel: Cancel<'_>,
    ) -> Result<Pairing> {
        unhex::<16>(recipient)?;
        invitation.live()?;
        let offer = invitation.offer.as_ref().ok_or(Error::Invalid)?;
        check(!invitation.opened && invitation.directory.is_none())?;
        let alias = self.register(w, d, offer, invitation.mailbox(), Some(recipient), cancel)?;
        invitation.directory = Some(Binding::new(&self.grant.session, alias));
        Ok(invitation)
    }

    fn register(
        &mut self,
        w: &Workspace,
        d: &mut Device,
        offer: &crate::pairing::Offer,
        reference: Hash,
        recipient: Option<&str>,
        cancel: Cancel<'_>,
    ) -> Result<Id> {
        let _lease = crate::SyncLease::take(w)?;
        let r = d.load(w)?;
        r.active(self.relay()?)?;
        r.owner()?;
        check(
            offer.scope == r.scope
                && offer.slot == r.access.slot
                && offer.at == r.at
                && r.pending.is_none()
                && w.sync_pending()? == 0,
        )?;
        let mut input = json!({"handle":hex::encode(r.scope.handle),"owner":hex::encode(r.access.slot),
                   "ref":hex::encode(reference)});
        if let Some(who) = recipient {
            input["recipient"] = json!(who);
        }
        let auth = Zeroizing::new(format!("Bearer {}", hex::encode(r.access.bearer)));
        let result = post(
            &mut self.boundary,
            "/v1/invite",
            Some((SESSION, &self.grant.session)),
            Some(&auth),
            input,
            cancel,
        )?;
        let assigned: Invitation = parse(&result, 200)?;
        expires(self.boundary.now(), assigned.expires, 300)?;
        let alias = unhex(&assigned.alias)?;
        // When the account is already present, adding a device must reuse
        // that person. Never silently create another identity for it.
        if recipient.is_none()
            && r.roster.iter().any(|m| m.alias == alias)
            && !r
                .roster
                .iter()
                .any(|m| m.alias == alias && m.person == offer.person)
        {
            return Err(Error::Recipient);
        }
        check(
            r.roster
                .iter()
                .all(|m| m.person != offer.person || m.alias == alias),
        )?;
        Ok(alias)
    }

    pub(crate) fn enroll_post(
        &mut self,
        access: &crate::wire::Access,
        body: serde_json::Value,
        cancel: Cancel<'_>,
    ) -> Result<Vec<u8>> {
        self.relay()?;
        let auth = Zeroizing::new(format!("Bearer {}", hex::encode(access.bearer)));
        let reply = post(
            &mut self.boundary,
            "/v1/enroll",
            Some((SESSION, &self.grant.session)),
            Some(&auth),
            body,
            cancel,
        )?;
        check(reply.status == 200)?;
        Ok(reply.body.to_vec())
    }

    /// Bind a device request to this verified account before sharing its public link.
    pub fn request(&mut self, pending: &crate::PendingRequest, cancel: Cancel<'_>) -> Result<()> {
        #[derive(Deserialize)]
        struct Saved {
            saved: bool,
        }
        pending.for_account(Some(self.grant.account()))?;
        let request = pending.original()?;
        let (slot, digest) = request.proof();
        let saved: Saved = self.call(
            "/v1/request",
            json!({"ref":hex::encode(request.reference()?),"expires":request.expires(),
            "slot":hex::encode(slot),"digest":hex::encode(digest)}),
            cancel,
        )?;
        check(saved.saved)
    }

    /// Same owner, account and generation checks as live admission.
    pub fn approve(
        &mut self,
        w: &Workspace,
        d: &mut Device,
        request: crate::DeviceRequest,
        person: Option<&str>,
        name: &str,
        cancel: Cancel<'_>,
    ) -> Result<crate::Admission> {
        check(request.hosted() && d.account(w)?.as_deref() == Some(self.grant.account()))?;
        let offer = d.offer(w, person, name)?;
        let alias = self.register(w, d, &offer, request.reference()?, None, cancel)?;
        request.approve(offer, Some(alias), w.state()?.name())
    }

    /// Advance at most one incoming and one outgoing flight. Call after each
    /// explicit confirmation too.
    pub fn advance_pairing(&mut self, p: &mut Pairing, cancel: Cancel<'_>) -> Result<()> {
        p.live()?;
        let mut link = p.directory.take().ok_or(Error::Authentication)?;
        let result = if link.session == hash(self.grant.session.as_bytes()) {
            let reference = hex::encode(p.mailbox());
            p.advance(&mut Directory {
                hosted: self,
                reference,
                transcript: &mut link.transcript,
                cancel,
            })
        } else {
            p.failed = true;
            Err(Error::Authentication)
        };
        p.directory = Some(link);
        result
    }

    /// Discard local keys on every outcome. A lost reply may leave the
    /// bounded mailbox on the service until its five-minute expiry.
    pub fn abort_pairing(&mut self, p: Pairing, cancel: Cancel<'_>) -> Result<()> {
        check(
            p.directory
                .as_ref()
                .is_some_and(|link| link.session == hash(self.grant.session.as_bytes())),
        )?;
        let result: Ended =
            self.call("/v1/abort", json!({"ref":hex::encode(p.mailbox())}), cancel)?;
        check(result.ended)
    }
}
