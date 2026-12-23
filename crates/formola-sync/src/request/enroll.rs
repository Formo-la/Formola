//! A private invitation authenticates two short messages. Only the owner can
//! grant membership and only the requesting device can open its Welcome.
use super::*;
use accounts::{Hosted, Service};
use aws_lc_rs::aead::{AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use device::Record;
use serde_json::{Value, json};
use wire::Access;

const LINK: &str = "formola://invite/v1#";
const APPLY: &[u8] = b"Formola invitation v1 request";
const GRANT: &[u8] = b"Formola invitation v1 grant";
type Cancel<'a> = &'a dyn Fn() -> bool;

#[derive(Serialize, Deserialize, zeroize::ZeroizeOnDrop)]
pub struct AccessLink {
    pub(super) origin: String,
    pub(super) hosted: bool,
    pub(super) handle: Hash,
    pub(super) expires: u64,
    pub(super) secret: Hash,
}

impl AccessLink {
    fn bytes(&self) -> Result<Zeroizing<Vec<u8>>> {
        use serde_bytes::Bytes;
        Ok(encode(&(
            &self.origin,
            self.hosted,
            Bytes::new(&self.handle),
            self.expires,
            Bytes::new(&self.secret),
        ))?
        .into())
    }
    pub fn matches(text: &str) -> bool {
        text.starts_with(LINK)
    }
    pub fn read(text: &str) -> Result<Self> {
        use serde_bytes::ByteBuf;
        let bytes = Zeroizing::new(unpack(LINK, text)?);
        let (origin, hosted, handle, expires, key): (String, bool, ByteBuf, u64, ByteBuf) =
            decode(&bytes)?;
        let key = Zeroizing::new(key.into_vec());
        check(normalize(&origin)? == origin)?;
        lifetime(expires)?;
        let link = Self {
            origin,
            hosted,
            handle: handle.as_slice().try_into().map_err(|_| Error::Invalid)?,
            expires,
            secret: key.as_slice().try_into().map_err(|_| Error::Invalid)?,
        };
        check(link.bytes()? == bytes)?;
        Ok(link)
    }
    fn link(&self) -> Result<String> {
        Ok(format!("{LINK}{}", BASE64URL_NOPAD.encode(&self.bytes()?)))
    }
    pub fn destination(&self) -> Value {
        json!({"origin":self.origin,"hosted":self.hosted,"handle":hex::encode(self.handle),"expires":self.expires})
    }
    fn ticket(&self) -> Result<Hash> {
        Ok(hash(&self.bytes()?))
    }
    fn key(&self) -> Result<LessSafeKey> {
        Ok(LessSafeKey::new(
            UnboundKey::new(&AES_256_GCM, &self.secret).map_err(|_| Error::Crypto)?,
        ))
    }
    fn seal(&self, direction: &[u8], text: &str) -> Result<String> {
        let nonce = random::<12>()?;
        let mut payload = text.as_bytes().to_vec();
        self.key()?
            .seal_in_place_append_tag(
                Nonce::assume_unique_for_key(nonce),
                Aad::from([direction, &self.ticket()?].concat()),
                &mut payload,
            )
            .map_err(|_| Error::Crypto)?;
        let text = BASE64URL_NOPAD.encode(&[nonce.as_slice(), &payload].concat());
        if text.len() > 12000 {
            return Err(Error::Limit);
        }
        Ok(text)
    }
    fn open(&self, direction: &[u8], payload: &str) -> Result<String> {
        if payload.len() > 12000 {
            return Err(Error::Limit);
        }
        let mut bytes = BASE64URL_NOPAD
            .decode(payload.as_bytes())
            .map_err(|_| Error::Invalid)?;
        let (nonce, body) = bytes.split_at_mut_checked(12).ok_or(Error::Invalid)?;
        let nonce = Nonce::try_assume_unique_for_key(nonce).map_err(|_| Error::Invalid)?;
        let plain = self
            .key()?
            .open_in_place(
                nonce,
                Aad::from([direction, &self.ticket()?].concat()),
                body,
            )
            .map_err(|_| Error::Unverified)?;
        String::from_utf8(plain.to_owned()).map_err(|_| Error::Invalid)
    }
    fn validate(&self, mail: &Mail<'_>) -> Result<()> {
        lifetime(self.expires)?;
        if self.hosted != mail.account().is_some() || self.origin != mail.relay()?.origin() {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

/// Both services carry identical ciphertext. The account service additionally
/// binds the requester to an authenticated account before owner approval.
pub enum Mail<'a> {
    Independent(&'a Relay),
    Hosted(&'a mut Hosted<Service>),
}
impl Mail<'_> {
    fn relay(&self) -> Result<&Relay> {
        match self {
            Self::Independent(r) => Ok(r),
            Self::Hosted(h) => h.relay(),
        }
    }
    fn account(&self) -> Option<&str> {
        match self {
            Self::Hosted(h) => Some(h.grant().account()),
            _ => None,
        }
    }
    fn send(
        &mut self,
        link: &AccessLink,
        access: &Access,
        mut body: Value,
        cancel: Cancel<'_>,
    ) -> Result<Option<String>> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Message {
            payload: Option<String>,
        }
        if cancel() {
            return Err(Error::Cancelled);
        }
        link.validate(self)?;
        check(access.account.map(hex::encode).as_deref() == self.account())?;
        body["handle"] = json!(hex::encode(link.handle));
        body["ticket"] = json!(hex::encode(link.ticket()?));
        let role = if matches!(body["action"].as_str(), Some("apply" | "check")) {
            "slot"
        } else {
            "owner"
        };
        body[role] = json!(hex::encode(access.slot));
        let bytes = match self {
            Self::Independent(r) => r.post(
                access,
                "enroll",
                &serde_json::to_vec(&body).map_err(|_| Error::Invalid)?,
                None,
            )?,
            Self::Hosted(h) => h.enroll_post(access, body, cancel)?,
        };
        let message: Message = serde_json::from_slice(&bytes).map_err(|_| Error::Invalid)?;
        Ok(message.payload)
    }
}

impl PendingRequest {
    /// Persist before the first network write. Retrying reuses exactly the same keys.
    pub fn begin(invitation: &str, label: &str, mail: &Mail<'_>) -> Result<Self> {
        let route = AccessLink::read(invitation)?;
        route.validate(mail)?;
        let mut pending = Self::create(label, mail.account())?;
        pending.expires = route.expires;
        pending.route = Some(route);
        Ok(pending)
    }
    pub fn pending(&self) -> Result<Value> {
        let Some(route) = &self.route else {
            return Ok(json!({}));
        };
        let mut view = route.destination();
        view["invitation"] = json!(route.link()?);
        view["ready"] = json!(false);
        Ok(view)
    }
    fn same(&self, text: &str, mail: &Mail<'_>) -> Result<&AccessLink> {
        self.for_account(mail.account())?;
        let route = self.route.as_ref().ok_or(Error::Conflict)?;
        if route.link()? != text {
            return Err(Error::Conflict);
        }
        route.validate(mail)?;
        Ok(route)
    }
    fn receive(
        &self,
        route: &AccessLink,
        mail: &mut Mail<'_>,
        cancel: Cancel<'_>,
    ) -> Result<Option<String>> {
        mail.send(route, &self.access, json!({"action":"check"}), cancel)?
            .map(|s| route.open(GRANT, &s))
            .transpose()
    }
    pub fn apply(self, text: &str, mail: &mut Mail<'_>, cancel: Cancel<'_>) -> Result<Value> {
        let route = self.same(text, mail)?;
        let mut view = self.pending()?;
        if self.restored {
            match self.receive(route, mail, cancel) {
                Ok(Some(reply)) => {
                    self.open_reply(&reply)?;
                    view["ready"] = json!(true);
                    return Ok(view);
                }
                Ok(None) => return Ok(view),
                // The applicant might have quit after saving its keys, before apply.
                Err(Error::Revoked | Error::Expired) if self.claimed.is_none() => {}
                Err(e) => return Err(e),
            }
        }
        let request = self.original()?;
        let mut body = json!({"action":"apply","payload":route.seal(APPLY,&request.link()?)?});
        if let Mail::Hosted(h) = mail {
            h.request(&self, cancel)?;
            body["ref"] = json!(hex::encode(request.reference()?));
        }
        mail.send(route, &self.access, body, cancel)?;
        Ok(view)
    }
    pub fn collect(
        self,
        text: &str,
        mail: &mut Mail<'_>,
        cancel: Cancel<'_>,
    ) -> Result<PrivateInvite> {
        let route = self.same(text, mail)?;
        let reply = self.receive(route, mail, cancel)?.ok_or(Error::Waiting)?;
        self.open_reply(&reply)
    }
}

#[derive(Serialize, Deserialize)]
pub(crate) struct Outstanding {
    route: AccessLink,
    name: String,
    person: Option<String>,
    opened: bool,
    applied: Option<(Hash, String)>,
    sent: bool,
}

#[derive(Serialize)]
pub struct OfferStatus {
    name: String,
    person: Option<String>,
    expires: u64,
    link: Option<String>,
    label: Option<String>,
    state: &'static str,
}

impl Outstanding {
    fn published<'a>(&self, r: &'a Record) -> Result<Option<&'a Reply>> {
        let ticket = self.route.ticket()?;
        Ok(r.reply.as_ref().filter(|v| {
            v.route.is_some_and(|(id, _)| id == ticket)
                && r.roster.iter().any(|m| m.device == v.device)
        }))
    }
    pub(crate) fn status(r: &Record) -> Result<Option<OfferStatus>> {
        let Some(o) = r.outstanding.as_ref().filter(|_| !r.unlinked && !r.retired) else {
            return Ok(None);
        };
        let state = if lifetime(o.route.expires).is_err() {
            "expired"
        } else if o.sent {
            "sent"
        } else if o.published(r)?.is_some() {
            "delivery"
        } else if o.applied.is_some() {
            "review"
        } else if o.opened {
            "waiting"
        } else {
            "opening"
        };
        Ok(Some(OfferStatus {
            name: o.name.clone(),
            person: o.person.clone(),
            expires: o.route.expires,
            state,
            label: o.applied.as_ref().map(|(_, label)| label.clone()),
            link: (state == "waiting").then(|| o.route.link()).transpose()?,
        }))
    }
    pub(crate) fn authorizes(&self, ticket: Hash, reference: Hash) -> Result<()> {
        lifetime(self.route.expires)?;
        check(
            self.route.ticket()? == ticket
                && !self.sent
                && self
                    .applied
                    .as_ref()
                    .is_some_and(|(key, _)| *key == reference),
        )
    }
}

/// No checkpoint or owner lease is held while the human reviews this request.
/// The subsequent cut rechecks the invitation and MLS device before publication.
pub struct Submission {
    name: String,
    person: Option<String>,
    ticket: Hash,
    request: DeviceRequest,
}
impl Submission {
    pub fn name(&self) -> &str {
        &self.name
    }
    pub fn label(&self) -> &str {
        self.request.label()
    }
    pub fn approve(
        self,
        d: &mut Device,
        w: &Workspace,
        mail: &mut Mail<'_>,
        cancel: Cancel<'_>,
    ) -> Result<Admission> {
        let reference = self.request.reference()?;
        let person = self.person.as_deref();
        let mut admission = match mail {
            Mail::Independent(_) => d.approve(w, self.request, person, &self.name)?,
            Mail::Hosted(h) => h.approve(w, d, self.request, person, &self.name, cancel)?,
        };
        admission.reply.as_mut().ok_or(Error::Invalid)?.route = Some((self.ticket, reference));
        Ok(admission)
    }
}

impl Device {
    pub fn start_offer(
        &mut self,
        w: &mut Workspace,
        mail: &Mail<'_>,
        person: Option<&str>,
        name: &str,
    ) -> Result<()> {
        readable(name)?;
        let _lease = SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.active(mail.relay()?)?;
        r.owner()?;
        if r.roster.len() >= r.profile.devices() {
            return Err(Error::Limit);
        }
        if person.is_some_and(|id| !formola_core::valid_id(id)) {
            return Err(Error::Recipient);
        }
        if r.outstanding
            .as_ref()
            .is_some_and(|o| !o.sent && lifetime(o.route.expires).is_ok())
        {
            return Err(Error::Conflict);
        }
        let route = AccessLink {
            origin: r.scope.origin.clone(),
            hosted: r.access.account.is_some(),
            handle: r.scope.handle,
            // Leave room for a small clock difference without extending any deadline.
            expires: now()? + WEEK - 300,
            secret: random()?,
        };
        route.validate(mail)?;
        r.outstanding = Some(Outstanding {
            route,
            name: name.to_owned(),
            person: person.map(str::to_owned),
            opened: false,
            applied: None,
            sent: false,
        });
        self.flush(w, &mut r)
    }
    pub fn close_offer(
        &mut self,
        w: &mut Workspace,
        mail: &mut Mail<'_>,
        cancel: Cancel<'_>,
    ) -> Result<()> {
        let _lease = SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.active(mail.relay()?)?;
        r.owner()?;
        let Some(o) = r.outstanding.as_ref() else {
            return Ok(());
        };
        if lifetime(o.route.expires).is_ok() {
            if o.published(&r)?.is_some() {
                return Err(Error::Conflict);
            }
            mail.send(&o.route, &r.access, json!({"action":"close"}), cancel)?;
        }
        r.outstanding = None;
        self.flush(w, &mut r)
    }
    pub fn refresh_offer(
        &mut self,
        w: &mut Workspace,
        mail: &mut Mail<'_>,
        cancel: Cancel<'_>,
    ) -> Result<Option<Submission>> {
        let _lease = SyncLease::take(w)?;
        let mut r = self.load(w)?;
        r.active(mail.relay()?)?;
        r.owner()?;
        let Some(o) = r.outstanding.as_ref() else {
            return Ok(None);
        };
        if o.sent || lifetime(o.route.expires).is_err() {
            return Ok(None);
        }
        let mut review = None;
        if let Some(reply) = o.published(&r)? {
            let payload = o.route.seal(GRANT, &reply.link)?;
            mail.send(
                &o.route,
                &r.access,
                json!({"action":"deliver","payload":payload}),
                cancel,
            )?;
            r.outstanding.as_mut().ok_or(Error::Invalid)?.sent = true;
        } else if !o.opened {
            mail.send(
                &o.route,
                &r.access,
                json!({"action":"open","expires":o.route.expires}),
                cancel,
            )?;
            r.outstanding.as_mut().ok_or(Error::Invalid)?.opened = true;
        } else {
            let Some(payload) =
                mail.send(&o.route, &r.access, json!({"action":"inspect"}), cancel)?
            else {
                return Ok(None);
            };
            let request = DeviceRequest::read(&o.route.open(APPLY, &payload)?)?;
            check(request.hosted() == o.route.hosted && request.expires() == o.route.expires)?;
            let applicant = (request.reference()?, request.label().to_owned());
            review = Some(Submission {
                name: o.name.clone(),
                person: o.person.clone(),
                ticket: o.route.ticket()?,
                request,
            });
            if let Some(prior) = &o.applied {
                check(prior == &applicant)?;
                return Ok(review);
            }
            r.outstanding.as_mut().ok_or(Error::Invalid)?.applied = Some(applicant);
        }
        self.flush(w, &mut r)?;
        Ok(review)
    }
}

impl OfferStatus {
    pub fn awaiting_delivery(&self) -> bool {
        self.state == "delivery"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_invitation_carries_only_its_two_messages() -> Result<()> {
        let mut link = AccessLink {
            origin: "https://relay.example".into(),
            handle: random()?,
            secret: random()?,
            expires: now()? + 600,
            hosted: true,
        };
        let text = link.link()?;
        let restored = AccessLink::read(&text)?;
        let request = link.seal(APPLY, "request")?;
        assert_eq!(restored.open(APPLY, &request)?, "request");
        assert!(restored.open(GRANT, &request).is_err());
        let grant = restored.seal(GRANT, "reply")?;
        assert_eq!(link.open(GRANT, &grant)?, "reply");
        link.handle = random()?;
        assert!(link.open(APPLY, &request).is_err());
        link.expires = now()? - 1;
        assert!(matches!(
            AccessLink::read(&link.link()?),
            Err(Error::Expired)
        ));
        Ok(())
    }

    #[test]
    fn oversized_address_refuses_before_application() {
        let origin = format!("https://example.org/{}", "a".repeat(180));
        assert_eq!(origin.len(), origin::MAX);
        let relay = Relay::at(&origin).unwrap();
        let link = AccessLink {
            origin,
            handle: [1; 32],
            secret: [2; 32],
            expires: now().unwrap() + 600,
            hosted: false,
        };
        let request =
            PendingRequest::begin(&link.link().unwrap(), "A", &Mail::Independent(&relay)).unwrap();
        assert!(matches!(
            request.save(),
            Err(Error::Domain("invitation_size"))
        ));
    }

    #[test]
    fn private_and_routed_custody_are_separate() -> Result<()> {
        let relay = Relay::at("https://sync.example.org")?;
        let mail = Mail::Independent(&relay);
        let link = AccessLink {
            origin: relay.origin().into(),
            handle: random()?,
            secret: random()?,
            expires: now()? + 600,
            hosted: false,
        };
        let text = link.link()?;
        let pending = PendingRequest::begin(&text, &"é".repeat(48), &mail)?;
        let bytes = pending.save()?;
        let mut next = PendingRequest::restore(&bytes)?;
        assert!(next.address().is_err());
        assert_eq!(next.same(&text, &mail)?.ticket()?, link.ticket()?);
        assert!(
            next.same(
                &text,
                &Mail::Independent(&Relay::at("https://other.example")?)
            )
            .is_err()
        );
        assert_eq!(
            next.original()?.reference()?,
            pending.original()?.reference()?
        );
        next.claimed = Some(random()?);
        assert!(next.save()?.len() <= 1024);
        assert!(next.open("formola://join/v1#test").is_err());
        Ok(())
    }
}
