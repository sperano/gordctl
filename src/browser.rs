//! Opens a link in the browser: the platform's opener (`open` on macOS,
//! `xdg-open` elsewhere) with the URL as its one argument, no shell.

use std::process::{Command, Stdio};

/// The program that opens a URL in the browser here.
pub fn opener() -> &'static str {
    if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    }
}

/// Runs program with url, its input and output away from the terminal
/// the client draws on; an error names the program and what went wrong.
pub async fn open(program: &str, url: &str) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let program = program.to_string();
    let status = tokio::task::spawn_blocking(move || cmd.status())
        .await
        .map_err(|e| format!("{program}: {e}"))?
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
