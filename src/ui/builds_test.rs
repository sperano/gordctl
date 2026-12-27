use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use serde_json::json;

use crate::api::infra::OutputRead;
use crate::api::infra::model::StoredEvent;
use crate::api::model::RunStream;
use crate::app::{App, Msg};
use crate::fixtures::{app, builds, drawn, los_angeles};
use crate::stream::Status;
use crate::stream::builds::BuildsUpdate;

const WIDTH: u16 = 120;
const HEIGHT: u16 = crate::ui::MIN_HEIGHT;

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

fn on_builds(b: Option<crate::api::infra::model::Builds>) -> App {
    let mut a = app();
    a.zone = los_angeles();
    a.key(KeyEvent::new(KeyCode::Char('5'), KeyModifiers::NONE));
    if let Some(b) = b {
        a.update(Msg::Builds(1, BuildsUpdate::Builds(b)));
    }
    a
}

#[test]
fn before_the_first_answer_the_screen_says_it_reads() {
    let rows = drawn(&on_builds(None), WIDTH, HEIGHT);
    assert!(has(&rows, "┌ Image builds · connecting ─"), "{rows:#?}");
    assert!(has(&rows, "Reading the builds…"), "{rows:#?}");
}

#[test]
fn the_builders_then_each_queues_builds_are_listed_in_local_time() {
    let mut a = on_builds(Some(builds()));
    a.update(Msg::Builds(1, BuildsUpdate::Status(Status::Open)));
    a.ops.builds.cancels.push(crate::app::builds::BuildCancel {
        build: "4".into(),
        key: "k".into(),
        state: crate::app::outbox::SentState::Sending,
    });
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert!(has(&rows, "Image builds · live"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "│builder linux/amd64 healthy · 2 workers · since 2026-12-23 01:00 PST"
        ),
        "{rows:#?}"
    );
    assert!(has(&rows, "│web · prod"), "{rows:#?}");
    assert!(
        has(
            &rows,
            "│  3            running    main@abc1234  manual by owner · asked 2026-12-23 02:00 PST"
        ),
        "{rows:#?}"
    );
    assert!(
        has(
            &rows,
            "│  4            queued     main@abc1234  manual by owner · asked 2026-12-23 02:00 PST · cancel sent"
        ),
        "{rows:#?}"
    );
    assert!(
        has(&rows, "│  2            succeeded  main@abc1234"),
        "{rows:#?}"
    );
}

#[test]
fn a_finished_build_shows_its_end_reason_and_node() {
    let mut b = builds();
    let f = &mut b.snapshot.queues[0].finished[0];
    f.state = "failed".into();
    f.attempt = 2;
    f.started_at = Some("2026-12-23T10:00:00Z".into());
    f.finished_at = Some("2026-12-23T10:05:00Z".into());
    f.reason = Some("exit 1".into());
    f.cancelled_by = Some("owner".into());
    f.node = Some("node-a".into());
    let rows = drawn(&on_builds(Some(b)), WIDTH + 40, HEIGHT);
    assert!(
        has(
            &rows,
            "failed     main@abc1234  manual by owner · attempt 2 · finished 2026-12-23 02:05 PST · exit 1 · cancelled by owner · on node-a"
        ),
        "{rows:#?}"
    );
}

#[test]
fn a_snapshot_without_builder_or_queue_says_so() {
    let mut b = builds();
    b.snapshot.builders.clear();
    b.snapshot.queues.clear();
    let rows = drawn(&on_builds(Some(b)), WIDTH, HEIGHT);
    assert!(
        has(
            &rows,
            "│No builder probed yet (or the worker's probes are off)."
        ),
        "{rows:#?}"
    );
    assert!(
        has(&rows, "│No build is queued, running or recent."),
        "{rows:#?}"
    );
}

#[test]
fn a_builders_error_follows_its_state() {
    let mut b = builds();
    let x = &mut b.snapshot.builders[0];
    x.state = "unreachable".into();
    x.workers = 0;
    x.error = Some("dial tcp: refused".into());
    let rows = drawn(&on_builds(Some(b)), WIDTH, HEIGHT);
    assert!(
        has(
            &rows,
            "builder linux/amd64 unreachable · 0 workers · since 2026-12-23 01:00 PST · dial tcp: refused"
        ),
        "{rows:#?}"
    );
}

