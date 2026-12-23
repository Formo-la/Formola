//! The MCP profile owns discovery and negotiation. It has no store or credentials.
use crate::{
    Error, Result,
    wire::{TOOLS, fields, patch},
};
use serde_json::{Value, json};
use std::collections::BTreeSet;
pub(crate) const VERSION: &str = "2025-11-25";

#[derive(Default)]
pub(crate) struct Mcp {
    ready: bool,
    started: bool,
    used: BTreeSet<String>,
}

pub(crate) fn valid_id(v: &Value) -> bool {
    v.as_i64()
        .is_some_and(|n| n.unsigned_abs() <= 9_007_199_254_740_991)
        || v.as_str()
            .is_some_and(|s| !s.is_empty() && s.len() <= 128 && !s.chars().any(char::is_control))
}

fn meta(params: &Value) -> bool {
    let Some(m) = params.get("_meta") else {
        return true;
    };
    fields(m, &[], &["progressToken", "ai.opencode/sessionID"])
        && m.get("progressToken").is_none_or(valid_id)
        && m.get("ai.opencode/sessionID")
            .is_none_or(|s| s.is_string() && valid_id(s))
}

fn failure(id: &Value, code: i64) -> Value {
    json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":"Request refused"}})
}

pub(crate) fn cancelled(id: &Value) -> Value {
    json!({"jsonrpc":"2.0","id":id,"result":{"isError":true,"content":[{"type":"text","text":Error::Cancelled.json().to_string()}]}})
}

impl Mcp {
    pub(crate) fn dispatch(
        &mut self,
        msg: &Value,
        tool: impl FnOnce(&str, &Value) -> Result<Value>,
    ) -> Result<Option<Value>> {
        if msg["jsonrpc"] != "2.0" || !fields(msg, &["jsonrpc", "method"], &["id", "params"]) {
            return Err(Error::Invalid);
        }
        let name = msg["method"].as_str().ok_or(Error::Invalid)?;
        let empty = json!({});
        let params = msg.get("params").unwrap_or(&empty);
        if msg.get("id").is_none() {
            if name == "notifications/initialized"
                && self.started
                && !self.ready
                && fields(params, &[], &["_meta"])
                && meta(params)
            {
                self.ready = true;
                return Ok(None);
            }
            return Err(Error::Invalid);
        }
        let id = &msg["id"];
        if !valid_id(id)
            || self.used.len() >= crate::broker::REQUESTS
            || !self.used.insert(id.to_string())
        {
            return Err(Error::Invalid);
        }
        if !meta(params) {
            return Ok(Some(failure(id, -32602)));
        }
        let result = match name {
            "initialize" if !self.started => {
                if !fields(
                    params,
                    &["protocolVersion", "capabilities", "clientInfo"],
                    &["_meta"],
                ) || params["protocolVersion"] != VERSION
                    || !params["capabilities"].is_object()
                    || params["clientInfo"]["name"].as_str().is_none()
                    || params["clientInfo"]["version"].as_str().is_none()
                    || params.to_string().len() > 8192
                {
                    return Ok(Some(failure(id, -32602)));
                }
                self.started = true;
                json!({"protocolVersion":VERSION,"capabilities":{"tools":{}},"serverInfo":{"name":"formola","version":env!("CARGO_PKG_VERSION")}})
            }
            "ping" if self.started && fields(params, &[], &["_meta"]) => json!({}),
            "tools/list" if self.ready && fields(params, &[], &["_meta"]) => {
                let mut list = json!({});
                list["tools"] = serde_json::from_slice(TOOLS).map_err(|_| Error::Invalid)?;
                list
            }
            "tools/call" if self.ready => {
                if !fields(params, &["name"], &["arguments", "_meta"]) {
                    return Ok(Some(failure(id, -32602)));
                }
                let args = params.get("arguments").unwrap_or(&empty);
                let response = match params["name"].as_str() {
                    Some("issue.read") if fields(args, &[], &[]) => tool("issue.read", args),
                    Some("issue.propose") if patch(args).is_ok() => tool("issue.propose", args),
                    Some("issue.read" | "issue.propose") => Err(Error::Denied),
                    _ => return Ok(Some(failure(id, -32602))),
                };
                let (failed, body) = match response {
                    Ok(v) => (false, v),
                    Err(e) => (true, e.json()),
                };
                json!({"content":[{"type":"text","text":body.to_string()}],"isError":failed})
            }
            _ => return Ok(Some(failure(id, -32601))),
        };
        // Move the already validated tree. Re-serializing it through the
        // literal macro duplicates the entire tool catalog and every reply.
        let mut reply = json!({"jsonrpc":"2.0","id":id});
        reply["result"] = result;
        Ok(Some(reply))
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn deny_callbacks_and_check_version_and_sequence() {
        let mut m = Mcp::default();
        let deny = |_: &str, _: &Value| -> Result<Value> { panic!("unexpected effect") };
        let list = json!({"id":1,"jsonrpc":"2.0","method":"tools/list"});
        assert_eq!(
            m.dispatch(&list, deny).unwrap().unwrap()["error"]["code"],
            -32601
        );
        let mut init = json!({"id":2,"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"other","capabilities":{"roots":{}},"clientInfo":{"name":"test","version":"1"}}});
        assert_eq!(
            m.dispatch(&init, deny).unwrap().unwrap()["error"]["code"],
            -32602
        );
        init["id"] = json!(3);
        init["params"]["protocolVersion"] = json!(VERSION);
        assert_eq!(
            m.dispatch(&init, deny).unwrap().unwrap()["result"]["capabilities"],
            json!({"tools":{}})
        );
        m.dispatch(
            &json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
            deny,
        )
        .unwrap();
        let call = json!({"id":4,"jsonrpc":"2.0","method":"tools/call","params":{"name":"issue.read","arguments":{"issue":"x"}}});
        assert_eq!(
            m.dispatch(&call, deny).unwrap().unwrap()["result"]["isError"],
            true
        );
        assert!(m.dispatch(&call, deny).is_err());
        let mut call = call;
        call["id"] = json!(5);
        call["params"]["arguments"] = json!({});
        call["params"]["_meta"] = json!({"progressToken":1,"ai.opencode/sessionID":"other"});
        assert_eq!(
            m.dispatch(&call, |_, _| Ok(json!({"title":"x"})))
                .unwrap()
                .unwrap()["result"]["isError"],
            false
        );
        call["id"] = json!(6);
        call["params"]["_meta"]["auth"] = json!(true);
        assert_eq!(
            m.dispatch(&call, deny).unwrap().unwrap()["error"]["code"],
            -32602
        );
    }
}
