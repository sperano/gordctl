//! Text helpers of the views: printable text, times, wrapping.

use unicode_width::{UnicodeWidthChar, UnicodeWidthStr};

/// The columns of the ellipsis that marks a cut.
const ELLIPSIS_COLUMNS: usize = 1;

/// text without control characters but newline and tab: an escape
/// sequence in an agent's reply (a title, a clipboard write, a cursor
/// move) does not reach the terminal, only its printable rest.
pub fn printable(text: &str) -> String {
    text.chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// An RFC 3339 time as `YYYY-MM-DD HH:MM` (UTC as Gordon writes it);
/// anything shorter as it is.
pub fn short_time(rfc3339: &str) -> String {
    const MINUTES: usize = 16;
    match rfc3339.get(..MINUTES) {
        Some(s) if s.as_bytes().get(10) == Some(&b'T') => s.replacen('T', " ", 1),
        _ => rfc3339.to_string(),
    }
}

/// How a time is shown in the local zone: date, minutes and the zone's
/// abbreviation.
const LOCAL_FORMAT: &str = "%Y-%m-%d %H:%M %Z";

/// An RFC 3339 time in zone (`YYYY-MM-DD HH:MM PST`); anything that is
/// not a time as it is.
pub fn local_time(rfc3339: &str, zone: &jiff::tz::TimeZone) -> String {
    rfc3339.parse::<jiff::Timestamp>().map_or_else(
        |_| rfc3339.to_string(),
        |t| {
            t.to_zoned_datetime(zone.clone())
                .strftime(LOCAL_FORMAT)
                .to_string()
        },
    )
}

/// text wrapped at width columns (at least one), each paragraph's lines.
pub fn wrap(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    text.lines()
        .flat_map(|l| {
            if l.is_empty() {
                vec![String::new()]
            } else {
                textwrap::wrap(l, width)
                    .into_iter()
                    .map(std::borrow::Cow::into_owned)
                    .collect()
            }
        })
        .collect()
}

/// text cut to max characters, an ellipsis marking the cut (within max).
pub fn clip_to(text: &str, max: usize) -> String {
    if text.chars().count() <= max {
        return text.to_string();
    }
    let keep = max.saturating_sub(1);
    let at = text.char_indices().nth(keep).map_or(text.len(), |(i, _)| i);
    if max == 0 {
        String::new()
    } else {
        format!("{}…", &text[..at])
    }
}

/// text cut to max display columns (a wide glyph takes two), an ellipsis
/// marking the cut (within max).
pub fn clip_cols(text: &str, max: usize) -> String {
    if text.width() <= max {
        return text.to_string();
    }
    let Some(room) = max.checked_sub(ELLIPSIS_COLUMNS) else {
        return String::new();
    };
    let mut used = 0;
    let mut out = String::new();
    for c in text.chars() {
        let w = c.width().unwrap_or(0);
        if used + w > room {
            break;
        }
        used += w;
        out.push(c);
    }
    out.push('…');
    out
}

#[cfg(test)]
#[path = "text_test.rs"]
mod tests;
