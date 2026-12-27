use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::{RunEventData, TaskRuns};
use crate::app::Msg;
use crate::app::notice::Level;
use crate::fixtures::{app, end, entry, notice_timer, raw_page, run, stream, task, told, work};
use crate::stream::{Event, Update};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

/// The app on task 151's page, read with a finished run of two streams
/// (a, then its retry b) and a run without output; the read's effects.
fn with_runs() -> (App, Vec<Effect>) {
    let mut a = app();
    a.open_task("151".into());
    let mut t = task("151", &["ASK"], vec![entry("7", "comment", "hi", None)]);
    t.runs = vec![
        run("task-151", "agent", "finished", Some(end("Failed"))),
        run("old", "reviewer", "finished", None),
    ];
    t.run_streams = vec![
        stream("a", "task-151", "run_finished"),
        stream("b", "task-151", "run_finished"),
    ];
    let fx = a.update(Msg::Task(1, Ok(Some((Box::new(t), false)))));
    (a, work(fx))
}

fn output(a: &App) -> &crate::app::output::Output {
    a.task.as_ref().unwrap().output.as_ref().unwrap()
}

#[test]
fn the_newest_stream_is_read_from_its_start_on_opening() {
    let (a, fx) = with_runs();
    assert_eq!(
        fx,
        vec![
            Effect::Follow {
                id: "151".into(),
                cursor: Some("7".into()),
                generation: 1
            },
            Effect::LoadRunEvents {
                generation: 1,
                uid: "b".into(),
                after: 0,
                request: 2
            }
        ]
    );
    assert!(output(&a).reading());
}

#[test]
fn a_page_answered_is_shown_and_stale_answers_are_dropped() {
    let (mut a, _) = with_runs();
    let page = |n| Ok(raw_page(1..=n, false));
    let stale = |uid: &str, generation, request| Msg::RunEvents {
        generation,
        uid: uid.into(),
        request,
        result: page(9),
    };
    a.update(stale("a", 1, 2));
    a.update(stale("b", 2, 2));
    a.update(stale("b", 1, 7));
    assert_eq!(output(&a).len(), 0);
    let fx = a.update(Msg::RunEvents {
        generation: 1,
        uid: "b".into(),
        request: 2,
        result: page(3),
    });
    assert_eq!(work(fx), vec![]);
    assert_eq!(output(&a).len(), 3);
}

#[test]
fn a_failed_page_is_told_and_r_reads_again() {
    let (mut a, _) = with_runs();
    a.update(Msg::RunEvents {
        generation: 1,
        uid: "b".into(),
        request: 2,
        result: Err(crate::api::ApiError::Transport("reset".into())),
    });
    let (level, text) = told(&a).unwrap();
    assert_eq!(level, Level::Error);
    assert!(text.starts_with("run output not read: "), "{text}");
    assert_eq!(
        work(press(&mut a, KeyCode::Tab)),
        vec![],
        "no read while failed"
    );
    let fx = work(press(&mut a, KeyCode::Char('r')));
    assert!(
        fx.contains(&Effect::LoadRunEvents {
            generation: 1,
            uid: "b".into(),
            after: 0,
            request: 3
        }),
        "{fx:?}"
    );
}

#[test]
fn r_picks_a_run_from_the_list_and_shows_it() {
    let (mut a, _) = with_runs();
    press(&mut a, KeyCode::Char('R'));
    let Some(Modal::Picker(p)) = &a.modal else {
        panic!("no picker: {:?}", a.modal)
    };
    assert_eq!(p.items.len(), 3);
    assert!(p.items[0].starts_with("task-151 · agent · claude-opus · run finished: Failed"));
    assert!(p.items[1].starts_with("task-151 · agent · claude-opus · run finished · "));
    assert!(p.items[2].contains("(no stored output)"));
    assert_eq!(p.cursor, 0, "on the run shown");
    press(&mut a, KeyCode::Down);
    let fx = work(press(&mut a, KeyCode::Enter));
    assert_eq!(
        fx,
        vec![Effect::LoadRunEvents {
            generation: 1,
            uid: "a".into(),
            after: 0,
            request: 3
        }]
    );
    let t = a.task.as_ref().unwrap();
    assert_eq!((t.focus, t.runs.chosen), (Focus::Run, true));
    press(&mut a, KeyCode::Char('R'));
    let Some(Modal::Picker(p)) = &a.modal else {
        panic!("no picker: {:?}", a.modal)
    };
    assert_eq!(p.cursor, 1, "on the run shown, not the first row");
    press(&mut a, KeyCode::Down);
    assert_eq!(work(press(&mut a, KeyCode::Enter)), vec![]);
    assert_eq!(
        told(&a),
        Some((Level::Info, "Gordon holds no output of this run".into()))
    );
    assert_eq!(output(&a).uid, "a");
}

