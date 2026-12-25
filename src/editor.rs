//! Editing a text in the user's own editor (`$VISUAL`, else `$EDITOR`):
//! the terminal is handed over while it runs and taken back after, even
//! when it fails.

use std::ffi::OsString;
use std::io::{self, Write};
use std::process::Command;

/// The editor run when neither `$VISUAL` nor `$EDITOR` names one.
pub const FALLBACK: &str = "vi";
/// The file's suffix, so the editor highlights the text as Markdown.
const SUFFIX: &str = ".md";

/// The editor command: `$VISUAL`, else `$EDITOR`, the first set and not
/// blank, else `FALLBACK`. It is a shell command line, as git reads it
/// ("code --wait" takes its argument).
pub fn command(visual: Option<OsString>, editor: Option<OsString>) -> String {
    [visual, editor]
        .into_iter()
        .flatten()
        .map(|v| v.to_string_lossy().trim().to_owned())
        .find(|v| !v.is_empty())
        .unwrap_or_else(|| FALLBACK.into())
}

/// The editor command of the environment.
pub fn from_env() -> String {
    command(std::env::var_os("VISUAL"), std::env::var_os("EDITOR"))
}

/// text as the editor command leaves it once it exits: written to a
/// temporary file ending in a line end, as editors write theirs (an empty
/// text as an empty file), the command run by the shell with the file's path as its last argument,
/// the file read back without that one final line end, so the text's own
/// trailing newlines survive. An editor that cannot start or exits
/// non-zero is an error, and the text is not taken.
pub fn edit(command: &str, text: &str) -> Result<String, String> {
    let mut file = tempfile::Builder::new()
        .prefix("gordctl-")
        .suffix(SUFFIX)
        .tempfile()
        .map_err(|e| format!("temporary file: {e}"))?;
    let contents = if text.is_empty() {
        String::new()
    } else {
        format!("{text}\n")
    };
    file.write_all(contents.as_bytes())
        .and_then(|()| file.flush())
        .map_err(|e| format!("temporary file: {e}"))?;
    let status = Command::new("sh")
        .arg("-c")
        .arg(format!("{command} \"$1\""))
        .arg("sh")
        .arg(file.path())
        .status()
        .map_err(|e| format!("{command}: {e}"))?;
    if !status.success() {
        return Err(format!("{command}: {status}"));
    }
    // By path: an editor may write a new file in the old one's place.
    let edited =
        std::fs::read_to_string(file.path()).map_err(|e| format!("reading the text back: {e}"))?;
    Ok(without_line_end(&edited).to_owned())
}

/// text without its one final line end (`\n` or `\r\n`), if it has one.
fn without_line_end(text: &str) -> &str {
    text.strip_suffix('\n')
        .map_or(text, |t| t.strip_suffix('\r').unwrap_or(t))
}

/// A terminal that can be handed to another program and taken back.
pub trait Suspend {
    /// Leaves the app's screen and raw mode.
    fn suspend(&mut self) -> io::Result<()>;
    /// Takes the terminal back and redraws from scratch.
    fn resume(&mut self) -> io::Result<()>;
}

/// Runs f with the terminal suspended, and resumes it whatever f answers.
/// A suspend that fails is resumed from too (it may have half left the
/// screen), f does not run, and the suspend's error is the one returned:
/// a resume failing after it is a consequence, not the cause.
pub fn suspended<S: Suspend, T>(term: &mut S, f: impl FnOnce() -> T) -> io::Result<T> {
    if let Err(e) = term.suspend() {
        let _ = term.resume();
        return Err(e);
    }
    let out = f();
    term.resume()?;
    Ok(out)
}

#[cfg(test)]
#[path = "editor_test.rs"]
mod tests;
