use ratatui::Terminal;
use ratatui::backend::TestBackend;
use serde_json::json;

use super::*;
use crate::api::model::{RunEventData, RunStream, TaskRuns};
use crate::fixtures::{end, run, stream, task};
use crate::stream::Event;

const WIDTH: u16 = 80;
const HEIGHT: u16 = 8;

/// The rows the task page t draws, trailing blanks trimmed.
fn rows(t: &TaskView, f: impl Fn(&mut Frame, Rect, &TaskView)) -> Vec<String> {
    let mut term = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    term.draw(|frame| f(frame, frame.area(), t)).unwrap();
    let buf = term.backend().buffer();
    (0..HEIGHT)
        .map(|y| {
            (0..WIDTH)
                .map(|x| buf[(x, y)].symbol())
                .collect::<String>()
                .trim_end()
                .to_string()
        })
        .collect()
}

fn page() -> TaskView {
    let mut t = TaskView::new("151".into(), 1);
    t.loaded(task("151", &["ASK"], vec![]), false);
    t
}

fn live(t: &mut TaskView, h: RunStream) {
    let uid = h.task_uid.clone();
    t.apply(Event::Run(h));
    let result = json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": "a\nb"}});
    t.apply(Event::RunEvent(RunEventData {
        task_uid: uid,
        pos: "1".into(),
        event: result,
    }));
}

#[test]
fn the_pane_names_the_run_its_state_and_folds_tools() {
    let mut t = page();
    live(&mut t, stream("u", "task-151", ""));
    let got = rows(&t, draw);
    assert!(
        got[0].starts_with("┌ Run task-151 · live · following ──"),
        "{}",
        got[0]
    );
    assert_eq!(got[1], format!("{:<79}│", "│◂ ok: a [+2 lines]"));
    t.output.as_mut().unwrap().toggle_fold();
    t.focus = Focus::Run;
    let got = rows(&t, draw);
    assert!(got[0].contains(" · tools unfolded "), "{}", got[0]);
    assert_eq!(
        got[1..4],
        ["│◂ ok: a", "│  a", "│  b"].map(|r| format!("{r:<79}│"))
    );
}

#[test]
fn the_title_tells_the_search_a_read_and_the_other_runs() {
    let mut t = page();
    live(&mut t, stream("u", "task-151", ""));
    t.apply(Event::Run(stream("v", "task-152", "run_finished")));
    let o = t.output.as_mut().unwrap();
    o.search("ok");
    let got = rows(&t, draw);
    assert!(
        got[0].starts_with("┌ Run task-151 · live · scrolled · /ok 1/1 · 2 runs (R) "),
        "{}",
        got[0]
    );
    assert!(
        got[1].contains("◂ ok: a"),
        "the match shown at the top: {got:#?}"
    );
    t.runs.choose("v".into());
    t.sync_output();
    let got = rows(&t, draw);
    assert!(got[0].contains("run finished · scrolled ·"), "{}", got[0]);
    assert_eq!(got[1], format!("{:<79}│", "│Reading the run's output…"));
    let o = t.output.as_mut().unwrap();
    let r = o.want().unwrap();
    o.requested(1, r);
    assert!(rows(&t, draw)[0].contains(" · reading… "));
    let o = t.output.as_mut().unwrap();
    o.answered(1, Err("x".into()));
    assert!(rows(&t, draw)[0].contains(" · not read (r retries) "));
}

#[test]
fn an_empty_output_and_a_run_without_one_say_so() {
    let mut t = page();
    t.apply(Event::Run(stream("u", "task-151", "")));
    assert_eq!(rows(&t, draw)[1], format!("{:<79}│", "│No output yet."));
    let mut none = page();
    none.runs_read(
        1,
        TaskRuns {
            runs: vec![run("old", "agent", "finished", Some(end("Succeeded")))],
            run_streams: vec![],
        },
    );
    let got = rows(&none, draw);
    assert!(got[0].starts_with("┌ Runs "), "{}", got[0]);
    assert_eq!(
        got[1],
        format!("{:<79}│", "│Gordon holds no output of this run.")
    );
}

#[test]
fn the_search_box_shows_its_text() {
    let t = page();
    let got = rows(&t, |f, a, _| search_box(f, a, "needle"));
    assert!(
        got[0].contains(" search the output held (Enter) "),
        "{}",
        got[0]
    );
    assert!(got[1].starts_with("│/needle▏"));
}
