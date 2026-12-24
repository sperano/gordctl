use super::*;

const GOOD: &str = "gordon_pat_abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ";

#[test]
fn server_takes_https_and_ends_in_a_slash() {
    let s = Server::parse("https://gordon.example/base", false).unwrap();
    assert_eq!(
        s.join("api/graphql").as_str(),
        "https://gordon.example/base/api/graphql"
    );
    assert_eq!(s.host(), "gordon.example");
    let s = Server::parse(" https://gordon.example ", false).unwrap();
    assert_eq!(
        s.join("api/tasks/7/events").as_str(),
        "https://gordon.example/api/tasks/7/events"
    );
}

#[test]
fn join_segments_keeps_each_segment_inside_the_path() {
    let s = Server::parse("https://gordon.example/base", false).unwrap();
    assert_eq!(
        s.join_segments(&["api", "tasks", "7", "events"]).as_str(),
        "https://gordon.example/base/api/tasks/7/events"
    );
    assert_eq!(
        s.join_segments(&["api", "tasks", "a?b/../x#y", "events"])
            .as_str(),
        "https://gordon.example/base/api/tasks/a%3Fb%2F..%2Fx%23y/events"
    );
}

#[test]
fn server_refuses_plain_http_but_to_loopback() {
    assert_eq!(
        Server::parse("http://gordon.lan:8443", false),
        Err(ConfigError::PlainHttp("gordon.lan".into()))
    );
    assert!(Server::parse("http://gordon.lan:8443", true).is_ok());
    for ok in [
        "http://localhost:8080",
        "http://127.0.0.1:8080",
        "http://[::1]:8080",
    ] {
        assert!(Server::parse(ok, false).is_ok(), "{ok}");
    }
}

#[test]
fn server_refuses_what_is_not_a_plain_base() {
    assert_eq!(
        Server::parse("gordon.example", false),
        Err(ConfigError::BadUrl("gordon.example".into()))
    );
    assert_eq!(
        Server::parse("ftp://gordon.example", false),
        Err(ConfigError::BadScheme("ftp".into()))
    );
    for extra in [
        "https://u:p@gordon.example",
        "https://gordon.example/?a=1",
        "https://gordon.example/#x",
    ] {
        assert_eq!(
            Server::parse(extra, false),
            Err(ConfigError::UrlExtras),
            "{extra}"
        );
    }
}

#[test]
fn token_must_be_shaped_as_gordons() {
    assert_eq!(Token::parse(&format!("  {GOOD}\n")).unwrap().secret(), GOOD);
    for bad in [
        "",
        "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQ",
        "gordon_pat_short",
        "gordon_pat_abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQR",
        "gordon_pat_abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOP=",
    ] {
        assert_eq!(Token::parse(bad), Err(ConfigError::BadToken), "{bad}");
    }
}

#[test]
fn token_debug_hides_the_secret() {
    let t = Token::parse(GOOD).unwrap();
    assert_eq!(format!("{t:?}"), "Token(<redacted>)");
}

/// A temporary configuration directory, removed when dropped.
fn temp_dir() -> tempfile::TempDir {
    let d = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(d.path().join("gordctl")).unwrap();
    d
}

#[test]
fn token_source_prefers_the_value_then_the_file_then_the_default() {
    let tmp = temp_dir();
    let d = tmp.path();
    let file = d.join("flag-token");
    let other = format!("{}R", &GOOD[..GOOD.len() - 1]);
    std::fs::write(&file, format!("{other}\n")).unwrap();
    std::fs::write(d.join(DEFAULT_TOKEN_FILE), GOOD).unwrap();
    let src = |value, file| TokenSource {
        value,
        file,
        config_dir: Some(d),
    };
    let (t, o) = src(Some(GOOD), Some(&file)).load().unwrap();
    assert_eq!((t.secret(), o), (GOOD, TokenOrigin::Variable));
    let (t, o) = src(Some("  "), Some(&file)).load().unwrap();
    assert_eq!(
        (t.secret(), o),
        (other.as_str(), TokenOrigin::File(file.clone()))
    );
    let (t, o) = src(None, None).load().unwrap();
    assert_eq!(
        (t.secret(), o),
        (GOOD, TokenOrigin::DefaultFile(d.join(DEFAULT_TOKEN_FILE)))
    );
}

