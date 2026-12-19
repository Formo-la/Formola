//! Isolated W12 account adapter. Inject one trusted local application boundary.
//! No built-in account network transport, provider calls, cookie handling or web sign-in.
use crate::{
    Device, DeviceRegistration, Enrollment, Error, Pairing, RecoveryKit, Relay, Result, check,
    hash, random, wire::unhex,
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
    pub body: &'a [u8],
}
pub struct Response {
    pub status: u16,
    pub body: Zeroizing<Vec<u8>>,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Delivery {
    NotSent,
    CancelledBeforeSend,
    Indeterminate,
}
/// Pin one synthetic account service for the entire object lifetime. Reject redirects,
/// never log headers or bodies, enforce a deadline, cap replies before allocation at
/// 32 KiB (24 × 33 KiB for the bounded mailbox transcript) and report cancellation
/// after dispatch as Indeterminate. Time is UNIX seconds.
pub trait Boundary {
    fn now(&self) -> u64;
    fn post(
        &mut self,
        req: Request<'_>,
        cancel: &dyn Fn() -> bool,
    ) -> std::result::Result<Response, Delivery>;
    /// Forward both the request session and this device Authorization header
    /// exclusively to the synthetic account service's invitation route.
    fn invite(
        &mut self,
        _req: Request<'_>,
        _authorization: &str,
        _cancel: &dyn Fn() -> bool,
    ) -> std::result::Result<Response, Delivery> {
        Err(Delivery::NotSent)
    }
}
mod mailbox;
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
    let request_limit = if path == "/v1/send" { 33 * 1024 } else { 32768 };
    let reply_limit = if path == "/v1/receive" {
        24 * 33 * 1024
    } else {
        32768
    };
    if body.len() > request_limit {
        return Err(Error::Limit);
    }
    if cancel() {
        return Err(Error::Cancelled);
    }
    let request = Request {
        path,
        content_type: "application/json",
        credential,
        body: &body,
    };
    let reply = match (path, authorization) {
        ("/v1/invite", Some(auth)) => b.invite(request, auth, cancel),
        ("/v1/invite", None) | (_, Some(_)) => return Err(Error::Authentication),
        (_, None) => b.post(request, cancel),
    }
    .map_err(|e| match e {
        Delivery::NotSent => Error::Offline,
        Delivery::CancelledBeforeSend => Error::Cancelled,
        Delivery::Indeterminate => Error::Unknown,
    })?;
    match reply.status {
        200 | 202 if reply.body.len() <= reply_limit => Ok(reply),
        400 => Err(Error::Invalid),
        401 | 403 => Err(Error::Authentication),
        409 => Err(Error::Conflict),
        429 => Err(Error::Throttled(60)),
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
fn expires(now: u64, end: u64, lifetime: u64) -> Result<()> {
    if end <= now {
        return Err(Error::Expired);
    }
    check(end - now <= lifetime)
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
struct Pending {
    pending: bool,
    interval: u64,
}
/// Compare this exact numeric GitHub identity before confirmation. A false
/// revocation result must be disclosed even though the grant was discarded.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub account: String,
    pub revoked: bool,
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
struct Cancelled {
    canceled: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct SignedOut {
    #[serde(rename = "signedOut")]
    signed_out: bool,
}
/// Query the anonymous admission hint before starting enrollment. A positive
/// result cannot reserve capacity or grant access to an existing workspace.
pub fn capacity(boundary: &mut impl Boundary, cancel: Cancel<'_>) -> Result<bool> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Capacity {
        available: bool,
    }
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
    /// Start only after explicit synthetic sign-in consent and endpoint selection.
    pub fn start(mut boundary: B, loopback_port: u16, cancel: Cancel<'_>) -> Result<Self> {
        if loopback_port == 0 {
            return Err(Error::Invalid);
        }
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
            relay: Relay::loopback(loopback_port),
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
            self.next = now.saturating_add(self.challenge.interval);
            let r = exchange(
                &mut self.boundary,
                "/v1/poll",
                Some((INIT, &self.proof)),
                json!({"transaction":self.challenge.transaction}),
                cancel,
            )?;
            expires(self.boundary.now(), self.challenge.expires, 900)?;
            if r.status == 202 {
                let p: Pending = parse(&r, 202)?;
                check(p.pending && (self.challenge.interval..=905).contains(&p.interval))?;
                self.challenge.interval = p.interval;
                self.next = self.boundary.now().saturating_add(p.interval);
                return Err(Error::Waiting);
            }
            let profile: Profile = parse(&r, 200)?;
            let n = profile
                .account
                .parse::<u64>()
                .map_err(|_| Error::Authentication)?;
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
    pub fn confirm(mut self, reviewed: &str, cancel: Cancel<'_>) -> Result<Hosted<B>> {
        let p = self.profile.as_ref().ok_or(Error::Waiting)?;
        check(reviewed == p.account)?;
        let confirmed_at = self.boundary.now();
        expires(confirmed_at, self.challenge.expires, 900)?;
        let r = exchange(
            &mut self.boundary,
            "/v1/confirm",
            Some((INIT, &self.proof)),
            json!({"transaction":self.challenge.transaction,"account":reviewed}),
            cancel,
        )?;
        // A late response can leave a remote session. Never return it for use.
        if self.boundary.now() >= self.challenge.expires {
            return Err(Error::Unknown);
        }
        let grant: Granted = parse(&r, 200)?;
        unhex::<16>(&grant.account)?;
        unhex::<32>(&grant.session)?;
        expires(self.boundary.now(), grant.expires, 30 * 86400)?;
        self.relay.set_session(Some(grant.session.clone()));
        Ok(Hosted {
            boundary: self.boundary,
            relay: self.relay,
            grant,
            confirmed_at,
            reservation: None,
        })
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
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Discovery {
    workspaces: Vec<Linked>,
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
    grant: Granted,
    confirmed_at: u64,
    reservation: Option<Attempt>,
}
impl<B: Boundary> Hosted<B> {
    pub fn account(&self) -> &str {
        &self.grant.account
    }
    pub fn expires(&self) -> u64 {
        self.grant.expires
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
    pub fn discover(&mut self, cancel: Cancel<'_>) -> Result<Vec<Linked>> {
        let d: Discovery = self.call("/v1/discover", json!({}), cancel)?;
        let mut seen = BTreeSet::new();
        check(d.workspaces.len() <= 8)?;
        for item in &d.workspaces {
            check(seen.insert(unhex::<32>(&item.handle)?) && (1..=8).contains(&item.slots.len()))?;
            unhex::<16>(&item.alias)?;
            let mut slots = BTreeSet::new();
            for s in &item.slots {
                check(slots.insert(unhex::<16>(&s.slot)?))?;
            }
            check(item.slots.iter().filter(|s| s.owner).count() <= 1)?;
        }
        Ok(d.workspaces)
    }
    /// An interrupted reservation keeps exactly the same operation, slot and bearer
    /// in memory. Retry only on this object for this workspace.
    pub fn reserve(
        &mut self,
        w: &Workspace,
        cancel: Cancel<'_>,
    ) -> Result<(Enrollment, RecoveryKit)> {
        if cancel() {
            return Err(Error::Cancelled);
        }
        if w.sync_record()?.0 != 0 {
            return Err(Error::Conflict);
        }
        if w.state()?.is_sample() {
            return Err(Error::Domain("denied"));
        }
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
        a.device
            .prepare_hosted(w, &self.relay, &r.handle, &r.alias, self.boundary.now())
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
        d.publish(w, self.relay()?, Some(&t.ticket.ticket), None, cancel)
    }
    /// Pairing consumes a single-use invitation. If delivery is uncertain,
    /// revoke the attempt and obtain a new invitation rather than replaying it.
    pub fn pair(
        &mut self,
        expected_handle: &str,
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
        unhex::<32>(expected_handle)?;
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
        check(p.handle == expected_handle)?;
        let mut pairing = device.join_hosted(code, &self.relay, &p.handle, &p.alias)?;
        pairing.directory = Some(Binding::new(&self.grant.session, unhex(&p.alias)?));
        Ok(pairing)
    }
    fn recovery_relay(&self) -> Result<&Relay> {
        if self
            .boundary
            .now()
            .checked_sub(self.confirmed_at)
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
        check(g.r#gen > 0 && g.r#gen >= kit.floor())?;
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
