use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::{Effect, Screen};
use crate::fixtures::app;

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

#[test]
fn question_mark_opens_the_help_which_scrolls_and_closes() {
    for close in [KeyCode::Esc, KeyCode::Char('?'), KeyCode::Char('q')] {
        let mut a = app();
        press(&mut a, KeyCode::Char('?'));
        a.help.as_ref().unwrap().max.set(1);
        press(&mut a, KeyCode::Char('j'));
        press(&mut a, KeyCode::Down);
        assert_eq!(a.help.as_ref().unwrap().scroll, 1, "stops at its max");
        press(&mut a, KeyCode::Up);
        press(&mut a, KeyCode::Char('k'));
        assert_eq!(a.help.as_ref().unwrap().scroll, 0);
        assert!(
            press(&mut a, KeyCode::Char('2')).is_empty(),
            "help takes the keys"
        );
        press(&mut a, close);
        assert_eq!((a.help.is_none(), a.quit), (true, false), "{close:?}");
        assert_eq!(a.screen, Screen::Inbox);
    }
}

#[test]
fn ctrl_c_quits_from_the_help_and_from_a_dialog() {
    let mut a = app();
    press(&mut a, KeyCode::Char('?'));
    a.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(a.quit);
    let mut a = app();
    a.screen = Screen::Board;
    press(&mut a, KeyCode::Char('p'));
    a.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(a.quit);
}

fn on_board(projects: &[&str], shown: Option<&str>) -> App {
    let mut a = app();
    a.screen = Screen::Board;
    a.board.projects = crate::fixtures::projects(projects);
    a.board.project = shown.map(str::to_owned);
    a
}

fn picked(a: &App) -> &Picker {
    match &a.modal {
        Some(Modal::Picker(p)) => p,
        other => panic!("{other:?}"),
    }
}

#[test]
fn p_picks_the_boards_project_by_filtering() {
    let mut a = on_board(&["gordon", "puckdb"], Some("puckdb"));
    press(&mut a, KeyCode::Char('p'));
    let p = picked(&a);
    assert_eq!(
        (p.items.clone(), p.highlighted(), p.multi),
        (
            vec!["every project".into(), "gordon".into(), "puckdb".into()],
            Some(2),
            false
        )
    );
    typed(&mut a, "gq");
    press(&mut a, KeyCode::Backspace);
    assert_eq!(picked(&a).filter, "g");
    assert!(!a.quit && a.screen == Screen::Board, "q filtered");
    let fx = press(&mut a, KeyCode::Enter);
    assert_eq!(
        fx,
        vec![
            Effect::LoadBoard(Some("gordon".into()), 2),
            Effect::SaveProject(Some("gordon".into()))
        ]
    );
    assert_eq!(
        (a.modal.is_none(), a.board.project.as_deref()),
        (true, Some("gordon"))
    );
}

#[test]
fn picking_every_project_shows_every_projects_board() {
    let mut a = on_board(&["gordon"], Some("gordon"));
    press(&mut a, KeyCode::Char('p'));
    press(&mut a, KeyCode::Up);
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        vec![Effect::LoadBoard(None, 2), Effect::SaveProject(None)]
    );
    assert_eq!(a.board.project, None);
}

#[test]
fn a_picker_with_no_match_chooses_nothing_and_esc_cancels() {
    let mut a = on_board(&["gordon"], None);
    press(&mut a, KeyCode::Char('p'));
    typed(&mut a, "zz");
    assert!(press(&mut a, KeyCode::Enter).is_empty());
    assert!(a.modal.is_some(), "still open");
    assert!(press(&mut a, KeyCode::Esc).is_empty());
    assert_eq!((a.modal.is_none(), a.board.project.clone()), (true, None));
}

#[test]
fn a_picker_moves_with_the_arrows_and_ctrl_n_p_and_types_altgr() {
    let mut a = on_board(&["a", "b", "c"], None);
    press(&mut a, KeyCode::Char('p'));
    press(&mut a, KeyCode::Down);
    a.key(KeyEvent::new(KeyCode::Char('n'), KeyModifiers::CONTROL));
    a.key(KeyEvent::new(KeyCode::Char('p'), KeyModifiers::CONTROL));
    assert_eq!(picked(&a).highlighted(), Some(1));
    a.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::ALT));
    a.key(KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    ));
    assert_eq!(picked(&a).filter, "@");
}

#[test]
fn tab_marks_in_a_picker_of_several_and_does_nothing_in_one_of_one() {
    let mut a = on_board(&["a", "b"], None);
    press(&mut a, KeyCode::Char('p'));
    press(&mut a, KeyCode::Tab);
    assert!(picked(&a).marked.is_empty());
    let Some(Modal::Picker(p)) = a.modal.as_mut() else {
        unreachable!()
    };
    p.multi = true;
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Tab);
    assert_eq!(picked(&a).chosen(), vec![1]);
}

#[test]
fn p_on_the_inbox_opens_nothing() {
    let mut a = app();
    press(&mut a, KeyCode::Char('p'));
    assert_eq!(a.modal, None);
}