fn raw(pos: &str, text: &str) -> StoredEvent {
    StoredEvent {
        pos: pos.into(),
        event: json!({ "kind": "raw", "raw": { "text": text } }).to_string(),
    }
}

#[test]
fn the_output_replaces_the_list_with_its_lines_and_state() {
    let mut a = on_builds(Some(builds()));
    a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert!(
        has(
            &rows,
            "┌ Build 3 · running · asked 2026-12-23 02:00 PST · output reading… ─"
        ),
        "{rows:#?}"
    );
    let events = (0..30)
        .map(|i| raw(&i.to_string(), &format!("step {i}")))
        .collect();
    let read = OutputRead {
        stream: RunStream {
            created_at: String::new(),
            dropped: 0,
            task_uid: "u1".into(),
            run_name: "build-3".into(),
            events: 30,
            ended: "run_finished".into(),
        },
        events,
        more: false,
    };
    a.update(Msg::BuildOutput(2, Ok(Some(read))));
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert!(has(&rows, "output ended: run_finished ─"), "{rows:#?}");
    assert!(has(&rows, "│step 29"), "the tail: {rows:#?}");
    assert!(!has(&rows, "│step 0 "), "{rows:#?}");
    let o = a.ops.builds.output.as_ref().unwrap();
    assert_eq!(o.max.get(), 30 - usize::from(HEIGHT - 4));
}

#[test]
fn a_scrolled_output_draws_the_window_above_the_tail() {
    const SCROLL: usize = 5;
    const EVENTS: usize = 40;
    let mut a = on_builds(Some(builds()));
    a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let events = (0..EVENTS)
        .map(|i| raw(&i.to_string(), &format!("step {i}")))
        .collect();
    let read = OutputRead {
        stream: RunStream {
            created_at: String::new(),
            dropped: 0,
            task_uid: "u1".into(),
            run_name: "build-3".into(),
            events: u64::try_from(EVENTS).unwrap(),
            ended: "run_finished".into(),
        },
        events,
        more: false,
    };
    a.update(Msg::BuildOutput(2, Ok(Some(read))));
    a.ops.builds.output.as_mut().unwrap().scroll = SCROLL;
    let rows = drawn(&a, WIDTH, HEIGHT);
    // The window's rows (all but the tab bar, the borders and the status
    // line) end SCROLL lines above the tail: steps 9 to 34.
    let window = usize::from(HEIGHT - 4);
    let last = EVENTS - 1 - SCROLL;
    let first = last + 1 - window;
    assert_eq!((first, last), (9, 34));
    assert!(has(&rows, &format!("│step {first} ")), "{rows:#?}");
    assert!(has(&rows, &format!("│step {last} ")), "{rows:#?}");
    assert!(!has(&rows, &format!("│step {} ", first - 1)), "{rows:#?}");
    assert!(!has(&rows, &format!("│step {} ", last + 1)), "{rows:#?}");
}

#[test]
fn an_output_with_lines_dropped_or_no_task_says_so() {
    let mut b = builds();
    b.snapshot.queues[0].running.as_mut().unwrap().task_name = None;
    let mut a = on_builds(Some(b));
    a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let rows = drawn(&a, WIDTH, HEIGHT);
    assert!(
        has(&rows, "output the build started no Task yet ─"),
        "{rows:#?}"
    );
    let mut c = on_builds(Some(builds()));
    c.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    c.update(Msg::BuildOutput(2, Ok(None)));
    c.ops.builds.output.as_mut().unwrap().dropped = 4;
    let rows = drawn(&c, WIDTH, HEIGHT);
    assert!(has(&rows, "output no output stored yet ─"), "{rows:#?}");
    assert!(has(&rows, "│… 4 earlier lines dropped"), "{rows:#?}");
    c.ops.builds.builds = None;
    let rows = drawn(&c, WIDTH, HEIGHT);
    assert!(
        has(&rows, "┌ Build 3 · output no output stored yet ─"),
        "{rows:#?}"
    );
}