#[test]
fn token_source_names_what_is_missing() {
    let tmp = temp_dir();
    let d = tmp.path();
    let src = TokenSource {
        value: None,
        file: None,
        config_dir: Some(d),
    };
    let want = d.join(DEFAULT_TOKEN_FILE).display().to_string();
    assert_eq!(src.load(), Err(ConfigError::NoToken(want)));
    let none = TokenSource {
        value: None,
        file: None,
        config_dir: None,
    };
    assert_eq!(
        none.load(),
        Err(ConfigError::NoToken("~/.config/gordctl/token".into()))
    );
    let gone = d.join("nope");
    let src = TokenSource {
        value: None,
        file: Some(&gone),
        config_dir: None,
    };
    assert!(
        matches!(src.load(), Err(ConfigError::TokenFile { path, .. }) if path == gone.display().to_string())
    );
}

#[test]
fn an_unreadable_default_token_file_is_not_called_missing() {
    let tmp = temp_dir();
    let not_a_dir = tmp.path().join("plain-file");
    std::fs::write(&not_a_dir, "").unwrap();
    let src = TokenSource {
        value: None,
        file: None,
        config_dir: Some(&not_a_dir),
    };
    let want = not_a_dir.join(DEFAULT_TOKEN_FILE).display().to_string();
    assert!(
        matches!(src.load(), Err(ConfigError::TokenFile { path, .. }) if path == want),
        "{:?}",
        src.load()
    );
}

#[test]
fn a_relative_xdg_config_home_is_ignored() {
    assert_eq!(
        config_dir(Some("rel/config"), Some("/h")),
        Some(PathBuf::from("/h/.config"))
    );
    assert_eq!(config_dir(Some("rel"), None), None);
}

#[test]
fn config_dir_is_xdg_else_home_config() {
    assert_eq!(
        config_dir(Some("/x"), Some("/h")),
        Some(PathBuf::from("/x"))
    );
    assert_eq!(
        config_dir(Some(""), Some("/h")),
        Some(PathBuf::from("/h/.config"))
    );
    assert_eq!(config_dir(None, None), None);
}

#[test]
fn a_malformed_token_is_named_by_where_it_came_from() {
    let tmp = temp_dir();
    let d = tmp.path();
    let file = d.join("flag-token");
    std::fs::write(&file, "gordon_pat_short").unwrap();
    std::fs::write(d.join(DEFAULT_TOKEN_FILE), "not a token").unwrap();
    let src = |value, file| TokenSource {
        value,
        file,
        config_dir: Some(d),
    };
    assert_eq!(
        src(Some("nope"), None).load(),
        Err(ConfigError::BadTokenIn("GORDON_TOKEN".into()))
    );
    assert_eq!(
        src(None, Some(&file)).load(),
        Err(ConfigError::BadTokenIn(format!(
            "the token file {} (--token-file or GORDON_TOKEN_FILE)",
            file.display()
        )))
    );
    assert_eq!(
        src(None, None).load(),
        Err(ConfigError::BadTokenIn(format!(
            "the token file {}",
            d.join(DEFAULT_TOKEN_FILE).display()
        )))
    );
}

#[test]
fn server_source_prefers_the_setting_then_the_file() {
    let tmp = temp_dir();
    let d = tmp.path();
    let file = d.join(DEFAULT_SERVER_FILE);
    std::fs::write(&file, "https://from.file/base\n").unwrap();
    let src = |value| ServerSource {
        value,
        config_dir: Some(d),
    };
    let (s, o) = src(Some("https://from.flag")).load(false).unwrap();
    assert_eq!(
        (s.to_string(), o),
        ("https://from.flag/".into(), ServerOrigin::Setting)
    );
    let (s, o) = src(Some(" ")).load(false).unwrap();
    assert_eq!(
        (s.to_string(), o),
        ("https://from.file/base/".into(), ServerOrigin::File(file))
    );
}

