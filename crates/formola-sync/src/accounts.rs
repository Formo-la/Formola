//! The hosted account client. A session proves who is asking and nothing more.
//! It never joins a group, decrypts a workspace or uploads one by itself.
//! No provider calls, cookie handling or web sign-in.
use crate::{
    Device, DeviceRegistration, Enrollment, Error, Pairing, RecoveryKit, Relay, Result, Setup,
    check, hash, random, wire::unhex,
};
use formola_store::Workspace;
use serde::{Deserialize, Serialize};
use serde_json::json;
use std::collections::BTreeSet;
use zeroize::{ZeroizeOnDrop, Zeroizing};

/// POST only. No dynamic URLs. Headers are borrowed for this operation only.
pub struct Request<'a> {
    pub path: &'static str,
    pub content_type: &'static str,
    pub credential: Option<(&'static str, &'a str)>,
    /// This device's own proof. Only an invitation carries it.
    pub authorization: Option<&'a str>,
    pub body: &'a [u8],
}
impl Request<'_> {
    /// Largest acceptable reply. Only a mailbox transcript exceeds 32 KiB.
    pub fn limit(&self) -> usize {
        if self.path == "/v1/receive" {
            24 * 33 * 1024
        } else {
            32768
        }
    }
}
pub struct Response {
    pub status: u16,
    pub body: Zeroizing<Vec<u8>>,
}
/// Pin one account service for the entire object lifetime. Reject redirects,
/// never log headers or bodies, enforce a deadline and cap replies before
/// allocation at [Request::limit]. Return `Offline`, `Untrusted` or
/// `Incompatible` only when nothing was sent, `Cancelled` before dispatch and
/// `Unknown` for every later failure. Time is UNIX seconds.
pub trait Boundary {
    fn origin(&self) -> &str;
    fn now(&self) -> u64;
    fn post(&mut self, req: Request<'_>, cancel: &dyn Fn() -> bool) -> Result<Response>;
}
mod http;
mod mailbox;
pub use http::Service;
pub(crate) use mailbox::Binding;
const INIT: &str = "x-formola-initiator";
const SESSION: &str = "x-formola-session";
const URL: &str = "https://github.com/login/device";
type Cancel<'a> = &'a dyn Fn() -> bool;
fn exchange(
    b: &mut impl Boundary,
    path: &'static str,
    credential: Option<(&'static str, &str)>,
    body: impl Serialize,
    cancel: Cancel<'_>,
) -> Result<Response> {
    post(b, path, credential, None, body, cancel)
}
fn post(
    b: &mut impl Boundary,
    path: &'static str,
    credential: Option<(&'static str, &str)>,
    authorization: Option<&str>,
    body: impl Serialize,
    cancel: Cancel<'_>,
) -> Result<Response> {
    let body = Zeroizing::new(serde_json::to_vec(&body).map_err(|_| Error::Invalid)?);
    if body.len() > if path == "/v1/send" { 33 * 1024 } else { 32768 } {
        return Err(Error::Limit);
    }
    if cancel() {
        return Err(Error::Cancelled);
    }
    check(matches!(path, "/v1/invite" | "/v1/enroll") == authorization.is_some())?;
    let request = Request {
        path,
        content_type: "application/json",
        credential,
        authorization,
        body: &body,
    };
    let limit = request.limit();
    let reply = b.post(request, cancel)?;
    match reply.status {
        200 | 202 if reply.body.len() <= limit => Ok(reply),
        400 => Err(Error::Invalid),
        401 => Err(Error::Authentication),
        // Signed in and still refused. Before that, this is the sign-in itself.
        403 if matches!(credential, Some((SESSION, _))) => Err(Error::Revoked),
        403 => Err(Error::Authentication),
        409 => Err(Error::Conflict),
        413 => Err(Error::Limit),
        429 => Err(match crate::wire::throttle(&reply.body) {
            Error::Throttled(seconds) if seconds > 0 => Error::Throttled(seconds),
            _ => Error::Throttled(60),
        }),
        _ => Err(Error::Unknown),
    }
}
fn parse<T: serde::de::DeserializeOwned>(r: &Response, status: u16) -> Result<T> {
    if r.status != status {
        return Err(Error::Unknown);
    }
    // A malformed success may still correspond to a committed mutation.
    serde_json::from_slice(&r.body).map_err(|_| Error::Unknown)
}
/// Clocks differ. A service whose clock is slightly ahead is not an attack.
const SKEW: u64 = 300;
fn expires(now: u64, end: u64, lifetime: u64) -> Result<()> {
    if end <= now {
        return Err(Error::Expired);
    }
    check(end - now <= lifetime + SKEW)
}
#[derive(Deserialize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
struct Challenge {
    transaction: String,
    code: String,
    url: String,
    interval: u64,
    expires: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Interval {
    pending: bool,
    interval: u64,
}
/// Compare this exact numeric GitHub identity before confirmation. A false
/// revocation result must be disclosed even though the grant was discarded.
/// The service passes `login` and `name` along once and never keeps them.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub account: String,
    pub revoked: bool,
    #[serde(default)]
    pub login: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}
/// One signed-in place. The name is opaque and useless as a credential.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Session {
    pub id: String,
    pub issued: u64,
    pub expires: u64,
    #[serde(default)]
    pub current: bool,
}
fn listed(sessions: Vec<Session>) -> Result<Vec<Session>> {
    check(sessions.len() <= 8 && sessions.iter().filter(|s| s.current).count() <= 1)?;
    for s in &sessions {
        unhex::<32>(&s.id)?;
        check(s.issued < s.expires)?;
    }
    Ok(sessions)
}
/// Everything a later run needs to act for this account. A secret for the
/// installation's protected store, never for settings, logs or arguments.
#[derive(Clone, Serialize, Deserialize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
pub struct Grant {
    v: u8,
    accounts: String,
    relay: String,
    session: String,
    account: String,
    expires: u64,
    confirmed_at: u64,
    login: Option<String>,
}
impl Grant {
    pub fn account(&self) -> &str {
        &self.account
    }
    pub fn login(&self) -> Option<&str> {
        self.login.as_deref()
    }
    pub fn expires(&self) -> u64 {
        self.expires
    }
    pub fn origins(&self) -> (&str, &str) {
        (&self.accounts, &self.relay)
    }
    /// The ID the service lists this session under. Useless as a credential.
    pub fn place(&self) -> Result<String> {
        Ok(hex::encode(hash(&hash(&unhex::<32>(&self.session)?))))
    }
    pub fn seal(&self) -> Result<Zeroizing<Vec<u8>>> {
        let bytes = Zeroizing::new(crate::encode(self)?);
        if bytes.len() > 1024 {
            return Err(Error::Limit);
        }
        Ok(bytes)
    }
    pub fn open(bytes: &[u8]) -> Result<Self> {
        let grant: Self = crate::decode(bytes)?;
        if grant.v != 1 {
            return Err(Error::Incompatible);
        }
        unhex::<32>(&grant.session)?;
        unhex::<16>(&grant.account)?;
        check(grant.confirmed_at < grant.expires)?;
        Ok(grant)
    }
}
/// Confirmation either signs in or, with every place taken, asks which one to
/// replace. The same confirmed identity can then try again.
pub enum SignIn<B> {
    Done(Box<Hosted<B>>),
    Full(Box<DeviceFlow<B>>, Vec<Session>),
}
#[derive(Deserialize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
struct Granted {
    session: String,
    account: String,
    expires: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Sessions {
    sessions: Vec<Session>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Cancelled {
    canceled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedOut {
    #[serde(rename = "signedOut")]
    signed_out: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Capacity {
    available: bool,
}
/// Query the anonymous admission hint before starting enrollment. A positive
/// result cannot reserve capacity or grant access to an existing workspace.
pub fn capacity(boundary: &mut impl Boundary, cancel: Cancel<'_>) -> Result<bool> {
    let response = exchange(boundary, "/v1/capacity", None, json!({}), cancel)?;
    Ok(parse::<Capacity>(&response, 200)?.available)
}
pub struct DeviceFlow<B> {
    boundary: B,
    relay: Relay,
    proof: Zeroizing<String>,
    challenge: Challenge,
    next: u64,
    profile: Option<Profile>,
}
impl<B: Boundary> DeviceFlow<B> {
    /// Start only after explicit consent to sign in and a confirmed service.
    pub fn start(mut boundary: B, relay: Relay, cancel: Cancel<'_>) -> Result<Self> {
        let secret = Zeroizing::new(random::<32>()?);
        let proof = Zeroizing::new(hex::encode(*secret));
        let reply = exchange(
            &mut boundary,
            "/v1/device",
            None,
            json!({"initiator":hex::encode(hash(&*secret))}),
            cancel,
        )?;
        let challenge: Challenge = parse(&reply, 200)?;
        unhex::<32>(&challenge.transaction)?;
        let now = boundary.now();
        expires(now, challenge.expires, 900)?;
        check(
            challenge.url == URL
                && (1..=900).contains(&challenge.interval)
                && (1..=64).contains(&challenge.code.len())
                && challenge
                    .code
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'-'),
        )?;
        let next = now.saturating_add(challenge.interval);
        Ok(Self {
            boundary,
            relay,
            proof,
            challenge,
            next,
            profile: None,
        })
    }
    pub fn challenge(&self) -> (&str, &str, u64) {
        (
            &self.challenge.url,
            &self.challenge.code,
            self.challenge.expires,
        )
    }
    pub fn next_poll(&self) -> u64 {
        self.next
    }
    /// One attempt. Pending and early calls return Waiting. No hidden timers.
    pub fn poll(&mut self, cancel: Cancel<'_>) -> Result<&Profile> {
        let now = self.boundary.now();
        expires(now, self.challenge.expires, 900)?;
        if self.profile.is_none() {
            if now < self.next {
                return Err(Error::Waiting);
            }
            let r = exchange(
                &mut self.boundary,
                "/v1/poll",
                Some((INIT, &self.proof)),
                json!({"transaction":self.challenge.transaction}),
                cancel,
            );
            // Count from the answer, or from its absence. A poll that comes too
            // early is refused, and that would end the sign-in.
            self.next = (self.boundary.now()).saturating_add(self.challenge.interval);
            let r = r?;
            expires(self.boundary.now(), self.challenge.expires, 900)?;
            if r.status == 202 {
                let p: Interval = parse(&r, 202)?;
                check(p.pending && (self.challenge.interval..=905).contains(&p.interval))?;
                self.challenge.interval = p.interval;
                self.next = self.boundary.now().saturating_add(p.interval);
                return Err(Error::Waiting);
            }
            let profile: Profile = parse(&r, 200)?;
            let n = profile
                .account
                .parse::<u64>()
                .map_err(|_| Error::Unverified)?;
            check((1..=9_007_199_254_740_991).contains(&n) && profile.account == n.to_string())?;
            self.profile = Some(profile);
        }
        self.profile.as_ref().ok_or(Error::Waiting)
    }
    pub fn cancel(mut self, cancel: Cancel<'_>) -> Result<()> {
        let r = exchange(
            &mut self.boundary,
            "/v1/cancel",
            Some((INIT, &self.proof)),
            json!({"transaction":self.challenge.transaction}),
            cancel,
        )?;
        check(parse::<Cancelled>(&r, 200)?.canceled)
    }
    /// Confirmation consumes the proof. An unknown result can leave a remote session.
    /// Never replay confirmation or guess the session secret.
    /// Name a listed place in `replace` to sign it out in the same step.
    pub fn confirm(
        mut self,
        reviewed: &str,
        replace: Option<&str>,
        cancel: Cancel<'_>,
    ) -> Result<SignIn<B>> {
        let p = self.profile.as_ref().ok_or(Error::Waiting)?;
        check(reviewed == p.account)?;
        let confirmed_at = self.boundary.now();
        expires(confirmed_at, self.challenge.expires, 900)?;
        let mut body = json!({"transaction":self.challenge.transaction,"account":reviewed});
        if let Some(id) = replace {
            unhex::<32>(id)?;
            body["replace"] = id.into();
        }
        let r = exchange(
            &mut self.boundary,
            "/v1/confirm",
            Some((INIT, &self.proof)),
            body,
            cancel,
        )?;
        if r.status == 202 {
            let places = listed(parse::<Sessions>(&r, 202)?.sessions)?;
            check(!places.is_empty())?;
            return Ok(SignIn::Full(Box::new(self), places));
        }
        // A late response can leave a remote session. Never return it for use.
        if self.boundary.now() >= self.challenge.expires {
            return Err(Error::Unknown);
        }
        let granted: Granted = parse(&r, 200)?;
        let login = self.profile.and_then(|p| p.login);
        let grant = Grant {
            v: 1,
            accounts: self.boundary.origin().into(),
            relay: self.relay.origin().into(),
            session: granted.session.clone(),
            account: granted.account.clone(),
            expires: granted.expires,
            confirmed_at,
            login,
        };
        Ok(SignIn::Done(Box::new(Hosted::resume(
            self.boundary,
            self.relay,
            grant,
        )?)))
    }
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reserved {
    handle: String,
    alias: String,
    expires: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Paired {
    handle: String,
    alias: String,
    /// Until the invitation expires. Both clocks may be wrong about when.
    seconds: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Discovery {
    pub workspaces: Vec<Linked>,
    /// Open invitations addressed to this account. Joining still needs the
    /// inviting device's code and the six words.
    #[serde(default)]
    pub invitations: Vec<Pending>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Pending {
    pub handle: String,
    pub expires: u64,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Linked {
    pub handle: String,
    pub alias: String,
    pub slots: Vec<Slot>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Slot {
    pub slot: String,
    pub owner: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Generation {
    r#gen: u32,
}
#[derive(Deserialize, ZeroizeOnDrop)]
#[serde(deny_unknown_fields)]
struct Ticket {
    ticket: String,
    expires: u64,
}
struct Attempt {
    op: String,
    device: DeviceRegistration,
    workspace: String,
}
/// Opaque one-use capability linked to the confirmed device.
pub struct Activation {
    ticket: Ticket,
    handle: String,
    slot: String,
}
pub struct Hosted<B> {
    boundary: B,
    relay: Relay,
    grant: Grant,
    reservation: Option<Attempt>,
}
/// What still prevents closing an account, or that it is closed.
#[derive(Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Closure {
    pub closed: bool,
    /// Synchronized workspaces this account still owns.
    #[serde(default)]
    pub owned: u32,
    /// Published copies still online.
    #[serde(default)]
    pub copies: bool,
    /// Whether this sign-in is recent enough.
    #[serde(default)]
    pub fresh: bool,
}
impl<B: Boundary> Hosted<B> {
    /// Continue with a grant from the protected store. It only ever works with
    /// the two services it was issued for.
    pub fn resume(boundary: B, mut relay: Relay, grant: Grant) -> Result<Self> {
        if grant.origins() != (boundary.origin(), relay.origin()) {
            return Err(Error::Authentication);
        }
        unhex::<16>(&grant.account)?;
        unhex::<32>(&grant.session)?;
        expires(boundary.now(), grant.expires, 30 * 86400)?;
        relay.set_session(Some(grant.session.clone()));
        Ok(Self {
            boundary,
            relay,
            grant,
            reservation: None,
        })
    }
    pub fn grant(&self) -> &Grant {
        &self.grant
    }
    /// Every place this account is signed in, most recent first.
    pub fn sessions(&mut self, cancel: Cancel<'_>) -> Result<Vec<Session>> {
        listed(
            self.call::<Sessions>("/v1/sessions", json!({}), cancel)?
                .sessions,
        )
    }
    /// End another place's session. Its device keeps its work and stops syncing.
    pub fn revoke(&mut self, session: &str, cancel: Cancel<'_>) -> Result<()> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Revoked {
            revoked: bool,
        }
        unhex::<32>(session)?;
        let r: Revoked = self.call("/v1/revoke", json!({"session":session}), cancel)?;
        check(r.revoked)
    }
    /// Erase the account after its workspaces and published copies are
    /// resolved. A blocked request changes nothing and says what remains.
    pub fn close(&mut self, cancel: Cancel<'_>) -> Result<Closure> {
        self.relay()?;
        let r = exchange(
            &mut self.boundary,
            "/v1/close",
            Some((SESSION, &self.grant.session)),
            json!({}),
            cancel,
        )?;
        let closure: Closure = parse(&r, r.status)?;
        check(closure.closed == (r.status == 200))?;
        Ok(closure)
    }
    pub fn relay(&self) -> Result<&Relay> {
        expires(self.boundary.now(), self.grant.expires, 30 * 86400)?;
        Ok(&self.relay)
    }
    fn call<T: serde::de::DeserializeOwned>(
        &mut self,
        path: &'static str,
        payload: impl Serialize,
        cancel: Cancel<'_>,
    ) -> Result<T> {
        self.relay()?;
        let r = exchange(
            &mut self.boundary,
            path,
            Some((SESSION, &self.grant.session)),
            payload,
            cancel,
        )?;
        parse(&r, 200)
    }
    pub fn discover(&mut self, cancel: Cancel<'_>) -> Result<Discovery> {
        let d: Discovery = self.call("/v1/discover", json!({}), cancel)?;
        let mut seen = BTreeSet::new();
        check(d.workspaces.len() <= 8 && d.invitations.len() <= 8)?;
        for item in &d.invitations {
            unhex::<32>(&item.handle)?;
        }
        for item in &d.workspaces {
            check(seen.insert(unhex::<32>(&item.handle)?) && (1..=8).contains(&item.slots.len()))?;
            unhex::<16>(&item.alias)?;
            let mut slots = BTreeSet::new();
            for s in &item.slots {
                check(slots.insert(unhex::<16>(&s.slot)?))?;
            }
            check(item.slots.iter().filter(|s| s.owner).count() <= 1)?;
        }
        Ok(d)
    }
    /// An interrupted reservation keeps exactly the same operation, slot and bearer
    /// in memory. Retry only on this object for this workspace.
    pub fn reserve(
        &mut self,
        w: &Workspace,
        mut setup: Setup<'_>,
        cancel: Cancel<'_>,
    ) -> Result<(Enrollment, RecoveryKit)> {
        if cancel() {
            return Err(Error::Cancelled);
        }
        // Check this before a reservation uses up one of the account's places.
        match &mut setup.previous {
            Some(earlier) => earlier.ended(w)?,
            None if w.sync_record()?.0 != 0 => return Err(Error::Conflict),
            None => {}
        }
        if w.state()?.is_sample() {
            return Err(Error::Domain("denied"));
        }
        crate::checkpoint::publishable(w)?;
        if self.reservation.is_none() {
            self.reservation = Some(Attempt {
                op: hex::encode(random::<16>()?),
                device: DeviceRegistration::fresh()?,
                workspace: w.workspace().into(),
            });
        }
        let a = self.reservation.as_ref().ok_or(Error::Invalid)?;
        check(a.workspace == w.workspace())?;
        let request = json!({"op":a.op,"slot":a.device.slot(),"digest":a.device.digest()});
        let r: Reserved = self.call("/v1/reserve", request, cancel)?;
        expires(self.boundary.now(), r.expires, 1800)?;
        unhex::<32>(&r.handle)?;
        unhex::<16>(&r.alias)?;
        let a = self.reservation.take().ok_or(Error::Invalid)?;
        a.device.prepare_hosted(
            w,
            &self.relay,
            &self.grant.account,
            (&r.handle, &r.alias),
            self.boundary.now(),
            setup,
        )
    }
    /// Request a ticket only after Enrollment::confirm has verified the saved kit.
    /// A replacement ticket supersedes an earlier one before activation.
    pub fn initialize(
        &mut self,
        w: &Workspace,
        d: &mut Device,
        cancel: Cancel<'_>,
    ) -> Result<Activation> {
        let (handle, slot) = self.initial_device(w, d)?;
        let ticket: Ticket = self.call(
            "/v1/initialize",
            json!({"handle":handle,"confirmed":true}),
            cancel,
        )?;
        expires(self.boundary.now(), ticket.expires, 300)?;
        unhex::<32>(&ticket.ticket)?;
        Ok(Activation {
            ticket,
            handle,
            slot,
        })
    }
    fn initial_device(&self, w: &Workspace, d: &mut Device) -> Result<(String, String)> {
        let _lease = crate::SyncLease::take(w)?;
        let r = d.load(w)?;
        r.destination(self.relay()?)?;
        r.owner()?;
        if r.paused {
            return Err(Error::Paused);
        }
        check(r.stage.is_some() && r.at.r#gen == 1 && r.floor.r#gen == 0)?;
        Ok((hex::encode(r.access.handle), hex::encode(r.access.slot)))
    }
    pub fn activate(
        &self,
        w: &mut Workspace,
        d: &mut Device,
        t: Activation,
        cancel: Cancel<'_>,
    ) -> Result<Vec<u8>> {
        let (handle, slot) = self.initial_device(w, d)?;
        check(t.handle == handle && t.slot == slot)?;
        expires(self.boundary.now(), t.ticket.expires, 300)?;
        let now = self.boundary.now();
        d.publish(w, self.relay()?, now, Some(&t.ticket.ticket), None, cancel)
    }
    /// Pairing consumes a single-use invitation. If delivery is uncertain,
    /// revoke the attempt and obtain a new invitation rather than replaying it.
    /// A copied invitation names the workspace. For a typed code the service
    /// does, and the owner's pinned offer has to agree with it later.
    pub fn pair(
        &mut self,
        expected_handle: Option<&str>,
        reference: &str,
        code: &str,
        cancel: Cancel<'_>,
    ) -> Result<Pairing> {
        #[derive(Serialize)]
        struct Pair<'a> {
            r#ref: &'a str,
            slot: String,
            digest: String,
        }
        expected_handle.map(unhex::<32>).transpose()?;
        unhex::<32>(reference)?;
        check(Pairing::reference(code)? == reference)?;
        let device = DeviceRegistration::fresh()?;
        let p: Paired = self.call(
            "/v1/pair",
            Pair {
                r#ref: reference,
                slot: device.slot(),
                digest: device.digest(),
            },
            cancel,
        )?;
        check(expected_handle.is_none_or(|h| p.handle == h))?;
        let place = (p.handle.as_str(), p.alias.as_str());
        let mut pairing = device.join_hosted(code, &self.relay, &self.grant.account, place)?;
        pairing.directory = Some(Binding::new(&self.grant.session, unhex(&p.alias)?));
        pairing.ends_in(p.seconds);
        Ok(pairing)
    }
    fn recovery_relay(&self) -> Result<&Relay> {
        if self
            .boundary
            .now()
            .checked_sub(self.grant.confirmed_at)
            .is_none_or(|age| age >= 300)
        {
            return Err(Error::Expired);
        }
        self.relay()
    }
    /// A candidate only. Retrieve the signed archive under this pin and inspect it.
    pub fn recovery_info(&mut self, kit: &RecoveryKit, cancel: Cancel<'_>) -> Result<u32> {
        check(kit.scope.origin == self.recovery_relay()?.origin())?;
        let g: Generation =
            self.call("/v1/recovery-info", json!({"handle":kit.handle()}), cancel)?;
        check(g.r#gen > 0)?;
        // The service has only an older copy than this kit vouches for.
        if g.r#gen < kit.floor() {
            return Err(Error::Continuity);
        }
        Ok(g.r#gen)
    }
    /// Read the signed archive using only a fresh owner session. The service
    /// checks freshness and account ownership again on each page.
    pub fn retrieve(
        &self,
        kit: &RecoveryKit,
        generation: u32,
        cancel: Cancel<'_>,
    ) -> Result<Vec<u8>> {
        kit.hosted_archive(self.recovery_relay()?, generation, cancel)
    }
    /// Unlink this enrolled device first. A failed session invalidation leaves
    /// the local queue intact and the runner disabled.
    pub fn sign_out_device(
        mut self,
        workspace: &mut Workspace,
        device: &mut Device,
        cancel: Cancel<'_>,
    ) -> Result<()> {
        device.sign_out(workspace, &mut self.relay)?;
        self.sign_out(cancel)
    }
    /// Always discards this local account capability. Device unlink is separate.
    pub fn sign_out(mut self, cancel: Cancel<'_>) -> Result<()> {
        let r: SignedOut = self.call("/v1/signout", json!({}), cancel)?;
        check(r.signed_out)
    }
}
#[cfg(test)]
mod tests;
