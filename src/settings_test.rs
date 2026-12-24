use super::*;

/// The settings of a config file holding raw.
fn from(raw: &str) -> Result<Settings, SettingsError> {
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join(CONFIG_FILE);
    std::fs::create_dir_all(p.parent().unwrap()).unwrap();
    std::fs::write(&p, raw).unwrap();
    load(Some(dir.path())).map_err(|e| SettingsError {
        path: e.path.replace(&dir.path().display().to_string(), "<dir>"),
        reason: e.reason,
    })
}

#[test]
fn no_file_or_no_directory_is_every_default_alerts_off() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(load(Some(dir.path())), Ok(Settings::default()));
    assert_eq!(load(None), Ok(Settings::default()));
    assert_eq!(Settings::default().notifications.alert, Alert::Off);
    assert_eq!(from("").unwrap().notifications.alert, Alert::Off);
    assert_eq!(
        from("[notifications]\n").unwrap().notifications.alert,
        Alert::Off
    );
}

#[test]
fn the_alert_is_read_from_the_notifications_table() {
    for (raw, want) in [
        ("off", Alert::Off),
        ("bell", Alert::Bell),
        ("osc9", Alert::Osc9),
        ("osc777", Alert::Osc777),
    ] {
        let s = from(&format!("[notifications]\nalert = \"{raw}\"\n")).unwrap();
        assert_eq!(s.notifications.alert, want, "{raw}");
    }
}

#[test]
fn an_unknown_value_or_key_is_refused_naming_the_file() {
    let e = from("[notifications]\nalert = \"loud\"\n").unwrap_err();
    assert_eq!(e.path, "<dir>/gordctl/config.toml");
    assert_eq!(
        e.reason,
        "line 2, column 9: unknown variant `loud`, expected one of `off`, `bell`, `osc9`, `osc777`"
    );
    let e = from("[notifications]\nalrt = \"bell\"\n").unwrap_err();
    assert_eq!(
        e.reason,
        "line 2, column 1: unknown field `alrt`, expected `alert`"
    );
    let e = from("color = true\n").unwrap_err();
    assert_eq!(
        e.reason,
        "line 1, column 1: unknown field `color`, expected `notifications`"
    );
}

#[test]
fn a_file_that_is_not_toml_is_refused() {
    let e = from("[notifications\n").unwrap_err();
    assert_eq!(
        e.to_string(),
        format!("the config file <dir>/gordctl/config.toml: {}", e.reason)
    );
    assert_eq!(e.reason, "line 1, column 15: unclosed table, expected `]`");
}

#[test]
fn a_parse_error_names_its_line_and_column() {
    let e = from("[notifications]\nalert = bell\n").unwrap_err();
    assert_eq!(
        e.reason,
        "line 2, column 9: string values must be quoted, expected literal string"
    );
}

#[test]
fn a_position_counts_characters_from_one() {
    assert_eq!(position("", 0), (1, 1));
    assert_eq!(position("ab\ncd", 4), (2, 2));
    assert_eq!(position("é=x", 3), (1, 3));
    assert_eq!(position("ab", 99), (1, 3));
}

#[test]
fn an_unreadable_file_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(dir.path().join(CONFIG_FILE)).unwrap();
    let e = load(Some(dir.path())).unwrap_err();
    assert!(e.reason.starts_with("cannot read it: "), "{}", e.reason);
}
