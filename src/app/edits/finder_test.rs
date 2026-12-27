use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::super::testing::{choose, menu_of, press, related, typed, update};
use super::super::{EditsEffect, EditsMsg, KINDS};
use super::*;
use crate::api::settings::Settings;
use crate::app::Msg;
use crate::fixtures::{settings_read, summary};

/// Task 151's page with the finder of a relation of kind open, its
/// relations those of s.
fn finder_of(s: Settings, kind: &str) -> App {
    let mut a = menu_of(s);
    assert_eq!(choose(&mut a, "Add a relation"), []);
    assert_eq!(choose(&mut a, kind), []);
    a
}

fn finder(a: &App) -> &Finder {
    match &a.modal {
        Some(Modal::Finder(f)) => f,
        other => panic!("{other:?}"),
    }
}

fn finder_mut(a: &mut App) -> &mut Finder {
    match &mut a.modal {
        Some(Modal::Finder(f)) => f,
        other => panic!("{other:?}"),
    }
}

/// The edit of the timer in fx.
fn timer(fx: &[Effect]) -> u64 {
    match fx {
        [Effect::Edits(EditsEffect::FindTimer { edit, after })] => {
            assert_eq!(*after, SEARCH_DEBOUNCE);
            *edit
        }
        other => panic!("{other:?}"),
    }
}

/// Types s, fires its pause and answers its read with tasks.
fn found(a: &mut App, s: &str, tasks: Vec<TaskSummary>) {
    let edit = timer(&typed(a, s)[s.len() - 1..]);
    let fx = update(a, Msg::Edits(EditsMsg::FindTimer(edit)));
    assert_eq!(
        fx,
        [Effect::Edits(EditsEffect::Find {
            query: s.trim().into(),
            edit
        })]
    );
    update(a, Msg::Edits(EditsMsg::Found(edit, Ok((tasks, false)))));
}

fn relation(kind: Kind, other: &str) -> Vec<Effect> {
    vec![Effect::Command {
        id: "151".into(),
        key: "key-1".into(),
        command: kind.command(other, false),
    }]
}

#[test]
fn typing_reads_the_line_once_it_pauses_and_lists_what_is_found_but_the_task() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    found(
        &mut a,
        "tui",
        vec![summary("151", "Rust TUI"), summary("12", "TUI keys")],
    );
    let f = finder(&a);
    assert_eq!(f.found, [summary("12", "TUI keys")]);
    assert!(!f.searching);
    assert_eq!(press(&mut a, KeyCode::Enter), relation(Kind::Related, "12"));
    assert_eq!(a.modal, None);
}

#[test]
fn an_older_edits_pause_or_answer_is_dropped() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    let first = timer(&typed(&mut a, "a"));
    let second = timer(&typed(&mut a, "b"));
    assert_eq!(update(&mut a, Msg::Edits(EditsMsg::FindTimer(first))), []);
    let old = Ok((vec![summary("12", "old")], false));
    update(&mut a, Msg::Edits(EditsMsg::Found(first, old)));
    assert!(finder(&a).found.is_empty());
    assert!(finder(&a).searching, "the newer read is still due");
    let fx = update(&mut a, Msg::Edits(EditsMsg::FindTimer(second)));
    assert_eq!(
        fx,
        [Effect::Edits(EditsEffect::Find {
            query: "ab".into(),
            edit: second
        })]
    );
}

#[test]
fn a_changed_line_drops_the_tasks_found_for_the_line_before() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    found(
        &mut a,
        "tui",
        vec![summary("12", "TUI"), summary("13", "TUI")],
    );
    press(&mut a, KeyCode::Down);
    finder_mut(&mut a).cut = true;
    let fx = typed(&mut a, "x");
    assert_eq!(fx.len(), 1, "the new line is read once it pauses");
    let f = finder(&a);
    assert_eq!(
        (f.found.len(), f.cursor, f.moved, f.cut),
        (0, 0, false, false)
    );
    assert_eq!(press(&mut a, KeyCode::Enter), [], "no stale row is related");
}

#[test]
fn a_failed_search_drops_the_tasks_found_before() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    found(&mut a, "tui", vec![summary("12", "TUI")]);
    let edit = timer(&typed(&mut a, "x"));
    update(&mut a, Msg::Edits(EditsMsg::FindTimer(edit)));
    // The rows of the line before are put back, as if the edit had kept them.
    finder_mut(&mut a).found = vec![summary("12", "TUI")];
    finder_mut(&mut a).cut = true;
    let e = crate::api::ApiError::Transport("down".into());
    update(&mut a, Msg::Edits(EditsMsg::Found(edit, Err(e))));
    let f = finder(&a);
    assert_eq!((f.found.len(), f.cut), (0, false));
    assert_eq!(press(&mut a, KeyCode::Enter), []);
}

#[test]
fn an_answer_says_whether_gordon_found_more() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    let edit = timer(&typed(&mut a, "t"));
    update(&mut a, Msg::Edits(EditsMsg::FindTimer(edit)));
    let more = Ok((vec![summary("12", "t")], true));
    update(&mut a, Msg::Edits(EditsMsg::Found(edit, more)));
    assert!(finder(&a).cut);
    let edit = timer(&typed(&mut a, "u"));
    update(&mut a, Msg::Edits(EditsMsg::FindTimer(edit)));
    finder_mut(&mut a).cut = true;
    let all = Ok((vec![summary("12", "tu")], false));
    update(&mut a, Msg::Edits(EditsMsg::Found(edit, all)));
    assert!(!finder(&a).cut, "a full answer clears it");
}

