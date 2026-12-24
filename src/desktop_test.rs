use super::*;

#[test]
fn base64_pads_each_remainder() {
    assert_eq!(base64(b""), "");
    assert_eq!(base64(b"f"), "Zg==");
    assert_eq!(base64(b"fo"), "Zm8=");
    assert_eq!(base64(b"foo"), "Zm9v");
    assert_eq!(base64(b"foob"), "Zm9vYg==");
    assert_eq!(base64(&[0xff, 0xfe, 0xfd]), "//79");
}

#[test]
fn copy_writes_the_clipboard_sequence() {
    let mut out = Vec::new();
    copy(&mut out, "https://g.example/tasks/151").unwrap();
    assert_eq!(
        String::from_utf8(out).unwrap(),
        "\x1b]52;c;aHR0cHM6Ly9nLmV4YW1wbGUvdGFza3MvMTUx\x07"
    );
}

/// Long enough for any test opener to answer.
const DEADLINE: Duration = Duration::from_secs(30);

#[tokio::test]
async fn open_runs_the_program_and_reports_its_failure() {
    assert_eq!(open("true", "https://g.example/", DEADLINE).await, Ok(()));
    let failed = open("false", "https://g.example/", DEADLINE)
        .await
        .unwrap_err();
    assert!(failed.starts_with("false exited with "), "{failed}");
    let missing = open("/nonexistent/opener", "https://g.example/", DEADLINE)
        .await
        .unwrap_err();
    assert!(missing.starts_with("/nonexistent/opener: "), "{missing}");
}

#[tokio::test]
async fn open_refuses_what_is_not_an_http_url() {
    for url in ["-a", "file:///etc/passwd", "javascript:x"] {
        assert_eq!(
            open("true", url, DEADLINE).await,
            Err("not an http(s) URL".to_string()),
            "{url}"
        );
    }
}

#[tokio::test]
async fn open_passes_the_url_as_one_argument() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("opener");
    let out = dir.path().join("args");
    std::fs::write(
        &script,
        format!("#!/bin/sh\nprintf '%s|' \"$@\" > '{}'\n", out.display()),
    )
    .unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    open(
        script.to_str().unwrap(),
        "https://g.example/a b?c=1",
        DEADLINE,
    )
    .await
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(out).unwrap(),
        "https://g.example/a b?c=1|"
    );
}

#[tokio::test(start_paused = true)]
async fn open_kills_an_opener_that_does_not_answer_in_time() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("opener");
    std::fs::write(&script, "#!/bin/sh\nexec sleep 600\n").unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    let program = script.to_str().unwrap();
    assert_eq!(
        open(program, "https://g.example/", OPEN_DEADLINE).await,
        Err(format!("{program} did not answer within {OPEN_DEADLINE:?}"))
    );
}
