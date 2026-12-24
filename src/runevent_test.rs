use serde_json::json;

use super::*;

/// The line of event without its detail, which the tests of details
/// check on their own.
fn line(event: &Value) -> Option<Line> {
    super::line(event).map(|l| Line { detail: None, ..l })
}

#[allow(clippy::unnecessary_wraps)] // compared with line(), an Option
fn l(kind: Kind, text: &str) -> Option<Line> {
    Some(Line {
        kind,
        text: text.into(),
        detail: None,
    })
}

#[test]
fn messages_by_role_and_type() {
    let m = |role, ty, text| json!({"kind": "message", "message": {"role": role, "type": ty, "text": text}});
    assert_eq!(
        line(&m("assistant", "text", "Done.")),
        l(Kind::Assistant, "Done.")
    );
    assert_eq!(
        line(&m("assistant", "reasoning", "hmm")),
        l(Kind::Reasoning, "hmm")
    );
    assert_eq!(line(&m("user", "text", "go")), l(Kind::User, "go"));
    assert_eq!(line(&m("assistant", "text", "  ")), None);
}

#[test]
fn tools_and_edits() {
    let call = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "Bash", "inputText": "ls\npwd"}});
    assert_eq!(line(&call), l(Kind::Tool, "▸ Bash: ls"));
    let titled = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "Read", "title": "main.rs", "inputText": "x"}});
    assert_eq!(line(&titled), l(Kind::Tool, "▸ Read: main.rs"));
    let bare = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "Think"}});
    assert_eq!(line(&bare), l(Kind::Tool, "▸ Think"));
    let ok = json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": "a\nb"}});
    assert_eq!(line(&ok), l(Kind::Result, "◂ ok: a"));
    let failed = json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "error", "exitCode": 2}});
    assert_eq!(line(&failed), l(Kind::Failure, "◂ error (exit 2)"));
    let edit = json!({"kind": "edit", "edit": {"path": "src/a.rs", "change": "update"}});
    assert_eq!(line(&edit), l(Kind::Tool, "✎ update src/a.rs"));
}

#[test]
fn lifecycle_usage_errors_gaps_and_raw() {
    let started = json!({"kind": "lifecycle", "lifecycle": {"phase": "session_started", "model": "claude-opus-5-5"}});
    assert_eq!(
        line(&started),
        l(Kind::Lifecycle, "· session started: claude-opus-5-5")
    );
    let plain = json!({"kind": "lifecycle", "lifecycle": {"phase": "setup_completed"}});
    assert_eq!(line(&plain), l(Kind::Lifecycle, "· setup completed"));
    let usage = json!({"kind": "usage", "usage": {"scope": "session", "inputTokens": 10, "outputTokens": 4, "costUSD": "0.12"}});
    assert_eq!(
        line(&usage),
        l(Kind::Lifecycle, "Σ session: 10 in, 4 out, $0.12")
    );
    let usage = json!({"kind": "usage", "usage": {"scope": "turn"}});
    assert_eq!(line(&usage), l(Kind::Lifecycle, "Σ turn: 0 in, 0 out"));
    let err = json!({"kind": "error", "error": {"message": "rate limited"}});
    assert_eq!(line(&err), l(Kind::Failure, "error: rate limited"));
    let gap = json!({"kind": "gap", "gap": {"reason": "source_truncated", "lines": 12}});
    assert_eq!(
        line(&gap),
        l(Kind::Failure, "… source truncated (12 lines)")
    );
    let gap = json!({"kind": "gap", "gap": {"reason": "read_interrupted"}});
    assert_eq!(line(&gap), l(Kind::Failure, "… read interrupted"));
    let raw = json!({"kind": "raw", "raw": {"reason": "text", "text": "Cloning…", "bytes": 8}});
    assert_eq!(line(&raw), l(Kind::Other, "Cloning…"));
}

#[test]
fn progress_is_left_out_and_unknown_kinds_named() {
    assert_eq!(
        line(&json!({"kind": "tool_progress", "toolProgress": {}})),
        None
    );
    assert_eq!(
        line(&json!({"kind": "hologram"})),
        l(Kind::Other, "[hologram]")
    );
    assert_eq!(line(&json!({"seq": 1})), None);
    assert_eq!(line(&json!({"kind": "message"})), None);
}

#[test]
fn long_text_is_clipped() {
    let long = "x".repeat(MAX_LINE_CHARS + 10);
    let got = line(&json!({"kind": "raw", "raw": {"text": long}})).unwrap();
    assert_eq!(got.text.chars().count(), MAX_LINE_CHARS);
    assert!(got.text.ends_with('…'));
}

