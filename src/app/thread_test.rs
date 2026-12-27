use serde_json::json;

use super::*;
use crate::api::model::{Draft, RunEventData};
use crate::fixtures::{entry, stream, summary, task};

fn page() -> TaskView {
    let mut t = TaskView::new("151".into(), 1);
    t.loaded(
        task(
            "151",
            &["DO", "ASK", "NOTE"],
            vec![
                entry("1", "comment", "a", None),
                entry("2", "comment", "b", None),
            ],
        ),
        false,
    );
    t
}

fn header(uid: &str, ended: &str) -> Event {
    Event::Run(stream(uid, &format!("run-{uid}"), ended))
}

fn raw(uid: &str, pos: &str, text: &str) -> Event {
    Event::RunEvent(RunEventData {
        task_uid: uid.into(),
        pos: pos.into(),
        event: json!({"kind": "raw", "raw": {"text": text}}),
    })
}

#[test]
fn loaded_takes_the_transcript_and_the_cursor_is_its_last_entry() {
    let t = page();
    assert_eq!(t.entries.len(), 2);
    assert_eq!(t.cursor(), Some("2".into()));
    assert!(t.task.as_ref().unwrap().transcript.entries.is_empty());
    assert_eq!(TaskView::new("1".into(), 1).cursor(), None);
}

#[test]
fn entries_are_added_once_and_end_their_draft() {
    let mut t = page();
    t.apply(Event::Draft(Draft {
        key: "ask/s/1".into(),
        author: "claude".into(),
        body: "par".into(),
        at: String::new(),
    }));
    assert_eq!(t.drafts.len(), 1);
    t.apply(Event::Entry(entry("2", "comment", "b again", None)));
    t.apply(Event::Entry(entry(
        "3",
        "agent_reply",
        "partial reply",
        Some("ask/s/1"),
    )));
    assert_eq!(
        t.entries.iter().map(|e| e.id.as_str()).collect::<Vec<_>>(),
        vec!["1", "2", "3"]
    );
    assert!(t.drafts.is_empty());
    assert_eq!(t.cursor(), Some("3".into()));
}

#[test]
fn the_streams_summary_supersedes_the_read() {
    let mut t = page();
    assert_eq!(
        t.header(),
        Some((
            "Rust TUI".into(),
            "RUNNING".into(),
            "DO".into(),
            "claude-opus".into()
        ))
    );
    let mut s = summary("151", "Renamed");
    s.agent = None;
    t.apply(Event::Task(s));
    assert_eq!(
        t.header(),
        Some((
            "Renamed".into(),
            "WAITING_ON_YOU".into(),
            "DO".into(),
            String::new()
        ))
    );
}

#[test]
fn run_events_follow_their_header_once_each() {
    let mut t = page();
    t.apply(raw("u1", "1", "before its header"));
    assert_eq!(t.output, None);
    t.apply(header("u1", ""));
    t.apply(raw("u1", "1", "one"));
    t.apply(raw("u1", "2", "two"));
    t.apply(raw("u1", "2", "two again"));
    t.apply(raw("u1", "x", "bad pos"));
    t.apply(header("u1", "run_finished"));
    let o = t.output.as_ref().unwrap();
    assert_eq!(
        o.items().map(|i| i.line.text.as_str()).collect::<Vec<_>>(),
        vec!["one", "two"]
    );
    let row = t.runs.selected_row().unwrap();
    assert_eq!(
        (row.ended.as_str(), row.name.as_str()),
        ("run_finished", "run-u1")
    );
}

/// A live stream the task stream already sent events of before it was
/// shown is read by pages; one it has not is taken from the stream.
#[test]
fn a_live_run_shown_late_is_read_by_pages() {
    let mut t = page();
    t.apply(header("u1", ""));
    t.apply(raw("u2", "5", "of a stream not listed"));
    assert_eq!(
        t.output.as_ref().unwrap().want(),
        None,
        "u1 comes by the stream"
    );
    t.apply(raw("u1", "1", "one"));
    t.runs.choose("u1".into());
    t.apply(header("u2", ""));
    assert_eq!(
        t.output.as_ref().unwrap().uid,
        "u1",
        "the user's choice stays"
    );
    t.runs.choose("u2".into());
    t.sync_output();
    assert_eq!(
        t.output.as_ref().unwrap().want(),
        None,
        "u2 sent nothing listed yet: the stream sends it"
    );
    t.apply(header("u3", ""));
    t.apply(raw("u3", "9", "streamed while not shown"));
    t.runs.choose("u3".into());
    t.sync_output();
    let o = t.output.as_ref().unwrap();
    assert_eq!(o.want().map(|r| r.after), Some(0));
    assert!(o.follow);
}

