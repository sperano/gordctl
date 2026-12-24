use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::{Inbox, TaskTag};
use crate::app::{Effect, Msg};
use crate::fixtures::{app, summary};

fn task(id: &str, title: &str, project: &str, status: &str, agent: Option<&str>) -> TaskSummary {
    let mut t = summary(id, title);
    t.project = project.into();
    t.status = status.into();
    t.agent = agent.map(str::to_owned);
    t
}

fn tagged(mut t: TaskSummary, tags: &[&str]) -> TaskSummary {
    t.tags = tags
        .iter()
        .map(|n| TaskTag {
            name: (*n).to_owned(),
            color: String::new(),
        })
        .collect();
    t
}

fn keeps(line: &str, t: &TaskSummary) -> bool {
    Filter::parse(line).matches(t)
}

#[test]
fn parse_sorts_terms_by_their_prefix_lowercased() {
    let f = Filter::parse("Fix  +Gordon @claude-opus #UI status:Waiting-On-You board");
    assert_eq!(
        f,
        Filter {
            words: vec!["fix".into(), "board".into()],
            projects: vec!["gordon".into()],
            agents: vec!["claude-opus".into()],
            tags: vec!["ui".into()],
            statuses: vec!["waiting_on_you".into()],
        }
    );
}

#[test]
fn a_bare_prefix_is_no_term() {
    let f = Filter::parse("+ @ # status:");
    assert_eq!(f, Filter::default());
    assert!(f.is_empty());
    assert!(!Filter::parse("x").is_empty());
}

#[test]
fn words_match_in_the_title_or_as_the_id() {
    let t = task("151", "Rust TUI client", "gordon", "RUNNING", None);
    assert!(keeps("tui", &t));
    assert!(keeps("RUST client", &t), "every word, any case");
    assert!(!keeps("rust web", &t), "a word missing");
    assert!(keeps("151", &t));
    assert!(!keeps("15", &t), "a part of the id is not the id");
}

#[test]
fn each_field_keeps_its_values_and_the_fields_all_match() {
    let t = tagged(
        task("1", "a", "gordon", "WAITING_ON_YOU", Some("claude-opus")),
        &["ui"],
    );
    assert!(keeps("+GORDON", &t));
    assert!(keeps("+puckdb +gordon", &t), "any of a field's values");
    assert!(!keeps("+gordo", &t), "a project is named whole");
    assert!(keeps("@claude-opus", &t));
    assert!(!keeps("@codex", &t));
    assert!(keeps("#UI", &t));
    assert!(!keeps("#web", &t));
    assert!(keeps("status:waiting_on_you", &t));
    assert!(keeps("status:waiting-on-you", &t));
    assert!(!keeps("status:review", &t));
    assert!(keeps(
        "+gordon @claude-opus #ui status:waiting_on_you a",
        &t
    ));
    assert!(!keeps("+gordon @codex", &t), "every field must match");
}

#[test]
fn an_agent_term_leaves_out_a_task_without_agent() {
    let t = task("1", "a", "gordon", "BACKLOG", None);
    assert!(!keeps("@claude-opus", &t));
}

fn loaded() -> Vec<Row> {
    vec![
        Row::Header("Waiting on you".into(), 9),
        Row::Task(task("1", "fix board", "gordon", "WAITING_ON_YOU", None)),
        Row::Task(task("2", "fix inbox", "puckdb", "WAITING_ON_YOU", None)),
        Row::Header("In review".into(), 4),
        Row::Task(task("3", "docs", "gordon", "REVIEW", None)),
    ]
}

#[test]
fn no_filter_shows_every_row_with_its_totals() {
    let mut f = ListFilter::default();
    let mut shown = Rows::default();
    f.load(loaded(), &mut shown);
    assert_eq!(shown.rows, loaded());
    assert!(!f.active());
    assert_eq!(f.loaded(), 3);
}

#[test]
fn a_filter_counts_the_tasks_kept_and_drops_an_emptied_section() {
    let mut f = ListFilter::default();
    let mut shown = Rows::default();
    f.load(loaded(), &mut shown);
    f.set("+gordon fix".into(), &mut shown);
    assert!(f.active());
    assert_eq!(
        shown.rows,
        vec![
            Row::Header("Waiting on you".into(), 1),
            Row::Task(task("1", "fix board", "gordon", "WAITING_ON_YOU", None)),
        ]
    );
    f.set("+gordon".into(), &mut shown);
    let headers: Vec<&Row> = shown
        .rows
        .iter()
        .filter(|r| matches!(r, Row::Header(..)))
        .collect();
    assert_eq!(
        headers,
        vec![
            &Row::Header("Waiting on you".into(), 1),
            &Row::Header("In review".into(), 1)
        ]
    );
    f.set("nothing".into(), &mut shown);
    assert!(shown.rows.is_empty());
    assert_eq!(shown.selected, None);
    assert_eq!(f.loaded(), 3, "the rows loaded stay");
}

#[test]
fn a_new_load_is_narrowed_by_the_filter_set() {
    let mut f = ListFilter::default();
    let mut shown = Rows::default();
    f.set("docs".into(), &mut shown);
    f.load(loaded(), &mut shown);
    assert_eq!(shown.task().map(|t| t.id.as_str()), Some("3"));
    f.clear_loaded();
    assert_eq!(f.loaded(), 0);
}

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

