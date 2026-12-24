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
    // An "editor" that appends a line to the file it is given, ending in
    // the newline editors add.
    let edited = edit("printf 'more\\n' >>", "some text\nsecond").unwrap();
    assert_eq!(edited, "some text\nsecond\nmore");
}

#[test]
fn trailing_blank_lines_survive_an_unchanged_save() {
    assert_eq!(edit("true", "a\n\n").unwrap(), "a\n\n");
    assert_eq!(edit("true", "a").unwrap(), "a");
    assert_eq!(edit("true", "").unwrap(), "");
}

#[test]
fn only_one_final_line_end_is_dropped_crlf_included() {
    let edited = edit("f() { printf 'x\\r\\n\\r\\n' > \"$1\"; }; f", "old").unwrap();
    assert_eq!(edited, "x\r\n");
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
    fail_resume: bool,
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
        if self.fail_resume {
            return Err(io::Error::other("resume lost"));
        }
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

#[test]
fn a_resume_that_fails_after_f_is_the_error() {
    let mut term = Recorder {
        fail_resume: true,
        ..Recorder::default()
    };
    let e = suspended(&mut term, || 1).unwrap_err();
    assert_eq!(e.to_string(), "resume lost");
    assert_eq!(term.calls, ["suspend", "resume"]);
}

#[test]
fn a_failed_suspend_keeps_its_error_when_resume_fails_too() {
    let mut term = Recorder {
        fail_suspend: true,
        fail_resume: true,
        ..Recorder::default()
    };
    let e = suspended(&mut term, || ()).unwrap_err();
    assert_eq!(e.to_string(), "no tty");
    assert_eq!(term.calls, ["suspend", "resume"]);
}
