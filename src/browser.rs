//! Opens a link in the browser: the platform's opener (`open` on macOS,
//! `xdg-open` elsewhere) with the URL as its one argument, no shell.

use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// How long the opener is waited for; one still running past it is left
/// to finish on its own, so it never holds the client open.
pub const OPENER_TIMEOUT: Duration = Duration::from_secs(10);

/// The program that opens a URL in the browser here.
pub fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// Runs program with url, its input and output away from the terminal
/// the client draws on, waiting `OPENER_TIMEOUT` at most; an error names
/// the program and what went wrong.
pub async fn open(program: &str, url: &str) -> Result<(), String> {
    let mut child = Command::new(program)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let status = tokio::time::timeout(OPENER_TIMEOUT, child.wait())
        .await
        .map_err(|_| {
            format!(
                "{program} did not finish within {}s",
                OPENER_TIMEOUT.as_secs()
            )
        })?
        .map_err(|e| format!("{program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} failed ({status})"))
    }
}

#[cfg(test)]
#[path = "browser_test.rs"]
mod tests;
