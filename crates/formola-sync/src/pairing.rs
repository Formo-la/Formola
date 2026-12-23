//! A pinned TLS 1.3 channel over an untrusted, bounded, one-use mailbox.
use super::*;
use super::{
    recovery::Scope,
    wire::{Access, Head},
};
use aws_lc_rs::{
    hmac,
    rand::SystemRandom,
    signature::{ECDSA_P256_SHA256_ASN1_SIGNING, EcdsaKeyPair},
};
use data_encoding::BASE32_NOPAD;
use rustls::{
    ClientConfig, ClientConnection, Connection, DigitallySignedStruct, ServerConfig,
    ServerConnection, SignatureScheme,
    client::{
        Resumption,
        danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier},
    },
    crypto::{aws_lc_rs::default_provider, verify_tls13_signature_with_raw_key},
    pki_types::{
        CertificateDer, PrivatePkcs8KeyDer, ServerName, SubjectPublicKeyInfoDer, UnixTime,
    },
    server::AlwaysResolvesServerRawPublicKeys,
    sign::CertifiedKey,
    version::TLS13,
};
use std::{
    io::{Read, Write},
    sync::Arc,
    time::Instant,
};
use uuid::Uuid;

#[derive(Debug)]
struct Pin(Hash);
impl ServerCertVerifier for Pin {
    fn requires_raw_public_keys(&self) -> bool {
        true
    }
    fn verify_server_cert(
        &self,
        end: &CertificateDer<'_>,
        rest: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> std::result::Result<ServerCertVerified, rustls::Error> {
        if rest.is_empty() && self.0 == hash(end.as_ref()) {
            Ok(ServerCertVerified::assertion())
        } else {
            Err(rustls::Error::General("pairing pin".into()))
        }
    }
    fn verify_tls12_signature(
        &self,
        _: &[u8],
        _: &CertificateDer<'_>,
        _: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("requires TLS 1.3".into()))
    }
    fn verify_tls13_signature(
        &self,
        msg: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> std::result::Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature_with_raw_key(
            msg,
            &SubjectPublicKeyInfoDer::from(cert.as_ref()),
            dss,
            &default_provider().signature_verification_algorithms,
        )
    }
    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        vec![SignatureScheme::ECDSA_NISTP256_SHA256]
    }
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Offer {
    #[serde(default, skip_serializing_if = "stream::Profile::legacy")]
    pub profile: stream::Profile,
    pub scope: Scope,
    /// Lets the other computer notice that it already holds this workspace
    /// while nobody has been admitted yet.
    pub workspace: String,
    pub at: Head,
    pub slot: Id,
    pub alias: Id,
    pub person: String,
    pub name: String,
}
#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Hello {
    #[serde(with = "serde_bytes")]
    pub package: Vec<u8>,
    pub slot: Id,
    pub alias: Id,
    pub device: String,
    pub digest: Hash,
    pub origin: String,
    /// What the joining person calls this device. Compared with the words.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
}
#[derive(Clone)]
pub struct Admission {
    pub(crate) offer: Offer,
    pub(crate) hello: Hello,
    pub(crate) deadline: Instant,
    pub(crate) reply: Option<crate::request::Reply>,
}
pub struct Joiner {
    pub(crate) offer: Offer,
    pub(crate) access: Access,
    pub(crate) hello: Hello,
    pub(crate) candidate: mls::Candidate,
    /// The approved checkpoint, once the owner has published it.
    pub(crate) frames: Vec<wire::Frame>,
}

