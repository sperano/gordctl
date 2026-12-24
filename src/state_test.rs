use super::*;

#[test]
fn the_state_directory_is_xdgs_else_under_home() {
    assert_eq!(
        state_dir(Some("/x/state"), Some("/home/u")),
        Some(PathBuf::from("/x/state"))
    );
    assert_eq!(
        state_dir(Some("rel"), Some("/home/u")),
        Some(PathBuf::from("/home/u/.local/state")),
        "a relative XDG_STATE_HOME is ignored"
    );
    assert_eq!(
        state_dir(None, Some("/home/u")),
        Some(PathBuf::from("/home/u/.local/state"))
    );
    assert_eq!(state_dir(None, Some("")), None);
    assert_eq!(state_dir(None, None), None);
}

#[test]
fn a_saved_project_loads_back_and_every_project_is_none() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join(PROJECT_FILE);
    assert_eq!(load_project(&f).unwrap(), None, "no file yet");
    save_project(&f, Some("puckdb")).unwrap();
    assert_eq!(std::fs::read_to_string(&f).unwrap(), "puckdb\n");
    assert_eq!(load_project(&f).unwrap(), Some("puckdb".into()));
    save_project(&f, None).unwrap();
    assert_eq!(load_project(&f).unwrap(), None);
    std::fs::write(&f, "  \n").unwrap();
    assert_eq!(load_project(&f).unwrap(), None, "blank");
}

#[test]
fn a_project_file_that_cannot_be_read_or_written_is_an_error() {
    let dir = tempfile::tempdir().unwrap();
    let e = load_project(dir.path()).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::IsADirectory);
    let e = save_project(dir.path(), Some("g")).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::IsADirectory);
}

#[test]
fn a_save_that_cannot_be_written_keeps_the_project_remembered() {
    let dir = tempfile::tempdir().unwrap();
    let f = dir.path().join(PROJECT_FILE);
    save_project(&f, Some("puckdb")).unwrap();
    assert!(!temp_path(&f).exists(), "renamed over the file");
    std::fs::create_dir(temp_path(&f)).unwrap();
    let e = save_project(&f, Some("gordon")).unwrap_err();
    assert_eq!(e.kind(), io::ErrorKind::IsADirectory);
    assert_eq!(load_project(&f).unwrap(), Some("puckdb".into()));
}

#[test]
fn the_temporary_file_sits_beside_the_project_file() {
    assert_eq!(
        temp_path(Path::new("/s/gordctl/project")),
        PathBuf::from("/s/gordctl/project.tmp")
    );
}
