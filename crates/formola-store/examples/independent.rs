//! A trusted downstream reader and conditional writer without the command-line client.
#![forbid(unsafe_code)]
use formola_store::Workspace;
use serde_json::json;
use std::{error::Error, path::Path};

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let [path, workspace, issue] = args.as_slice() else {
        return Err("expected a trusted database path, workspace and issue UUID".into());
    };
    let mut ws = Workspace::open(Path::new(path), workspace)?;
    let before = ws.query("issue.get", &json!({"issue":issue}), &|| false)?;
    let change = json!({
        "issue":issue, "incarnation":ws.incarnation(),
        "expected":before["revision"], "op":uuid::Uuid::new_v4().to_string(),
        "patch":{"priority":"urgent"}
    });
    let receipt = ws.execute("issue.update", &change, &|| false)?;
    println!("{}", json!({"before":before["revision"],"after":receipt}));
    Ok(())
}
