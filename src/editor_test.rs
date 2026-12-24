use std::ffi::OsString;
use std::io;

use super::*;

fn os(s: &str) -> OsString {
    s.into()
}

#[test]
fn visual_wins_then_editor_then_vi() {
    assert_eq!(
        command(Some(os("code --wait")), Some(os("nano"))),
        "code --wait"
    );
    assert_eq!(command(None, Some(os("nano"))), "nano");
    assert_eq!(
        command(Some(os("  ")), Some(os(" nano "))),
        "nano",
        "blank is unset"
    );
    assert_eq!(command(None, Some(os(""))), FALLBACK);
    assert_eq!(command(None, None), FALLBACK);
}

#[test]
fn the_editor_gets_the_text_and_its_file_is_read_back() {
    // An "editor" that appends to the file it is given, ending in the
    // newline editors add.
    let edited = edit("printf ' and more\\n\\n' >>", "some text\nsecond").unwrap();
    assert_eq!(edited, "some text\nsecond and more");
}

#[test]
fn an_editor_replacing_its_file_is_read_by_path() {
    let edited = edit(
        "f() { printf new > \"$1.tmp\" && mv \"$1.tmp\" \"$1\"; }; f",
        "old",
    )
    .unwrap();
    assert_eq!(edited, "new");
}

#[test]
fn an_editor_exiting_non_zero_is_an_error() {
    assert_eq!(
        edit("exit 3; :", "kept"),
        Err("exit 3; :: exit status: 3".into())
    );
}

#[test]
fn an_editor_that_is_not_there_is_an_error() {
    let e = edit("gordctl-no-such-editor", "kept").unwrap_err();
    assert_eq!(e, "gordctl-no-such-editor: exit status: 127");
}

/// A terminal recording what was asked of it, failing as told.
#[derive(Default)]
struct Recorder {
    calls: Vec<&'static str>,
    fail_suspend: bool,
}

impl Suspend for Recorder {
    fn suspend(&mut self) -> io::Result<()> {
        self.calls.push("suspend");
        if self.fail_suspend {
            return Err(io::Error::other("no tty"));
        }
        Ok(())
    }

    fn resume(&mut self) -> io::Result<()> {
        self.calls.push("resume");
        Ok(())
    }
}

#[test]
fn the_terminal_is_resumed_after_an_editor_that_failed() {
    let mut term = Recorder::default();
    let out = suspended(&mut term, || edit("false", "kept")).unwrap();
    assert_eq!(out, Err("false: exit status: 1".into()));
    assert_eq!(term.calls, ["suspend", "resume"]);
}

#[test]
fn a_suspend_that_fails_is_resumed_from_and_runs_nothing() {
    let mut term = Recorder {
        fail_suspend: true,
        ..Recorder::default()
    };
    let mut ran = false;
    let e = suspended(&mut term, || ran = true).unwrap_err();
    assert_eq!(e.to_string(), "no tty");
    assert!(!ran);
    assert_eq!(term.calls, ["suspend", "resume"]);
}
