use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

fn main() {
    let path = "../../contracts/local/v2/schema.json";
    println!("cargo:rerun-if-changed={path}");
    let bytes = fs::read(path).unwrap();
    let schema: serde_json::Value = serde_json::from_slice(&bytes).unwrap();
    let digest = Sha256::digest(&bytes)
        .iter()
        .map(|n| format!("{n:02x}"))
        .collect::<String>();
    let mut code = format!(
        "pub const SCHEMA_DIGEST:&str={digest:?};\npub const SCHEMA_ID:&str={:?};\n",
        schema["$id"].as_str().unwrap()
    );
    code.push_str("fn fields(method:&str)->Option<Fields>{match method {\n");
    for (name, definition) in schema["$defs"].as_object().unwrap() {
        if let Some(n) = name.strip_prefix("params.") {
            let keys: Vec<_> = definition["properties"]
                .as_object()
                .unwrap()
                .keys()
                .collect();
            let required: Vec<_> = definition["required"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| s.as_str().unwrap())
                .collect();
            let target = definition.get("oneOf").is_some();
            code.push_str(&format!(
                "{n:?}=>Some((&{keys:?},&{required:?},{target})),\n"
            ));
        }
    }
    code.push_str("_=>None}}\n");
    for (field, def) in [
        ("patch", &schema["$defs"]["patch"]),
        (
            "fields",
            &schema["$defs"]["params.issue.create"]["properties"]["fields"],
        ),
    ] {
        let props = def["properties"].as_object().unwrap();
        let keys: Vec<_> = props.keys().collect();
        code.push_str(&format!("fn check_{field}(obj:&Map<String,Value>)->bool{{ !obj.is_empty() && allowed(obj,&{keys:?})"));
        for (key, spec) in props {
            if let Some(options) = spec["enum"].as_array() {
                let values: Vec<_> = options.iter().map(|s| s.as_str().unwrap()).collect();
                code.push_str(&format!("&& obj.get({key:?}).is_none_or(|v|v.as_str().is_some_and(|s|{values:?}.contains(&s)))"));
            }
        }
        code.push_str("}\n");
    }
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("fields.rs"),
        code,
    )
    .unwrap();
}