#[test]
fn a_line_that_is_a_task_id_relates_that_task_unless_one_found_was_chosen() {
    let mut a = finder_of(settings_read("BACKLOG"), "blocked by");
    found(&mut a, "#12", vec![summary("40", "issue 12")]);
    assert_eq!(finder(&a).chosen().as_deref(), Some("12"));
    press(&mut a, KeyCode::Down);
    assert_eq!(
        finder(&a).chosen().as_deref(),
        Some("40"),
        "chosen with the arrows"
    );
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        relation(Kind::BlockedBy, "40")
    );

    let mut b = finder_of(settings_read("BACKLOG"), "parent");
    typed(&mut b, "7");
    assert_eq!(
        press(&mut b, KeyCode::Enter),
        relation(Kind::Parent, "7"),
        "before any answer"
    );
}

#[test]
fn a_relation_the_client_refuses_keeps_the_finder_with_the_reason() {
    let mut s = settings_read("BACKLOG");
    s.task.relations.blocking = vec![related("12")];
    let mut a = finder_of(s, "blocked by");
    typed(&mut a, "12");
    assert_eq!(press(&mut a, KeyCode::Enter), []);
    assert_eq!(
        finder(&a).error.as_deref(),
        Some(
            "#12 is blocked by this task: it cannot also be blocking this task; remove that relation first"
        )
    );
    assert!(a.outbox.is_empty());
    let fx = press(&mut a, KeyCode::Backspace);
    assert_eq!(finder(&a).error, None, "an edit clears it");
    assert_eq!(fx.len(), 1);
    typed(&mut a, "51");
    assert_eq!(finder(&a).input.text(), "151");
    assert_eq!(press(&mut a, KeyCode::Enter), []);
    assert_eq!(
        finder(&a).error.as_deref(),
        Some("a task cannot relate to itself")
    );
}

#[test]
fn enter_with_nothing_typed_or_found_sends_nothing_and_esc_closes() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    assert_eq!(press(&mut a, KeyCode::Enter), []);
    assert!(matches!(a.modal, Some(Modal::Finder(_))));
    found(&mut a, "words", vec![]);
    assert_eq!(press(&mut a, KeyCode::Enter), []);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.modal, None);
}

#[test]
fn a_blank_line_finds_nothing_unread() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    found(&mut a, "x", vec![summary("12", "x")]);
    let fx = press(&mut a, KeyCode::Backspace);
    assert_eq!(fx, []);
    let f = finder(&a);
    assert!(f.found.is_empty() && !f.searching);
    assert_eq!(typed(&mut a, " "), [], "whitespace only");
}

#[test]
fn a_failed_search_says_so_in_the_finder() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    let edit = timer(&typed(&mut a, "x"));
    update(&mut a, Msg::Edits(EditsMsg::FindTimer(edit)));
    let e = crate::api::ApiError::Transport("connection refused".into());
    update(&mut a, Msg::Edits(EditsMsg::Found(edit, Err(e))));
    let f = finder(&a);
    assert!(!f.searching);
    assert_eq!(
        f.error.as_deref(),
        Some("cannot search: cannot reach Gordon: connection refused")
    );
}

#[test]
fn the_arrows_move_among_the_tasks_found_and_stop_at_either_end() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    found(&mut a, "t", vec![summary("1", "t"), summary("2", "t")]);
    let ctrl_n = KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL);
    a.key(ctrl_n);
    a.key(ctrl_n);
    assert_eq!(finder(&a).cursor, 1);
    press(&mut a, KeyCode::Up);
    press(&mut a, KeyCode::Up);
    assert_eq!(finder(&a).cursor, 0);
    assert!(finder(&a).moved);
}

#[test]
fn a_line_past_gordons_search_bound_is_refused_typed_or_pasted() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    let long = "x".repeat(MAX_SEARCH_BYTES);
    assert_eq!(a.paste(&long).len(), 1);
    assert_eq!(typed(&mut a, "y"), []);
    assert_eq!(finder(&a).input.text(), long);
    assert_eq!(
        finder(&a).error,
        Some(format!("a search is at most {MAX_SEARCH_BYTES} bytes"))
    );
    assert_eq!(a.paste("z"), []);
    assert_eq!(finder(&a).input.text(), long);
}

#[test]
fn a_paste_takes_its_newlines_as_spaces() {
    let mut a = finder_of(settings_read("BACKLOG"), "related");
    let fx = a.paste("rust\ntui");
    assert_eq!(finder(&a).input.text(), "rust tui");
    assert_eq!(fx.len(), 1);
}

#[test]
fn the_finder_starts_empty_with_its_kind() {
    for kind in KINDS {
        let f = Finder::new(
            Target {
                id: "151".into(),
                label: "#151".into(),
            },
            kind,
            EditRelations::default(),
            1,
        );
        assert_eq!((f.kind, f.input.text(), f.chosen()), (kind, "", None));
    }
}
