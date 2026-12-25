use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::Inbox;
use crate::app::Msg;
use crate::app::notice::Level;
use crate::app::thread::Focus;
use crate::fixtures::{app, on_task, summary, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    a.key(KeyEvent::new(code, KeyModifiers::NONE))
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

#[test]
fn quit_on_q_and_ctrl_c() {
    let mut a = app();
    press(&mut a, KeyCode::Char('q'));
    assert!(a.quit);
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    a.key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL));
    assert!(a.quit, "ctrl-c quits even from the reply box");
}

#[test]
fn number_keys_switch_screens_and_r_reloads() {
    let mut a = app();
    assert_eq!(
        press(&mut a, KeyCode::Char('2')),
        vec![Effect::LoadProjects(1), Effect::LoadBoard(None, 2)]
    );
    assert_eq!(a.screen, Screen::Board);
    assert_eq!(
        press(&mut a, KeyCode::Char('3')),
        vec![Effect::LoadChatProjects]
    );
    assert_eq!(
        press(&mut a, KeyCode::Char('i')),
        vec![Effect::LoadInbox(3)]
    );
    assert_eq!(
        press(&mut a, KeyCode::Char('r')),
        vec![Effect::LoadInbox(4)]
    );
}

#[test]
fn enter_opens_the_selected_task() {
    let mut a = app();
    let inbox = Inbox {
        waiting_on_you: vec![summary("1", "a"), summary("2", "b")],
        awaiting_approval: vec![],
        ready_to_merge: vec![],
        review: vec![],
    };
    a.update(Msg::Inbox(1, Ok(inbox)));
    press(&mut a, KeyCode::Char('j'));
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
    assert!(
        press(&mut app(), KeyCode::Enter).is_empty(),
        "nothing to open"
    );
}

#[test]
fn brackets_cycle_the_boards_project_through_every_project() {
    let mut a = app();
    press(&mut a, KeyCode::Char('2'));
    a.board.projects = crate::fixtures::projects(&["gordon", "puckdb"]);
    assert_eq!(
        press(&mut a, KeyCode::Char(']')),
        vec![
            Effect::LoadBoard(Some("gordon".into()), 3),
            Effect::SaveProject(Some("gordon".into()))
        ]
    );
    assert_eq!(
        press(&mut a, KeyCode::Char(']')),
        vec![
            Effect::LoadBoard(Some("puckdb".into()), 4),
            Effect::SaveProject(Some("puckdb".into()))
        ]
    );
    assert_eq!(
        press(&mut a, KeyCode::Char(']')),
        vec![Effect::LoadBoard(None, 5), Effect::SaveProject(None)]
    );
    assert_eq!(
        press(&mut a, KeyCode::Char('[')),
        vec![
            Effect::LoadBoard(Some("puckdb".into()), 6),
            Effect::SaveProject(Some("puckdb".into()))
        ]
    );
    assert!(
        press(&mut app(), KeyCode::Char(']')).is_empty(),
        "the inbox has no project"
    );
}

#[test]
fn chats_open_the_global_chat_or_a_projects() {
    let mut a = app();
    press(&mut a, KeyCode::Char('3'));
    a.chats.projects = vec!["gordon".into()];
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        vec![Effect::OpenChat(Chat::Global, 2)]
    );
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Down);
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        vec![Effect::OpenChat(Chat::Project("gordon".into()), 3)]
    );
    press(&mut a, KeyCode::Up);
    press(&mut a, KeyCode::Up);
    assert_eq!(a.chats.selected, 0);
}

#[test]
fn task_keys_scroll_the_focused_pane_and_esc_goes_back() {
    const THREAD_MAX: usize = 3 * PAGE_LINES;
    let mut a = on_task(&["ASK"]);
    a.task.as_ref().unwrap().thread_max.set(THREAD_MAX);
    press(&mut a, KeyCode::Char('k'));
    press(&mut a, KeyCode::PageUp);
    assert_eq!(a.task.as_ref().unwrap().thread_scroll, 1 + PAGE_LINES);
    press(&mut a, KeyCode::PageDown);
    press(&mut a, KeyCode::Char('j'));
    press(&mut a, KeyCode::Char('j'));
    assert_eq!(a.task.as_ref().unwrap().thread_scroll, 0);
    press(&mut a, KeyCode::Tab);
    assert_eq!(
        a.task.as_ref().unwrap().focus,
        Focus::Details,
        "no run: the details next"
    );
    press(&mut a, KeyCode::Tab);
    assert_eq!(a.task.as_ref().unwrap().focus, Focus::Thread);
    live_run(&mut a, 30);
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Up);
    let t = a.task.as_ref().unwrap();
    let o = t.output.as_ref().unwrap();
    assert_eq!((t.focus, o.follow, t.thread_scroll), (Focus::Run, false, 0));
    assert_eq!(
        o.top.map(|a| a.pos),
        Some(25),
        "one row above the last five"
    );
    press(&mut a, KeyCode::Char('G'));
    assert!(a.task.as_ref().unwrap().output.as_ref().unwrap().follow);
    assert_eq!(
        press(&mut a, KeyCode::Esc),
        vec![Effect::StopFollow, Effect::LoadInbox(2)]
    );
    assert_eq!(a.screen, Screen::Inbox);
}

/// a's page with a live run whose stream sent n one-row events
/// (positions 1 to n), drawn five rows high.
fn live_run(a: &mut App, n: u64) {
    let t = a.task.as_mut().unwrap();
    t.apply(crate::stream::Event::Run(crate::fixtures::stream(
        "u", "r", "",
    )));
    for pos in 1..=n {
        t.apply(crate::stream::Event::RunEvent(
            crate::api::model::RunEventData {
                task_uid: "u".into(),
                pos: pos.to_string(),
                event: crate::fixtures::raw_event("x"),
            },
        ));
    }
    let o = t.output.as_ref().unwrap();
    o.width.set(40);
    o.height.set(5);
}

