//! What the binary does before it takes the terminal: the completions
//! subcommand reads no setting, and a missing or malformed one stops it.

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

#[test]
fn a_malformed_config_file_fails_before_reaching_gordon() {
    let config = tempfile::tempdir().unwrap();
    let dir = config.path().join("gordctl");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("config.toml"),
        "[notifications]\nalert = \"loud\"\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_gordctl"))
        .env_clear()
        .env("HOME", config.path())
        .env("XDG_CONFIG_HOME", config.path())
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    assert!(out.stdout.is_empty());
    let stderr = String::from_utf8(out.stderr).unwrap();
    let want = format!(
        "gordctl: the config file {}: unknown variant `loud`, expected one of `off`, `bell`, `osc9`, `osc777`\n",
        dir.join("config.toml").display()
    );
    assert_eq!(stderr, want);
}
