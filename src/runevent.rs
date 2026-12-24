//! One line per Lucarne event (`lucarne.transcript/v1`, Gordon's
//! internal/podlog contract): what the run pane shows, with the full
//! text of a tool call or result for when it is unfolded.

use std::fmt::Write;

use serde_json::Value;

/// The longest text kept of a tool's or another event's line: a pane
/// line, not the whole output. A message's line is bounded by
/// `MAX_DETAIL_CHARS` instead.
pub const MAX_LINE_CHARS: usize = 400;
/// The longest message, or unfolded tool input or output, kept of one
/// event: the run pane holds a bounded number of events, each bounded.
pub const MAX_DETAIL_CHARS: usize = 8192;

/// The fields of a tool call's structured `input`, in the order the line
/// prefers them, that say what the call works on.
const INPUT_SUMMARY_FIELDS: [&str; 5] = ["command", "file_path", "path", "pattern", "url"];

/// What a run line is, for its style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Assistant,
    Reasoning,
    User,
    Tool,
    Result,
    Failure,
    Lifecycle,
    Other,
}

/// One event of a run as the pane shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Line {
    pub kind: Kind,
    pub text: String,
    /// A tool call's input, a result's output or an edit's diff in full
    /// (up to `MAX_DETAIL_CHARS`), shown when tools are unfolded; None
    /// when the line says it all.
    pub detail: Option<String>,
}

/// The line of event, None for an event the pane leaves out (a tool's
/// progress) or one it cannot read. An unknown kind is shown by name, so
/// a newer runner adapter never hides a run.
pub fn line(event: &Value) -> Option<Line> {
    let kind = event.get("kind")?.as_str()?;
    let (k, text) = match kind {
        "message" => {
            let (k, text) = message(event.get("message")?)?;
            return Some(Line {
                kind: k,
                text: crate::text::clip_to(&crate::text::printable(&text), MAX_DETAIL_CHARS),
                detail: None,
            });
        }
        "tool_call" | "tool_result" | "edit" => return tool_line(kind, event),
        "error" => (
            Kind::Failure,
            format!("error: {}", str_of(event.get("error")?, "message")),
        ),
        "lifecycle" => (Kind::Lifecycle, lifecycle(event.get("lifecycle")?)),
        "raw" => (Kind::Other, str_of(event.get("raw")?, "text").to_string()),
        "gap" => (Kind::Failure, gap(event.get("gap")?)),
        "usage" => (Kind::Lifecycle, usage(event.get("usage")?)),
        "tool_progress" => return None,
        other => (Kind::Other, format!("[{other}]")),
    };
    Some(Line {
        kind: k,
        text: clip(&crate::text::printable(&text)),
        detail: None,
    })
}

/// The line of a tool call, result or edit, with its detail.
fn tool_line(kind: &str, event: &Value) -> Option<Line> {
    let (k, text, detail) = match kind {
        "tool_call" => {
            let t = event.get("toolCall")?;
            (Kind::Tool, tool_call(t), tool_input(t))
        }
        "tool_result" => {
            let r = event.get("toolResult")?;
            let (k, text) = tool_result(r);
            (k, text, str_of(r, "output").to_string())
        }
        _ => {
            let e = event.get("edit")?;
            (Kind::Tool, edit(e), str_of(e, "diff").to_string())
        }
    };
    let detail = crate::text::printable(detail.trim_end());
    Some(Line {
        kind: k,
        text: clip(&crate::text::printable(&text)),
        detail: (!detail.trim().is_empty())
            .then(|| crate::text::clip_to(&detail, MAX_DETAIL_CHARS)),
    })
}

/// A tool call's input in full: its text, else its structured input as
/// indented JSON; empty without either.
fn tool_input(t: &Value) -> String {
    let text = str_of(t, "inputText");
    if !text.is_empty() {
        return text.to_string();
    }
    match t.get("input") {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(s)) => s.clone(),
        Some(v) => serde_json::to_string_pretty(v).unwrap_or_default(),
    }
}

fn str_of<'a>(v: &'a Value, field: &str) -> &'a str {
    v.get(field).and_then(Value::as_str).unwrap_or_default()
}

fn message(m: &Value) -> Option<(Kind, String)> {
    let text = str_of(m, "text");
    if text.trim().is_empty() {
        return None;
    }
    let kind = match (str_of(m, "role"), str_of(m, "type")) {
        (_, "reasoning") => Kind::Reasoning,
        ("user", _) => Kind::User,
        _ => Kind::Assistant,
    };
    Some((kind, text.to_string()))
}

fn tool_call(t: &Value) -> String {
    let name = str_of(t, "name");
    let input = t.get("input").map_or("", input_summary);
    let what = [str_of(t, "title"), str_of(t, "inputText"), input]
        .into_iter()
        .find(|s| !s.is_empty())
        .map(first_line);
    match what {
        Some(w) => format!("▸ {name}: {w}"),
        None => format!("▸ {name}"),
    }
}

/// The first of `INPUT_SUMMARY_FIELDS` a tool call's `input` carries as
/// text, empty when it has none.
fn input_summary(input: &Value) -> &str {
    INPUT_SUMMARY_FIELDS
        .iter()
        .map(|f| str_of(input, f))
        .find(|s| !s.is_empty())
        .unwrap_or_default()
}

fn tool_result(r: &Value) -> (Kind, String) {
    let status = str_of(r, "status");
    let kind = if status == "ok" {
        Kind::Result
    } else {
        Kind::Failure
    };
    let mut text = format!("◂ {status}");
    if let Some(code) = r.get("exitCode").and_then(Value::as_i64) {
        let _ = write!(text, " (exit {code})");
    }
    let output = first_line(str_of(r, "output"));
    if !output.is_empty() {
        text.push_str(": ");
        text.push_str(output);
    }
    (kind, text)
}

fn edit(e: &Value) -> String {
    format!("✎ {} {}", str_of(e, "change"), str_of(e, "path"))
}

fn lifecycle(l: &Value) -> String {
    let phase = str_of(l, "phase").replace('_', " ");
    let extra = [
        str_of(l, "model"),
        str_of(l, "detail"),
        str_of(l, "stopReason"),
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(", ");
    if extra.is_empty() {
        format!("· {phase}")
    } else {
        format!("· {phase}: {}", first_line(&extra))
    }
}

fn gap(g: &Value) -> String {
    let reason = str_of(g, "reason").replace('_', " ");
    match g.get("lines").and_then(Value::as_u64) {
        Some(n) => format!("… {reason} ({n} lines)"),
        None => format!("… {reason}"),
    }
}

fn usage(u: &Value) -> String {
    let n = |f: &str| u.get(f).and_then(Value::as_u64).unwrap_or(0);
    let mut text = format!(
        "Σ {}: {} in, {} out",
        str_of(u, "scope"),
        n("inputTokens"),
        n("outputTokens")
    );
    let cost = str_of(u, "costUSD");
    if !cost.is_empty() {
        let _ = write!(text, ", ${cost}");
    }
    text
}

fn first_line(s: &str) -> &str {
    s.trim().lines().next().unwrap_or_default()
}

/// text cut to `MAX_LINE_CHARS` characters.
pub fn clip(text: &str) -> String {
    crate::text::clip_to(text, MAX_LINE_CHARS)
}

#[cfg(test)]
#[path = "runevent_test.rs"]
mod tests;
