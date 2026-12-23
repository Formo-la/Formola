use super::*;
use clock::Clock;
use serde_json::Value;
use std::{
    collections::BTreeSet,
    sync::Arc,
    time::{Duration, Instant, UNIX_EPOCH},
};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

const HEADER: usize = 32768;
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Head {
    pub r#gen: u32,
    pub head: u32,
    pub prev: Hash,
}
impl Head {
    pub fn aad(&self, handle: Hash, kind: u8, id: Id, index: u16, count: u16) -> Vec<u8> {
        let mut a = Vec::with_capacity(97);
        a.extend(b"FSY1");
        a.extend(handle);
        a.extend(self.r#gen.to_be_bytes());
        a.push(kind);
        a.extend(self.head.to_be_bytes());
        a.extend(index.to_be_bytes());
        a.extend(count.to_be_bytes());
        a.extend(id);
        a.extend(self.prev);
        a
    }
    /// Whether a server that stands here has lost something up to `seen`. What
    /// a device has read there never goes away again, unless the server came
    /// back from an older copy of its data.
    pub fn lacks(&self, seen: &Self) -> bool {
        let place = |at: &Self| (at.r#gen, at.head);
        place(self) < place(seen) || place(self) == place(seen) && self.prev != seen.prev
    }
    pub fn advance(&mut self, f: &Frame) -> Result<()> {
        self.head = self
            .head
            .checked_add(1)
            .filter(|n| *n <= 16384)
            .ok_or(Error::Limit)?;
        self.prev = hash(&f.data);
        Ok(())
    }
}
#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Kind {
    Manifest,
    Descriptor,
    Archive,
    Welcome,
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(crate) struct Frame {
    pub id: Id,
    pub kind: Option<Kind>,
    #[serde(with = "serde_bytes")]
    pub data: Vec<u8>,
}
impl Frame {
    pub fn metadata(&self) -> Meta {
        Meta {
            id: hex::encode(self.id),
            kind: self.kind,
            size: self.data.len(),
            digest: hex::encode(hash(&self.data)),
        }
    }
}
#[derive(Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct Meta {
    id: String,
    size: usize,
    digest: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    kind: Option<Kind>,
}
pub(crate) fn unhex<const N: usize>(value: &str) -> Result<[u8; N]> {
    if value.len() != N * 2 || value.bytes().any(|b| b.is_ascii_uppercase()) {
        return Err(Error::Invalid);
    }
    let mut b = [0; N];
    hex::decode_to_slice(value, &mut b).map_err(|_| Error::Invalid)?;
    Ok(b)
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope {
    v: u8,
    r#gen: u32,
    head: u32,
    prev: String,
    frames: Vec<Meta>,
    #[serde(default)]
    after: Option<String>,
    #[serde(default)]
    pending: Option<String>,
    #[serde(default)]
    published: Option<String>,
    #[serde(default)]
    cleanup: bool,
    #[serde(default, rename = "cutRequested")]
    cut_requested: bool,
    #[serde(default)]
    retired: bool,
    #[serde(default)]
    cut: Option<String>,
    #[serde(default)]
    index: Option<usize>,
    #[serde(default)]
    total: Option<usize>,
}
pub(crate) struct Reply {
    pub pending: Option<String>,
    pub published: Option<String>,
    pub cleanup: bool,
    pub cut_requested: bool,
    pub at: Head,
    /// What these frames follow on the server, by its last digest.
    pub after: Option<Hash>,
    pub cut: Option<Id>,
    pub index: Option<usize>,
    pub total: Option<usize>,
    pub frames: Vec<Frame>,
    pub headers: Vec<Meta>,
}
fn split(b: &[u8]) -> Result<(&[u8], &[u8])> {
    let n = u32::from_be_bytes(
        b.get(..4)
            .ok_or(Error::Invalid)?
            .try_into()
            .map_err(|_| Error::Invalid)?,
    ) as usize;
    if n > HEADER || b.len() < 4 + n || b.len() > 4 + n + PAGE {
        return Err(Error::Limit);
    }
    Ok(b[4..].split_at(n))
}
fn unpack(meta: &[Meta], mut body: &[u8], payload: bool) -> Result<Vec<Frame>> {
    if meta.len() > 64 {
        return Err(Error::Limit);
    }
    let mut seen = BTreeSet::new();
    let mut frames = vec![];
    let mut n = 0;
    for f in meta {
        let id = unhex(&f.id)?;
        let digest: Hash = unhex(&f.digest)?;
        if !seen.insert(id) || !(1..=FRAME).contains(&f.size) {
            return Err(Error::Invalid);
        }
        n += f.size;
        if n > PAGE {
            return Err(Error::Limit);
        }
        if payload {
            let (data, left) = body.split_at_checked(f.size).ok_or(Error::Invalid)?;
            check(hash(data) == digest)?;
            frames.push(Frame {
                id,
                data: data.to_vec(),
                kind: f.kind,
            });
            body = left;
        }
    }
    if !body.is_empty() {
        return Err(Error::Invalid);
    }
    Ok(frames)
}
fn reply(b: &[u8], op: &str) -> Result<Reply> {
    let (header, body) = split(b)?;
    let e: Envelope = serde_json::from_slice(header).map_err(|_| Error::Invalid)?;
    let payload = matches!(op, "read" | "transitions" | "checkpoint" | "recovery");
    if e.retired != (op == "retire") {
        return Err(Error::Revoked);
    }
    if e.v != 1 || e.head > 16384 {
        return Err(Error::Incompatible);
    }
    let prev = if e.prev.is_empty() && e.head == 0 {
        [0; 32]
    } else {
        unhex(&e.prev)?
    };
    Ok(Reply {
        pending: e.pending,
        published: e.published,
        cleanup: e.cleanup,
        cut_requested: e.cut_requested,
        at: Head {
            r#gen: e.r#gen,
            head: e.head,
            prev,
        },
        after: e.after.as_deref().map(unhex).transpose()?,
        frames: unpack(&e.frames, body, payload)?,
        headers: e.frames,
        cut: e.cut.as_deref().map(unhex).transpose()?,
        index: e.index,
        total: e.total,
    })
}
fn pack(header: &Value, frames: &[Frame], payload: bool) -> Result<Vec<u8>> {
    let m = serde_json::to_vec(header).map_err(|_| Error::Invalid)?;
    if m.len() > HEADER || frames.len() > 64 {
        return Err(Error::Limit);
    }
    let mut out = (m.len() as u32).to_be_bytes().to_vec();
    out.extend(m);
    let mut n = 0;
    for f in frames {
        if !(1..=FRAME).contains(&f.data.len()) {
            return Err(Error::Limit);
        }
        n += f.data.len();
        if n > PAGE {
            return Err(Error::Limit);
        }
        if payload {
            out.extend(&f.data)
        }
    }
    Ok(out)
}

/// The bounded client every service call uses. Certificates are judged by the
/// operating system, including roots the person installed for their own server.
/// No redirects, proxies, cookies, compression or automatic mutation retries.
pub(crate) fn client(origin: &str) -> ureq::Agent {
    #[cfg(test)]
    let roots = ROOTS
        .with_borrow(Clone::clone)
        .unwrap_or(RootCerts::PlatformVerifier);
    #[cfg(not(test))]
    let roots = RootCerts::PlatformVerifier;
    let secure = origin.starts_with("https://");
    let tls = TlsConfig::builder()
        .provider(TlsProvider::Rustls)
        .root_certs(roots)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    ureq::Agent::config_builder()
        .https_only(secure)
        .tls_config(tls)
        .max_redirects(0)
        .proxy(None)
        .http_status_as_error(false)
        .timeout_connect(Some(Duration::from_secs(10)))
        .timeout_global(Some(Duration::from_secs(if secure { 30 } else { 15 })))
        .build()
        .into()
}
/// An untrusted certificate, a server without HTTPS and an unreachable one
/// need different next steps. None falls back to an open connection.
pub(crate) fn unreachable(error: &ureq::Error) -> Error {
    let secure = match error {
        ureq::Error::Rustls(e) => Some(e),
        ureq::Error::Io(e) => e.get_ref().and_then(|e| e.downcast_ref()),
        _ => None,
    };
    match secure {
        Some(rustls::Error::InvalidCertificate(_)) => Error::Untrusted,
        Some(_) => Error::Incompatible,
        None => Error::Offline,
    }
}

/// As [unreachable], unless the request itself may have arrived.
pub(crate) fn undelivered(error: &ureq::Error) -> Error {
    use ureq::Timeout::{Connect, Resolve};
    match error {
        ureq::Error::HostNotFound
        | ureq::Error::ConnectionFailed
        | ureq::Error::Timeout(Connect | Resolve) => Error::Offline,
        other => match unreachable(other) {
            Error::Offline => Error::Unknown,
            secure => secure,
        },
    }
}
/// One answer about a mailbox. `handle` names the workspace behind a typed
/// code, and `left` counts the seconds until the server closes it by itself.
pub(crate) struct Mail {
    pub flight: Vec<u8>,
    pub handle: Option<Hash>,
    pub left: Option<u64>,
}

/// One pinned relay. Every request goes to this origin alone.
pub struct Relay {
    origin: String,
    team_capability: std::cell::Cell<Option<bool>>,
    /// The time on the server's last answer, and when that arrived.
    heard: std::cell::Cell<Option<(u64, Instant)>>,
    agent: ureq::Agent,
    session: Option<zeroize::Zeroizing<String>>,
}
#[cfg(test)]
thread_local! {
    /// Ciphertexts up/down and framed binary bodies up/down, before HTTP.
    pub(crate) static TRAFFIC: std::cell::Cell<[usize;4]> = const { std::cell::Cell::new([0;4]) };
    /// Trust one disposable certificate in this test thread only.
    pub(crate) static ROOTS: std::cell::RefCell<Option<RootCerts>> = const { std::cell::RefCell::new(None) };
    /// How far the server's clock is ahead of the invented times most tests
    /// use. `None` for one that says no time, `Real` for the actual header.
    pub(crate) static SKEW: std::cell::Cell<Skew> = const { std::cell::Cell::new(Skew::Ahead(0)) };
}
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) enum Skew {
    Ahead(i64),
    None,
    Real,
}

impl Relay {
    /// Use an address that was already normalized and shown to the person.
    pub fn at(origin: &str) -> Result<Self> {
        if normalize(origin)? != origin {
            return Err(Error::Invalid);
        }
        Ok(Self::pinned(origin.into()))
    }
    /// A relay on this computer.
    pub fn loopback(port: u16) -> Self {
        Self::pinned(format!("http://127.0.0.1:{port}"))
    }
    fn pinned(origin: String) -> Self {
        Self {
            agent: client(&origin),
            origin,
            team_capability: std::cell::Cell::new(None),
            heard: std::cell::Cell::new(None),
            session: None,
        }
    }
    pub fn set_session(&mut self, s: Option<String>) {
        self.team_capability.set(None);
        self.session = s.map(Into::into)
    }
    fn listen(&self, headers: &ureq::http::HeaderMap) {
        let time = headers
            .get("date")
            .and_then(|date| httpdate::parse_http_date(date.to_str().ok()?).ok())
            .and_then(|date| Some(date.duration_since(UNIX_EPOCH).ok()?.as_secs()));
        if let Some(time) = time {
            self.heard.set(Some((time, Instant::now())));
        }
    }
    /// This computer's time beside the server's, as far as it said one.
    pub(crate) fn clock(&self, local: u64) -> Clock {
        #[cfg(test)]
        match SKEW.get() {
            Skew::Ahead(by) => {
                return Clock {
                    local,
                    server: Some(local.saturating_add_signed(by)),
                };
            }
            Skew::None => {
                return Clock {
                    local,
                    server: None,
                };
            }
            Skew::Real => {}
        }
        Clock {
            local,
            server: (self.heard.get()).map(|(time, then)| time + then.elapsed().as_secs()),
        }
    }
    /// Discover compatibility without disclosing credentials. Returns true
    /// if this call used one request. Discovery does not authenticate an operator.
    pub fn verify(&self) -> Result<bool> {
        if self.team_capability.get().is_some() {
            return Ok(false);
        }
        let mut response = self
            .agent
            .post(format!("{}/v1/capabilities", self.origin))
            .header("content-type", "application/octet-stream")
            .send_empty()
            .map_err(|e| unreachable(&e))?;
        match response.status().as_u16() {
            // It is being restarted, or whatever stands in front of it can't
            // reach it. That says nothing about what it speaks.
            500..=599 => return Err(Error::Offline),
            429 => {
                let body = response.body_mut().with_config().limit(1024).read_to_vec();
                return Err(throttle(&body.map_err(|_| Error::Unknown)?));
            }
            _ => {}
        }
        if response.status().as_u16() != 200
            || response.headers().contains_key("content-encoding")
            || response
                .headers()
                .get("content-type")
                .is_none_or(|s| s != "application/octet-stream")
        {
            return Err(Error::Incompatible);
        }
        let bytes = response
            .body_mut()
            .with_config()
            .limit((4 + HEADER) as u64)
            .read_to_vec()
            .map_err(|_| Error::Incompatible)?;
        let (h, b) = split(&bytes)?;
        #[derive(Deserialize)]
        struct Capabilities {
            v: u8,
            auth: String,
            frame: usize,
            page: usize,
            frames: usize,
            header: usize,
            operations: Vec<String>,
        }
        let c: Capabilities = serde_json::from_slice(h).map_err(|_| Error::Incompatible)?;
        let mode = if self.session.is_some() {
            "session"
        } else {
            "operator"
        };
        let required = [
            "activate",
            "head",
            "append",
            "read",
            "receipt",
            "pause",
            "transition",
            "transitions",
            "stage",
            "publish",
            "checkpoint",
            "recovery",
            "cleanup",
            "retire",
        ];
        if !b.is_empty()
            || c.v != 1
            || c.auth != mode
            || c.frame != FRAME
            || c.page != PAGE
            || c.frames != 64
            || c.header != HEADER
            || !required
                .iter()
                .all(|op| c.operations.iter().any(|item| item == op))
        {
            return Err(Error::Incompatible);
        }
        self.team_capability.set(Some(
            self.session.is_none() && c.operations.iter().any(|op| op == "activate-team16"),
        ));
        self.listen(response.headers());
        Ok(true)
    }
    pub fn require_team(&self) -> Result<()> {
        self.verify()?;
        if self.team_capability.get() != Some(true) {
            return Err(Error::Incompatible);
        }
        Ok(())
    }
    pub fn origin(&self) -> &str {
        &self.origin
    }
    pub(crate) fn send(
        &self,
        auth: &Access,
        op: &str,
        mut header: Value,
        frames: &[Frame],
        ticket: Option<&str>,
    ) -> Result<Reply> {
        header["v"] = 1.into();
        header["handle"] = hex::encode(auth.handle).into();
        header["slot"] = hex::encode(auth.slot).into();
        if !frames.is_empty() {
            header["frames"] =
                serde_json::to_value(frames.iter().map(Frame::metadata).collect::<Vec<_>>())
                    .map_err(|_| Error::Invalid)?;
        }
        let body = pack(&header, frames, op != "receipt")?;
        let b = self.post(auth, op, &body, ticket)?;
        let result = reply(&b, op)?;
        #[cfg(test)]
        {
            let [up, down, request, response] = TRAFFIC.get();
            let bytes = |frames: &[Frame]| frames.iter().map(|f| f.data.len()).sum::<usize>();
            TRAFFIC.set([
                up + bytes(frames),
                down + bytes(&result.frames),
                request + body.len(),
                response + b.len(),
            ]);
        }
        Ok(result)
    }
    pub(crate) fn mail(
        &self,
        auth: &Access,
        op: &str,
        index: u8,
        ticket: Option<&str>,
        raw: &[u8],
    ) -> Result<Mail> {
        if index >= 24 || raw.len() > 16384 {
            return Err(Error::Limit);
        }
        let h = serde_json::json!({"v":1,"handle":hex::encode(auth.handle),"slot":hex::encode(auth.slot),"index":index});
        let mut packet = pack(&h, &[], false)?;
        packet.extend(raw);
        let b = self.post(auth, op, &packet, ticket)?;
        let (h, body) = split(&b)?;
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Ack {
            v: u8,
            index: u8,
            total: u8,
            expires: u64,
            // Only for a typed code, which names no workspace by itself.
            #[serde(default)]
            handle: Option<String>,
        }
        let m: Ack = serde_json::from_slice(h).map_err(|_| Error::Invalid)?;
        check(
            m.v == 1
                && m.index == index
                && m.total <= 24
                && m.expires > 0
                && body.len() <= 16384
                && (op == "receive") != body.is_empty()
                && m.handle.is_some() == (auth.handle == [0; 32]),
        )?;
        Ok(Mail {
            flight: body.to_vec(),
            handle: m.handle.as_deref().map(unhex).transpose()?,
            left: (self.heard.get()).map(|(time, _)| m.expires.saturating_sub(time)),
        })
    }
    pub(crate) fn post(
        &self,
        auth: &Access,
        op: &str,
        body: &[u8],
        ticket: Option<&str>,
    ) -> Result<Vec<u8>> {
        if op == "recovery" && self.session.is_some() == ticket.is_some() {
            return Err(Error::Authentication);
        }
        self.verify()?;
        let mut req = self
            .agent
            .post(format!("{}/v1/{op}", self.origin))
            .header("content-type", "application/octet-stream");
        if op != "recovery" {
            req = req.header(
                "authorization",
                format!("Bearer {}", hex::encode(auth.bearer)),
            );
        }
        if let Some(s) = &self.session {
            unhex::<32>(s)?;
            req = req.header("x-formola-session", s.as_str())
        }
        if let Some(t) = ticket {
            unhex::<32>(t)?;
            req = req.header("x-formola-ticket", t)
        }
        // What other requests came to shows at the next one. After this one
        // there is none, so say when it may have arrived.
        let broken = if op == "retire" {
            undelivered
        } else {
            unreachable
        };
        let mut response = req.send(body).map_err(|e| broken(&e))?;
        let status = response.status().as_u16();
        if response.headers().contains_key("content-encoding") {
            return Err(Error::Invalid);
        }
        let b = response
            .body_mut()
            .with_config()
            .limit((4 + HEADER + PAGE) as u64)
            .read_to_vec()
            .map_err(|_| Error::Unknown)?;
        if status != 200 {
            return Err(match (status, refusal(&b).as_deref()) {
                (401, _) => Error::Authentication,
                // Only the server itself knows who belongs to the group. A
                // page from something in front of it removes nobody.
                (403, Some("denied")) => Error::Revoked,
                (403, Some("invitation")) => Error::Expired,
                (404, Some("absent")) if op == "receive" => Error::Waiting,
                (404, Some("absent")) => Error::Continuity,
                // The owner's device is in the middle of a change to the
                // group. Reading again helps only with the other conflicts.
                (409, Some("paused")) => Error::Waiting,
                (409, _) => Error::Conflict,
                (413, _) => Error::Limit,
                (429, _) => throttle(&b),
                (400, _) => Error::Invalid,
                _ => Error::Unknown,
            });
        }
        if response
            .headers()
            .get("content-type")
            .is_none_or(|s| s != "application/octet-stream")
        {
            return Err(Error::Incompatible);
        }
        self.listen(response.headers());
        Ok(b)
    }
}
/// The server's own word for why it refused, as one complete v1 object.
fn refusal(body: &[u8]) -> Option<String> {
    #[derive(Deserialize)]
    struct Refusal {
        v: u8,
        error: String,
    }
    let object = body.trim_ascii_start().starts_with(b"{");
    let said = serde_json::from_slice::<Refusal>(body).ok()?;
    (object && said.v == 1).then_some(said.error)
}
// Only a complete v1 throttle can authorize a delayed resend. Distinguish
// omitted retryAfter from an explicit zero, null or conflicting field.
pub(crate) fn throttle(body: &[u8]) -> Error {
    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    struct Throttle {
        v: u8,
        error: String,
        #[serde(default, deserialize_with = "positive")]
        retry_after: u64,
    }
    fn positive<'de, D: serde::Deserializer<'de>>(d: D) -> std::result::Result<u64, D::Error> {
        Ok(std::num::NonZeroU64::deserialize(d)?.get())
    }
    // Serde structs can also accept positional arrays.
    if !body.trim_ascii_start().starts_with(b"{") {
        return Error::Unknown;
    }
    match serde_json::from_slice::<Throttle>(body) {
        Ok(t) if t.v == 1 && t.error == "throttled" => Error::Throttled(t.retry_after),
        _ => Error::Unknown,
    }
}

#[derive(Serialize, Deserialize, zeroize::ZeroizeOnDrop)]
pub(crate) struct Access {
    pub handle: Hash,
    pub slot: Id,
    pub bearer: Hash,
    /// The account this slot belongs to. An independent server has none.
    pub account: Option<Id>,
}
impl Access {
    pub fn fresh(handle: Hash) -> Result<Self> {
        Ok(Self {
            handle,
            slot: random()?,
            bearer: random()?,
            account: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn throttle_requires_one_unambiguous_v1_object() {
        use serde_json::json;
        assert_eq!(
            throttle(br#"{"v":1,"error":"throttled"}"#),
            Error::Throttled(0)
        );
        for seconds in [1, 60, 86_400, 86_401] {
            let body = json!({"v":1,"error":"throttled","retryAfter":seconds});
            assert_eq!(
                throttle(body.to_string().as_bytes()),
                Error::Throttled(seconds)
            );
        }
        for bad in [
            "",
            "{}",
            "[1, \"throttled\", 1]",
            r#"{"v":1,"retryAfter":1}"#,
            r#"{"error":"throttled","retryAfter":1}"#,
            r#"{"v":2,"error":"throttled","retryAfter":1}"#,
            r#"{"v":1,"error":"unknown","retryAfter":1}"#,
            r#"{"v":1,"error":"throttled","retryAfter":1,"retryAfter":2}"#,
            r#"{"v":1,"error":"throttled","retryAfter":1}{}"#,
        ] {
            assert_eq!(throttle(bad.as_bytes()), Error::Unknown);
        }
        for value in [json!(0), json!(-1), json!(1.5), json!("1"), Value::Null] {
            let body = json!({"v":1,"error":"throttled","retryAfter":value});
            assert_eq!(throttle(body.to_string().as_bytes()), Error::Unknown);
        }
    }

    #[test]
    fn mls_context_frozen() {
        let examples: Vec<Value> =
            serde_json::from_str(include_str!("../../../contracts/sync/authenticated.json"))
                .unwrap();
        for v in examples {
            let s = |k: &str| v[k].as_str().unwrap();
            let n = |k: &str| v[k].as_u64().unwrap();
            let h = Head {
                r#gen: n("gen") as u32,
                head: n("position") as u32,
                prev: unhex(s("prev")).unwrap(),
            };
            assert_eq!(
                hex::encode(h.aad(
                    unhex(s("handle")).unwrap(),
                    n("kind") as u8,
                    unhex(s("id")).unwrap(),
                    n("index") as u16,
                    n("count") as u16
                )),
                s("aad")
            );
        }
    }
    #[test]
    fn independent_wire_corpus() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/hosted/relay.json")).unwrap();
        for (name, v) in fixture["cases"].as_object().unwrap() {
            let bytes = hex::decode(v["hex"].as_str().unwrap()).unwrap();
            let (h, p) = split(&bytes).unwrap();
            let header: Value = serde_json::from_slice(h).unwrap();
            assert_eq!(header, v["header"]);
            if let Some(f) = header.get("frames") {
                let meta: Vec<Meta> = serde_json::from_value(f.clone()).unwrap();
                let frames = unpack(&meta, p, name != "receipt");
                assert_eq!(frames.is_err(), name == "digest");
                if let Ok(frames) = frames {
                    let other = pack(&header, &frames, true).unwrap();
                    let (h, b) = split(&other).unwrap();
                    assert_eq!(serde_json::from_slice::<Value>(h).unwrap(), header);
                    assert_eq!(b, p)
                }
            }
        }
        assert!(split(&[0xff; 10]).is_err());
    }
    #[test]
    fn retired_ack_requires_matching_request() {
        let mut h = serde_json::json!({"v":1,"gen":1,"head":0,"prev":"00".repeat(32),"frames":[],"retired":true});
        let b = pack(&h, &[], false).unwrap();
        assert!(reply(&b, "retire").is_ok());
        assert!(reply(&b, "head").is_err());
        h["retired"] = false.into();
        assert!(reply(&pack(&h, &[], false).unwrap(), "retire").is_err());
    }
    #[test]
    fn independent_mailbox_corpus() {
        let fixture: Value =
            serde_json::from_str(include_str!("../../../contracts/hosted/mailbox.json")).unwrap();
        for case in fixture["requests"].as_array().unwrap() {
            let bytes = hex::decode(case["hex"].as_str().unwrap()).unwrap();
            let (json, opaque) = split(&bytes).unwrap();
            assert_eq!(
                serde_json::from_slice::<Value>(json).unwrap(),
                case["header"]
            );
            assert_eq!(case["route"] == "/v1/send", !opaque.is_empty());
            assert!(opaque.len() <= 16384);
            assert!(case["header"]["index"].as_u64().unwrap() < 24);
        }
        // A typed code differs from a copied invitation in the handle alone.
        let mut typed = fixture["typed"].clone();
        let bytes = hex::decode(typed["hex"].as_str().unwrap()).unwrap();
        assert_eq!(
            serde_json::from_slice::<Value>(split(&bytes).unwrap().0).unwrap(),
            typed["header"]
        );
        assert_eq!(typed["header"]["handle"], hex::encode([0; 32]));
        typed["header"]["handle"] = typed["found"].take();
        assert_eq!(typed["header"], fixture["requests"][1]["header"]);
    }
}
