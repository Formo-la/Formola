//! Opt-in networking. Never follow an API redirect or send a credential to an arbitrary origin.
use super::{Duration, Error, Method, Result, Transport, Value, device::OAuth};
use ureq::Agent;
use zeroize::Zeroizing;

pub struct GitHub;
fn agent(remaining: Duration) -> Agent {
    Agent::config_builder()
        .https_only(true)
        .proxy(None)
        .http_status_as_error(false)
        .max_redirects(0)
        .timeout_global(Some(remaining.min(Duration::from_secs(30))))
        .build()
        .into()
}
fn parse(mut r: ureq::http::Response<ureq::Body>) -> Result<Value> {
    let backoff = r
        .headers()
        .get("retry-after")
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.parse::<u64>().ok());
    match r.status().as_u16() {
        200..=299 => {}
        401 => return Err(Error::Revoked),
        429 | 403
            if backoff.is_some()
                || r.headers()
                    .get("x-ratelimit-remaining")
                    .is_some_and(|n| n == "0")
                || r.status().as_u16() == 429 =>
        {
            let reset = r
                .headers()
                .get("x-ratelimit-reset")
                .and_then(|v| v.to_str().ok())
                .and_then(|s| s.parse::<u64>().ok())
                .and_then(|at| {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .ok()
                        .map(|t| at.saturating_sub(t.as_secs()))
                })
                .unwrap_or(0);
            return Err(Error::RateLimited(backoff.unwrap_or(60).max(reset)));
        }
        403 | 404 => return Err(Error::Denied),
        409 | 422 => return Err(Error::Ambiguous),
        _ => return Err(Error::Unavailable),
    }
    let bytes = Zeroizing::new(
        r.body_mut()
            .with_config()
            .limit(4 * 1024 * 1024)
            .read_to_vec()
            .map_err(|_| Error::Incomplete)?,
    );
    serde_json::from_slice(&bytes).map_err(|_| Error::Incomplete)
}
impl Transport for GitHub {
    fn request(
        &mut self,
        method: Method,
        path: &str,
        body: Option<&Value>,
        token: &str,
        remaining: Duration,
    ) -> Result<Value> {
        if !path.starts_with('/')
            || path.starts_with("//")
            || path.contains("..")
            || path.contains('\\')
        {
            return Err(Error::Invalid);
        }
        let verb = match method {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Patch => "PATCH",
        };
        let bytes = body.map(Value::to_string).unwrap_or_default();
        let bearer = Zeroizing::new(format!("Bearer {token}"));
        let mut header = ureq::http::HeaderValue::from_str(&bearer).map_err(|_| Error::Invalid)?;
        header.set_sensitive(true);
        let r = ureq::http::Request::builder()
            .method(verb)
            .uri(format!("https://api.github.com{path}"))
            .header("Accept", "application/vnd.github+json")
            .header("X-GitHub-Api-Version", "2026-03-10")
            .header("User-Agent", "formola-device")
            .header("Authorization", header)
            .header("Content-Type", "application/json")
            .body(bytes.as_bytes())
            .map_err(|_| Error::Invalid)?;
        parse(agent(remaining).run(r).map_err(|_| Error::Unavailable)?)
    }
}
impl OAuth for GitHub {
    fn code(&mut self, client: &str) -> Result<Value> {
        parse(
            agent(Duration::from_secs(30))
                .post("https://github.com/login/device/code")
                .header("Accept", "application/json")
                .send_form([("client_id", client)])
                .map_err(|_| Error::Unavailable)?,
        )
    }
    fn poll(&mut self, client: &str, secret: &str) -> Result<Value> {
        parse(
            agent(Duration::from_secs(30))
                .post("https://github.com/login/oauth/access_token")
                .header("Accept", "application/json")
                .send_form([
                    ("client_id", client),
                    ("device_code", secret),
                    ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ])
                .map_err(|_| Error::Unavailable)?,
        )
    }
    fn subject(&mut self, access: &str) -> Result<u64> {
        self.request(Method::Get, "/user", None, access, Duration::from_secs(30))?["id"]
            .as_u64()
            .ok_or(Error::Denied)
    }
}