#[test]
fn tool_calls_read_their_structured_input() {
    let call = |input| json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "T", "input": input}});
    assert_eq!(
        line(&call(
            json!({"description": "d", "command": "go test\nmore"})
        )),
        l(Kind::Tool, "▸ T: go test")
    );
    assert_eq!(
        line(&call(json!({"file_path": "/a.go", "path": "/b"}))),
        l(Kind::Tool, "▸ T: /a.go")
    );
    assert_eq!(
        line(&call(json!({"path": "src"}))),
        l(Kind::Tool, "▸ T: src")
    );
    assert_eq!(
        line(&call(json!({"pattern": "fn main"}))),
        l(Kind::Tool, "▸ T: fn main")
    );
    assert_eq!(
        line(&call(json!({"url": "https://x"}))),
        l(Kind::Tool, "▸ T: https://x")
    );
    assert_eq!(
        line(&call(json!({"command": "", "limit": 3}))),
        l(Kind::Tool, "▸ T")
    );
    let both = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "T", "inputText": "raw", "input": {"command": "c"}}});
    assert_eq!(line(&both), l(Kind::Tool, "▸ T: raw"));
}

/// Every event of a golden Lucarne transcript (copied from Gordon's
/// web/src/run/dev/goldens) reads to the line the pane shows.
#[test]
fn golden_transcripts_read() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("testdata/lucarne");
    let b = std::fs::read(dir.join("claude-session-basic.golden.json")).unwrap();
    let events: Vec<serde_json::Value> = serde_json::from_slice(&b).unwrap();
    let lines: Vec<Option<Line>> = events.iter().map(line).collect();
    let want = [
        l(Kind::Lifecycle, "· setup started"),
        l(Kind::Other, "Cloning into '/workspace/repo'..."),
        l(Kind::Lifecycle, "· setup completed"),
        l(Kind::Lifecycle, "· session started: claude-opus-5-5"),
        l(
            Kind::Reasoning,
            "The test expects the greeting to name the world; check greet.go first.",
        ),
        l(Kind::Assistant, "I'll look at the greeting first."),
        l(Kind::Tool, "▸ Read: /workspace/repo/greet.go"),
        l(Kind::Result, "◂ ok: 1\tpackage widget"),
        l(Kind::Tool, "▸ Edit: /workspace/repo/greet.go"),
        l(
            Kind::Result,
            "◂ ok: The file /workspace/repo/greet.go has been updated successfully.",
        ),
        l(Kind::Tool, "✎ update /workspace/repo/greet.go"),
        l(Kind::Tool, "▸ Bash: go test ./..."),
        l(Kind::Result, "◂ ok: ok  \texample.com/widget\t0.004s"),
        l(
            Kind::Assistant,
            "The greeting now reads \"Hello, world\" and the tests pass.",
        ),
        l(Kind::Lifecycle, "Σ message: 5 in, 19 out"),
        l(Kind::Lifecycle, "· session completed: end_turn"),
        l(Kind::Lifecycle, "Σ session: 18 in, 202 out, $0.4182"),
        l(Kind::Lifecycle, "· kelos outputs"),
    ];
    assert_eq!(lines, want);
}

#[test]
fn tools_carry_their_input_output_and_diff_in_full() {
    let detail = |e: &Value| super::line(e).unwrap().detail;
    let call = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "Bash", "inputText": "ls\npwd"}});
    assert_eq!(detail(&call), Some("ls\npwd".into()));
    let structured = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "Read", "input": {"file_path": "/a"}}});
    assert_eq!(
        detail(&structured),
        Some("{\n  \"file_path\": \"/a\"\n}".into())
    );
    let bare = json!({"kind": "tool_call", "toolCall": {"callId": "1", "name": "Think"}});
    assert_eq!(detail(&bare), None);
    let ok = json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": "a\nb\n"}});
    assert_eq!(detail(&ok), Some("a\nb".into()));
    let edit = json!({"kind": "edit", "edit": {"path": "a", "change": "update", "diff": "-x\n+y"}});
    assert_eq!(detail(&edit), Some("-x\n+y".into()));
    let msg =
        json!({"kind": "message", "message": {"role": "assistant", "type": "text", "text": "hi"}});
    assert_eq!(detail(&msg), None);
}

#[test]
fn messages_and_details_are_bounded_and_printable() {
    let long = "x".repeat(MAX_DETAIL_CHARS + 10);
    let msg =
        json!({"kind": "message", "message": {"role": "assistant", "type": "text", "text": long}});
    let got = super::line(&msg).unwrap();
    assert_eq!(got.text.chars().count(), MAX_DETAIL_CHARS);
    assert!(got.text.ends_with('…'));
    let out = json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": long}});
    let d = super::line(&out).unwrap().detail.unwrap();
    assert_eq!(d.chars().count(), MAX_DETAIL_CHARS);
    let esc = json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": "a\u{1b}]0;t\u{7}b"}});
    assert_eq!(super::line(&esc).unwrap().detail, Some("a]0;tb".into()));
    let msg = json!({"kind": "message", "message": {"role": "user", "type": "text", "text": "a\u{1b}[2Jb"}});
    assert_eq!(super::line(&msg).unwrap().text, "a[2Jb");
}
