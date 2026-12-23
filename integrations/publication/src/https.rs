//! Optional trusted HTTP boundary. The native network gate is closed.
//! The injected exchange is privileged and must be isolated from callers.
use super::*;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use ureq::http::{HeaderValue, Request, Response};
use zeroize::Zeroizing;

const MAX_REPLY: usize = 8192;
const RELEASE_APPROVED: bool = false;

/// Wire boundary for trusted host tests. Implementations receive sensitive
/// requests and must never record headers or message bodies.
pub trait Exchange {
    fn exchange(&mut self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>>;
    fn cancelled(&self) -> bool {
        false
    }
    fn now(&self) -> Result<u64> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|t| t.as_secs())
            .map_err(|_| Error::Denied)
    }
}

/// No environment variable, caller option, test argument or runtime
/// credential enables this transport. Opening requires provider review.
pub struct Rustls;
impl Exchange for Rustls {
    fn exchange(&mut self, request: Request<Vec<u8>>) -> Result<Response<Vec<u8>>> {
        if !RELEASE_APPROVED {
            return Err(Error::Denied);
        }
        let agent: ureq::Agent = ureq::Agent::config_builder()
            .https_only(true)
            .proxy(None)
            .max_redirects(0)
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(10)))
            .build()
            .into();
        let (parts, bytes) = request.into_parts();
        let mut res = agent
            .run(Request::from_parts(parts, bytes.as_slice()))
            .map_err(|_| Error::Unknown)?;
        let body = res
            .body_mut()
            .with_config()
            .limit(MAX_REPLY as u64)
            .read_to_vec()
            .map_err(|_| Error::Unknown)?;
        Ok(Response::from_parts(res.into_parts().0, body))
    }
}
fn secret(value: &str) -> Result<HeaderValue> {
    let mut header = HeaderValue::from_str(value).map_err(|_| Error::Denied)?;
    header.set_sensitive(true);
    Ok(header)
}
// Deserialize closed objects before converting to Value. A generic Value
// would silently keep the last duplicate key, including a false rejection.
#[derive(Deserialize, Serialize)]
#[serde(untagged, deny_unknown_fields)]
enum Reply {
    Policy {
        revision: String,
    },
    Permit {
        permit: String,
        expires: u64,
    },
    Write(Receipt),
    Status {
        #[serde(deserialize_with = "Option::deserialize")]
        receipt: Option<Receipt>,
    },
    Removed {
        removed: bool,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Refusal {
    v: u8,
    error: String,
    #[serde(rename = "retryAfter")]
    _retry_after: Option<u64>,
}

fn send<X: Exchange>(
    x: &mut X,
    url: String,
    headers: Option<(&str, Option<&str>)>,
    body: &Value,
    limit: usize,
) -> Result<Value> {
    if x.cancelled() {
        return Err(Error::Cancelled);
    }
    let mut request = Request::builder()
        .method("POST")
        .uri(url)
        .header("accept", "application/json")
        .header("content-type", "application/json")
        .header("cache-control", "no-store");
    if let Some((session, bearer)) = headers {
        request = request.header("x-formola-session", secret(session)?);
        if let Some(token) = bearer {
            let auth = Zeroizing::new(format!("Bearer {token}"));
            request = request.header("authorization", secret(&auth)?);
        }
    }
    let bytes = serde_json::to_vec(body).map_err(|_| Error::Invalid)?;
    if bytes.len() > limit {
        return Err(Error::Limit);
    }
    let response = x.exchange(request.body(bytes).map_err(|_| Error::Invalid)?)?;
    if response.body().len() > MAX_REPLY
        // Struct deserializers can also accept positional arrays. No reply
        // permits arrays or arbitrary text, only opaque hex and fixed labels.
        || response.body().contains(&b'[')
        || response.headers().get_all("content-type").iter().count() != 1
        || response.headers().get_all("cache-control").iter().count() != 1
        || response.headers().contains_key("content-encoding")
        || response.headers().contains_key("set-cookie")
        || response
            .headers()
            .get("content-type")
            .and_then(|v| v.to_str().ok())
            .and_then(|s| s.split(';').next())
            != Some("application/json")
        || response
            .headers()
            .get("cache-control")
            .is_none_or(|v| v != "no-store")
    {
        return Err(Error::Unknown);
    }
    if response.status().as_u16() == 200 {
        let reply: Reply = serde_json::from_slice(response.body()).map_err(|_| Error::Unknown)?;
        return serde_json::to_value(reply).map_err(|_| Error::Unknown);
    }
    let refusal: Refusal = serde_json::from_slice(response.body()).map_err(|_| Error::Unknown)?;
    match (response.status().as_u16(), refusal.error.as_str()) {
        // A relay that no longer knows the session has done nothing either.
        (400, "invalid")
        | (401, "session")
        | (403, "denied")
        | (409, "stale")
        | (429, "throttled")
            if refusal.v == 1 =>
        {
            Err(Error::Rejected)
        }
        _ => Err(Error::Unknown),
    }
}
/// Account and device secrets are confined to relay policy and permit POSTs.
/// Construct from the same verified enrollment used to open the journal.
pub struct HostedHttp<X> {
    exchange: X,
    relay: String,
    manager: String,
    handle: String,
    slot: String,
    session: Zeroizing<String>,
    bearer: Zeroizing<String>,
}
impl<X: Exchange> HostedHttp<X> {
    pub fn new(b: &Binding, session: String, bearer: String, exchange: X) -> Result<Self> {
        let session = Zeroizing::new(session);
        let bearer = Zeroizing::new(bearer);
        b.validate()?;
        check(opaque(&session, 64) && opaque(&bearer, 64) && session != bearer)?;
        Ok(Self {
            exchange,
            relay: b.relay_origin.clone(),
            manager: b.management_origin.clone(),
            handle: b.handle.clone(),
            slot: b.slot.clone(),
            session,
            bearer,
        })
    }
}
impl<X: Exchange> Transport for HostedHttp<X> {
    fn now(&self) -> Result<u64> {
        self.exchange.now()
    }
    fn cancelled(&self) -> bool {
        self.exchange.cancelled()
    }
    fn post(&mut self, origin: &str, route: Route, body: &Value) -> Result<Value> {
        let expected = if route.relay() {
            &self.relay
        } else {
            &self.manager
        };
        if origin != expected
            || (route != Route::Status && body["handle"] != self.handle)
            || (route.relay() && body["slot"] != self.slot)
        {
            return Err(Error::Denied);
        }
        exact(
            body,
            match route {
                Route::Policy => &[
                    "handle", "slot", "revision", "expected", "enabled", "members",
                ],
                Route::Permit => &[
                    "handle",
                    "slot",
                    "op",
                    "ref",
                    "projection",
                    "policy",
                    "action",
                    "edition",
                ],
                Route::Write => &[
                    "handle",
                    "op",
                    "ref",
                    "projection",
                    "permit",
                    "copy",
                    "action",
                    "edition",
                ],
                Route::Status => &["op", "ref"],
            },
        )?;
        let credentials = route
            .relay()
            .then_some((self.session.as_str(), Some(self.bearer.as_str())));
        send(
            &mut self.exchange,
            format!("{expected}{}", route.path()),
            credentials,
            body,
            if route == Route::Write { 140000 } else { 32768 },
        )
    }
}

/// Fresh account session only. This object has no device bearer or issue reader.
pub struct AccountHttp<X> {
    exchange: X,
    origin: String,
    session: Zeroizing<String>,
}
impl<X: Exchange> AccountHttp<X> {
    pub fn new(origin: &str, session: String, exchange: X) -> Result<Self> {
        let session = Zeroizing::new(session);
        validate_origin(origin)?;
        check(opaque(&session, 64))?;
        Ok(Self {
            exchange,
            origin: origin.to_owned(),
            session,
        })
    }
}
impl<X: Exchange> RecoveryAccount for AccountHttp<X> {
    fn remove(&mut self, path: &str, request: &Value) -> Result<Value> {
        if path != "/v1/remove" {
            return Err(Error::Denied);
        }
        exact(request, &["handle", "ref"])?;
        for field in ["handle", "ref"] {
            check(request[field].as_str().is_some_and(|v| opaque(v, 64)))?;
        }
        send(
            &mut self.exchange,
            format!("{}{path}", self.origin),
            Some((&self.session, None)),
            request,
            32768,
        )
    }
}
