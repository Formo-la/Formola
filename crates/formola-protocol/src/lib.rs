//! Local v2 packet boundaries for trusted installed clients and the browser binding.
//! This library does no I/O and makes no domain decisions.
#![forbid(unsafe_code)]

use serde::de::{self, DeserializeSeed, Visitor};
use serde_json::{Map, Value, json};
use std::fmt;

pub const MAX_FRAME: usize = 256 * 1024;
pub const MAX_DEPTH: usize = 16;
pub const MAX_TIMEOUT_MS: u64 = 30_000;
pub const VIEWS: &str = include_str!("../../../contracts/local/v2/views.json");
pub const SCHEMA: &str = include_str!("../../../contracts/local/v2/schema.json");
type Fields = (&'static [&'static str], &'static [&'static str], bool);
pub const SCHEMA_DIGEST: &str = env!("FORMOLA_SCHEMA_DIGEST");
include!("fields.rs");

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error(&'static str);
impl Error {
    pub fn code(self) -> &'static str {
        self.0
    }
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}
impl std::error::Error for Error {}
const INVALID: Error = Error("invalid");
const LIMIT: Error = Error("limit");
const INCOMPATIBLE: Error = Error("incompatible");

/// A validated regular request. The recipient must separately authorize the operation.
pub struct Request {
    pub id: String,
    pub method: String,
    pub params: Value,
    pub timeout_ms: u64,
}

#[derive(Clone, Copy)]
struct Checked(usize);
impl<'de> DeserializeSeed<'de> for Checked {
    type Value = Value;
    fn deserialize<D: de::Deserializer<'de>>(self, d: D) -> Result<Value, D::Error> {
        d.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for Checked {
    type Value = Value;
    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("bounded JSON")
    }
    fn visit_str<E: de::Error>(self, s: &str) -> Result<Value, E> {
        Ok(s.into())
    }
    fn visit_bool<E: de::Error>(self, b: bool) -> Result<Value, E> {
        Ok(b.into())
    }
    fn visit_unit<E: de::Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }
    fn visit_u64<E: de::Error>(self, n: u64) -> Result<Value, E> {
        Ok(n.into())
    }
    fn visit_i64<E: de::Error>(self, n: i64) -> Result<Value, E> {
        Ok(n.into())
    }
    fn visit_f64<E: de::Error>(self, n: f64) -> Result<Value, E> {
        Ok(n.into())
    }
    fn visit_map<M: de::MapAccess<'de>>(self, mut map: M) -> Result<Value, M::Error> {
        if self.0 >= MAX_DEPTH {
            return Err(de::Error::custom("depth"));
        }
        let mut out = Map::new();
        while let Some(key) = map.next_key::<String>()? {
            if out.contains_key(&key) {
                return Err(de::Error::custom("duplicate key"));
            }
            out.insert(key, map.next_value_seed(Checked(self.0 + 1))?);
        }
        Ok(Value::Object(out))
    }
    fn visit_seq<S: de::SeqAccess<'de>>(self, mut seq: S) -> Result<Value, S::Error> {
        if self.0 >= MAX_DEPTH {
            return Err(de::Error::custom("depth"));
        }
        let mut out = Vec::new();
        while let Some(v) = seq.next_element_seed(Checked(self.0 + 1))? {
            out.push(v)
        }
        Ok(Value::Array(out))
    }
}

/// Decode exactly one object. Stream owners must also require a terminating LF.
pub fn decode(bytes: &[u8]) -> Result<Value, Error> {
    let data = bytes.strip_suffix(b"\n").unwrap_or(bytes);
    if data.len() >= MAX_FRAME {
        return Err(LIMIT);
    }
    if data.contains(&b'\n') {
        return Err(INVALID);
    }
    object(data)
}

/// Decode a local JSON document with duplicate-key and depth checks.
/// Callers must also bound the read itself. For wire packets use [decode].
pub fn document(bytes: &[u8], limit: usize) -> Result<Value, Error> {
    if bytes.len() > limit {
        return Err(LIMIT);
    }
    object(bytes)
}