#[test]
fn r_without_runs_says_so() {
    let mut a = crate::fixtures::on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('R'));
    assert_eq!(a.modal, None);
    assert_eq!(told(&a), Some((Level::Info, "this task has no run".into())));
    press(&mut a, KeyCode::Char('f'));
    assert!(!a.task.as_ref().unwrap().expanded);
}

/// A run event entry, its run's name in detail.
fn run_event(id: &str) -> Msg {
    let mut e = entry(id, "run_event", "", None);
    e.detail = "started".into();
    Msg::Stream(1, Update::Event(Event::Entry(e)))
}

#[test]
fn a_run_event_entry_reads_the_runs_again() {
    let (mut a, _) = with_runs();
    assert_eq!(
        work(a.update(run_event("8"))),
        vec![Effect::LoadRuns {
            id: "151".into(),
            generation: 1,
            request: 3
        }]
    );
    let runs = TaskRuns {
        runs: vec![run("task-152", "agent", "active", None)],
        run_streams: vec![stream("c", "task-152", "")],
    };
    a.update(Msg::Runs(1, 3, Ok(Some(runs))));
    let t = a.task.as_ref().unwrap();
    assert_eq!(t.runs.selected.as_deref(), Some("c"));
    assert!(output(&a).follow, "a live run follows its tail");
    a.update(Msg::Runs(
        1,
        3,
        Err(crate::api::ApiError::Transport("x".into())),
    ));
    assert_eq!(told(&a).unwrap().1, "runs not read: cannot reach Gordon: x");
    a.update(Msg::Runs(2, 3, Ok(None)));
    a.update(Msg::Runs(1, 3, Ok(None)));
    assert_eq!(a.task.as_ref().unwrap().runs.rows.len(), 1);
}

fn runs_reads(effects: Vec<Effect>) -> Vec<u64> {
    effects
        .into_iter()
        .filter_map(|fx| match fx {
            Effect::LoadRuns { request, .. } => Some(request),
            _ => None,
        })
        .collect()
}

fn one_run(ended: &str) -> TaskRuns {
    TaskRuns {
        runs: vec![run("task-152", "agent", "active", None)],
        run_streams: vec![stream("c", "task-152", ended)],
    }
}

/// A burst of run event entries keeps one runs read in flight: the
/// entries that come meanwhile read the runs once more after its answer.
#[test]
fn a_burst_of_run_events_reads_the_runs_once_more_after_the_answer() {
    let (mut a, _) = with_runs();
    let sent: Vec<u64> = [run_event("8"), run_event("9"), run_event("10")]
        .into_iter()
        .flat_map(|m| runs_reads(work(a.update(m))))
        .collect();
    assert_eq!(sent, vec![3]);
    assert_eq!(
        work(a.update(Msg::Runs(1, 3, Ok(Some(one_run("")))))),
        vec![Effect::LoadRuns {
            id: "151".into(),
            generation: 1,
            request: 4
        }]
    );
    assert_eq!(
        runs_reads(work(a.update(Msg::Runs(
            1,
            4,
            Ok(Some(one_run("run_finished")))
        )))),
        Vec::<u64>::new()
    );
    let t = a.task.as_ref().unwrap();
    assert!(!t.runs.rows[0].live(), "the last read's answer is shown");
    assert_eq!(runs_reads(work(a.update(run_event("11")))), vec![5]);
}