fn inbox_app() -> App {
    let mut a = app();
    a.update(Msg::Inbox(
        1,
        Ok(Inbox {
            waiting_on_you: vec![
                task("1", "fix board", "gordon", "WAITING_ON_YOU", None),
                task("2", "quit early", "puckdb", "WAITING_ON_YOU", None),
            ],
            awaiting_approval: vec![],
            ready_to_merge: vec![],
            review: vec![],
        }),
    ));
    a
}

fn ids(rows: &Rows) -> Vec<&str> {
    rows.rows
        .iter()
        .filter_map(|r| match r {
            Row::Task(t) => Some(t.id.as_str()),
            Row::Header(..) => None,
        })
        .collect()
}

#[test]
fn f_edits_the_filter_which_narrows_as_typed_and_takes_every_character() {
    let mut a = inbox_app();
    press(&mut a, KeyCode::Char('f'));
    assert!(a.filtering());
    assert_eq!(press(&mut a, KeyCode::Char('q')), vec![]);
    assert!(!a.quit, "q is typed into the filter");
    typed(&mut a, "uit2");
    assert_eq!(a.inbox_filter.line, "quit2");
    assert_eq!(ids(&a.inbox), Vec::<&str>::new());
    press(&mut a, KeyCode::Backspace);
    assert_eq!(ids(&a.inbox), vec!["2"]);
    assert_eq!(a.screen, Screen::Inbox, "2 was typed, not the board's key");
    press(&mut a, KeyCode::Enter);
    assert!(!a.filtering());
    assert_eq!(a.inbox_filter.line, "quit");
    assert_eq!(ids(&a.inbox), vec!["2"], "Enter keeps the filter");
}

#[test]
fn esc_puts_back_the_line_the_edit_started_from() {
    let mut a = inbox_app();
    press(&mut a, KeyCode::Char('f'));
    typed(&mut a, "+gordon");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Char('f'));
    typed(&mut a, " zzz");
    assert!(ids(&a.inbox).is_empty());
    press(&mut a, KeyCode::Esc);
    assert!(!a.filtering());
    assert_eq!(a.inbox_filter.line, "+gordon");
    assert_eq!(ids(&a.inbox), vec!["1"]);
}

#[test]
fn shift_f_clears_the_filter() {
    let mut a = inbox_app();
    press(&mut a, KeyCode::Char('f'));
    typed(&mut a, "+gordon");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Char('F'));
    assert_eq!(a.inbox_filter.line, "");
    assert!(!a.inbox_filter.active());
    assert_eq!(ids(&a.inbox), vec!["1", "2"]);
}

#[test]
fn the_inbox_and_the_board_keep_filters_of_their_own_across_reads() {
    let mut a = inbox_app();
    press(&mut a, KeyCode::Char('f'));
    typed(&mut a, "board");
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Char('2'));
    assert_eq!(a.board.filter.line, "", "the board's own filter");
    let fx = press(&mut a, KeyCode::Char('1'));
    let n = match fx.as_slice() {
        [Effect::LoadInbox(n)] => *n,
        other => panic!("{other:?}"),
    };
    a.update(Msg::Inbox(
        n,
        Ok(Inbox {
            waiting_on_you: vec![
                task("1", "fix board", "gordon", "WAITING_ON_YOU", None),
                task("5", "board again", "gordon", "WAITING_ON_YOU", None),
                task("6", "other", "gordon", "WAITING_ON_YOU", None),
            ],
            awaiting_approval: vec![],
            ready_to_merge: vec![],
            review: vec![],
        }),
    ));
    assert_eq!(ids(&a.inbox), vec!["1", "5"], "a new read is narrowed");
}

#[test]
fn a_board_project_switch_forgets_the_rows_but_keeps_the_filter() {
    let mut a = app();
    press(&mut a, KeyCode::Char('2'));
    a.board.filter.set("x".into(), &mut a.board.rows);
    a.board
        .filter
        .load(loaded(), &mut crate::app::rows::Rows::default());
    let n = a.project_list_read;
    a.update(Msg::Projects(
        n,
        Ok(vec![crate::fixtures::project("gordon", false, false)]),
    ));
    press(&mut a, KeyCode::Char(']'));
    assert_eq!(a.board.filter.loaded(), 0);
    assert_eq!(a.board.filter.line, "x");
}

#[test]
fn the_chats_screen_has_no_filter() {
    let mut a = app();
    press(&mut a, KeyCode::Char('3'));
    press(&mut a, KeyCode::Char('f'));
    assert!(!a.filtering());
    assert!(a.shown_filter().is_none());
}

#[test]
fn the_filter_lines_help_names_the_syntax_parsed() {
    assert!(
        crate::app::keymap::FILTER.title.contains(SYNTAX),
        "{}",
        crate::app::keymap::FILTER.title
    );
    let f = Filter::parse(SYNTAX);
    assert!(
        [&f.words, &f.projects, &f.agents, &f.tags, &f.statuses]
            .iter()
            .all(|v| v.len() == 1),
        "{f:?}"
    );
}
