//! Short lived MLS sessions. Restore one current epoch per operation and never persist a prior epoch.
use super::*;
use mls_rs::{
    CipherSuite, CipherSuiteProvider, Client, CryptoProvider, ExtensionList, Group,
    GroupStateStorage, IdentityProvider, MlsMessage, WireFormat,
    client_builder::{BaseConfig, WithCryptoProvider, WithIdentityProvider},
    group::{CommitEffect, ReceivedMessage},
    identity::{CredentialType, SigningIdentity, basic::BasicCredential},
    mls_rules::{CommitOptions, DefaultMlsRules, EncryptionOptions},
    storage_provider::in_memory::{InMemoryGroupStateStorage, InMemoryKeyPackageStorage},
    time::MlsTime,
};
use mls_rs_core::{group::GroupState, identity::MemberValidationContext};
use mls_rs_crypto_awslc::AwsLcCryptoProvider;
use zeroize::ZeroizeOnDrop;

const SUITE: CipherSuite = CipherSuite::P256_AES128;
type Profile = WithCryptoProvider<AwsLcCryptoProvider, WithIdentityProvider<LeafKey, BaseConfig>>;
#[derive(Clone, Debug)]
struct LeafKey;
impl mls_rs::error::IntoAnyError for Error {}

// A basic credential here names a signing key, not a person. Pairing and the
// owner-authenticated roster bind those keys to the authorized device and person.
fn key(id: &SigningIdentity) -> Result<Hash> {
    let fp = hash(id.signature_key.as_bytes());
    check(
        id.credential
            .as_basic()
            .is_some_and(|c| c.identifier() == fp),
    )?;
    Ok(fp)
}
impl IdentityProvider for LeafKey {
    type Error = Error;
    fn validate_member(
        &self,
        id: &SigningIdentity,
        _: Option<MlsTime>,
        _: MemberValidationContext<'_>,
    ) -> Result<()> {
        key(id).map(drop)
    }
    fn validate_external_sender(
        &self,
        _: &SigningIdentity,
        _: Option<MlsTime>,
        _: Option<&ExtensionList>,
    ) -> Result<()> {
        Err(Error::Unverified)
    }
    fn identity(&self, id: &SigningIdentity, _: &ExtensionList) -> Result<Vec<u8>> {
        Ok(key(id)?.to_vec())
    }
    fn valid_successor(
        &self,
        before: &SigningIdentity,
        after: &SigningIdentity,
        _: &ExtensionList,
    ) -> Result<bool> {
        Ok(key(before)? == key(after)?)
    }
    fn supported_types(&self) -> Vec<CredentialType> {
        vec![CredentialType::BASIC]
    }
}
#[derive(Serialize, Deserialize, ZeroizeOnDrop)]
pub(crate) struct Keys {
    #[serde(with = "serde_bytes")]
    secret: Vec<u8>,
    #[serde(with = "serde_bytes")]
    public: Vec<u8>,
}
type Repo = InMemoryGroupStateStorage;
pub(crate) struct Session {
    group: Group<Profile>,
    repo: Repo,
}
pub(crate) struct Candidate {
    keys: Keys,
    packages: InMemoryKeyPackageStorage,
    pub package: Vec<u8>,
}
impl Keys {
    pub fn generate() -> Result<Self> {
        let (secret, public) = AwsLcCryptoProvider::default()
            .cipher_suite_provider(SUITE)
            .ok_or(Error::Crypto)?
            .signature_key_generate()
            .map_err(|_| Error::Crypto)?;
        Ok(Self {
            secret: secret.as_bytes().to_vec(),
            public: public.as_bytes().to_vec(),
        })
    }
    pub fn fingerprint(&self) -> Hash {
        hash(&self.public)
    }
    fn client(&self, repo: Repo, packages: InMemoryKeyPackageStorage) -> Client<Profile> {
        self.client_with_lifetime(repo, packages, 300)
    }
    fn client_with_lifetime(
        &self,
        repo: Repo,
        packages: InMemoryKeyPackageStorage,
        lifetime: u64,
    ) -> Client<Profile> {
        let id = SigningIdentity::new(
            BasicCredential::new(self.fingerprint().to_vec()).into_credential(),
            self.public.clone().into(),
        );
        let rules = DefaultMlsRules::new()
            .with_commit_options(
                CommitOptions::new()
                    .with_path_required(true)
                    .with_ratchet_tree_extension(true),
            )
            .with_encryption_options(EncryptionOptions::new(
                true,
                mls_rs::client_builder::PaddingMode::None,
            ));
        Client::builder()
            .crypto_provider(AwsLcCryptoProvider::default())
            .identity_provider(LeafKey)
            .group_state_storage(repo)
            .key_package_repo(packages)
            .mls_rules(rules)
            .key_package_lifetime(std::time::Duration::from_secs(lifetime))
            .signing_identity(id, self.secret.clone().into(), SUITE)
            .build()
    }
    pub fn create(&self, id: Hash) -> Result<Session> {
        let repo = Repo::new();
        let group = self
            .client(repo.clone(), Default::default())
            .create_group_with_id(id.to_vec(), Default::default(), Default::default(), None)
            .map_err(|_| Error::Crypto)?;
        Ok(Session { group, repo })
    }
    pub fn load(&self, id: Hash, r#gen: u32, bytes: &[u8]) -> Result<Session> {
        let mut repo = Repo::new();
        let stored = GroupState {
            id: id.to_vec(),
            data: bytes.to_vec().into(),
        };
        let Ok(()) = repo.write(stored, vec![], vec![]);
        let group = self
            .client(repo.clone(), Default::default())
            .load_group(&id)
            .map_err(|_| Error::Continuity)?;
        check(
            group.group_id() == id
                && group.cipher_suite() == SUITE
                && group.current_epoch() + 1 == u64::from(r#gen)
                && key(group
                    .current_member_signing_identity()
                    .map_err(|_| Error::Crypto)?)?
                    == self.fingerprint(),
        )?;
        Ok(Session { group, repo })
    }
}
impl Candidate {
    pub fn new() -> Result<Self> {
        Self::generate(300)
    }
    pub fn generate(lifetime: u64) -> Result<Self> {
        let keys = Keys::generate()?;
        let packages = InMemoryKeyPackageStorage::new();
        let package = keys
            .client_with_lifetime(Default::default(), packages.clone(), lifetime)
            .generate_key_package_message(Default::default(), Default::default(), None)
            .map_err(|_| Error::Crypto)?
            .to_bytes()
            .map_err(|_| Error::Crypto)?;
        Ok(Self {
            keys,
            packages,
            package,
        })
    }
    /// Keep the library's one-use private package once, plus its message envelope.
    pub(super) fn save(&self) -> Result<zeroize::Zeroizing<Vec<u8>>> {
        use mls_rs::mls_rs_codec::MlsEncode;
        let (_, data) = self.packages.key_packages().pop().ok_or(Error::Storage)?;
        let header = self
            .package
            .strip_suffix(data.key_package_bytes.as_slice())
            .ok_or(Error::Storage)?;
        let private =
            zeroize::Zeroizing::new(data.mls_encode_to_vec().map_err(|_| Error::Storage)?);
        Ok(encode(&(
            &self.keys,
            serde_bytes::Bytes::new(header),
            serde_bytes::Bytes::new(&private),
        ))?
        .into())
    }
    pub(super) fn restore(bytes: &[u8]) -> Result<Self> {
        use mls_rs::mls_rs_codec::MlsDecode;
        use mls_rs_core::key_package::KeyPackageData;
        let (keys, header, private): (Keys, serde_bytes::ByteBuf, serde_bytes::ByteBuf) =
            decode(bytes)?;
        let private = zeroize::Zeroizing::new(private.into_vec());
        let mut rest = private.as_slice();
        let data = KeyPackageData::mls_decode(&mut rest).map_err(|_| Error::Storage)?;
        check(rest.is_empty())?;
        let package = [header.as_slice(), &data.key_package_bytes].concat();
        check(package_pin(&package)? == keys.fingerprint())?;
        let packages = InMemoryKeyPackageStorage::new();
        packages.insert(package_ref(&package)?, data);
        Ok(Self {
            keys,
            packages,
            package,
        })
    }
    pub fn join(
        self,
        id: Hash,
        r#gen: u32,
        owner: Hash,
        welcome: &[u8],
    ) -> Result<(Keys, Session)> {
        let repo = Repo::new();
        let (group, _) = self
            .keys
            .client(repo.clone(), self.packages)
            .join_group(None, &parse(welcome, WireFormat::Welcome)?, None)
            .map_err(|_| Error::Unverified)?;
        check(
            group.group_id() == id
                && group.cipher_suite() == SUITE
                && group.current_epoch() + 1 == u64::from(r#gen),
        )?;
        let session = Session { group, repo };
        check(session.peer(0)? == owner)?;
        Ok((self.keys, session))
    }
}
fn parse(bytes: &[u8], format: WireFormat) -> Result<MlsMessage> {
    if bytes.len() > FRAME {
        return Err(Error::Limit);
    }
    let msg = MlsMessage::from_bytes(bytes).map_err(|_| Error::Invalid)?;
    check(msg.wire_format() == format && msg.to_bytes().map_err(|_| Error::Invalid)? == bytes)?;
    Ok(msg)
}
pub(crate) fn package_pin(bytes: &[u8]) -> Result<Hash> {
    let msg = parse(bytes, WireFormat::KeyPackage)?;
    let pkg = msg.as_key_package().ok_or(Error::Invalid)?;
    check(pkg.cipher_suite() == SUITE)?;
    key(pkg.signing_identity())
}
pub(crate) enum Rotation<'a> {
    Add(&'a [u8]),
    Remove(Vec<Hash>),
    Refresh,
}
impl Session {
    fn peer(&self, index: u32) -> Result<Hash> {
        key(self
            .group
            .member_at_index(index)
            .ok_or(Error::Unverified)?
            .signing_identity())
    }
    pub fn verify_roster(
        &self,
        profile: crate::stream::Profile,
        owner: Hash,
        mut expected: Vec<Hash>,
    ) -> Result<()> {
        let mut actual = self
            .group
            .roster()
            .members_iter()
            .map(|m| key(m.signing_identity()))
            .collect::<Result<Vec<_>>>()?;
        actual.sort_unstable();
        expected.sort_unstable();
        check(
            self.peer(0)? == owner
                && actual == expected
                && actual.len() <= profile.devices()
                && actual.windows(2).all(|w| w[0] != w[1]),
        )
    }
    pub fn save(mut self) -> Result<Vec<u8>> {
        self.group.write_to_storage().map_err(|_| Error::Storage)?;
        let Ok(value) = self.repo.state(self.group.group_id());
        Ok(value.ok_or(Error::Storage)?.to_vec())
    }
    pub fn seal(&mut self, bytes: &[u8], aad: Vec<u8>) -> Result<Vec<u8>> {
        let out = self
            .group
            .encrypt_application_message(bytes, aad)
            .map_err(|_| Error::Crypto)?
            .to_bytes()
            .map_err(|_| Error::Crypto)?;
        if out.len() > FRAME {
            return Err(Error::Limit);
        }
        Ok(out)
    }
    pub fn open(&mut self, bytes: &[u8], aad: &[u8]) -> Result<(Hash, Vec<u8>)> {
        let msg = parse(bytes, WireFormat::PrivateMessage)?;
        let ReceivedMessage::ApplicationMessage(app) = self
            .group
            .process_incoming_message(msg)
            .map_err(|_| Error::Unverified)?
        else {
            return Err(Error::Unverified);
        };
        check(app.authenticated_data == aad)?;
        Ok((self.peer(app.sender_index)?, app.data().to_vec()))
    }
    pub fn propose(
        &mut self,
        rotation: Rotation<'_>,
        aad: Vec<u8>,
    ) -> Result<(Vec<u8>, Option<Vec<u8>>)> {
        check(self.group.current_member_index() == 0 && !self.group.has_pending_commit())?;
        let mut out = vec![];
        if let Rotation::Remove(pins) = &rotation {
            for pin in pins {
                let leaf = self
                    .group
                    .roster()
                    .members_iter()
                    .find(|m| m.index() != 0 && key(m.signing_identity()) == Ok(*pin))
                    .ok_or(Error::Invalid)?;
                out.push(leaf.index());
            }
        }
        let mut commit = self.group.commit_builder().authenticated_data(aad);
        for leaf in out {
            commit = commit.remove_member(leaf).map_err(|_| Error::Invalid)?
        }
        if let Rotation::Add(package) = rotation {
            commit = commit
                .add_member(parse(package, WireFormat::KeyPackage)?)
                .map_err(|_| Error::Unverified)?
        }
        let out = commit.build().map_err(|_| Error::Unverified)?;
        check(out.commit_message.wire_format() == WireFormat::PrivateMessage)?;
        Ok((
            out.commit_message.to_bytes().map_err(|_| Error::Crypto)?,
            out.welcome_messages
                .first()
                .map(|w| w.to_bytes())
                .transpose()
                .map_err(|_| Error::Crypto)?,
        ))
    }
    pub fn abandon(&mut self) -> Result<()> {
        check(self.group.has_pending_commit())?;
        self.group.clear_pending_commit();
        Ok(())
    }
    pub fn accept(&mut self) -> Result<()> {
        self.group
            .apply_pending_commit()
            .map_err(|_| Error::Continuity)?;
        Ok(())
    }
    pub fn advance(&mut self, bytes: &[u8], aad: &[u8], owner: Hash) -> Result<()> {
        check(self.peer(0)? == owner)?;
        let msg = parse(bytes, WireFormat::PrivateMessage)?;
        let ReceivedMessage::Commit(c) = self
            .group
            .process_incoming_message(msg)
            .map_err(|_| Error::Unverified)?
        else {
            return Err(Error::Unverified);
        };
        check(!c.is_external && c.committer == 0 && c.authenticated_data == aad)?;
        if !matches!(c.effect, CommitEffect::NewEpoch(_)) {
            return Err(Error::Revoked);
        }
        check(self.peer(0)? == owner)
    }
}
pub(crate) fn package_ref(bytes: &[u8]) -> Result<Vec<u8>> {
    let msg = parse(bytes, WireFormat::KeyPackage)?;
    let package = msg.as_key_package().ok_or(Error::Invalid)?;
    let provider = AwsLcCryptoProvider::default()
        .cipher_suite_provider(SUITE)
        .ok_or(Error::Crypto)?;
    package
        .to_reference(&provider)
        .map(|v| v.to_vec())
        .map_err(|_| Error::Unverified)
}