/// Display on both trusted devices. The words alone are never an identity or a transport credential.
pub struct Comparison {
    pub words: [&'static str; 6],
    pub label: Option<String>,
    pub device: String,
    pub person: String,
    pub name: String,
    pub workspace: String,
    pub origin: String,
    pub handle: String,
    pub owner_alias: Id,
    pub member_alias: Id,
}
pub struct Pairing {
    pub(crate) directory: Option<accounts::Binding>,
    tls: Connection,
    pin: Hash,
    pub(crate) offer: Option<Offer>,
    hello: Option<Hello>,
    join: Option<(Access, mls::Candidate)>,
    deadline: Instant,
    sent: bool,
    confirmed: bool,
    other: bool,
    read: Vec<u8>,
    count: u8,
    pub(crate) failed: bool,
    pub(crate) opened: bool,
    // The next shared message position and a flight not yet known to be there.
    next: usize,
    out: Vec<u8>,
}
/// One bounded, ordered list of opaque flights both devices append to.
pub(crate) trait Post {
    /// `Conflict` when this position is already taken.
    fn put(&mut self, index: usize, flight: &[u8]) -> Result<()>;
    /// `Waiting` while this position is empty.
    fn get(&mut self, index: usize) -> Result<Vec<u8>>;
}
const MAX: usize = 16384;
const PROOF: usize = 32;
/// What the first message proves with. Only someone who has the full code gets
/// an answer. Otherwise whoever runs the mailbox could speak first, pretend to
/// be the new device and read what its owner says before any words are compared.
fn greeting(pin: &Hash, hello: &[u8]) -> (hmac::Key, Vec<u8>) {
    let text = [b"EXPERIMENTAL-formola-pair-v2 hello", hello].concat();
    (hmac::Key::new(hmac::HMAC_SHA256, pin), text)
}
impl Pairing {
    fn init(tls: Connection, pin: Hash) -> Self {
        Self {
            directory: None,
            tls,
            pin,
            offer: None,
            hello: None,
            join: None,
            deadline: Instant::now() + std::time::Duration::from_secs(300),
            sent: false,
            confirmed: false,
            other: false,
            read: vec![],
            count: 0,
            failed: false,
            opened: false,
            next: 0,
            out: vec![],
        }
    }
    pub(crate) fn invite(offer: Offer) -> Result<Self> {
        let key =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &SystemRandom::new())
                .map_err(|_| Error::Crypto)?;
        let provider = default_provider();
        let signer = provider
            .key_provider
            .load_private_key(PrivatePkcs8KeyDer::from(key.as_ref().to_vec()).into())
            .map_err(|_| Error::Crypto)?;
        let raw = signer.public_key().ok_or(Error::Crypto)?.as_ref().to_vec();
        let pin = hash(&raw);
        let cert = CertifiedKey::new(vec![CertificateDer::from(raw)], signer);
        let mut config = ServerConfig::builder_with_provider(provider.into())
            .with_protocol_versions(&[&TLS13])
            .map_err(|_| Error::Crypto)?
            .with_no_client_auth()
            .with_cert_resolver(Arc::new(AlwaysResolvesServerRawPublicKeys::new(Arc::new(
                cert,
            ))));
        config.send_tls13_tickets = 0;
        let mut side = Self::init(
            ServerConnection::new(Arc::new(config))
                .map_err(|_| Error::Crypto)?
                .into(),
            pin,
        );
        side.offer = Some(offer);
        Ok(side)
    }
    /// Send the full code independently, via QR or an authenticated conversation.
    pub fn code(&self) -> String {
        BASE32_NOPAD.encode(&self.pin)
    }
    /// The code with its server and workspace, for a message to that person.
    pub fn invitation(&self) -> Result<String> {
        check(self.join.is_none())?;
        let scope = &self.offer.as_ref().ok_or(Error::Invalid)?.scope;
        Ok(Invitation::write(&scope.origin, &scope.handle, &self.pin))
    }
    /// Name the joining device before the two devices first speak.
    pub fn name_device(&mut self, label: &str) -> Result<()> {
        readable(label)?;
        check(!self.sent && self.join.is_some())?;
        self.hello.as_mut().ok_or(Error::Invalid)?.label = Some(label.into());
        Ok(())
    }
    /// Whether the other device has spoken. Nothing about the workspace has
    /// been sent to it yet.
    pub fn arrived(&self) -> bool {
        self.count > 0
    }
    pub(crate) fn move_to(&mut self, scope: &Scope, at: Head) -> Result<()> {
        self.live()?;
        let offer = self.offer.as_mut().ok_or(Error::Invalid)?;
        check(!self.sent && self.join.is_none() && offer.scope == *scope)?;
        offer.at = at;
        Ok(())
    }
    pub fn mailbox(&self) -> Hash {
        hash(&self.pin[..16])
    }
    /// Use the independently confirmed operator and a fresh published account alias when applicable.
    pub fn join(code: &str, relay: &wire::Relay, alias: Option<Id>) -> Result<Self> {
        Self::with_access(code, relay, Access::fresh([0; 32])?, alias)
    }
    /// A mailbox reference for directory pairing. Keep the full pin independent.
    pub fn reference(code: &str) -> Result<String> {
        let pin = Self::decode_code(code)?;
        Ok(hex::encode(hash(&pin[..16])))
    }
    fn decode_code(code: &str) -> Result<Hash> {
        if code.len() != 52 {
            return Err(Error::Invalid);
        }
        let pin = BASE32_NOPAD
            .decode(code.as_bytes())
            .map_err(|_| Error::Invalid)?
            .try_into()
            .map_err(|_| Error::Invalid)?;
        Ok(pin)
    }
    pub(crate) fn with_access(
        code: &str,
        relay: &Relay,
        access: Access,
        alias: Option<Id>,
    ) -> Result<Self> {
        let pin = Self::decode_code(code)?;
        let mut config = ClientConfig::builder_with_provider(default_provider().into())
            .with_protocol_versions(&[&TLS13])
            .map_err(|_| Error::Crypto)?
            .dangerous()
            .with_custom_certificate_verifier(Arc::new(Pin(pin)))
            .with_no_client_auth();
        config.resumption = Resumption::disabled();
        let tls = ClientConnection::new(
            Arc::new(config),
            ServerName::try_from("pairing.invalid").map_err(|_| Error::Invalid)?,
        )
        .map_err(|_| Error::Crypto)?;
        let mut side = Self::init(tls.into(), pin);
        let candidate = mls::Candidate::new()?;
        side.hello = Some(Hello {
            package: candidate.package.clone(),
            device: Uuid::new_v4().to_string(),
            slot: access.slot,
            alias: alias.unwrap_or(access.slot),
            digest: hash(&access.bearer),
            origin: relay.origin().into(),
            label: None,
        });
        side.join = Some((access, candidate));
        Ok(side)
    }
    pub(crate) fn live(&self) -> Result<()> {
        if self.failed {
            return Err(Error::Cancelled);
        }
        if Instant::now() >= self.deadline {
            return Err(Error::Expired);
        }
        Ok(())
    }
    fn send(&mut self, b: &[u8]) -> Result<()> {
        if b.len() > MAX - 128 {
            return Err(Error::Limit);
        }
        let mut out = self.tls.writer();
        out.write_all(&(b.len() as u16).to_be_bytes())
            .and_then(|_| out.write_all(b))
            .map_err(|_| Error::Crypto)
    }
    fn flight(&mut self, mut input: &[u8]) -> Result<Vec<u8>> {
        if !input.is_empty() {
            if self.count == 0 {
                let (hello, proof) = input.split_last_chunk::<PROOF>().ok_or(Error::Unverified)?;
                let (key, text) = greeting(&self.pin, hello);
                hmac::verify(&key, &text, proof).map_err(|_| Error::Unverified)?;
                input = hello;
            }
            self.count += 1;
        }
        if input.len() > MAX || self.count > 24 {
            return Err(Error::Limit);
        }
        while !input.is_empty() {
            if self.tls.read_tls(&mut input).map_err(|_| Error::Invalid)? == 0 {
                return Err(Error::Invalid);
            }
            self.tls
                .process_new_packets()
                .map_err(|_| Error::Unverified)?;
        }
        if !self.tls.is_handshaking() {
            if !self.sent {
                let data = if let Some(offer) = &self.offer {
                    encode(offer)?
                } else {
                    encode(self.hello.as_ref().ok_or(Error::Invalid)?)?
                };
                self.send(&data)?;
                self.sent = true;
            }
            let mut part = [0; MAX];
            loop {
                match self.tls.reader().read(&mut part) {
                    Ok(0) => return Err(Error::Cancelled),
                    Ok(n) => self.read.extend(&part[..n]),
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => break,
                    Err(_) => return Err(Error::Invalid),
                }
                if self.read.len() > MAX {
                    return Err(Error::Limit);
                }
            }
            while self.read.len() >= 2 {
                let n = usize::from(u16::from_be_bytes([self.read[0], self.read[1]]));
                if n + 2 > self.read.len() {
                    break;
                }
                let data = &self.read[2..2 + n];
                if self.offer.is_none() {
                    self.offer = Some(decode(data)?);
                } else if self.hello.is_none() {
                    self.hello = Some(decode(data)?);
                } else {
                    check(!self.other && data == b"confirmed")?;
                    self.other = true;
                }
                self.read.drain(..n + 2);
            }
        }
        let mut out = vec![];
        while self.tls.wants_write() {
            if self.tls.write_tls(&mut out).map_err(|_| Error::Crypto)? == 0 {
                return Err(Error::Invalid);
            }
        }
        if !out.is_empty() {
            // The joining device always speaks first.
            if self.count == 0 {
                let (key, text) = greeting(&self.pin, &out);
                out.extend(hmac::sign(&key, &text).as_ref());
            }
            self.count += 1;
        }
        if out.len() > MAX || self.count > 24 {
            return Err(Error::Limit);
        }
        Ok(out)
    }
    /// Pass empty input to start the joiner or drain confirmation. Forward only returned TLS bytes.
    pub fn exchange(&mut self, input: &[u8]) -> Result<Vec<u8>> {
        self.live()?;
        self.failed = true;
        let out = self.flight(input)?;
        self.failed = false;
        Ok(out)
    }
    /// Read at most one flight and write at most one. A connection problem
    /// keeps the exact flight for another try before the invitation expires.
    /// `Revoked` means the service closed this channel. Any other failure ends
    /// this pairing for good.
    pub(crate) fn advance(&mut self, post: &mut impl Post) -> Result<()> {
        self.live()?;
        let result = self.step(post);
        if !matches!(
            result,
            Ok(())
                | Err(Error::Waiting
                    | Error::Offline
                    | Error::Unknown
                    | Error::Throttled(_)
                    | Error::Cancelled
                    | Error::Revoked)
        ) {
            self.failed = true;
        }
        result
    }
    fn step(&mut self, post: &mut impl Post) -> Result<()> {
        if self.out.is_empty() {
            self.out = self.exchange(&[])?;
        }
        if self.out.is_empty() {
            let flight = post.get(self.next)?;
            self.next += 1;
            self.out = self.exchange(&flight)?;
        }
        while !self.out.is_empty() {
            match post.put(self.next, &self.out) {
                Ok(()) => self.out.clear(),
                Err(Error::Conflict) => {
                    let flight = post.get(self.next)?;
                    if flight == self.out {
                        // This flight arrived earlier and only its reply was lost.
                        self.out.clear();
                    } else {
                        // Both sides spoke at once. Each direction keeps its own order.
                        let more = self.exchange(&flight)?;
                        self.out.extend(more);
                        if self.out.len() > MAX {
                            return Err(Error::Limit);
                        }
                    }
                }
                Err(other) => return Err(other),
            }
            self.next += 1;
        }
        Ok(())
    }
    /// Both people confirmed and this side's confirmation was delivered.
    pub fn agreed(&self) -> bool {
        self.ready().is_ok()
    }
    /// Time left before the invitation expires.
    pub fn remaining(&self) -> std::time::Duration {
        self.deadline.saturating_duration_since(Instant::now())
    }
    /// The five minutes began when the invitation was made, not when this
    /// device took it up.
    pub(crate) fn ends_in(&mut self, seconds: u64) {
        let end = Instant::now() + std::time::Duration::from_secs(seconds);
        self.deadline = self.deadline.min(end);
    }
    pub fn compare(&self) -> Result<Comparison> {
        self.live()?;
        let (offer, hello) = self
            .offer
            .as_ref()
            .zip(self.hello.as_ref())
            .ok_or(Error::Review)?;
        check(
            offer.scope.origin == hello.origin
                && hello.slot != offer.slot
                && formola_core::valid_id(&offer.workspace),
        )?;
        if let Some(label) = &hello.label {
            readable(label)?;
        }
        if let Some((auth, _)) = &self.join {
            check(auth.handle == [0; 32] || auth.handle == offer.scope.handle)?;
        }
        if let Some(link) = &self.directory {
            check(hello.alias == link.alias)?;
        }
        let pin = mls::package_pin(&hello.package)?;
        check(pin != offer.scope.owner)?;
        let context = encode(&(
            1u8,
            "owner",
            "member",
            self.pin,
            offer,
            hello,
            pin,
            mls::package_ref(&hello.package)?,
        ))?;
        let bytes = self
            .tls
            .export_keying_material([0; 32], b"EXPERIMENTAL-formola-pair-v2", Some(&context))
            .map_err(|_| Error::Crypto)?;
        let words = compare_words(&bytes);
        Ok(Comparison {
            words,
            workspace: offer.workspace.clone(),
            origin: hello.origin.clone(),
            handle: hex::encode(offer.scope.handle),
            person: offer.person.clone(),
            name: offer.name.clone(),
            device: hello.device.clone(),
            label: hello.label.clone(),
            owner_alias: offer.alias,
            member_alias: hello.alias,
        })
    }
    /// Call only after both identities and the other screen's six words were independently checked.
    pub fn confirm(&mut self, other: &[&str]) -> Result<()> {
        let words = self.compare()?.words;
        self.failed = true;
        check(other == words && !self.confirmed)?;
        self.send(b"confirmed")?;
        self.confirmed = true;
        self.failed = false;
        Ok(())
    }
    fn ready(&self) -> Result<()> {
        self.live()?;
        check(self.confirmed && self.other && self.delivered())
    }
    /// This person answered and that answer reached the service.
    pub fn answered(&self) -> bool {
        !self.failed && self.confirmed && self.delivered()
    }
    fn delivered(&self) -> bool {
        self.read.is_empty() && self.out.is_empty() && !self.tls.wants_write()
    }
    pub fn admission(&self) -> Result<Admission> {
        self.ready()?;
        check(self.join.is_none())?;
        Ok(Admission {
            reply: None,
            offer: self.offer.clone().ok_or(Error::Invalid)?,
            hello: self.hello.clone().ok_or(Error::Invalid)?,
            deadline: self.deadline,
        })
    }
    /// The joining device is done once its own answer was delivered. The
    /// pinned owner signs its admission only after both people answered, and
    /// that closes this channel, often before the last message is read here.
    /// What stays behind can still tell whether the owner closed it.
    pub fn finish(&mut self) -> Result<Joiner> {
        check(self.answered())?;
        let offer = self.offer.clone().ok_or(Error::Invalid)?;
        let hello = self.hello.clone().ok_or(Error::Invalid)?;
        let (mut access, candidate) = self.join.take().ok_or(Error::Invalid)?;
        access.handle = offer.scope.handle;
        Ok(Joiner {
            offer,
            access,
            candidate,
            hello,
            frames: vec![],
        })
    }
}