fn object(bytes: &[u8]) -> Result<Value, Error> {
    let mut d = serde_json::Deserializer::from_slice(bytes);
    let value = Checked(0).deserialize(&mut d).map_err(|_| INVALID)?;
    d.end().map_err(|_| INVALID)?;
    if !value.is_object() {
        return Err(INVALID);
    }
    Ok(value)
}

pub fn valid_id(v: &Value) -> bool {
    v.as_str().is_some_and(|s| {
        (1..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric())
    })
}
fn allowed(obj: &Map<String, Value>, keys: &[&str]) -> bool {
    obj.keys().all(|k| keys.contains(&k.as_str()))
}
/// Validate the envelope, the negotiated method's field set and framing types.
/// Field values are interpreted only by the authority for that operation.
pub fn request(mut value: Value) -> Result<Request, Error> {
    let obj = value.as_object_mut().ok_or(INVALID)?;
    if obj.get("v").and_then(Value::as_u64) != Some(2) {
        return Err(INCOMPATIBLE);
    }
    if !allowed(obj, &["id", "method", "params", "v", "timeoutMs"])
        || !obj.get("id").is_some_and(valid_id)
    {
        return Err(INVALID);
    }
    let id = obj["id"].as_str().ok_or(INVALID)?.to_owned();
    let timeout_ms = match obj.get("timeoutMs") {
        Some(t) => t
            .as_u64()
            .filter(|n| (1..=MAX_TIMEOUT_MS).contains(n))
            .ok_or(INVALID)?,
        None => 5000,
    };
    let method = obj
        .get("method")
        .and_then(Value::as_str)
        .ok_or(INVALID)?
        .to_owned();
    let (permitted, required, one) = fields(&method).ok_or(Error("unsupported"))?;
    let params = obj.remove("params").ok_or(INVALID)?;
    let p = params.as_object().ok_or(INVALID)?;
    if !allowed(p, permitted)
        || !required.iter().all(|k| p.contains_key(*k))
        || (one && p.contains_key("issue") == p.contains_key("key"))
    {
        return Err(INVALID);
    }
    if (matches!(method.as_str(), "issue.update" | "issue.resolve")
        && !p["patch"].as_object().is_some_and(check_patch))
        || (method == "issue.create" && !p["fields"].as_object().is_some_and(check_fields))
    {
        return Err(INVALID);
    }
    if p.get("limit")
        .is_some_and(|n| !n.as_u64().is_some_and(|i| (1..=100).contains(&i)))
        || p.get("cursor")
            .is_some_and(|n| !n.as_str().is_some_and(|s| s.len() <= 512))
        || (method == "cancel" && !valid_id(&p["requestId"]))
    {
        return Err(INVALID);
    }
    Ok(Request {
        id,
        method,
        params,
        timeout_ms,
    })
}

/// Add the version and digest of the exact schema used by this build.
pub fn capabilities(mut base: Value) -> Value {
    if let Some(o) = base.as_object_mut() {
        o.insert("v".into(), 2.into());
        o.insert("major".into(), 2.into());
        o.insert("minor".into(), 0.into());
        o.insert(
            "schema".into(),
            json!({"id":SCHEMA_ID,"sha256":SCHEMA_DIGEST}),
        );
        if o.get("operations")
            .and_then(Value::as_array)
            .is_some_and(|ops| ops.iter().any(|op| op == "view.list"))
        {
            o.insert(
                "views".into(),
                json!({"id":"urn:formola:local:2:views:1","sha256":env!("FORMOLA_VIEW_DIGEST")}),
            );
        }
        o.insert("limits".into(),json!({"frameBytes":MAX_FRAME,"depth":MAX_DEPTH,"timeoutMs":MAX_TIMEOUT_MS,"page":100,"inFlight":1}));
    }
    base
}

pub fn hello(base: Value, params: &Value) -> Result<Value, Error> {
    if !params["workspace"].is_string() || params["workspace"] != base["workspace"] {
        return Err(Error("denied"));
    }
    if !params["maxMinor"].as_u64().is_some_and(|m| m <= 65535) {
        return Err(INVALID);
    }
    let operations = base["operations"].as_array().ok_or(Error("internal"))?;
    for op in params["require"].as_array().ok_or(INVALID)? {
        if !op.is_string() {
            return Err(INVALID);
        }
        if !operations.contains(op) {
            return Err(INCOMPATIBLE);
        }
    }
    Ok(capabilities(base))
}