/// A failed or empty runs read ends the one in flight all the same, and
/// reads again when a run event came meanwhile.
#[test]
fn a_failed_runs_read_lets_the_next_go() {
    let (mut a, _) = with_runs();
    assert_eq!(runs_reads(work(a.update(run_event("8")))), vec![3]);
    let failed = Err(crate::api::ApiError::Transport("x".into()));
    assert_eq!(
        runs_reads(work(a.update(Msg::Runs(1, 3, failed)))),
        Vec::<u64>::new()
    );
    assert_eq!(runs_reads(work(a.update(run_event("9")))), vec![4]);
    assert_eq!(
        runs_reads(work(a.update(run_event("10")))),
        Vec::<u64>::new()
    );
    assert_eq!(
        runs_reads(work(a.update(Msg::Runs(1, 4, Ok(None))))),
        vec![5]
    );
    assert_eq!(
        runs_reads(work(a.update(run_event("11")))),
        Vec::<u64>::new()
    );
    let failed = Err(crate::api::ApiError::Transport("x".into()));
    assert_eq!(
        runs_reads(work(a.update(Msg::Runs(1, 5, failed)))),
        vec![6],
        "a failed read with a run event pending reads the runs once more"
    );
}

#[test]
fn the_run_panes_keys_fold_expand_and_go_to_the_start() {
    let (mut a, _) = with_runs();
    a.update(Msg::RunEvents {
        generation: 1,
        uid: "b".into(),
        request: 2,
        result: Ok(raw_page(1..=3, false)),
    });
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Char('o'));
    assert!(output(&a).unfolded);
    press(&mut a, KeyCode::Char('f'));
    assert!(a.task.as_ref().unwrap().expanded);
    press(&mut a, KeyCode::Tab);
    assert_eq!(
        a.task.as_ref().unwrap().focus,
        Focus::Run,
        "expanded: one pane"
    );
    assert_eq!(work(press(&mut a, KeyCode::Esc)), vec![]);
    assert!(!a.task.as_ref().unwrap().expanded, "Esc shrinks it first");
    assert_eq!(a.screen, Screen::Task);
    a.task.as_mut().unwrap().output.as_mut().unwrap().follow = true;
    press(&mut a, KeyCode::Char('g'));
    assert!(!output(&a).follow);
    assert_eq!(output(&a).top, None);
}

#[test]
fn slash_searches_the_output_and_n_moves_among_the_matches() {
    let (mut a, _) = with_runs();
    a.update(Msg::RunEvents {
        generation: 1,
        uid: "b".into(),
        request: 2,
        result: Ok(raw_page(1..=12, false)),
    });
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Char('/'));
    assert!(a.searching());
    typed(&mut a, "1x");
    press(&mut a, KeyCode::Backspace);
    assert_eq!(a.task.as_ref().unwrap().search.as_deref(), Some("1"));
    assert!(!a.composing());
    press(&mut a, KeyCode::Enter);
    assert!(!a.searching());
    assert_eq!(
        told(&a),
        Some((Level::Info, "4 matching events held".into()))
    );
    assert_eq!(output(&a).current, Some(1));
    press(&mut a, KeyCode::Char('n'));
    assert_eq!(output(&a).current, Some(10));
    press(&mut a, KeyCode::Char('N'));
    assert_eq!(output(&a).current, Some(1));
    notice_timer(&mut a);
    press(&mut a, KeyCode::Char('/'));
    typed(&mut a, "zz");
    press(&mut a, KeyCode::Enter);
    assert_eq!(told(&a), Some((Level::Info, "no match of “zz”".into())));
    notice_timer(&mut a);
    press(&mut a, KeyCode::Char('n'));
    assert_eq!(told(&a), Some((Level::Info, "no match".into())));
    press(&mut a, KeyCode::Char('/'));
    typed(&mut a, "q");
    press(&mut a, KeyCode::Esc);
    assert!(!a.searching());
    assert_eq!(a.screen, Screen::Task, "Esc closes the box only");
    assert_eq!(output(&a).query.as_deref(), Some("zz"));
}

#[test]
fn a_streamed_event_of_the_run_shown_reaches_it() {
    let (mut a, _) = with_runs();
    a.update(Msg::Stream(
        1,
        Update::Event(Event::Run(stream("c", "task-152", ""))),
    ));
    let fx = a.update(Msg::Stream(
        1,
        Update::Event(Event::RunEvent(RunEventData {
            task_uid: "c".into(),
            pos: "4".into(),
            event: crate::fixtures::raw_event("live"),
        })),
    ));
    assert_eq!(work(fx), vec![]);
    assert_eq!(output(&a).uid, "c");
    assert_eq!(output(&a).items().next().unwrap().line.text, "live");
}
