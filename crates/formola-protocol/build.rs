use sha2::{Digest, Sha256};

fn digest(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .map(|n| format!("{n:02x}"))
        .collect()
}

fn main() {
    // Keep plain Cargo builds fail-closed without compiling a second JSON
    // parser for the host. The independent contract gate regenerates all bytes.
    let schema = digest(include_bytes!("../../contracts/local/v2/schema.json"));
    let views = digest(include_bytes!("../../contracts/local/v2/views.json"));
    let (header, table) = include_str!("src/fields.rs").split_once('\n').unwrap();
    assert_eq!(
        header,
        format!(
            "// tools/protocol.py {schema} {views} {}",
            digest(table.as_bytes())
        ),
        "stale protocol table, regenerate with python3 tools/protocol.py"
    );
    println!("cargo:rustc-env=FORMOLA_SCHEMA_DIGEST={schema}");
    println!("cargo:rerun-if-changed=../../contracts/local/v2/schema.json");
    println!("cargo:rustc-env=FORMOLA_VIEW_DIGEST={views}");
    println!("cargo:rerun-if-changed=../../contracts/local/v2/views.json");
    println!("cargo:rerun-if-changed=src/fields.rs");
}
