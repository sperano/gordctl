use super::*;
use crate::fixtures::{end, run, stream};

#[test]
fn rows_list_each_stream_with_its_run_newest_first() {
    let runs = vec![
        run("task-2", "agent", "active", None),
        run("task-1", "agent", "finished", Some(end("Failed"))),
        run("old", "reviewer", "finished", Some(end("Succeeded"))),
    ];
    let streams = vec![
        stream("a", "task-1", "run_finished"),
        stream("b", "task-1", "run_finished"),
        stream("c", "task-2", ""),
        stream("d", "task-3", ""),
    ];
    let rows = rows(&runs, &streams);
    let got: Vec<_> = rows
        .iter()
        .map(|r| (r.uid.as_deref(), r.name.as_str(), r.state_label()))
        .collect();
    assert_eq!(
        got,
        vec![
            (Some("d"), "task-3", "live".into()),
            (Some("c"), "task-2", "live".into()),
            (Some("b"), "task-1", "run finished: Failed".into()),
            (Some("a"), "task-1", "run finished".into()),
            (None, "old", "finished: Succeeded (no stored output)".into()),
        ]
    );
    assert_eq!(rows[0].family, "", "a run not read yet has no family");
    assert_eq!(rows[1].family, "agent");
}

#[test]
fn a_label_names_family_agent_state_end_and_start() {
    let mut e = end("Succeeded");
    e.exit_code = Some(0);
    e.reason = Some("Completed".into());
    e.duration_seconds = Some(723);
    e.head_sha = Some("0123456789abcdef".into());
    let r = rows(
        &[run("task-1", "agent", "finished", Some(e))],
        &[stream("a", "task-1", "run_finished")],
    );
    assert_eq!(
        r[0].label(),
        "task-1 · agent · claude-opus · run finished: Succeeded · exit 0 (Completed) · 12 min 03 s · on 01234567 · 2026-12-23 10:00"
    );
}

#[test]
fn end_text_and_durations() {
    let mut e = end("Failed");
    assert_eq!(end_text(&e), "");
    e.reason = Some("OOMKilled".into());
    assert_eq!(end_text(&e), "OOMKilled");
    e.reason = None;
    e.exit_code = Some(2);
    e.duration_seconds = Some(59);
    assert_eq!(end_text(&e), "exit 2 · 59 s");
    e.duration_seconds = Some(-1);
    assert_eq!(end_text(&e), "exit 2", "a negative duration is not shown");
    assert_eq!(duration(60), "1 min 00 s");
}

#[test]
fn the_live_stream_is_shown_by_default_until_one_is_chosen() {
    let mut l = RunList::default();
    l.replace(
        vec![run("task-1", "agent", "finished", None)],
        vec![stream("a", "task-1", "run_finished")],
    );
    assert_eq!(l.selected.as_deref(), Some("a"), "no live one: the newest");
    l.header(stream("b", "task-2", ""));
    assert_eq!(l.selected.as_deref(), Some("b"), "a new live run is shown");
    l.choose("a".into());
    l.header(stream("c", "task-3", ""));
    assert_eq!(l.selected.as_deref(), Some("a"), "the choice stays");
    assert_eq!(l.selected_row().unwrap().name, "task-1");
    l.header(stream("b", "task-2", "run_finished"));
    l.replace(vec![], vec![stream("c", "task-3", "")]);
    assert_eq!(
        l.selected.as_deref(),
        Some("c"),
        "a choice gone is forgotten"
    );
    assert!(!l.chosen);
}

#[test]
fn a_read_keeps_the_live_streams_it_does_not_list_yet_and_headers_are_bounded() {
    let mut l = RunList::default();
    l.header(stream("new", "task-9", ""));
    l.header(stream("gone", "task-8", "run_finished"));
    l.replace(vec![], vec![stream("a", "task-1", "run_finished")]);
    assert!(l.stream("new").is_some());
    assert!(
        l.stream("gone").is_none(),
        "an ended stream the read leaves out goes"
    );
    assert_eq!(l.rows.len(), 2);
    let mut h = stream("a", "task-1", "run_deleted");
    h.events = 7;
    l.header(h);
    assert_eq!(l.stream("a").unwrap().ended, "run_deleted");
    for i in 0..MAX_STREAMS {
        l.header(stream(&format!("s{i}"), "task-x", "run_finished"));
    }
    assert_eq!(l.rows.len(), MAX_STREAMS);
    assert!(l.stream("new").is_none(), "the oldest went");
}