/// The stream reopened from a transcript entry sends every run again
/// from its start: what it sent before no longer counts.
#[test]
fn a_new_follow_forgets_what_was_streamed() {
    let mut t = page();
    t.apply(header("u1", ""));
    t.apply(header("u2", ""));
    t.runs.choose("u1".into());
    t.sync_output();
    t.apply(raw("u2", "1", "x"));
    t.follow_started();
    t.runs.choose("u2".into());
    t.sync_output();
    let o = t.output.as_ref().unwrap();
    assert_eq!(o.uid, "u2", "a new output, made after the reset");
    assert_eq!(o.want(), None, "the stream sends u2 again from its start");
}

#[test]
fn a_finished_run_shows_its_start_and_no_runs_means_no_run_pane() {
    let mut t = page();
    assert!(!t.has_runs());
    t.focus = Focus::Run;
    t.sync_output();
    assert_eq!((t.focus, t.output.is_none()), (Focus::Thread, true));
    t.apply(header("u1", "run_finished"));
    let o = t.output.as_ref().unwrap();
    assert!(!o.follow);
    assert_eq!(o.want().map(|r| r.after), Some(0));
    assert!(t.has_runs());
}

#[test]
fn compose_opens_in_ask_and_cycles_the_tasks_modes() {
    let mut t = page();
    assert!(t.open_compose("k1".into(), None));
    assert_eq!(t.compose_mode(), Some("ASK"));
    t.cycle_mode();
    assert_eq!(t.compose_mode(), Some("NOTE"));
    t.cycle_mode();
    assert_eq!(t.compose_mode(), Some("DO"));
    assert!(
        t.open_compose("k2".into(), None),
        "an open box stays as it is"
    );
    assert_eq!(t.compose.as_ref().unwrap().key, "k1");
}

#[test]
fn compose_without_ask_opens_in_the_first_mode_and_not_at_all_without_modes() {
    let mut t = TaskView::new("1".into(), 1);
    assert!(!t.open_compose("k".into(), None), "not read yet");
    t.loaded(task("1", &["NOTE", "DO"], vec![]), false);
    assert!(t.open_compose("k".into(), None));
    assert_eq!(t.compose_mode(), Some("NOTE"));
    let mut none = TaskView::new("2".into(), 1);
    none.loaded(task("2", &[], vec![]), false);
    assert!(!none.open_compose("k".into(), None));
    assert_eq!(none.compose, None);
}

/// An older runs answer arriving after a newer one does not replace it.
#[test]
fn an_older_runs_answer_arriving_last_is_dropped() {
    use crate::api::model::TaskRuns;
    use crate::fixtures::run;
    let mut t = page();
    let newer = TaskRuns {
        runs: vec![run("task-152", "agent", "finished", None)],
        run_streams: vec![stream("c", "task-152", "run_finished")],
    };
    let older = TaskRuns {
        runs: vec![run("task-152", "agent", "active", None)],
        run_streams: vec![stream("c", "task-152", "")],
    };
    t.runs_read(4, newer);
    t.runs_read(3, older);
    assert_eq!(t.runs.rows.len(), 1);
    assert!(
        !t.runs.rows[0].live(),
        "the newer answer, the run ended, stays"
    );
}

/// While a runs read is in flight no other is wanted; its answer says
/// whether one more is due, and only the answer to that read counts.
#[test]
fn one_runs_read_in_flight_marks_one_more() {
    let mut t = page();
    assert!(t.runs_wanted());
    t.runs_requested(3);
    assert!(!t.runs_wanted());
    assert!(!t.runs_answered(2), "another read's answer changes nothing");
    assert!(t.runs_answered(3));
    assert!(t.runs_wanted());
    t.runs_requested(4);
    assert!(!t.runs_answered(4), "nothing came meanwhile");
    assert!(t.runs_wanted());
}
