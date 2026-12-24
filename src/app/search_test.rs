use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::Msg;
use crate::fixtures::{app, on_task, summary, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

/// Types s, answering the edit of its last character.
fn typed(a: &mut App, s: &str) -> u64 {
    let mut edit = 0;
    for c in s.chars() {
        match press(a, KeyCode::Char(c)).as_slice() {
            [Effect::SearchTimer { edit: e, after }] => {
                assert_eq!(*after, SEARCH_DEBOUNCE);
                edit = *e;
            }
            other => panic!("typing {c:?}: {other:?}"),
        }
    }
    edit
}

fn searching() -> App {
    let mut a = app();
    assert_eq!(press(&mut a, KeyCode::Char('/')), vec![]);
    a
}

fn found(ids: &[&str]) -> (Vec<TaskSummary>, bool) {
    (ids.iter().map(|id| summary(id, "t")).collect(), false)
}

fn shown(a: &App) -> Vec<&str> {
    a.search
        .rows
        .rows
        .iter()
        .filter_map(|r| match r {
            Row::Task(t) => Some(t.id.as_str()),
            Row::Header(..) => None,
        })
        .collect()
}

#[test]
fn slash_opens_an_empty_search_that_goes_back_to_the_list() {
    let mut a = app();
    press(&mut a, KeyCode::Char('2'));
    press(&mut a, KeyCode::Char('/'));
    assert_eq!(a.screen, Screen::Search);
    assert_eq!(a.search.back, Some(Screen::Board));
    assert_eq!(a.search.query, "");
    let fx = press(&mut a, KeyCode::Esc);
    assert_eq!(a.screen, Screen::Board);
    assert!(
        matches!(
            fx.as_slice(),
            [Effect::LoadProjects(_), Effect::LoadBoard(None, _)]
        ),
        "{fx:?}"
    );
}

#[test]
fn from_a_task_page_the_search_goes_back_to_that_pages_list() {
    let mut a = on_task(&["ASK"]);
    let fx = press(&mut a, KeyCode::Char('/'));
    assert_eq!(fx, vec![Effect::StopFollow]);
    assert!(a.task.is_none());
    assert_eq!(a.search.back, Some(Screen::Inbox));
}

#[test]
fn typing_waits_for_a_pause_and_reads_only_the_newest_query() {
    let mut a = searching();
    let first = typed(&mut a, "ru");
    let last = typed(&mut a, "st ");
    assert!(last > first);
    assert!(a.search.pending());
    assert_eq!(a.update(Msg::SearchTimer(first)), vec![], "typed since");
    assert_eq!(
        a.update(Msg::SearchTimer(last)),
        vec![Effect::Search {
            query: "rust".into(),
            edit: last
        }]
    );
}

#[test]
fn a_late_answer_to_an_older_query_is_dropped() {
    let mut a = searching();
    let old = typed(&mut a, "ru");
    a.update(Msg::SearchTimer(old));
    let new = typed(&mut a, "st");
    a.update(Msg::Search(old, Ok(found(&["1"]))));
    assert!(shown(&a).is_empty());
    assert!(a.search.pending());
    a.update(Msg::Search(new, Ok(found(&["2", "3"]))));
    assert_eq!(shown(&a), vec!["2", "3"]);
    assert_eq!(a.search.found_for.as_deref(), Some("rust"));
    assert!(!a.search.pending());
    a.update(Msg::Search(old, Ok(found(&["1"]))));
    assert_eq!(
        shown(&a),
        vec!["2", "3"],
        "still dropped after the newer one"
    );
}

#[test]
fn an_answer_to_an_earlier_search_is_dropped_by_a_new_one() {
    let mut a = searching();
    let edit = typed(&mut a, "x");
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Char('/'));
    a.update(Msg::Search(edit, Ok(found(&["1"]))));
    assert!(shown(&a).is_empty());
}

