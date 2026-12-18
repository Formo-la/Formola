//! GitHub App device flow. Clients must display the destination and code on a
//! trusted device. Tokens go only to the host's reviewed credential store.
use super::{Duration, Error, Instant, Result, Value, Zeroize, Zeroizing};

pub trait Vault {
    /// Atomically replace both tokens or invalidate the old pair.
    fn replace(
        &mut self,
        account: u64,
        access: Zeroizing<String>,
        refresh: Zeroizing<String>,
        access_lifetime: Duration,
        refresh_lifetime: Duration,
    ) -> Result<()>;
    fn revoke_local(&mut self);
}
pub trait OAuth {
    /// Linked to the trusted controller, including while provider calls block.
    fn cancelled(&self) -> bool {
        false
    }
    fn code(&mut self, client: &str) -> Result<Value>;
    fn poll(&mut self, client: &str, device_code: &str) -> Result<Value>;
    fn subject(&mut self, access: &str) -> Result<u64>;
}

pub struct DeviceFlow {
    client: String,
    secret: Zeroizing<String>,
    pub user_code: String,
    next: Instant,
    interval: Duration,
    expires: Instant,
    ended: bool,
}
pub const VERIFICATION: &str = "https://github.com/login/device";
/// A host calls begin only after explicit opt-in. No token or code in process arguments.
impl DeviceFlow {
    pub fn begin(api: &mut impl OAuth, client: &str, now: Instant) -> Result<Self> {
        if !(1..=128).contains(&client.len())
            || !client
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        {
            return Err(Error::Invalid);
        }
        if api.cancelled() {
            return Err(Error::Cancelled);
        }
        let mut v = api.code(client)?;
        let secret = token(&mut v, "device_code")?;
        if api.cancelled() {
            return Err(Error::Cancelled);
        }
        if v["verification_uri"] != VERIFICATION {
            return Err(Error::Denied);
        }
        let expires = v["expires_in"]
            .as_u64()
            .filter(|v| (1..=3600).contains(v))
            .ok_or(Error::Invalid)?;
        let interval = match v.get("interval") {
            None => 5,
            Some(n) => n
                .as_u64()
                .filter(|n| (1..=3600).contains(n))
                .ok_or(Error::Invalid)?
                .max(5),
        };
        let interval = Duration::from_secs(interval);
        let user_code = v["user_code"]
            .as_str()
            .filter(|s| {
                !s.is_empty()
                    && s.len() <= 32
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            })
            .ok_or(Error::Invalid)?;
        Ok(Self {
            client: client.into(),
            user_code: user_code.into(),
            secret,
            next: now + interval,
            interval,
            expires: now + Duration::from_secs(expires),
            ended: false,
        })
    }
    pub fn cancel(&mut self) {
        self.ended = true;
        self.secret.zeroize()
    }
    pub fn next_poll(&self) -> Option<Instant> {
        (!self.ended && self.next < self.expires).then_some(self.next)
    }
    /// A pending result is None. A completed connection identifies the verified account.
    pub fn poll(
        &mut self,
        api: &mut impl OAuth,
        vault: &mut impl Vault,
        now: Instant,
    ) -> Result<Option<u64>> {
        if api.cancelled() {
            self.cancel();
            return Err(Error::Cancelled);
        }
        let now = now.max(Instant::now());
        if self.ended || now >= self.expires {
            self.cancel();
            return Err(Error::Denied);
        }
        if now < self.next {
            return Ok(None);
        }
        self.next = now + self.interval;
        let reply = api.poll(&self.client, &self.secret)?;
        // Successful replies go to install so the tokens are taken from the
        // response and zeroized even when the grant ended during the call.
        if reply.get("error").is_some() {
            if api.cancelled() {
                self.cancel();
                return Err(Error::Cancelled);
            }
            if Instant::now() >= self.expires {
                self.cancel();
                return Err(Error::Denied);
            }
        }
        match reply["error"].as_str() {
            Some("authorization_pending") => Ok(None),
            Some("slow_down") => {
                self.interval += Duration::from_secs(5);
                self.next = now + self.interval;
                Ok(None)
            }
            Some(_) => {
                self.cancel();
                Err(Error::Denied)
            }
            None => {
                self.cancel();
                install(api, vault, reply, None, Some(self.expires)).map(Some)
            }
        }
    }
}
fn token(v: &mut Value, field: &str) -> Result<Zeroizing<String>> {
    let Some(Value::String(s)) = v.get_mut(field).map(Value::take) else {
        return Err(Error::Denied);
    };
    let value = Zeroizing::new(s);
    if value.is_empty() || value.len() > 4096 || !value.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(Error::Denied);
    }
    Ok(value)
}
fn install(
    api: &mut impl OAuth,
    vault: &mut impl Vault,
    mut v: Value,
    expected: Option<u64>,
    deadline: Option<Instant>,
) -> Result<u64> {
    let received = Instant::now();
    let access = token(&mut v, "access_token")?;
    let refresh = token(&mut v, "refresh_token")?;
    let ttl = |s: &str| {
        v[s].as_u64()
            .filter(|t| (1..=31_536_000).contains(t))
            .map(Duration::from_secs)
            .and_then(|time| time.checked_sub(received.elapsed()))
            .filter(|time| !time.is_zero())
            .ok_or(Error::Denied)
    };
    if api.cancelled() {
        return Err(Error::Cancelled);
    }
    if v.get("error").is_some()
        || v.get("scope").is_some_and(|s| s != "")
        || v.get("token_type")
            .is_some_and(|t| t.as_str().is_none_or(|s| !s.eq_ignore_ascii_case("bearer")))
    {
        return Err(Error::Denied);
    }
    if access == refresh || deadline.is_some_and(|end| Instant::now() >= end) {
        return Err(Error::Denied);
    }
    let account = api.subject(&access)?;
    if api.cancelled() {
        return Err(Error::Cancelled);
    }
    if account == 0
        || expected.is_some_and(|e| e != account)
        || deadline.is_some_and(|end| Instant::now() >= end)
    {
        return Err(Error::Denied);
    }
    vault.replace(
        account,
        access,
        refresh,
        ttl("expires_in")?,
        ttl("refresh_token_expires_in")?,
    )?;
    Ok(account)
}
/// Serialize refresh via the exclusive vault owner. Only a reviewed issuer can supply
/// a rotation. Never embed an app secret to perform confidential-client exchange.
pub fn rotate(
    api: &mut impl OAuth,
    vault: &mut impl Vault,
    expected: u64,
    exchange: impl FnOnce() -> Result<Value>,
) -> Result<()> {
    if api.cancelled()
        || exchange()
            .and_then(|r| install(api, vault, r, Some(expected), None))
            .is_err()
    {
        vault.revoke_local();
        return Err(Error::Revoked);
    }
    Ok(())
}
