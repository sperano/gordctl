use super::*;

#[test]
fn the_opener_is_the_platforms() {
    let expected = if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    assert_eq!(opener(), expected);
}

#[tokio::test]
async fn a_program_that_succeeds_opened_the_url() {
    assert_eq!(open("true", "https://x.y").await, Ok(()));
}

#[tokio::test]
async fn the_url_is_the_programs_one_argument_and_a_failure_is_told() {
    let dir = tempfile::tempdir().unwrap();
    let script = dir.path().join("opener");
    std::fs::write(
        &script,
        "#!/bin/sh\n[ \"$#\" = 1 ] && [ \"$1\" = 'https://x.y/a b;c' ] || exit 3\n",
    )
    .unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    std::os::unix::fs::PermissionsExt::set_mode(&mut perms, 0o755);
    std::fs::set_permissions(&script, perms).unwrap();
    let program = script.to_str().unwrap();
    assert_eq!(open(program, "https://x.y/a b;c").await, Ok(()));
    assert_eq!(
        open(program, "https://other").await,
        Err(format!("{program} failed (exit status: 3)"))
    );
}

#[tokio::test]
async fn a_missing_program_is_named() {
    let err = open("/nonexistent/opener", "https://x.y")
        .await
        .unwrap_err();
    assert!(
        err.starts_with("/nonexistent/opener: "),
        "unexpected error {err:?}"
    );
}

#[tokio::test(start_paused = true)]
async fn an_opener_still_running_past_the_timeout_is_not_waited_for() {
    // `sleep` takes the URL argument as its seconds; the paused clock
    // reaches the timeout as soon as nothing else is ready.
    let seconds = (OPENER_TIMEOUT * 2).as_secs().to_string();
    assert_eq!(
        open("sleep", &seconds).await,
        Err(format!(
            "sleep did not finish within {}s",
            OPENER_TIMEOUT.as_secs()
        ))
    );
}
