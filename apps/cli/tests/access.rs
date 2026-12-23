#![forbid(unsafe_code)]
use serde_json::Value;
use std::process::Command;

#[test]
fn build_inventory_has_no_installation_side_effects() {
    let dir = tempfile::tempdir().unwrap();
    let home = dir.path().join("missing");
    let output = Command::new(env!("CARGO_BIN_EXE_formola"))
        .env_clear()
        .env("FORMOLA_HOME", &home)
        .env("HOME", &home)
        .env("XDG_RUNTIME_DIR", &home)
        .args(["access", "capabilities", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success());
    assert!(output.stderr.is_empty());
    assert!(!home.exists());
    let frame: Value = serde_json::from_slice(&output.stdout).unwrap();
    let inventory = &frame["result"];
    assert_eq!(inventory["remote"]["state"], "disabled");
    let state = if !cfg!(feature = "powers") {
        "disabled"
    } else if cfg!(target_os = "linux") {
        "requires_grant"
    } else {
        "unqualified_platform"
    };
    for feature in ["machine", "assistant", "plugin", "session"] {
        assert_eq!(inventory[feature]["state"], state);
    }
    assert!(!inventory.to_string().contains("workspace"));
    assert!(inventory.get("grant").is_none());
}