pub fn success(id: &str, result: Value) -> Value {
    // json! serializes nested Values by reference, copying the entire reply.
    let mut frame = Map::new();
    frame.insert("v".into(), 2.into());
    frame.insert("id".into(), id.into());
    frame.insert("result".into(), result);
    Value::Object(frame)
}
pub fn failure(id: Value, code: &str, unknown: bool) -> Value {
    let recovery = if unknown {
        "check_receipt"
    } else {
        match code {
            "busy" => "backoff",
            "op_reused" => "inspect_intent",
            "stale" | "cursor_reset" | "absent" => "reread",
            "conflict" => "compare",
            "denied" | "read_only" => "review_access",
            "incompatible" | "unsupported" => "negotiate",
            "storage" | "key_exhausted" | "internal" => "recover",
            "unavailable" | "timeout" | "cancelled" => "check_status",
            _ => "correct_request",
        }
    };
    let id = if valid_id(&id) { id } else { Value::Null };
    json!({"v":2,"id":id,"error":{"code":code,"retryable":!unknown && code=="busy",
       "outcome":if unknown{"unknown"}else{"unchanged"},"recovery":recovery}})
}
pub fn exit_code(code: &str) -> u8 {
    match code {
        "invalid" | "limit" | "unsupported" => 2,
        "absent" => 3,
        "stale" | "conflict" | "cursor_reset" | "op_reused" => 4,
        "denied" | "read_only" => 5,
        "busy" | "timeout" | "cancelled" | "unavailable" => 6,
        _ => 7,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn success_moves_the_result_tree_into_the_frame() {
        let result = json!({"items":[{"title":"retained allocation"}]});
        let title = result["items"][0]["title"].as_str().unwrap().as_ptr();
        let frame = success("r", result);
        assert_eq!(
            title,
            frame["result"]["items"][0]["title"]
                .as_str()
                .unwrap()
                .as_ptr()
        );
        assert_eq!(
            frame.to_string(),
            r#"{"id":"r","result":{"items":[{"title":"retained allocation"}]},"v":2}"#
        );
    }
    #[test]
    fn vectors() {
        let v: Value =
            serde_json::from_str(include_str!("../../../contracts/local/v2/vectors.json")).unwrap();
        for x in v["valid"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| x.get("method").is_some())
        {
            request(decode(x.to_string().as_bytes()).unwrap()).unwrap();
        }
        for x in v["invalid"].as_array().unwrap() {
            assert!(request(x.clone()).is_err())
        }
        for x in v["rawInvalid"].as_array().unwrap() {
            assert!(decode(x.as_str().unwrap().as_bytes()).is_err())
        }
    }
    #[test]
    fn boundaries() {
        let mut f = b"{}".to_vec();
        f.resize(MAX_FRAME - 1, b' ');
        f.push(b'\n');
        assert!(decode(&f).is_ok());
        f.push(b'\n');
        assert_eq!(decode(&f), Err(LIMIT));
        for invalid in [
            br#"{"\u0061":2,"a":1}"#.as_slice(),
            br#"{"x":"\uD800"}"#,
            b"{}\n{}\n",
            b"{\xff}",
        ] {
            assert_eq!(decode(invalid), Err(INVALID))
        }
        let nested = |n| format!("{{\"x\":{}1{}}}", "[".repeat(n), "]".repeat(n));
        assert!(decode(nested(15).as_bytes()).is_ok());
        assert_eq!(decode(nested(16).as_bytes()), Err(INVALID));
    }
    #[test]
    fn negotiation() {
        let base = json!({"workspace":"A","operations":["issue.list"]});
        let mut p = json!({"workspace":"A","require":["issue.list"],"maxMinor":8});
        assert_eq!(hello(base.clone(), &p).unwrap()["minor"], 0);
        p["require"] = json!(["secret"]);
        assert_eq!(hello(base, &p), Err(INCOMPATIBLE));
        assert_eq!(
            failure(Value::Null, "timeout", true)["error"]["recovery"],
            "check_receipt"
        );
    }
}
