//! What the client asks of the desktop: the browser opening a page, and
//! the clipboard taking a link (an OSC 52 sequence, which terminals and
//! tmux pass on, over ssh too).

use std::io::{self, Write};
use std::process::Stdio;
use std::time::Duration;

use tokio::process::Command;

/// The program that opens a URL in the default browser.
pub const OPENER: &str = if cfg!(target_os = "macos") {
    "open"
} else {
    "xdg-open"
};

/// How long the opener may take to answer before it is killed: `open`
/// and `xdg-open` hand the page to the browser and exit at once.
pub const OPEN_DEADLINE: Duration = Duration::from_secs(10);

/// Opens url with program, waiting for it to answer for at most
/// deadline, then killing it. Only an http(s) URL is opened: what Gordon
/// sends never reaches the opener as an option or a file.
pub async fn open(program: &str, url: &str, deadline: Duration) -> Result<(), String> {
    if !(url.starts_with("https://") || url.starts_with("http://")) {
        return Err("not an http(s) URL".into());
    }
    let mut child = Command::new(program)
        .arg(url)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|e| format!("{program}: {e}"))?;
    let Ok(status) = tokio::time::timeout(deadline, child.wait()).await else {
        // Reaps it too; kill_on_drop stays the fallback if this fails.
        let _ = child.kill().await;
        return Err(format!("{program} did not answer within {deadline:?}"));
    };
    let status = status.map_err(|e| format!("{program}: {e}"))?;
    if status.success() {
        Ok(())
    } else {
        Err(format!("{program} exited with {status}"))
    }
}

/// The OSC 52 sequence setting the clipboard to text.
pub fn osc52(text: &str) -> String {
    format!("\x1b]52;c;{}\x07", base64(text.as_bytes()))
}

/// Writes text's OSC 52 sequence to out.
pub fn copy(out: &mut impl Write, text: &str) -> io::Result<()> {
    out.write_all(osc52(text).as_bytes())?;
    out.flush()
}

const BASE64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

/// bytes in standard base64, padded.
fn base64(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = u32::from(b[0]) << 16 | u32::from(b[1]) << 8 | u32::from(b[2]);
        for i in 0..4 {
            if i <= chunk.len() {
                let six = (n >> (18 - 6 * i)) & 0x3f;
                out.push(char::from(BASE64[six as usize]));
            } else {
                out.push('=');
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "desktop_test.rs"]
mod tests;