/// The independent server's mailbox. One is open per workspace at a time.
pub struct Mailbox<'a> {
    relay: &'a Relay,
    access: Access,
}
impl Post for Mailbox<'_> {
    fn put(&mut self, index: usize, flight: &[u8]) -> Result<()> {
        self.relay
            .mail(&self.access, "send", index as u8, None, flight)?;
        Ok(())
    }
    fn get(&mut self, index: usize) -> Result<Vec<u8>> {
        self.relay
            .mail(&self.access, "receive", index as u8, None, &[])
            .map(|mail| mail.flight)
    }
}
impl<'a> Mailbox<'a> {
    fn open(
        relay: &'a Relay,
        auth: &Access,
        handle: Hash,
        p: &mut Pairing,
        op: &str,
    ) -> Result<Self> {
        let mut access = Access {
            handle,
            slot: auth.slot,
            bearer: auth.bearer,
            account: auth.account,
        };
        let mail = relay.mail(&access, op, 0, Some(&hex::encode(p.mailbox())), &[])?;
        if let Some(handle) = mail.handle {
            access.handle = handle;
        }
        if let Some(left) = mail.left {
            p.ends_in(left);
        }
        Ok(Self { relay, access })
    }
    /// Advance at most one incoming and one outgoing flight. Call after each
    /// explicit confirmation too.
    pub fn advance(&mut self, p: &mut Pairing) -> Result<()> {
        p.advance(self)
    }
    /// Release the workspace's one mailbox before it expires by itself.
    pub fn abort(self) -> Result<()> {
        self.relay.mail(&self.access, "abort", 0, None, &[])?;
        Ok(())
    }
}
impl Device {
    pub fn mailbox<'a>(
        &mut self,
        w: &formola_store::Workspace,
        relay: &'a Relay,
        invitation: &mut Pairing,
    ) -> Result<Mailbox<'a>> {
        let _lock = crate::SyncLease::take(w)?;
        let r = self.load(w)?;
        r.active(relay)?;
        r.owner()?;
        invitation.live()?;
        check(!invitation.opened && invitation.directory.is_none() && invitation.join.is_none())?;
        invitation.opened = true;
        let offer = invitation.offer.as_ref().ok_or(Error::Invalid)?;
        check(offer.scope == r.scope && offer.at == r.at && offer.slot == r.access.slot)?;
        Mailbox::open(relay, &r.access, r.scope.handle, invitation, "invite")
    }
}
impl Pairing {
    /// Open the recipient's mailbox. A copied invitation names the workspace.
    /// For a typed code this server says which one it opened, and the owner's
    /// pinned offer must agree before anything is compared.
    pub fn mailbox_join<'a>(
        &mut self,
        relay: &'a Relay,
        handle: Option<&str>,
    ) -> Result<Mailbox<'a>> {
        self.live()?;
        check(
            !self.opened
                && self
                    .hello
                    .as_ref()
                    .is_some_and(|h| h.origin == relay.origin()),
        )?;
        self.opened = true;
        let (auth, _) = self.join.as_mut().ok_or(Error::Invalid)?;
        check(auth.handle == [0; 32])?;
        if let Some(handle) = handle {
            auth.handle = wire::unhex(handle)?;
            check(auth.handle != [0; 32])?;
        }
        let (mut auth, candidate) = self.join.take().ok_or(Error::Invalid)?;
        let mail = Mailbox::open(relay, &auth, auth.handle, self, "pair")?;
        auth.handle = mail.access.handle;
        self.join = Some((auth, candidate));
        Ok(mail)
    }
}

