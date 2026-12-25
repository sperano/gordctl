use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::super::notice::Level;
use super::super::{DRAFT_KEPT, Effect, Msg, Screen};
use super::*;
use crate::api::ApiError;
use crate::api::model::CommandReceipt;
use crate::fixtures::{entry, on_task, task, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

/// The open reply box's text.
fn text(a: &App) -> &str {
    a.task
        .as_ref()
        .unwrap()
        .compose
        .as_ref()
        .unwrap()
        .input
        .text()
}

/// The status line's notice: its level and text.
fn notice(a: &App) -> Option<(Level, &str)> {
    a.notice().map(|n| (n.level, n.text.as_str()))
}

/// Opens task id's page and answers its read, with an ASK mode.
fn open(a: &mut App, id: &str) {
    a.open_task(id.into());
    let g = a.task.as_ref().unwrap().generation;
    let t = task(id, &["ASK", "DO"], vec![entry("7", "comment", "hi", None)]);
    a.update(Msg::Task(g, Ok(Some((Box::new(t), false)))));
}

/// The key of the send Enter starts.
fn sent_key(a: &mut App) -> String {
    match &work(press(a, KeyCode::Enter))[..] {
        [Effect::Send { key, .. }] => key.clone(),
        other => panic!("{other:?}"),
    }
}

fn second_key() -> String {
    "key-2".into()
}

#[test]
fn a_typo_fixed_in_the_middle_is_sent_as_fixed() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "wh?");
    press(&mut a, KeyCode::Left);
    typed(&mut a, "y");
    match &work(press(&mut a, KeyCode::Enter))[..] {
        [Effect::Send { text, .. }] => assert_eq!(text, "why?"),
        other => panic!("{other:?}"),
    }
}

#[test]
fn shift_enter_types_a_newline_and_ctrl_enter_sends() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "a");
    let fx = a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::SHIFT));
    assert!(fx.is_empty());
    typed(&mut a, "b");
    assert_eq!(text(&a), "a\nb");
    let fx = work(a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::CONTROL)));
    assert!(matches!(&fx[..], [Effect::Send { text, .. }] if text == "a\nb"));
}

#[test]
fn a_pasted_newline_is_text_and_never_sends() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "[]");
    press(&mut a, KeyCode::Left);
    a.paste("one\r\ntwo\n");
    assert_eq!(text(&a), "[one\ntwo\n]");
    assert_eq!(notice(&a), None, "nothing was sent");
    assert!(!a.task.as_ref().unwrap().compose.as_ref().unwrap().sending);
}

#[test]
fn a_paste_without_an_open_box_or_while_sending_is_dropped() {
    let mut a = on_task(&["ASK"]);
    a.paste("lost");
    assert_eq!(a.task.as_ref().unwrap().compose, None);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Enter);
    a.paste("lost");
    assert_eq!(text(&a), "x");
}

#[test]
fn ctrl_g_hands_the_text_to_the_editor_and_takes_its_answer() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "draft");
    let fx = a.key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
    assert_eq!(
        fx,
        vec![Effect::Edit {
            generation: 1,
            text: "draft".into()
        }]
    );
    a.update(Msg::Edited(1, Ok("edited\r\ntext".into())));
    assert_eq!(text(&a), "edited\ntext");
    assert_eq!(notice(&a), None);
    typed(&mut a, "!");
    assert_eq!(text(&a), "edited\ntext!", "the cursor is at the end");
}

#[test]
fn an_editor_that_failed_leaves_the_text_and_says_why() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "draft");
    a.update(Msg::Edited(1, Err("vi: exit status: 1".into())));
    assert_eq!(text(&a), "draft");
    assert_eq!(
        notice(&a),
        Some((Level::Error, "editor failed, text kept: vi: exit status: 1"))
    );
}

