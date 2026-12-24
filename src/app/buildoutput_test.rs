use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::json;

use super::*;
use crate::app::builds::BuildsView;
use crate::app::notice::Notices;
use crate::app::{Modal, Msg};
use crate::fixtures::{app, builds, told, work};
use crate::stream::builds::BuildsUpdate;

fn press(a: &mut App, c: char) -> Vec<Effect> {
    work(a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)))
}

fn key(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

/// app on the builds screen with build 3's (running) output open: the
/// subscription is 1, the output's first read 2.
fn on_output() -> App {
    let mut a = app();
    press(&mut a, '5');
    a.update(Msg::Builds(1, BuildsUpdate::Builds(builds())));
    assert_eq!(
        key(&mut a, KeyCode::Enter),
        vec![Effect::LoadBuildOutput {
            name: "build-3".into(),
            held: None,
            read: 2
        }]
    );
    a
}

fn raw(pos: &str, text: &str) -> StoredEvent {
    let event = json!({ "kind": "raw", "raw": { "text": text } }).to_string();
    StoredEvent {
        pos: pos.into(),
        event,
    }
}

fn answer(uid: &str, ended: &str, events: Vec<StoredEvent>, more: bool) -> OutputRead {
    OutputRead {
        stream: RunStream {
            created_at: String::new(),
            dropped: 0,
            task_uid: uid.into(),
            run_name: "build-3".into(),
            events: 0,
            ended: ended.into(),
        },
        events,
        more,
    }
}

fn texts(a: &App) -> Vec<String> {
    out(a).lines.iter().map(|l| l.text.clone()).collect()
}

fn out(a: &App) -> &OutputView {
    a.ops.builds.output.as_ref().expect("an output open")
}

fn timer(poll: u64) -> Effect {
    Effect::PollTimer {
        poll,
        after: OUTPUT_POLL,
    }
}

#[test]
fn a_running_output_is_read_again_after_the_last_event_held() {
    let mut a = on_output();
    let fx = a.update(Msg::BuildOutput(
        2,
        Ok(Some(answer(
            "u1",
            "",
            vec![raw("7", "a"), raw("8", "b")],
            false,
        ))),
    ));
    assert_eq!(fx, vec![timer(1)]);
    assert_eq!(texts(&a), ["a", "b"]);
    assert!(out(&a).loaded);
    assert_eq!(
        a.update(Msg::PollTimer(1)),
        vec![Effect::LoadBuildOutput {
            name: "build-3".into(),
            held: Some(("u1".into(), "8".into())),
            read: 3
        }]
    );
    a.update(Msg::BuildOutput(
        3,
        Ok(Some(answer("u1", "", vec![raw("9", "c")], false))),
    ));
    assert_eq!(texts(&a), ["a", "b", "c"]);
}

#[test]
fn more_stored_is_read_at_once_and_an_ended_stream_is_not_read_again() {
    let mut a = on_output();
    let fx = a.update(Msg::BuildOutput(
        2,
        Ok(Some(answer("u1", "", vec![raw("7", "a")], true))),
    ));
    assert_eq!(
        fx,
        vec![Effect::LoadBuildOutput {
            name: "build-3".into(),
            held: Some(("u1".into(), "7".into())),
            read: 3
        }]
    );
    let done = answer("u1", "run_finished", vec![], false);
    assert_eq!(a.update(Msg::BuildOutput(3, Ok(Some(done)))), vec![]);
    assert_eq!(texts(&a), ["a"], "an empty read keeps the lines");
}

#[test]
fn a_task_made_again_starts_the_output_over() {
    let mut a = on_output();
    a.update(Msg::BuildOutput(
        2,
        Ok(Some(answer("u1", "", vec![raw("7", "old")], false))),
    ));
    a.update(Msg::PollTimer(1));
    a.update(Msg::BuildOutput(
        3,
        Ok(Some(answer("u2", "", vec![raw("90", "new")], false))),
    ));
    assert_eq!(texts(&a), ["new"]);
    assert_eq!(out(&a).held(), Some(("u2".into(), "90".into())));
    assert_eq!(a.update(Msg::PollTimer(2)).len(), 1);
    assert_eq!(
        a.update(Msg::PollTimer(2)),
        vec![],
        "the timer already fired"
    );
}

#[test]
fn no_stream_yet_is_read_again_while_the_build_is_live_only() {
    let mut a = on_output();
    assert_eq!(a.update(Msg::BuildOutput(2, Ok(None))), vec![timer(1)]);
    assert!(out(&a).loaded && out(&a).stream.is_none());
    let mut b = app();
    press(&mut b, '5');
    b.update(Msg::Builds(1, BuildsUpdate::Builds(builds())));
    press(&mut b, 'G');
    let fx = key(&mut b, KeyCode::Enter);
    assert!(matches!(fx[..], [Effect::LoadBuildOutput { .. }]));
    assert_eq!(
        b.update(Msg::BuildOutput(2, Ok(None))),
        vec![],
        "build 2 succeeded"
    );
}

#[test]
fn the_oldest_lines_go_past_the_most_held_and_events_left_out_or_unreadable_are_marked() {
    let mut a = on_output();
    let mut events: Vec<StoredEvent> = (0..=MAX_OUTPUT_LINES)
        .map(|i| raw(&i.to_string(), &format!("l{i}")))
        .collect();
    events.push(StoredEvent {
        pos: "x1".into(),
        event: json!({ "kind": "tool_progress" }).to_string(),
    });
    events.push(StoredEvent {
        pos: "x2".into(),
        event: "{not json".into(),
    });
    a.update(Msg::BuildOutput(
        2,
        Ok(Some(answer("u1", "", events, false))),
    ));
    let o = out(&a);
    assert_eq!(o.lines.len(), MAX_OUTPUT_LINES);
    assert_eq!(o.dropped, 2);
    assert_eq!(o.lines.front().map(|l| l.text.as_str()), Some("l2"));
    let last = o.lines.back().unwrap();
    assert_eq!((last.kind, last.text.as_str()), (Kind::Failure, UNREADABLE));
    assert_eq!(o.held(), Some(("u1".into(), "x2".into())));
}

#[test]
fn a_failed_read_is_told_and_only_a_transient_one_read_again() {
    let mut a = on_output();
    a.notices = Notices::default();
    let busy = ApiError::Unavailable("busy".into());
    assert_eq!(
        work(a.update(Msg::BuildOutput(2, Err(busy.clone())))),
        vec![timer(1)]
    );
    assert_eq!(
        told(&a),
        Some((Level::Error, format!("the build's output: {busy}")))
    );
    a.update(Msg::PollTimer(1));
    let refused = ApiError::GraphQL(vec!["bad task name".into()]);
    assert_eq!(work(a.update(Msg::BuildOutput(3, Err(refused)))), vec![]);
}

#[test]
fn back_closes_the_output_and_its_pending_reads_and_timers_are_dropped() {
    let mut a = on_output();
    assert_eq!(key(&mut a, KeyCode::Esc), vec![]);
    assert!(a.ops.builds.output.is_none());
    assert_eq!(a.update(Msg::BuildOutput(2, Ok(None))), vec![]);
    assert_eq!(a.update(Msg::PollTimer(1)), vec![]);
}

#[test]
fn leaving_the_screen_stops_the_reads_and_coming_back_reads_the_output_again() {
    let mut a = on_output();
    a.update(Msg::BuildOutput(
        2,
        Ok(Some(answer("u1", "", vec![raw("7", "a")], false))),
    ));
    press(&mut a, '1');
    assert_eq!(a.update(Msg::PollTimer(1)), vec![]);
    let fx = press(&mut a, '5');
    assert_eq!(
        fx,
        vec![
            Effect::FollowBuilds(3),
            Effect::LoadBuildOutput {
                name: "build-3".into(),
                held: Some(("u1".into(), "7".into())),
                read: 4
            }
        ]
    );
}

#[test]
fn a_build_without_a_task_opens_with_nothing_to_read() {
    let mut a = app();
    press(&mut a, '5');
    let mut b = builds();
    b.snapshot.queues[0].running.as_mut().unwrap().task_name = None;
    a.update(Msg::Builds(1, BuildsUpdate::Builds(b)));
    assert_eq!(key(&mut a, KeyCode::Enter), vec![]);
    assert_eq!(out(&a).task_name, None);
    assert_eq!(a.update(Msg::PollTimer(1)), vec![]);
}

#[test]
fn an_output_opened_before_its_task_is_read_once_the_build_names_it() {
    let mut a = app();
    press(&mut a, '5');
    let mut b = builds();
    b.snapshot.queues[0].running.as_mut().unwrap().task_name = None;
    a.update(Msg::Builds(1, BuildsUpdate::Builds(b.clone())));
    key(&mut a, KeyCode::Enter);
    assert_eq!(a.update(Msg::Builds(1, BuildsUpdate::Builds(b))), vec![]);
    let read = vec![Effect::LoadBuildOutput {
        name: "build-3".into(),
        held: None,
        read: 2,
    }];
    assert_eq!(
        a.update(Msg::Builds(1, BuildsUpdate::Builds(builds()))),
        read
    );
    assert_eq!(out(&a).task_name.as_deref(), Some("build-3"));
    assert_eq!(
        a.update(Msg::Builds(1, BuildsUpdate::Builds(builds()))),
        vec![],
        "named already: the reads go on from their answers"
    );
}

#[test]
fn the_output_scrolls_within_what_the_view_drew_and_cancels_its_build() {
    let mut a = on_output();
    out(&a).max.set(15);
    press(&mut a, 'k');
    assert_eq!(out(&a).scroll, 1);
    key(&mut a, KeyCode::PageUp);
    assert_eq!(out(&a).scroll, 11);
    key(&mut a, KeyCode::PageUp);
    assert_eq!(out(&a).scroll, 15, "the top");
    press(&mut a, 'j');
    assert_eq!(out(&a).scroll, 14);
    key(&mut a, KeyCode::PageDown);
    assert_eq!(out(&a).scroll, 4);
    press(&mut a, 'G');
    assert_eq!(out(&a).scroll, 0);
    press(&mut a, 'g');
    assert_eq!(out(&a).scroll, 15);
    press(&mut a, 'x');
    let Some(Modal::Confirm(c)) = &a.modal else {
        panic!("no confirm")
    };
    assert_eq!(c.then, crate::app::Confirmed::CancelBuild("3".into()));
}

#[test]
fn an_empty_builds_screen_opens_no_output() {
    let mut a = app();
    press(&mut a, '5');
    assert_eq!(key(&mut a, KeyCode::Enter), vec![]);
    assert!(a.ops.builds.output.is_none());
    assert!(BuildsView::default().selected_build().is_none());
}