fn compare_words(bytes: &Hash) -> [&'static str; 6] {
    std::array::from_fn(|i| {
        let mut word = 0;
        for bit in i * 11..i * 11 + 11 {
            word = (word << 1) | usize::from((bytes[bit / 8] >> (7 - bit % 8)) & 1)
        }
        bip39::Language::English.word_list()[word]
    })
}
#[test]
fn dictionary_and_bit_order() {
    let text = bip39::Language::English.word_list().join("\n") + "\n";
    assert_eq!(
        hex::encode(hash(text.as_bytes())),
        "2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda"
    );
    let bytes = std::array::from_fn(|i| i as u8);
    assert_eq!(
        compare_words(&bytes),
        ["abandon", "amount", "liar", "amount", "expire", "adjust"]
    );
}

#[cfg(test)]
fn offer(relay: &Relay) -> Result<Offer> {
    let (signer, _) = recovery::Signer::new()?;
    Ok(Offer {
        profile: Default::default(),
        scope: Scope {
            origin: relay.origin().into(),
            handle: [1; 32],
            owner: [2; 32],
            verifier: signer.verifier()?,
        },
        workspace: id(),
        at: Head {
            r#gen: 1,
            head: 0,
            prev: [3; 32],
        },
        slot: [4; 16],
        alias: [4; 16],
        person: id(),
        name: "Second device".into(),
    })
}
#[test]
fn whoever_runs_the_mailbox_cannot_speak_first() -> Result<()> {
    let relay = Relay::loopback(1234);
    // The reference is all a server is told. It pretends to have the code.
    let mut owner = Pairing::invite(offer(&relay)?)?;
    let mut stranger = Pairing::join(&BASE32_NOPAD.encode(&owner.mailbox()), &relay, None)?;
    let hello = stranger.exchange(&[])?;
    assert_eq!(owner.exchange(&hello), Err(Error::Unverified));
    assert!(!owner.arrived());
    // One attempt is all there is, even for the right device.
    let hello = Pairing::join(&owner.code(), &relay, None)?.exchange(&[])?;
    assert_eq!(owner.exchange(&hello), Err(Error::Cancelled));

    // Without a proof, or with one for another message, there is no answer.
    for cut in [PROOF, 0] {
        let mut owner = Pairing::invite(offer(&relay)?)?;
        let mut hello = Pairing::join(&owner.code(), &relay, None)?.exchange(&[])?;
        hello.truncate(hello.len() - cut);
        hello[60] ^= 1;
        assert_eq!(owner.exchange(&hello), Err(Error::Unverified));
    }
    let owner = Pairing::invite(offer(&relay)?)?;
    let mut join = Pairing::join(&owner.code(), &relay, None)?;
    // The new device checks in turn. Another owner's key ends the attempt.
    let mut other = Pairing::invite(offer(&relay)?)?;
    let hello = join.exchange(&[])?;
    assert_eq!(other.exchange(&hello), Err(Error::Unverified));
    let mut other = Pairing::invite(offer(&relay)?)?;
    other.pin = owner.pin;
    let reply = other.exchange(&hello)?;
    assert_eq!(join.exchange(&reply), Err(Error::Unverified));
    Ok(())
}
#[test]
fn a_lost_reply_or_two_answers_at_once_keep_one_channel() -> Result<()> {
    use std::{cell::RefCell, rc::Rc};
    /// A mailbox that stores a message, then loses every second reply to it.
    struct Flaky(Rc<RefCell<Vec<Vec<u8>>>>, u8);
    impl Post for Flaky {
        fn put(&mut self, index: usize, flight: &[u8]) -> Result<()> {
            let mut all = self.0.borrow_mut();
            if index != all.len() {
                return Err(Error::Conflict);
            }
            all.push(flight.into());
            self.1 += 1;
            if self.1.is_multiple_of(2) {
                return Err(Error::Unknown);
            }
            Ok(())
        }
        fn get(&mut self, index: usize) -> Result<Vec<u8>> {
            self.0.borrow().get(index).cloned().ok_or(Error::Waiting)
        }
    }
    let relay = Relay::loopback(1234);
    let mut owner = Pairing::invite(offer(&relay)?)?;
    let mut guest = Pairing::join(&owner.code(), &relay, None)?;
    let shared = Rc::new(RefCell::new(vec![]));
    let mut left = Flaky(shared.clone(), 0);
    let mut right = Flaky(shared.clone(), 1);
    let mut turns = 0;
    while owner.compare().is_err() || guest.compare().is_err() {
        for (side, post) in [(&mut guest, &mut right), (&mut owner, &mut left)] {
            match side.advance(post) {
                Ok(()) | Err(Error::Waiting | Error::Unknown) => {}
                Err(e) => return Err(e),
            }
        }
        turns += 1;
        assert!(turns < 12);
    }
    let words = owner.compare()?.words;
    owner.confirm(&words)?;
    guest.confirm(&words)?;
    while !(owner.agreed() && guest.agreed()) {
        for (side, post) in [(&mut owner, &mut left), (&mut guest, &mut right)] {
            match side.advance(post) {
                Ok(()) | Err(Error::Waiting | Error::Unknown) => {}
                Err(e) => return Err(e),
            }
        }
        turns += 1;
        assert!(turns < 24);
    }
    assert!(shared.borrow().len() <= 8);
    owner.admission()?;
    guest.finish()?;
    Ok(())
}
