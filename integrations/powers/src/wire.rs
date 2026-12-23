//! Shape checks shared by machine and session pipes.
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use uuid::Uuid;

use crate::{Error, Result};

pub(crate) const SCHEMA: &[u8] = include_bytes!("../../../contracts/machine/v1/schema.json");
pub(crate) const TOOLS: &[u8] = include_bytes!("../../../contracts/extensions/tools.json");

pub(crate) fn hash(bytes: &[u8]) -> String {
    hex(&Sha256::digest(bytes))
}

pub(crate) fn fields(v: &Value, required: &[&str], optional: &[&str]) -> bool {
    v.as_object().is_some_and(|o| {
        o.keys()
            .all(|k| required.contains(&k.as_str()) || optional.contains(&k.as_str()))
            && required.iter().all(|k| o.contains_key(*k))
    })
}
pub(crate) fn id(v: &Value) -> Result<&str> {
    let s = v.as_str().ok_or(Error::Invalid)?;
    if !formola_protocol::valid_id(v) {
        return Err(Error::Invalid);
    }
    Ok(s)
}

pub(crate) fn uuid(v: &Value) -> Result<&str> {
    let s = v.as_str().ok_or(Error::Invalid)?;
    let parsed = Uuid::parse_str(s).map_err(|_| Error::Invalid)?;
    if s != parsed.to_string()
        || parsed.get_version_num() != 4
        || parsed.get_variant() != uuid::Variant::RFC4122
    {
        return Err(Error::Invalid);
    }
    Ok(s)
}
pub(crate) fn patch(params: &Value) -> Result<()> {
    let x = &params["patch"];
    if !fields(params, &["expected", "patch"], &[])
        || uuid(&params["expected"]).is_err()
        || !fields(x, &[], &["title", "body", "selection"])
        || (x.get("selection").is_some() && !fields(x, &["selection"], &[]))
        || !x
            .as_object()
            .is_some_and(|o| !o.is_empty() && o.values().all(Value::is_string))
        || x.get("title")
            .and_then(Value::as_str)
            .is_some_and(|s| s.is_empty() || s.chars().count() > 240)
        || x.get("selection")
            .and_then(Value::as_str)
            .is_some_and(|s| s.len() > 8192)
        || x.get("body")
            .and_then(Value::as_str)
            .is_some_and(|s| s.len() > 8192)
    {
        return Err(Error::Invalid);
    }
    Ok(())
}

pub(crate) fn request(packet: &Value, command: bool) -> Result<&str> {
    if !fields(packet, &["v", "id", "method", "params"], &[]) {
        return Err(Error::Invalid);
    }
    if packet["v"] != 1 {
        return Err(Error::Incompatible);
    }
    id(&packet["id"])?;
    let prefix = if command { "session." } else { "access." };
    let m = packet["method"]
        .as_str()
        .and_then(|m| m.strip_prefix(prefix))
        .ok_or(Error::Denied)?;
    let p = &packet["params"];
    let ok = match m {
        "hello" if !command => {
            fields(p, &["maxMinor", "required"], &[])
                && p["maxMinor"].as_u64().is_some_and(|n| n <= u16::MAX as u64)
                && p["required"].as_array().is_some_and(|a| {
                    a.len() <= 7
                        && a.iter().enumerate().all(|(i, x)| {
                            x.as_str().is_some_and(|s| (1..=64).contains(&s.len()))
                                && !a[..i].contains(x)
                        })
                })
        }
        "read" => fields(p, &[], &[]),
        "observe" if !command => {
            fields(p, &["after"], &[])
                && p["after"]
                    .as_str()
                    .is_some_and(|s| s.parse::<u64>().is_ok_and(|n| n.to_string() == s))
        }
        "cancel" => fields(p, &["requestId"], &[]) && id(&p["requestId"]).is_ok(),
        "receipt" => fields(p, &["op"], &[]) && uuid(&p["op"]).is_ok(),
        "progress" => {
            fields(p, &["op", "expected", "comment", "body"], &[])
                && uuid(&p["comment"]).is_ok()
                && uuid(&p["op"]).is_ok()
                && uuid(&p["expected"]).is_ok()
                && p["body"]
                    .as_str()
                    .is_some_and(|s| !s.trim().is_empty() && s.len() <= 512)
        }
        "review" | "draftPr" if command || m == "review" => {
            fields(p, &["op", "expected"], &[])
                && uuid(&p["op"]).is_ok()
                && uuid(&p["expected"]).is_ok()
        }
        "propose" if command => patch(p).is_ok(),
        _ => return Err(Error::Denied),
    };
    if !ok {
        return Err(Error::Invalid);
    }
    Ok(m)
}

pub(crate) fn response(id: &Value, outcome: Result<Value>) -> Value {
    let mut reply = json!({"v":1,"id":id});
    match outcome {
        Ok(data) => reply["result"] = data,
        Err(e) => reply["error"] = e.json(),
    }
    reply
}
pub(crate) fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;
    bytes
        .iter()
        .fold(String::with_capacity(bytes.len() * 2), |mut s, b| {
            let _ = write!(s, "{b:02x}");
            s
        })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn response_moves_the_disclosed_content() {
        let result = json!({"title":"a".repeat(8192)});
        let allocation = result["title"].as_str().unwrap().as_ptr();
        let reply = response(&json!("r"), Ok(result));
        assert_eq!(
            reply["result"]["title"].as_str().unwrap().as_ptr(),
            allocation
        );
    }
    #[test]
    fn matches_neutral_examples() {
        let v: Value = serde_json::from_slice(include_bytes!(
            "../../../contracts/machine/v1/examples.json"
        ))
        .unwrap();
        for k in ["valid", "invalid"] {
            for entry in v[k].as_array().unwrap() {
                assert_eq!(request(entry, false).is_ok(), k == "valid");
                if k == "valid" {
                    assert!(request(entry, true).is_err());
                }
            }
        }
    }
}
