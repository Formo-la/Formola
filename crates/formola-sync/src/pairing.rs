//! A pinned TLS 1.3 channel over an untrusted, bounded, one-use mailbox.
use super::*;
use super::{
    recovery::Scope,
    wire::{Access, Head},
};
use aws_lc_rs::{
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
}
pub struct Admission {
    pub(crate) offer: Offer,
    pub(crate) hello: Hello,
    pub(crate) deadline: Instant,
}
pub struct Joiner {
    pub(crate) offer: Offer,
    pub(crate) access: Access,
    pub(crate) hello: Hello,
    pub(crate) candidate: mls::Candidate,
}

/// Display on both trusted devices. The words alone are never an identity or a transport credential.
pub struct Comparison {
    pub words: [&'static str; 6],
    pub device: String,
    pub person: String,
    pub name: String,
    pub origin: String,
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
}
const MAX: usize = 16384;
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
                .map_err(|_| Error::Authentication)?;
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
    pub fn compare(&self) -> Result<Comparison> {
        self.live()?;
        let (offer, hello) = self
            .offer
            .as_ref()
            .zip(self.hello.as_ref())
            .ok_or(Error::Review)?;
        check(offer.scope.origin == hello.origin && hello.slot != offer.slot)?;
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
            origin: hello.origin.clone(),
            person: offer.person.clone(),
            name: offer.name.clone(),
            device: hello.device.clone(),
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
        check(self.confirmed && self.other && self.read.is_empty() && !self.tls.wants_write())
    }
    pub fn admission(self) -> Result<Admission> {
        self.ready()?;
        check(self.join.is_none())?;
        Ok(Admission {
            offer: self.offer.ok_or(Error::Invalid)?,
            hello: self.hello.ok_or(Error::Invalid)?,
            deadline: self.deadline,
        })
    }
    pub fn finish(self) -> Result<Joiner> {
        self.ready()?;
        let (mut access, candidate) = self.join.ok_or(Error::Invalid)?;
        let offer = self.offer.ok_or(Error::Invalid)?;
        access.handle = offer.scope.handle;
        Ok(Joiner {
            offer,
            access,
            candidate,
            hello: self.hello.ok_or(Error::Invalid)?,
        })
    }
}

/// A single current, bounded mailbox. Read and write in global message order
/// during an explicit pairing attempt. A missing next message is `Waiting`.
pub struct Mailbox {
    access: Access,
    origin: String,
    index: u8,
    deadline: Instant,
}
impl Mailbox {
    fn open(relay: &Relay, auth: &Access, handle: Hash, p: &Pairing, op: &str) -> Result<Self> {
        let access = Access {
            handle,
            slot: auth.slot,
            bearer: auth.bearer,
        };
        relay.mail(&access, op, 0, Some(&hex::encode(p.mailbox())), &[])?;
        Ok(Self {
            access,
            origin: relay.origin().into(),
            index: 0,
            deadline: p.deadline,
        })
    }
    fn check(&self, relay: &Relay) -> Result<()> {
        if Instant::now() >= self.deadline {
            return Err(Error::Expired);
        }
        check(relay.origin() == self.origin)
    }
    /// Send a previously generated TLS flight, retrying with exactly those bytes only.
    pub fn send(&mut self, relay: &Relay, flight: &[u8]) -> Result<()> {
        self.check(relay)?;
        if flight.is_empty() {
            return Err(Error::Invalid);
        }
        relay.mail(&self.access, "send", self.index, None, flight)?;
        self.index += 1;
        Ok(())
    }
    pub fn receive(&mut self, relay: &Relay) -> Result<Vec<u8>> {
        self.check(relay)?;
        let raw = relay.mail(&self.access, "receive", self.index, None, &[])?;
        self.index += 1;
        Ok(raw)
    }
    pub fn abort(self, relay: &Relay) -> Result<()> {
        self.check(relay)?;
        relay.mail(&self.access, "abort", 0, None, &[])?;
        Ok(())
    }
}
impl Device {
    pub fn mailbox(
        &mut self,
        w: &formola_store::Workspace,
        relay: &Relay,
        invitation: &mut Pairing,
    ) -> Result<Mailbox> {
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
    /// Open the recipient's mailbox using the separately transferred opaque handle.
    pub fn mailbox_join(&mut self, relay: &Relay, handle: &str) -> Result<Mailbox> {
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
        auth.handle = wire::unhex(handle)?;
        let (auth, _) = self.join.as_ref().ok_or(Error::Invalid)?;
        Mailbox::open(relay, auth, auth.handle, self, "pair")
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