#[test]
fn a_blank_query_clears_the_results_without_a_read() {
    let mut a = searching();
    let edit = typed(&mut a, "a");
    a.update(Msg::Search(edit, Ok(found(&["1"]))));
    assert_eq!(press(&mut a, KeyCode::Backspace), vec![]);
    assert!(shown(&a).is_empty());
    assert_eq!(a.search.found_for, None);
    assert!(!a.search.pending());
    a.update(Msg::Search(edit, Ok(found(&["1"]))));
    assert!(shown(&a).is_empty(), "the old query's answer is dropped");
    a.update(Msg::Search(a.search.edit, Ok(found(&["1"]))));
    assert!(
        shown(&a).is_empty(),
        "the blank query's own edit, never read, shows nothing"
    );
    assert_eq!(a.search.found_for, None);
    assert_eq!(
        press(&mut a, KeyCode::Backspace),
        vec![],
        "nothing to delete"
    );
    assert_eq!(
        press(&mut a, KeyCode::Char(' ')),
        vec![],
        "a blank is never read"
    );
    assert_eq!(a.search.query, " ");
}

#[test]
fn a_failed_search_is_told_and_keeps_the_rows() {
    let mut a = searching();
    let edit = typed(&mut a, "a");
    a.update(Msg::Search(edit, Ok(found(&["1"]))));
    let edit = typed(&mut a, "b");
    a.update(Msg::Search(edit, Err(ApiError::Unavailable("busy".into()))));
    assert_eq!(
        told(&a),
        Some((Level::Error, "Gordon is unavailable: busy".into()))
    );
    assert!(!a.search.pending());
    assert_eq!(shown(&a), vec!["1"]);
}

#[test]
fn enter_opens_the_task_chosen_and_esc_comes_back_to_the_search() {
    let mut a = searching();
    let edit = typed(&mut a, "t");
    a.update(Msg::Search(edit, Ok(found(&["1", "2"]))));
    press(&mut a, KeyCode::Down);
    let fx = press(&mut a, KeyCode::Enter);
    assert_eq!(
        fx,
        vec![
            Effect::StopFollow,
            Effect::LoadTask {
                id: "2".into(),
                generation: 1
            }
        ]
    );
    assert_eq!(a.back, Screen::Search);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.screen, Screen::Search);
    assert_eq!(a.search.query, "t");
    assert_eq!(a.search.rows.task().map(|t| t.id.as_str()), Some("2"));
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Char('/'));
    assert_eq!(a.search.query, "", "a new search starts empty");
    assert_eq!(press(&mut a, KeyCode::Enter), vec![], "nothing to open");
}

#[test]
fn a_search_opened_from_a_task_found_goes_back_to_the_first_list() {
    let mut a = app();
    press(&mut a, KeyCode::Char('3'));
    press(&mut a, KeyCode::Char('/'));
    let edit = typed(&mut a, "t");
    a.update(Msg::Search(edit, Ok(found(&["1"]))));
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Char('/'));
    assert_eq!(a.search.back, Some(Screen::Chats));
}

#[test]
fn a_task_id_opens_directly_unless_a_row_was_chosen() {
    let mut a = searching();
    typed(&mut a, "#12");
    let fx = press(&mut a, KeyCode::Enter);
    assert_eq!(
        fx,
        vec![
            Effect::StopFollow,
            Effect::LoadTask {
                id: "12".into(),
                generation: 1
            }
        ],
        "before any answer"
    );
    let mut a = searching();
    let edit = typed(&mut a, "12");
    a.update(Msg::Search(edit, Ok(found(&["12", "120"]))));
    assert_eq!(a.search.direct_id(), Some("12"));
    press(&mut a, KeyCode::Down);
    assert_eq!(a.search.direct_id(), None);
    let fx = press(&mut a, KeyCode::Enter);
    assert!(
        matches!(fx.as_slice(), [_, Effect::LoadTask { id, .. }] if id == "120"),
        "{fx:?}"
    );
}

#[test]
fn moving_without_rows_keeps_the_direct_open() {
    let mut a = searching();
    typed(&mut a, "7");
    press(&mut a, KeyCode::Down);
    assert_eq!(a.search.direct_id(), Some("7"));
}

#[test]
fn task_id_reads_a_number_with_or_without_its_hash() {
    assert_eq!(task_id(" 12 "), Some("12"));
    assert_eq!(task_id("#12"), Some("12"));
    assert_eq!(task_id("#"), None);
    assert_eq!(task_id("12a"), None);
    assert_eq!(task_id("1 2"), None);
    assert_eq!(task_id(""), None);
}

