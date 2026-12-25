//! The terminal alert of a new notification: the bell, or a desktop
//! notification the terminal raises for an OSC 9 (iTerm2, kitty,
//! WezTerm, Ghostty) or an OSC 777 (rxvt-unicode, foot, WezTerm,
//! Ghostty) sequence. Off unless the config file sets one.

use std::io::Write;

use serde::Deserialize;

use crate::text::clip_to;

/// The desktop notification's title (OSC 777) or prefix (OSC 9).
pub const TITLE: &str = "Gordon";
/// The most characters of a desktop notification's text.
pub const MAX_TEXT_CHARS: usize = 200;
const BEL: &str = "\x07";
/// An operating system command's introducer, ESC `]`; BEL ends it.
const OSC: &str = "\x1b]";

/// How a new notification alerts (`[notifications] alert`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Alert {
    #[default]
    Off,
    Bell,
    Osc9,
    Osc777,
}

/// What the terminal is sent to alert of text in mode; None when off.
pub fn sequence(mode: Alert, text: &str) -> Option<String> {
    let clean = || clip_to(&one_line(text), MAX_TEXT_CHARS);
    match mode {
        Alert::Off => None,
        Alert::Bell => Some(BEL.to_string()),
        Alert::Osc9 => Some(format!("{OSC}9;{TITLE}: {}{BEL}", clean())),
        Alert::Osc777 => Some(format!("{OSC}777;notify;{TITLE};{}{BEL}", clean())),
    }
}

/// text on one line, without a control character: a task title cannot
/// end the sequence early or start one of its own.
fn one_line(text: &str) -> String {
    text.chars()
        .filter_map(|c| match c {
            '\n' | '\t' | '\r' => Some(' '),
            c if c.is_control() => None,
            c => Some(c),
        })
        .collect()
}

/// Writes the alerts of one mode to the terminal.
pub struct Alerter {
    mode: Alert,
    out: Box<dyn Write + Send>,
}

impl Alerter {
    pub fn new(mode: Alert, out: Box<dyn Write + Send>) -> Self {
        Self { mode, out }
    }

    /// Alerts of text. A failed write is dropped: an alert is not worth
    /// ending the client for, and the badge still counts it.
    pub fn alert(&mut self, text: &str) {
        if let Some(s) = sequence(self.mode, text) {
            let _ = self
                .out
                .write_all(s.as_bytes())
                .and_then(|()| self.out.flush());
        }
    }
}

#[cfg(test)]
#[path = "alert_test.rs"]
mod tests;