#[test]
fn server_source_names_what_is_missing() {
    let tmp = temp_dir();
    let d = tmp.path();
    let src = ServerSource {
        value: None,
        config_dir: Some(d),
    };
    let want = d.join(DEFAULT_SERVER_FILE).display().to_string();
    assert_eq!(src.load(false), Err(ConfigError::NoServer(want)));
    let none = ServerSource {
        value: None,
        config_dir: None,
    };
    assert_eq!(
        none.load(false),
        Err(ConfigError::NoServer("~/.config/gordctl/server".into()))
    );
}

#[test]
fn a_bad_server_file_is_named() {
    let tmp = temp_dir();
    let d = tmp.path();
    let file = d.join(DEFAULT_SERVER_FILE);
    let path = file.display().to_string();
    let src = ServerSource {
        value: None,
        config_dir: Some(d),
    };
    let in_file = |reason: &str| {
        Err(ConfigError::ServerFile {
            path: path.clone(),
            reason: reason.into(),
        })
    };
    std::fs::write(&file, " \n").unwrap();
    assert_eq!(src.load(false), in_file("it is empty"));
    std::fs::write(&file, "http://gordon.lan").unwrap();
    assert_eq!(
        src.load(false),
        in_file(&ConfigError::PlainHttp("gordon.lan".into()).to_string())
    );
    let (s, _) = src.load(true).unwrap();
    assert_eq!(s.to_string(), "http://gordon.lan/");
    std::fs::remove_file(&file).unwrap();
    std::fs::create_dir(&file).unwrap();
    assert!(
        matches!(src.load(false), Err(ConfigError::ServerFile { path: p, reason }) if p == path && reason.starts_with("cannot read it: ")),
        "{:?}",
        src.load(false)
    );
}

#[test]
fn a_bad_server_setting_is_named() {
    let src = ServerSource {
        value: Some("gordon.example"),
        config_dir: None,
    };
    let err = src.load(false).unwrap_err();
    assert_eq!(
        err,
        ConfigError::ServerSetting(ConfigError::BadUrl("gordon.example".into()).to_string())
    );
    assert_eq!(
        err.to_string(),
        "--server or GORDON_URL: the server URL \"gordon.example\" is not a URL"
    );
}

#[test]
fn web_url_puts_task_pages_under_its_path() {
    let root = WebUrl::parse("https://gordon.example").unwrap();
    assert_eq!(root.task_page("151"), "https://gordon.example/tasks/151");
    let based = WebUrl::parse(" http://gordon.example/app/ ").unwrap();
    assert_eq!(
        based.task_page("151"),
        "http://gordon.example/app/tasks/151"
    );
    assert_eq!(
        root.task_page("a/b"),
        "https://gordon.example/tasks/a%2Fb",
        "an id stays one segment"
    );
}

#[test]
fn web_url_refuses_what_is_not_a_plain_http_url() {
    for raw in [
        "gordon.example",
        "ftp://gordon.example",
        "https://u:p@gordon.example",
        "https://u@gordon.example",
        "https://:secret@gordon.example",
        "https://gordon.example/?q=1",
        "https://gordon.example/#top",
        "file:///tmp",
    ] {
        assert_eq!(
            WebUrl::parse(raw),
            Err(ConfigError::BadWebUrl(raw.into())),
            "{raw}"
        );
    }
    assert_eq!(
        ConfigError::BadWebUrl("x".into()).to_string(),
        "--web-url or GORDON_WEB_URL: \"x\" is not an http(s) URL without a user, a password, a query or a fragment"
    );
}
