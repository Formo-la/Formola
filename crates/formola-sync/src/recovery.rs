//! One signed, encrypted archive for the MLS group and the independently held offline kit.
use super::*;
use age::{pq, secrecy::ExposeSecret};
use aws_lc_rs::{
    rand::SystemRandom,
    signature::{
        ECDSA_P256_SHA256_FIXED, ECDSA_P256_SHA256_FIXED_SIGNING, EcdsaKeyPair, KeyPair,
        UnparsedPublicKey,
    },
};
use coset::{CborSerializable, CoseSign1, CoseSign1Builder, HeaderBuilder, iana::Algorithm};
use std::io::Write;
use wire::{Frame, Head, Kind};
use zeroize::{ZeroizeOnDrop, Zeroizing};

const ARCHIVE_CONTEXT: &[u8] = b"Formola checkpoint 1";
const RECEIPT_CONTEXT: &[u8] = b"Formola publication 1";

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq)]
pub(crate) struct Scope {
    pub origin: String,
    pub handle: Hash,
    pub owner: Hash,
    #[serde(with = "serde_bytes")]
    pub verifier: Vec<u8>,
}
#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
pub(crate) struct Signer {
    #[serde(with = "serde_bytes")]
    key: Vec<u8>,
    pub recipient: String,
    pub version: u32,
}
#[derive(Serialize, Deserialize, PartialEq, Eq, Clone)]
pub(crate) struct Floor {
    pub r#gen: u32,
    pub digest: Hash,
}
#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
pub struct RecoveryKit {
    #[zeroize(skip)]
    pub(crate) scope: Scope,
    #[zeroize(skip)]
    pub(crate) floor: Floor,
    version: u32,
    secret: String,
}
#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
pub(crate) struct Manifest {
    pub key: String,
    pub digest: Hash,
}
#[derive(Serialize, Deserialize)]
pub(crate) struct Archive {
    format: u8,
    schema: u8,
    scope_hash: Hash,
    handle: Hash,
    pub r#gen: u32,
    pub prior: Head,
    pub previous: Hash,
    pub cut: Id,
    pub seconds: u64,
    pub version: u32,
    parts: Vec<(Id, u32, Hash)>,
    whole: Hash,
}
fn header() -> coset::Header {
    HeaderBuilder::new().algorithm(Algorithm::ESP256).build()
}
fn unsigned(payload: Vec<u8>) -> CoseSign1Builder {
    CoseSign1Builder::new().protected(header()).payload(payload)
}
fn verify(scope: &Scope, signed: &[u8], context: &[u8]) -> Result<Vec<u8>> {
    if signed.len() > FRAME {
        return Err(Error::Limit);
    }
    let sign = CoseSign1::from_slice(signed).map_err(|_| Error::Authentication)?;
    let payload = sign.payload.as_ref().ok_or(Error::Authentication)?;
    // Accept only the exact protected algorithm, no unprotected headers or detached content.
    let canonical = unsigned(payload.clone())
        .signature(sign.signature.clone())
        .build()
        .to_vec()
        .map_err(|_| Error::Invalid)?;
    check(canonical == signed)?;
    let verifier = UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &scope.verifier);
    sign.verify_signature(context, |sig, msg| verifier.verify(msg, sig))
        .map_err(|_| Error::Authentication)?;
    Ok(payload.clone())
}
impl Signer {
    pub fn new() -> Result<(Self, String)> {
        let key =
            EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &SystemRandom::new())
                .map_err(|_| Error::Crypto)?;
        let mut s = Self {
            key: key.as_ref().to_vec(),
            recipient: String::new(),
            version: 0,
        };
        let secret = s.rotate()?;
        Ok((s, secret))
    }
    pub fn rotate(&mut self) -> Result<String> {
        self.version = self.version.checked_add(1).ok_or(Error::Limit)?;
        let id = pq::Identity::generate();
        self.recipient = id.to_public().to_string();
        Ok(id.to_string().expose_secret().to_string())
    }
    fn signer(&self) -> Result<EcdsaKeyPair> {
        EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_FIXED_SIGNING, &self.key)
            .map_err(|_| Error::Crypto)
    }
    pub fn verifier(&self) -> Result<Vec<u8>> {
        Ok(self.signer()?.public_key().as_ref().to_vec())
    }
    fn sign(&self, bytes: Vec<u8>, context: &[u8]) -> Result<Vec<u8>> {
        let key = self.signer()?;
        unsigned(bytes)
            .try_create_signature(context, |msg| {
                key.sign(&SystemRandom::new(), msg)
                    .map(|sig| sig.as_ref().to_vec())
            })
            .map_err(|_| Error::Crypto)?
            .build()
            .to_vec()
            .map_err(|_| Error::Crypto)
    }
    pub fn receipt(&self, scope: &Scope, floor: &Floor) -> Result<Vec<u8>> {
        self.sign(encode(&(scope, floor, self.version))?, RECEIPT_CONTEXT)
    }
}
impl Archive {
    pub fn new(
        scope: Scope,
        prior: Head,
        previous: Hash,
        cut: Id,
        seconds: u64,
        version: u32,
    ) -> Result<Self> {
        let r#gen = prior.r#gen.checked_add(1).ok_or(Error::Limit)?;
        Ok(Self {
            format: 1,
            schema: 2,
            scope_hash: hash(&encode(&scope)?),
            handle: scope.handle,
            r#gen,
            prior,
            previous,
            cut,
            seconds,
            version,
            parts: vec![],
            whole: [0; 32],
        })
    }
    pub fn encrypt(mut self, signer: &Signer, data: &[u8]) -> Result<(Manifest, Vec<Frame>)> {
        if data.len() > ARCHIVE {
            return Err(Error::Large);
        }
        let private = pq::Identity::generate();
        let recipients = [
            private.to_public(),
            signer.recipient.parse().map_err(|_| Error::Crypto)?,
        ];
        let enc =
            age::Encryptor::with_recipients(recipients.iter().map(|r| r as &dyn age::Recipient))
                .map_err(|_| Error::Crypto)?;
        let mut output = enc.wrap_output(Vec::new()).map_err(|_| Error::Crypto)?;
        output.write_all(data).map_err(|_| Error::Crypto)?;
        let encrypted = output.finish().map_err(|_| Error::Crypto)?;
        self.whole = hash(&encrypted);
        let mut frames = vec![];
        for part in encrypted.chunks(FRAME) {
            let id = random()?;
            self.parts.push((id, part.len() as u32, hash(part)));
            frames.push(Frame {
                id,
                kind: Some(Kind::Archive),
                data: part.to_vec(),
            });
        }
        let payload = encode(&self)?;
        let digest = hash(&payload);
        let descriptor = signer.sign(payload, ARCHIVE_CONTEXT)?;
        if descriptor.len() > FRAME || descriptor.len() + encrypted.len() > ARCHIVE {
            return Err(Error::Large);
        }
        frames.insert(
            0,
            Frame {
                id: random()?,
                kind: Some(Kind::Descriptor),
                data: descriptor,
            },
        );
        Ok((
            Manifest {
                key: private.to_string().expose_secret().to_string(),
                digest,
            },
            frames,
        ))
    }
    pub fn decrypt(
        scope: &Scope,
        secret: &str,
        frames: &[Frame],
    ) -> Result<(Self, Hash, Zeroizing<Vec<u8>>)> {
        let (descriptor, parts) = frames.split_first().ok_or(Error::Invalid)?;
        check(descriptor.kind == Some(Kind::Descriptor))?;
        let bytes = verify(scope, &descriptor.data, ARCHIVE_CONTEXT)?;
        let info: Self = decode(&bytes)?;
        check(
            encode(&info)? == bytes
                && info.format == 1
                && info.schema == 2
                && info.scope_hash == hash(&encode(scope)?)
                && info.handle == scope.handle
                && info.r#gen > 0
                && info.prior.r#gen == info.r#gen - 1
                && info.parts.len() == parts.len()
                && !parts.is_empty()
                && parts.len() <= 510,
        )?;
        let mut buf = vec![];
        let mut seen = std::collections::BTreeSet::from([descriptor.id]);
        for ((id, size, digest), part) in info.parts.iter().zip(parts) {
            check(
                part.kind == Some(Kind::Archive)
                    && (1..=FRAME).contains(&part.data.len())
                    && seen.insert(part.id)
                    && *id == part.id
                    && *size as usize == part.data.len()
                    && hash(&part.data) == *digest,
            )?;
            if buf.len() + part.data.len() > ARCHIVE {
                return Err(Error::Limit);
            }
            buf.extend(&part.data)
        }
        check(hash(&buf) == info.whole)?;
        let identity: pq::Identity = secret.parse().map_err(|_| Error::Authentication)?;
        let plain = age::decrypt(&identity, &buf).map_err(|_| Error::Authentication)?;
        Ok((info, hash(&bytes), Zeroizing::new(plain)))
    }
}
impl RecoveryKit {
    pub(crate) fn new(scope: Scope, floor: Floor, version: u32, secret: String) -> Self {
        Self {
            scope,
            floor,
            version,
            secret,
        }
    }
    /// Secret bytes. Only retain independently in a protected store.
    pub fn export(&self) -> Result<Zeroizing<Vec<u8>>> {
        Ok(Zeroizing::new(encode(self)?))
    }
    pub fn import(bytes: &[u8]) -> Result<Self> {
        if bytes.len() > 8192 {
            return Err(Error::Limit);
        }
        let kit: Self = decode(bytes)?;
        check(
            kit.floor.r#gen != 0
                && kit.version != 0
                && kit.scope.verifier.len() == 65
                && kit.scope.verifier[0] == 4
                && kit.secret.parse::<pq::Identity>().is_ok()
                && kit.export()?.as_slice() == bytes,
        )?;
        Ok(kit)
    }
    pub fn floor(&self) -> u32 {
        self.floor.r#gen
    }
    pub fn advance(&mut self, receipt: &[u8]) -> Result<()> {
        let (scope, floor, version): (Scope, Floor, u32) =
            decode(&verify(&self.scope, receipt, RECEIPT_CONTEXT)?)?;
        check(scope == self.scope && version == self.version)?;
        self.check(&floor)?;
        self.floor = floor;
        Ok(())
    }
    fn check(&self, f: &Floor) -> Result<()> {
        if f.r#gen < self.floor.r#gen || f.r#gen == self.floor.r#gen && f != &self.floor {
            return Err(Error::Continuity);
        }
        Ok(())
    }
    pub(crate) fn open(&self, frames: &[Frame]) -> Result<(Archive, Zeroizing<Vec<u8>>)> {
        let (info, digest, plain) = Archive::decrypt(&self.scope, &self.secret, frames)?;
        check(self.version == info.version)?;
        self.check(&Floor {
            r#gen: info.r#gen,
            digest,
        })?;
        if info.prior.r#gen == self.floor.r#gen {
            check(info.previous == self.floor.digest)?;
        }
        Ok((info, plain))
    }
}
impl RecoveryKit {
    pub(crate) fn matches(&self, scope: &Scope, signer: &Signer) -> Result<()> {
        let id: pq::Identity = self.secret.parse().map_err(|_| Error::Authentication)?;
        check(
            &self.scope == scope
                && self.version == signer.version
                && signer.recipient == id.to_public().to_string(),
        )
    }
}

#[test]
fn independent_esp256_vector() -> Result<()> {
    let v: serde_json::Value =
        serde_json::from_str(include_str!("../../../contracts/sync/cose.json")).unwrap();
    let raw = |k: &str| hex::decode(v[k].as_str().unwrap()).unwrap();
    let mut scope = Scope {
        origin: String::new(),
        handle: [0; 32],
        owner: [0; 32],
        verifier: raw("publicKeyX962"),
    };
    let signed = raw("sign1");
    assert_eq!(
        verify(&scope, &signed, ARCHIVE_CONTEXT)?,
        v["payload"].as_str().unwrap().as_bytes()
    );
    assert!(verify(&scope, &signed, RECEIPT_CONTEXT).is_err());
    scope.verifier[8] ^= 1;
    assert!(verify(&scope, &signed, ARCHIVE_CONTEXT).is_err());
    Ok(())
}
