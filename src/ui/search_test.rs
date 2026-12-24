use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::*;
use crate::app::rows::{Row, Rows};
use crate::app::search::Read;
use crate::fixtures::summary;

const WIDTH: u16 = 100;
const HEIGHT: u16 = 12;

/// The rows s draws, trailing blanks trimmed.
fn shown(s: &SearchView) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(WIDTH, HEIGHT)).unwrap();
    t.draw(|f| draw(f, f.area(), s)).unwrap();
    let buf = t.backend().buffer();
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

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

fn view(query: &str, ids: &[&str]) -> SearchView {
    let mut rows = Rows::default();
    rows.replace(
        ids.iter()
            .map(|id| Row::Task(summary(id, "Rust TUI")))
            .collect(),
    );
    let mut s = SearchView::default();
    s.query = query.into();
    s.rows = rows;
    s.found_for = Some(query.into());
    s
}

#[test]
fn the_query_shows_with_its_cursor_and_the_tasks_found_under_it() {
    let got = shown(&view("rust", &["11", "12"]));
    assert!(has(&got, "│› rust▏"), "{got:#?}");
    assert!(has(&got, "Search every project"), "{got:#?}");
    assert!(has(&got, " 2 tasks found "), "{got:#?}");
    assert!(has(&got, "#11    gordon         Rust TUI"), "{got:#?}");
}

#[test]
fn one_task_found_is_singular() {
    assert!(has(&shown(&view("rust", &["11"])), " 1 task found "));
}

#[test]
fn a_read_under_way_says_so_and_no_answer_yet_says_nothing_found() {
    let mut s = view("rust", &[]);
    s.read = Read::Due;
    let got = shown(&s);
    assert!(has(&got, " Searching… "), "{got:#?}");
    assert!(!has(&got, "No task matches."), "{got:#?}");
    let got = shown(&SearchView::default());
    assert!(has(&got, " Found "), "{got:#?}");
    assert!(!has(&got, "No task matches."), "{got:#?}");
}

#[test]
fn an_answer_with_no_task_says_so() {
    assert!(has(&shown(&view("zzz", &[])), "No task matches."));
}

#[test]
fn a_cut_answer_names_the_limit_and_a_task_id_what_enter_opens() {
    let mut s = view("12", &["12"]);
    s.cut = true;
    let got = shown(&s);
    assert!(
        has(&got, " The first 50 tasks found · Enter opens #12 "),
        "{got:#?}"
    );
    s.moved = true;
    assert!(!has(&shown(&s), "Enter opens"));
}

#[test]
fn a_query_not_answered_yet_does_not_say_nothing_matches() {
    let mut s = view("rust", &[]);
    s.query = "rusty".into();
    let got = shown(&s);
    assert!(!has(&got, "No task matches."), "{got:#?}");
    s.query = " rust ".into();
    assert!(
        has(&shown(&s), "No task matches."),
        "the same query, trimmed"
    );
}
