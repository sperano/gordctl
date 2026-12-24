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

#[test]
fn open_runs_the_program_and_reports_its_failure() {
    assert_eq!(open("true", "https://g.example/"), Ok(()));
    let failed = open("false", "https://g.example/").unwrap_err();
    assert!(failed.starts_with("false exited with "), "{failed}");
    let missing = open("/nonexistent/opener", "https://g.example/").unwrap_err();
    assert!(missing.starts_with("/nonexistent/opener: "), "{missing}");
}

#[test]
fn open_refuses_what_is_not_an_http_url() {
    for url in ["-a", "file:///etc/passwd", "javascript:x"] {
        assert_eq!(
            open("true", url),
            Err("not an http(s) URL".to_string()),
            "{url}"
        );
    }
}

#[test]
fn open_passes_the_url_as_one_argument() {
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
    open(script.to_str().unwrap(), "https://g.example/a b?c=1").unwrap();
    assert_eq!(
        std::fs::read_to_string(out).unwrap(),
        "https://g.example/a b?c=1|"
    );
}
