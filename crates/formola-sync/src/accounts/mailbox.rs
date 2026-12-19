//! Account JSON mailbox. Only Pairing can produce the TLS bytes we forward.
use super::*;
use crate::{Hash, Id};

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
        let auth = Zeroizing::new(format!("Bearer {}", hex::encode(r.access.bearer)));
        let result = post(
            &mut self.boundary,
            "/v1/invite",
            Some((SESSION, &self.grant.session)),
            Some(&auth),
            json!({"handle":hex::encode(r.scope.handle),"owner":hex::encode(r.access.slot),
                   "ref":hex::encode(invitation.mailbox()),"recipient":recipient}),
            cancel,
        )?;
        let assigned: Invitation = parse(&result, 200)?;
        expires(self.boundary.now(), assigned.expires, 300)?;
        let alias = unhex(&assigned.alias)?;
        check(
            r.roster
                .iter()
                .all(|m| m.person != offer.person || m.alias == alias),
        )?;
        invitation.directory = Some(Binding::new(&self.grant.session, alias));
        Ok(invitation)
    }

    /// Advance at most one incoming and one outgoing flight. Call after each
    /// explicit confirmation too. On unknown delivery abort and pair afresh.
    pub fn advance_pairing(&mut self, p: &mut Pairing, cancel: Cancel<'_>) -> Result<()> {
        p.live()?;
        let mut link = p.directory.take().ok_or(Error::Authentication)?;
        let result = self.advance(p, &mut link, cancel);
        p.directory = Some(link);
        if !matches!(result, Ok(()) | Err(Error::Waiting)) {
            p.failed = true;
        }
        result
    }

    fn advance(&mut self, p: &mut Pairing, link: &mut Binding, cancel: Cancel<'_>) -> Result<()> {
        check(link.session == hash(self.grant.session.as_bytes()))?;
        let reference = hex::encode(p.mailbox());
        let mut flight = p.exchange(&[])?;
        if flight.is_empty() {
            let reply: Messages = self.call("/v1/receive", json!({"ref":reference}), cancel)?;
            if reply.messages.len() > 24 {
                return Err(Error::Limit);
            }
            if reply.messages.len() < link.transcript.len() {
                return Err(Error::Continuity);
            }
            let mut next = None;
            for (i, packet) in reply.messages.into_iter().enumerate() {
                let raw = packet.payload.as_bytes();
                check(
                    packet.seq == i
                        && (2..=32768).contains(&raw.len())
                        && !raw.iter().any(u8::is_ascii_uppercase),
                )?;
                let bytes = hex::decode(raw).map_err(|_| Error::Invalid)?;
                if let Some(old) = link.transcript.get(i) {
                    check(*old == hash(&bytes))?;
                } else if i == link.transcript.len() {
                    next = Some(bytes);
                }
            }
            let bytes = next.ok_or(Error::Waiting)?;
            flight = p.exchange(&bytes)?;
            link.transcript.push(hash(&bytes));
        }
        if !flight.is_empty() {
            let seq = link.transcript.len();
            if seq >= 24 || flight.len() > 16384 {
                return Err(Error::Limit);
            }
            let sent: Sent = self.call(
                "/v1/send",
                json!({"ref":reference,"seq":seq,"payload":hex::encode(&flight)}),
                cancel,
            )?;
            check(seq == sent.seq)?;
            link.transcript.push(hash(&flight));
        }
        Ok(())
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