#[test]
fn every_character_is_typed_and_ctrl_c_still_quits() {
    let mut a = searching();
    typed(&mut a, "q1?r");
    assert_eq!(a.search.query, "q1?r");
    assert!(!a.quit);
    assert_eq!(a.screen, Screen::Search);
    assert_eq!(
        work(a.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL))),
        vec![]
    );
    assert_eq!(a.search.query, "q1?r", "a Ctrl chord is not text");
    a.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(a.quit);
}

#[test]
fn the_query_stops_at_gordons_bound_and_a_trailing_blank_is_kept_but_not_sent() {
    let mut a = searching();
    a.search.query = "a".repeat(MAX_SEARCH_BYTES);
    assert_eq!(press(&mut a, KeyCode::Char('b')), vec![]);
    assert_eq!(a.search.query.len(), MAX_SEARCH_BYTES);
    assert_eq!(
        told(&a),
        Some((Level::Info, "a search is at most 200 bytes".into()))
    );
    let edit = typed(&mut a, " ");
    assert_eq!(
        a.search.query.len(),
        MAX_SEARCH_BYTES + 1,
        "the blank is kept"
    );
    assert_eq!(
        a.update(Msg::SearchTimer(edit)),
        vec![Effect::Search {
            query: "a".repeat(MAX_SEARCH_BYTES),
            edit
        }],
        "the read is trimmed"
    );
}

#[test]
fn the_bound_counts_bytes_not_characters() {
    let mut a = searching();
    a.search.query = format!("{}é", "a".repeat(MAX_SEARCH_BYTES - 2));
    assert_eq!(a.search.query.chars().count(), MAX_SEARCH_BYTES - 1);
    assert_eq!(a.search.query.len(), MAX_SEARCH_BYTES);
    assert_eq!(press(&mut a, KeyCode::Char('b')), vec![], "201 bytes");
    assert_eq!(a.search.query.len(), MAX_SEARCH_BYTES);
    assert_eq!(
        told(&a),
        Some((Level::Info, "a search is at most 200 bytes".into()))
    );
}

#[test]
fn a_pause_while_on_a_task_page_reads_on_the_return() {
    let mut a = searching();
    let edit = typed(&mut a, "12");
    press(&mut a, KeyCode::Enter);
    assert_eq!(a.update(Msg::SearchTimer(edit)), vec![]);
    let fx = press(&mut a, KeyCode::Esc);
    assert_eq!(
        fx,
        vec![
            Effect::StopFollow,
            Effect::Search {
                query: "12".into(),
                edit
            }
        ]
    );
}

#[test]
fn an_answer_while_on_a_task_page_is_kept_for_the_return() {
    let mut a = searching();
    let edit = typed(&mut a, "12");
    a.update(Msg::SearchTimer(edit));
    press(&mut a, KeyCode::Enter);
    a.update(Msg::Search(edit, Ok((vec![summary("12", "t")], true))));
    assert!(a.search.cut);
    let fx = press(&mut a, KeyCode::Esc);
    assert_eq!(fx, vec![Effect::StopFollow]);
    assert_eq!(shown(&a), vec!["12"]);
}

#[test]
fn a_pause_read_on_the_return_is_not_read_again_by_its_timer() {
    let mut a = searching();
    let edit = typed(&mut a, "12");
    press(&mut a, KeyCode::Enter);
    let fx = press(&mut a, KeyCode::Esc);
    assert_eq!(
        fx,
        vec![
            Effect::StopFollow,
            Effect::Search {
                query: "12".into(),
                edit
            }
        ],
        "back before the pause ended"
    );
    assert_eq!(a.update(Msg::SearchTimer(edit)), vec![], "already read");
    let next = typed(&mut a, "3");
    assert_eq!(
        a.update(Msg::SearchTimer(next)),
        vec![Effect::Search {
            query: "123".into(),
            edit: next
        }],
        "a new edit is read"
    );
}

#[test]
fn a_read_under_way_when_the_search_is_left_is_not_sent_again_on_the_return() {
    let mut a = searching();
    let edit = typed(&mut a, "12");
    assert_eq!(a.update(Msg::SearchTimer(edit)).len(), 1);
    press(&mut a, KeyCode::Enter);
    let fx = press(&mut a, KeyCode::Esc);
    assert_eq!(fx, vec![Effect::StopFollow]);
    assert!(a.search.pending());
}
