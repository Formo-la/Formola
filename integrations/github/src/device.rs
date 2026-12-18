//! GitHub App device flow. Clients must display the destination and code on a
//! trusted device. Tokens go only to the host's reviewed credential store.
use super::{Duration, Error, Instant, Result, Value, Zeroizing};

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
        let v = api.code(client)?;
        if v["verification_uri"] != VERIFICATION {
            return Err(Error::Denied);
        }
        let expires = v["expires_in"]
            .as_u64()
            .filter(|v| (1..=3600).contains(v))
            .ok_or(Error::Invalid)?;
        let interval = Duration::from_secs(v["interval"].as_u64().unwrap_or(5).clamp(5, 3600));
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
            secret: token(&v["device_code"])?,
            next: now + interval,
            interval,
            expires: now + Duration::from_secs(expires),
            ended: false,
        })
    }
    pub fn cancel(&mut self) {
        self.ended = true;
        self.secret.clear()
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
        if self.ended || now >= self.expires {
            self.cancel();
            return Err(Error::Denied);
        }
        if now < self.next {
            return Ok(None);
        }
        self.next = now + self.interval;
        let reply = api.poll(&self.client, &self.secret)?;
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
                install(api, vault, &reply, None).map(Some)
            }
        }
    }
}
fn token(v: &Value) -> Result<Zeroizing<String>> {
    let s = v
        .as_str()
        .filter(|s| !s.is_empty() && s.len() <= 4096 && s.bytes().all(|b| b.is_ascii_graphic()))
        .ok_or(Error::Denied)?;
    Ok(Zeroizing::new(s.to_string()))
}
fn install(
    api: &mut impl OAuth,
    vault: &mut impl Vault,
    v: &Value,
    expected: Option<u64>,
) -> Result<u64> {
    let ttl = |s: &str| {
        v[s].as_u64()
            .filter(|t| (1..=31_536_000).contains(t))
            .map(Duration::from_secs)
            .ok_or(Error::Denied)
    };
    let access = token(&v["access_token"])?;
    let account = api.subject(&access)?;
    if account == 0 || expected.is_some_and(|e| e != account) {
        return Err(Error::Denied);
    }
    vault.replace(
        account,
        access,
        token(&v["refresh_token"])?,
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
    if exchange()
        .and_then(|r| install(api, vault, &r, Some(expected)))
        .is_err()
    {
        vault.revoke_local();
        return Err(Error::Revoked);
    }
    Ok(())
}
