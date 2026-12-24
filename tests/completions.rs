//! The completions subcommand runs before any setting is read or Gordon is reached.

use std::process::Command;

#[test]
fn completions_run_without_a_server_or_token() {
    let config = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gordctl"))
        .args(["completions", "fish"])
        .env_clear()
        .env("HOME", config.path())
        .env("XDG_CONFIG_HOME", config.path())
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let script = String::from_utf8(out.stdout).unwrap();
    assert!(script.contains("complete -c gordctl"), "{script}");
}

#[test]
fn the_client_without_a_server_fails_before_drawing() {
    let config = tempfile::tempdir().unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gordctl"))
        .env_clear()
        .env("HOME", config.path())
        .env("XDG_CONFIG_HOME", config.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    assert!(
        stderr.starts_with("gordctl: no server URL: set GORDON_URL, pass --server"),
        "{stderr}"
    );
}
