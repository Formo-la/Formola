//! The account service over HTTPS, under the relay's certificate rules.
use super::{Boundary, Cancel, Request, Response};
use crate::{Error, Result, normalize, wire};
use std::time::{SystemTime, UNIX_EPOCH};
use zeroize::Zeroizing;

pub struct Service {
    origin: String,
    agent: ureq::Agent,
}
impl Service {
    /// Use an address that was already normalized and shown to the person.
    pub fn at(origin: &str) -> Result<Self> {
        if normalize(origin)? != origin {
            return Err(Error::Invalid);
        }
        Ok(Self {
            agent: wire::client(origin),
            origin: origin.into(),
        })
    }
}
impl Boundary for Service {
    fn origin(&self) -> &str {
        &self.origin
    }
    fn now(&self) -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |t| t.as_secs())
    }
    fn post(&mut self, r: Request<'_>, cancel: Cancel<'_>) -> Result<Response> {
        if cancel() {
            return Err(Error::Cancelled);
        }
        let limit = r.limit() as u64;
        let mut request = self
            .agent
            .post(format!("{}{}", self.origin, r.path))
            .header("content-type", r.content_type)
            .header("accept", "application/json");
        for (name, value) in r
            .credential
            .into_iter()
            .chain(r.authorization.map(|v| ("authorization", v)))
        {
            let mut value = ureq::http::HeaderValue::from_str(value).map_err(|_| Error::Invalid)?;
            value.set_sensitive(true);
            request = request.header(name, value);
        }
        let mut response = request.send(r.body).map_err(|e| wire::undelivered(&e))?;
        let status = response.status().as_u16();
        let headers = response.headers();
        if headers.contains_key("content-encoding")
            || headers
                .get("content-type")
                .is_none_or(|v| v != "application/json")
        {
            // A redirect or a proxy page. The service itself always replies in JSON.
            return Err(Error::Unknown);
        }
        let body = response
            .body_mut()
            .with_config()
            .limit(limit + 1)
            .read_to_vec()
            .map_err(|_| Error::Unknown)?;
        Ok(Response {
            status,
            body: Zeroizing::new(body),
        })
    }
}