/// Scrolling stops at the top of the pane as last drawn, so the first
/// key back down moves it.
#[test]
fn scrolling_past_the_top_stops_there() {
    const MAX: usize = 4;
    let mut a = on_task(&["ASK"]);
    a.task.as_ref().unwrap().thread_max.set(MAX);
    press(&mut a, KeyCode::PageUp);
    press(&mut a, KeyCode::PageUp);
    press(&mut a, KeyCode::Up);
    assert_eq!(a.task.as_ref().unwrap().thread_scroll, MAX);
    press(&mut a, KeyCode::Down);
    assert_eq!(a.task.as_ref().unwrap().thread_scroll, MAX - 1);
    a.task.as_ref().unwrap().thread_max.set(0);
    press(&mut a, KeyCode::Up);
    assert_eq!(
        a.task.as_ref().unwrap().thread_scroll,
        0,
        "a pane that fits does not scroll"
    );
}

/// The run pane stops at its own top, not the thread's.
#[test]
fn scrolling_the_run_pane_past_its_top_stops_there() {
    const THREAD_MAX: usize = 10 * PAGE_LINES;
    let mut a = on_task(&["ASK"]);
    a.task.as_ref().unwrap().thread_max.set(THREAD_MAX);
    live_run(&mut a, 8);
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::PageUp);
    press(&mut a, KeyCode::Up);
    let t = a.task.as_ref().unwrap();
    let o = t.output.as_ref().unwrap();
    assert_eq!(
        (t.focus, o.top.map(|a| a.pos), t.thread_scroll),
        (Focus::Run, Some(1), 0)
    );
    press(&mut a, KeyCode::Down);
    let o = a.task.as_ref().unwrap().output.as_ref().unwrap();
    assert_eq!(o.top.map(|a| a.pos), Some(2));
}

#[test]
fn a_types_an_ask_and_enter_sends_it_under_the_boxs_key() {
    let mut a = on_task(&["DO", "ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "why q?");
    press(&mut a, KeyCode::Backspace);
    typed(&mut a, "?");
    a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Backspace);
    press(&mut a, KeyCode::Backspace);
    let fx = work(press(&mut a, KeyCode::Enter));
    assert_eq!(
        fx,
        vec![Effect::Send {
            generation: 1,
            id: "151".into(),
            key: "key-1".into(),
            mode: "ASK".into(),
            text: "why q?".into()
        }]
    );
    assert_eq!(told(&a), Some((Level::Info, "sending ask…".into())));
    assert!(
        press(&mut a, KeyCode::Enter).is_empty(),
        "no second send while one is in flight"
    );
    assert!(!a.quit, "q was typed, not a quit");
}

#[test]
fn tab_changes_the_mode_and_esc_closes_the_box() {
    let mut a = on_task(&["DO", "ASK"]);
    press(&mut a, KeyCode::Char('a'));
    press(&mut a, KeyCode::Tab);
    typed(&mut a, "go");
    a.key(KeyEvent::new(KeyCode::Char('j'), KeyModifiers::CONTROL));
    typed(&mut a, "on");
    let fx = work(press(&mut a, KeyCode::Enter));
    assert!(
        matches!(&fx[..], [Effect::Send { mode, text, .. }] if mode == "DO" && text == "go\non")
    );
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('m'));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.task.as_ref().unwrap().compose, None);
    assert_eq!(a.screen, Screen::Task, "esc closed the box, not the page");
}

#[test]
fn ctrl_and_alt_chords_type_nothing_but_shift_and_altgr_do() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    a.key(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::CONTROL));
    a.key(KeyEvent::new(KeyCode::Char('y'), KeyModifiers::ALT));
    a.key(KeyEvent::new(KeyCode::Char('A'), KeyModifiers::SHIFT));
    a.key(KeyEvent::new(
        KeyCode::Char('@'),
        KeyModifiers::CONTROL | KeyModifiers::ALT,
    ));
    let text = &a
        .task
        .as_ref()
        .unwrap()
        .compose
        .as_ref()
        .unwrap()
        .input
        .text();
    assert_eq!(*text, "A@");
}

#[test]
fn an_empty_box_sends_nothing_and_a_task_without_modes_says_so() {
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    typed(&mut a, "  ");
    assert!(press(&mut a, KeyCode::Enter).is_empty());
    let mut a = on_task(&[]);
    press(&mut a, KeyCode::Char('a'));
    assert_eq!(
        told(&a),
        Some((Level::Info, "this task takes no message".into()))
    );
}

/// The list's navigation keys move the selection as their bindings name.
#[test]
fn the_list_keys_move_the_selection_as_named() {
    let rows = (0..=PAGE_LINES + 1)
        .map(|i| summary(&i.to_string(), "t"))
        .collect();
    let mut a = app();
    a.update(Msg::Inbox(
        1,
        Ok(Inbox {
            waiting_on_you: rows,
            awaiting_approval: vec![],
            ready_to_merge: vec![],
            review: vec![],
        }),
    ));
    for (key, want) in [
        (KeyCode::Char('j'), 1),
        (KeyCode::Char('k'), 0),
        (KeyCode::PageDown, PAGE_LINES),
        (KeyCode::PageUp, 0),
        (KeyCode::Char('G'), PAGE_LINES + 1),
        (KeyCode::Char('g'), 0),
    ] {
        press(&mut a, key);
        let selected = a.inbox.task().map(|t| t.id.clone());
        assert_eq!(selected, Some(want.to_string()), "{key:?}");
    }
}