#[test]
fn an_editor_answer_for_another_page_or_a_closed_box_is_dropped() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "draft");
    a.update(Msg::Edited(0, Ok("stale".into())));
    assert_eq!(text(&a), "draft");
    press(&mut a, KeyCode::Esc);
    a.update(Msg::Edited(1, Ok("stale".into())));
    assert_eq!(a.task.as_ref().unwrap().compose, None);
    assert_eq!(notice(&a), None);
}

#[test]
fn ctrl_g_does_nothing_while_sending() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Enter);
    let fx = a.key(KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL));
    assert!(fx.is_empty());
}

#[test]
fn esc_keeps_the_text_and_a_brings_it_back_with_its_mode() {
    let mut a = on_task(&["ASK", "DO"]);
    press(&mut a, KeyCode::Char('a'));
    press(&mut a, KeyCode::Tab);
    typed(&mut a, "later");
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.task.as_ref().unwrap().compose, None);
    assert_eq!(a.modal, None, "nothing is lost, so nothing is asked");
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "later");
    assert_eq!(a.task.as_ref().unwrap().compose_mode(), Some("DO"));
}

#[test]
fn a_draft_is_kept_per_task_across_pages() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "for 151");
    open(&mut a, "152");
    assert_eq!(notice(&a), None, "152 has no draft");
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "", "152's box is its own");
    typed(&mut a, "for 152");
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.screen, Screen::Inbox, "left the page");
    open(&mut a, "151");
    assert_eq!(notice(&a), Some((Level::Info, DRAFT_KEPT)));
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "for 151");
    open(&mut a, "152");
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "for 152");
}

#[test]
fn a_box_emptied_drops_its_draft() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Char('a'));
    press(&mut a, KeyCode::Backspace);
    typed(&mut a, "  ");
    press(&mut a, KeyCode::Esc);
    assert!(a.drafts.is_empty());
    open(&mut a, "151");
    assert_eq!(notice(&a), None);
}

#[test]
fn a_send_received_leaves_no_draft() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Enter);
    let receipt = CommandReceipt {
        task: "151".into(),
        command: "ask".into(),
        duplicate: false,
    };
    a.update(Msg::Sent(1, Ok(receipt)));
    open(&mut a, "151");
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "");
}

#[test]
fn a_draft_whose_send_was_lost_retries_under_its_key_and_an_edit_takes_a_new_one() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    a.new_key = second_key;
    typed(&mut a, "why");
    assert_eq!(sent_key(&mut a), "key-1");
    // The page is left with the send in flight: its answer is dropped.
    open(&mut a, "152");
    a.update(Msg::Sent(1, Err(ApiError::Transport("reset".into()))));
    open(&mut a, "151");
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "why");
    assert_eq!(sent_key(&mut a), "key-1", "unchanged: the same key");
    let g = a.task.as_ref().unwrap().generation;
    a.update(Msg::Sent(g, Err(ApiError::Transport("reset".into()))));
    typed(&mut a, "?");
    assert_eq!(sent_key(&mut a), "key-2", "edited: a new key");
}

#[test]
fn a_draft_in_a_mode_the_task_no_longer_takes_opens_in_the_default() {
    let mut a = on_task(&["NOTE", "DO", "ASK"]);
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(a.task.as_ref().unwrap().compose_mode(), Some("ASK"));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Esc);
    // The task now takes two modes, the default second: the draft's
    // third is gone, and the default is found by name, not taken first.
    a.open_task("151".into());
    let g = a.task.as_ref().unwrap().generation;
    let t = task(
        "151",
        &["DO", "ASK"],
        vec![entry("7", "comment", "hi", None)],
    );
    a.update(Msg::Task(g, Ok(Some((Box::new(t), false)))));
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(text(&a), "x");
    assert_eq!(a.task.as_ref().unwrap().compose_mode(), Some("ASK"));
    assert_eq!(a.task.as_ref().unwrap().compose.as_ref().unwrap().mode, 1);
}
