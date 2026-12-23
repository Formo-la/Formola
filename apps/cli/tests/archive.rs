#![forbid(unsafe_code)]
use serde_json::Value;
use std::{
    fs,
    io::Write,
    process::{Command, Stdio},
};

#[test]
fn explicit_archive_round_trip_refuses_overwrite_and_invalid_registration() {
    let root = tempfile::tempdir().unwrap();
    let home = root.path().canonicalize().unwrap().join("registry");
    let run = |args: &[&str], payload: &[u8], success: bool| {
        let mut child = Command::new(env!("CARGO_BIN_EXE_formola"))
            .env_clear()
            .env("FORMOLA_HOME", &home)
            .args(args)
            .arg("--json")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        child.stdin.take().unwrap().write_all(payload).unwrap();
        let out = child.wait_with_output().unwrap();
        let frame: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(out.stderr.is_empty());
        assert_eq!(out.status.success(), success, "{frame}");
        assert_eq!(frame.get("result").is_some(), success, "{frame}");
        frame
    };
    let first = run(&["workspace", "create"], b"{\"name\":\"Core\"}\n", true);
    let id = first["result"]["workspace"].as_str().unwrap();
    let dest = root.path().canonicalize().unwrap().join("portable");
    let path = dest.to_str().unwrap();
    run(&["workspace", "select", id], b"", true);
    run(&["workspace", "export-archive", path], b"", false);
    assert!(!dest.exists());
    let export = ["workspace", "export-archive", path, "--workspace", id];
    run(&export, b"", true);
    let original = fs::read(&dest).unwrap();
    run(&export, b"", false);
    assert_eq!(fs::read(&dest).unwrap(), original);
    let import = ["workspace", "import-archive", path];
    let second = run(&import, b"", true);
    let other = second["result"]["workspace"].as_str().unwrap();
    assert_ne!(other, id);
    assert_ne!(
        first["result"]["incarnation"],
        second["result"]["incarnation"]
    );
    run(&["workspace", "verify", "--workspace", other], b"", true);
    fs::write(&dest, &original[..original.len() / 2]).unwrap();
    run(&import, b"", false);
    let registry = run(&["workspace", "list"], b"", true);
    assert_eq!(registry["result"]["items"].as_array().unwrap().len(), 2);
}
