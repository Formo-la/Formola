//! Delayed admission over an existing authenticated, private conversation.
//! Neither the directory nor an unverified device label authenticates the sender.
//! Only the reply is encrypted here. The same MLS Welcome grants access as in live pairing.
use super::*;
use age::{pq, secrecy::ExposeSecret};
use data_encoding::BASE64URL_NOPAD;
use formola_store::Workspace;
use pairing::{Hello, Offer};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

mod enroll;
pub(crate) use enroll::Outstanding;
pub use enroll::{AccessLink, Mail, OfferStatus, Submission};

const REQUEST: &str = "formola://request/v1#";
const JOIN: &str = "formola://join/v1#";
const WEEK: u64 = 7 * 86400;
fn now() -> Result<u64> {
    Ok(SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| Error::Invalid)?
        .as_secs())
}
fn lifetime(end: u64) -> Result<Duration> {
    let left = end.saturating_sub(now()?);
    if !(1..=WEEK).contains(&left) {
        return Err(Error::Expired);
    }
    Ok(Duration::from_secs(left))
}
fn unpack(prefix: &str, text: &str) -> Result<Vec<u8>> {
    if text.len() > 6144 {
        return Err(Error::Limit);
    }
    BASE64URL_NOPAD
        .decode(text.strip_prefix(prefix).ok_or(Error::Invalid)?.as_bytes())
        .map_err(|_| Error::Invalid)
}
/// Private, installation-local material. Never serialize this into a link.
pub struct PendingRequest {
    claimed: Option<Hash>,
    route: Option<AccessLink>,
    restored: bool,
    candidate: mls::Candidate,
    key: pq::Identity,
    access: wire::Access,
    expires: u64,
    device: Id,
    label: String,
}
#[derive(Serialize, Deserialize, Clone)]
pub(crate) struct Reply {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub route: Option<(Hash, Hash)>,
    pub link: String,
    pub expires: u64,
    pub device: String,
}
impl Reply {
    pub fn current(&self) -> bool {
        lifetime(self.expires).is_ok()
    }
}
#[derive(Serialize, Deserialize)]
struct Address {
    hello: Hello,
    recipient: String,
    expires: u64,
    hosted: bool,
}
pub struct DeviceRequest(Address);
impl PendingRequest {
    pub fn create(label: &str, account: Option<&str>) -> Result<Self> {
        readable(label)?;
        if label.len() > 96 {
            return Err(Error::Limit);
        }
        let mut access = wire::Access::fresh([0; 32])?;
        access.account = account.map(wire::unhex).transpose()?;
        Ok(Self {
            claimed: None,
            route: None,
            restored: false,
            key: pq::Identity::generate(),
            access,
            expires: now()? + WEEK,
            device: uuid::Uuid::new_v4().into_bytes(),
            label: label.into(),
            candidate: mls::Candidate::generate(WEEK)?,
        })
    }
    pub fn save(&self) -> Result<Zeroizing<Vec<u8>>> {
        use serde_bytes::Bytes;
        let account = self.access.account.as_ref().map(|a| Bytes::new(a));
        let key = self.key.to_string();
        let candidate = self.candidate.save()?;
        let route = self.route.as_ref().map(|r| {
            (
                r.origin.as_str(),
                Bytes::new(&r.handle),
                Bytes::new(&r.secret),
            )
        });
        let bytes = Zeroizing::new(encode(&(
            2u8,
            self.expires,
            &self.label,
            Bytes::new(&self.device),
            Bytes::new(&self.access.slot),
            Bytes::new(&self.access.bearer),
            account,
            key.expose_secret(),
            Bytes::new(&candidate),
            self.claimed.as_ref().map(|value| Bytes::new(value)),
            route,
        ))?);
        // The encoded 32-byte receipt replaces a one-byte null. Reject before
        // apply if the eventual claim would not fit this same protected item.
        let reserve = if self.claimed.is_none() { 33 } else { 0 };
        if bytes.len() + reserve > 1024 {
            return Err(if self.route.is_some() {
                Error::Domain("invitation_size")
            } else {
                Error::Limit
            });
        }
        Ok(bytes)
    }
    pub fn restore(bytes: &[u8]) -> Result<Self> {
        use serde_bytes::ByteBuf as B;
        // Version one was a ten-element tuple. Keep decoding it in place.
        #[derive(Deserialize)]
        struct Saved(
            u8,
            u64,
            String,
            B,
            B,
            B,
            Option<B>,
            String,
            B,
            Option<B>,
            #[serde(default)] Option<(String, B, B)>,
        );
        let Saved(
            version,
            expires,
            label,
            device,
            slot,
            bearer,
            account,
            key,
            private,
            claimed,
            route,
        ) = decode(bytes)?;
        check(version == 2 || version == 1 && route.is_none())?;
        let key = Zeroizing::new(key);
        let private = Zeroizing::new(private.into_vec());
        let bearer = Zeroizing::new(bearer.into_vec());
        lifetime(expires)?;
        let id = |b: B| b.as_slice().try_into().map_err(|_| Error::Storage);
        Ok(Self {
            restored: true,
            route: route
                .map(|(origin, handle, secret)| {
                    Ok::<_, Error>(AccessLink {
                        origin,
                        expires,
                        hosted: account.is_some(),
                        handle: handle.as_slice().try_into().map_err(|_| Error::Storage)?,
                        secret: secret.as_slice().try_into().map_err(|_| Error::Storage)?,
                    })
                })
                .transpose()?,
            claimed: claimed
                .map(|b| b.as_slice().try_into().map_err(|_| Error::Storage))
                .transpose()?,
            key: key.parse().map_err(|_| Error::Storage)?,
            candidate: mls::Candidate::restore(&private)?,
            access: wire::Access {
                handle: [0; 32],
                account: account.map(id).transpose()?,
                slot: id(slot)?,
                bearer: bearer.as_slice().try_into().map_err(|_| Error::Storage)?,
            },
            expires,
            label,
            device: id(device)?,
        })
    }
    pub fn for_account(&self, account: Option<&str>) -> Result<()> {
        if self.access.account != account.map(wire::unhex).transpose()? {
            return Err(Error::Authentication);
        }
        Ok(())
    }
    pub fn hosted(&self) -> bool {
        self.access.account.is_some()
    }
    pub fn address(&self) -> Result<DeviceRequest> {
        if self.route.is_some() || self.claimed.is_some() {
            return Err(Error::Conflict);
        }
        self.original()
    }
    pub(crate) fn original(&self) -> Result<DeviceRequest> {
        lifetime(self.expires)?;
        let hello = Hello {
            package: self.candidate.package.clone(),
            slot: self.access.slot,
            alias: self.access.slot,
            device: uuid::Uuid::from_bytes(self.device).to_string(),
            digest: hash(&self.access.bearer),
            origin: String::new(),
            label: Some(self.label.clone()),
        };
        Ok(DeviceRequest(Address {
            hello,
            recipient: self.key.to_public().to_string(),
            expires: self.expires,
            hosted: self.access.account.is_some(),
        }))
    }
    pub fn open(self, text: &str) -> Result<PrivateInvite> {
        if self.route.is_some() {
            return Err(Error::Conflict);
        }
        self.open_reply(text)
    }
    fn open_reply(mut self, text: &str) -> Result<PrivateInvite> {
        let bytes = unpack(JOIN, text)?;
        let plain = age::decrypt(&self.key, &bytes).map_err(|_| Error::Unverified)?;
        let (reference, offer, alias, workspace): (Hash, Offer, Id, String) = decode(&plain)?;
        let request = self.original()?;
        check(
            self.claimed
                .is_none_or(|receipt| receipt == hash(text.as_bytes())),
        )?;
        check(
            reference == request.reference()?
                && formola_core::valid_id(&offer.workspace)
                && formola_core::valid_id(&offer.person)
                && normalize(&offer.scope.origin)? == offer.scope.origin,
        )?;
        if let Some(route) = &self.route {
            check(route.origin == offer.scope.origin && route.handle == offer.scope.handle)?;
        }
        readable(&offer.name)?;
        let mut hello = request.0.hello;
        hello.alias = alias;
        hello.origin = offer.scope.origin.clone();
        self.claimed = Some(hash(text.as_bytes()));
        Ok(PrivateInvite {
            pending: self,
            hello,
            offer,
            workspace,
        })
    }
}
impl DeviceRequest {
    pub fn read(text: &str) -> Result<Self> {
        let bytes = unpack(REQUEST, text)?;
        let a: Address = decode(&bytes)?;
        lifetime(a.expires)?;
        let h = &a.hello;
        check(
            h.alias == h.slot
                && h.origin.is_empty()
                && formola_core::valid_id(&h.device)
                && encode(&a)? == bytes,
        )?;
        readable(h.label.as_deref().ok_or(Error::Invalid)?)?;
        mls::package_pin(&h.package)?;
        a.recipient
            .parse::<pq::Recipient>()
            .map_err(|_| Error::Invalid)?;
        Ok(Self(a))
    }
    pub fn link(&self) -> Result<String> {
        Ok(format!(
            "{REQUEST}{}",
            BASE64URL_NOPAD.encode(&encode(&self.0)?)
        ))
    }
    pub fn label(&self) -> &str {
        self.0.hello.label.as_deref().unwrap_or_default()
    }
    pub fn expires(&self) -> u64 {
        self.0.expires
    }
    pub(crate) fn reference(&self) -> Result<Hash> {
        Ok(hash(&encode(&self.0)?))
    }
    pub(crate) fn hosted(&self) -> bool {
        self.0.hosted
    }
    pub(crate) fn proof(&self) -> (Id, Hash) {
        (self.0.hello.slot, self.0.hello.digest)
    }
    pub(crate) fn approve(
        self,
        offer: Offer,
        alias: Option<Id>,
        workspace: &str,
    ) -> Result<Admission> {
        check(alias.is_some() == self.0.hosted)?;
        let deadline = Instant::now() + lifetime(self.0.expires)?.min(Duration::from_secs(300));
        let pin = self
            .0
            .recipient
            .parse::<pq::Recipient>()
            .map_err(|_| Error::Invalid)?;
        let alias = alias.unwrap_or(self.0.hello.slot);
        let plain = encode(&(self.reference()?, &offer, alias, workspace))?;
        let cipher = age::encrypt(&pin, &plain).map_err(|_| Error::Crypto)?;
        let reply = format!("{JOIN}{}", BASE64URL_NOPAD.encode(&cipher));
        if reply.len() > 6144 {
            return Err(Error::Limit);
        }
        let mut hello = self.0.hello;
        hello.alias = alias;
        hello.origin = offer.scope.origin.clone();
        Ok(Admission {
            offer,
            reply: Some(Reply {
                route: None,
                link: reply,
                expires: self.0.expires,
                device: hello.device.clone(),
            }),
            hello,
            deadline,
        })
    }
}
impl Device {
    pub fn approve(
        &mut self,
        w: &Workspace,
        request: DeviceRequest,
        person: Option<&str>,
        name: &str,
    ) -> Result<Admission> {
        check(self.account(w)?.is_none())?;
        request.approve(self.offer(w, person, name)?, None, w.state()?.name())
    }
}
/// Inspect locally before choosing a server or sending any credential.
pub struct PrivateInvite {
    pending: PendingRequest,
    hello: Hello,
    offer: Offer,
    workspace: String,
}
impl PrivateInvite {
    pub fn matches(link: &str) -> bool {
        link.starts_with(JOIN)
    }
    pub fn origin(&self) -> &str {
        &self.offer.scope.origin
    }
    pub fn handle(&self) -> String {
        hex::encode(self.offer.scope.handle)
    }
    pub fn workspace(&self) -> &str {
        &self.offer.workspace
    }
    pub fn title(&self) -> &str {
        &self.workspace
    }
    pub fn name(&self) -> &str {
        &self.offer.name
    }
    /// Bind any interrupted retry to this exact invitation. The host writes
    /// the claim only after verifying the Welcome and reserving the local slot.
    pub fn claim(&self) -> Result<Zeroizing<Vec<u8>>> {
        self.pending.save()
    }
    pub fn join(self, account: Option<&str>) -> Result<Joiner> {
        self.pending.for_account(account)?;
        lifetime(self.pending.expires)?;
        let mut access = self.pending.access;
        access.handle = self.offer.scope.handle;
        Ok(Joiner {
            hello: self.hello,
            offer: self.offer,
            access,
            candidate: self.pending.candidate,
            frames: vec![],
        })
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_request_survives_restart() {
        let request = PendingRequest::create(&"é".repeat(48), Some(&"ab".repeat(16))).unwrap();
        let bytes = request.save().unwrap();
        assert!(bytes.len() <= 1024);
        // Remove the new, absent route and re-encode the original 10-tuple header.
        let mut old = bytes.clone();
        assert_eq!(old.pop(), Some(0xf6));
        old[..2].copy_from_slice(&[0x8a, 1]);
        assert_eq!(
            PendingRequest::restore(&old)
                .unwrap()
                .address()
                .unwrap()
                .link()
                .unwrap(),
            request.address().unwrap().link().unwrap()
        );
        let mut expired = PendingRequest::restore(&bytes).unwrap();
        expired.expires = now().unwrap() - 1;
        assert!(matches!(
            PendingRequest::restore(&expired.save().unwrap()),
            Err(Error::Expired)
        ));
        let mut claimed = PendingRequest::restore(&bytes).unwrap();
        claimed.claimed = Some([1; 32]);
        assert!(claimed.save().unwrap().len() <= 1024);
        let restored = PendingRequest::restore(&bytes).unwrap();
        assert!(restored.for_account(None).is_err());
        let link = request.address().unwrap().link().unwrap();
        assert_eq!(link, restored.address().unwrap().link().unwrap());
        assert!(DeviceRequest::read(&link).is_ok());
        assert!(DeviceRequest::read(&(link + "?")).is_err());
    }
}
