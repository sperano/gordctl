use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::{BoardColumn, BoardLane};
use crate::app::notice::{ERROR_SHOWN, MIN_SHOWN};
use crate::fixtures::{app, entry, fixed_key, notice_timer, on_task, summary, task, told, work};
use crate::stream::{Event, Status};

fn inbox() -> Inbox {
    Inbox {
        waiting_on_you: vec![summary("1", "a")],
        awaiting_approval: vec![],
        ready_to_merge: vec![],
        review: vec![],
    }
}

#[test]
fn starts_on_the_inbox_reading_it_and_the_pods_status() {
    let (a, fx) = App::new("h".into(), fixed_key);
    assert_eq!(a.screen, Screen::Inbox);
    assert_eq!(
        fx,
        vec![
            Effect::LoadInbox(1),
            Effect::LoadPodsStatus,
            Effect::LoadNotifications(1),
        ]
    );
}

#[test]
fn answers_fill_the_lists_and_errors_are_told() {
    let mut a = app();
    a.update(Msg::Inbox(1, Ok(inbox())));
    assert_eq!(a.inbox.task().map(|t| t.id.as_str()), Some("1"));
    a.update(Msg::Inbox(1, Err(ApiError::Unavailable("busy".into()))));
    assert_eq!(
        told(&a),
        Some((Level::Error, "Gordon is unavailable: busy".into()))
    );
    assert_eq!(
        a.inbox.task().map(|t| t.id.as_str()),
        Some("1"),
        "an error keeps what was read"
    );
    a.show(Screen::Board);
    a.update(Msg::Projects(1, Ok(crate::fixtures::projects(&["gordon"]))));
    assert_eq!(a.board.projects, crate::fixtures::projects(&["gordon"]));
    a.chats.selected = 5;
    a.update(Msg::ChatProjects(Ok(vec!["gordon".into()])));
    assert_eq!((a.chats.projects.len(), a.chats.selected), (1, 1));
}

fn board(id: &str) -> Board {
    Board {
        project: None,
        columns: vec![BoardColumn {
            status: "BACKLOG".into(),
            total: 1,
            tasks: vec![summary(id, "e")],
        }],
        needs_approval: BoardLane {
            total: 0,
            tasks: vec![],
        },
    }
}

#[test]
fn an_older_board_read_answering_late_is_dropped() {
    let mut a = app();
    a.screen = Screen::Board;
    a.update(Msg::Refresh);
    assert_eq!(
        a.update(Msg::Refresh),
        vec![
            Effect::LoadProjects(2),
            Effect::LoadBoard(None, 3),
            Effect::LoadNotifications(3)
        ]
    );
    a.update(Msg::Board(3, Ok(board("5"))));
    a.update(Msg::Board(2, Ok(board("6"))));
    assert_eq!(a.board.rows.task().map(|t| t.id.as_str()), Some("5"));
    a.update(Msg::Board(2, Err(ApiError::Unavailable("busy".into()))));
    assert_eq!(told(&a), None, "a superseded read's error is not told");
}

#[test]
fn a_board_read_before_the_project_changed_is_dropped() {
    let mut a = app();
    a.screen = Screen::Board;
    a.update(Msg::Refresh);
    a.board.project = Some("gordon".into());
    a.update(Msg::Refresh);
    a.update(Msg::Board(2, Ok(board("6"))));
    assert!(a.board.rows.rows.is_empty());
}

#[test]
fn an_older_inbox_read_answering_late_is_dropped() {
    let mut a = app();
    assert_eq!(
        a.update(Msg::Refresh),
        vec![Effect::LoadInbox(2), Effect::LoadNotifications(2)]
    );
    a.update(Msg::Inbox(2, Ok(inbox())));
    let mut older = inbox();
    older.waiting_on_you = vec![summary("9", "old")];
    a.update(Msg::Inbox(1, Ok(older)));
    assert_eq!(a.inbox.task().map(|t| t.id.as_str()), Some("1"));
    a.update(Msg::Inbox(1, Err(ApiError::Unavailable("busy".into()))));
    assert_eq!(told(&a), None, "a superseded read's error is not told");
}

#[test]
fn opening_a_task_reads_it_then_follows_its_stream_after_the_last_entry() {
    let mut a = app();
    a.screen = Screen::Board;
    let fx = a.open_task("151".into());
    assert_eq!(
        fx,
        vec![
            Effect::StopFollow,
            Effect::LoadTask {
                id: "151".into(),
                generation: 1
            }
        ]
    );
    assert_eq!((a.screen, a.back), (Screen::Task, Screen::Board));
    let fx = a.update(Msg::Task(
        1,
        Ok(Some((
            Box::new(task(
                "151",
                &["ASK"],
                vec![entry("7", "comment", "hi", None)],
            )),
            false,
        ))),
    ));
    assert_eq!(
        fx,
        vec![Effect::Follow {
            id: "151".into(),
            cursor: Some("7".into()),
            generation: 1
        }]
    );
}

#[test]
fn answers_for_an_older_page_are_dropped() {
    let mut a = on_task(&["ASK"]);
    a.open_task("152".into());
    let fx = a.update(Msg::Task(
        1,
        Ok(Some((Box::new(task("151", &["ASK"], vec![])), false))),
    ));
    assert!(fx.is_empty());
    a.update(Msg::Stream(1, Update::Status(Status::Open)));
    a.update(Msg::Task(1, Err(ApiError::Transport("x".into()))));
    let t = a.task.as_ref().unwrap();
    assert_eq!(
        (t.id.as_str(), t.task.is_none(), t.stream.is_none()),
        ("152", true, true)
    );
    assert_eq!(told(&a), None);
}

#[test]
fn a_missing_task_or_a_failed_read_is_told() {
    let mut a = app();
    a.open_task("404".into());
    assert!(work(a.update(Msg::Task(1, Ok(None)))).is_empty());
    assert_eq!(told(&a), Some((Level::Error, "no task 404".into())));
    notice_timer(&mut a);
    assert!(a.task.as_ref().unwrap().gone);
    a.update(Msg::Task(1, Err(ApiError::Transport("refused".into()))));
    assert_eq!(
        told(&a),
        Some((Level::Error, "cannot reach Gordon: refused".into()))
    );
}

/// Every notice told asks the runtime for its timer: first for
/// `MIN_SHOWN`, then, once fired, for the rest of its level's time.
#[test]
fn a_notice_told_asks_for_its_timer() {
    let mut a = app();
    a.open_task("404".into());
    let fx = a.update(Msg::Task(1, Err(ApiError::Transport("refused".into()))));
    let id = a.notice().expect("told").id;
    assert_eq!(
        fx,
        vec![Effect::NoticeTimer {
            id,
            after: MIN_SHOWN
        }]
    );
    assert_eq!(
        notice_timer(&mut a),
        vec![Effect::NoticeTimer {
            id,
            after: ERROR_SHOWN.checked_sub(MIN_SHOWN).unwrap()
        }]
    );
    let mut a = on_task(&[]);
    let fx = a.key(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    let id = a.notice().expect("told").id;
    assert_eq!(
        fx,
        vec![Effect::NoticeTimer {
            id,
            after: MIN_SHOWN
        }],
        "a key press telling a notice asks for its timer too"
    );
}

/// A page already read whose reload finds no task drops the task read
/// before and its reply box, so the page says it is gone; a later read
/// that finds it shows it again.
#[test]
fn a_task_gone_on_reload_drops_its_page_until_found_again() {
    let mut a = on_task(&["ASK"]);
    a.task.as_mut().unwrap().open_compose("key-1".into(), None);
    assert!(work(a.update(Msg::Task(1, Ok(None)))).is_empty());
    let t = a.task.as_ref().unwrap();
    assert_eq!(
        (t.gone, t.task.is_none(), t.compose.is_none(), t.header()),
        (true, true, true, None)
    );
    assert_eq!(told(&a), Some((Level::Error, "no task 151".into())));
    a.update(Msg::Task(
        1,
        Ok(Some((Box::new(task("151", &["ASK"], vec![])), false))),
    ));
    let t = a.task.as_ref().unwrap();
    assert_eq!((t.gone, t.gordon_id()), (false, Some("151")));
}

#[test]
fn stream_updates_reach_the_page() {
    let mut a = on_task(&["ASK"]);
    a.update(Msg::Stream(1, Update::Status(Status::Open)));
    a.update(Msg::Stream(
        1,
        Update::Event(Event::Entry(entry("8", "comment", "new", None))),
    ));
    let t = a.task.as_ref().unwrap();
    assert_eq!(t.stream, Some(Status::Open));
    assert_eq!(t.cursor(), Some("8".into()));
}

#[test]
fn leaving_the_task_stops_its_stream() {
    let mut a = on_task(&["ASK"]);
    let fx = a.show(Screen::Inbox);
    assert_eq!(fx, vec![Effect::StopFollow, Effect::LoadInbox(2)]);
    assert!(a.task.is_none());
    assert_eq!(
        a.show(Screen::Board),
        vec![Effect::LoadProjects(1), Effect::LoadBoard(None, 3)]
    );
    assert_eq!(a.show(Screen::Chats), vec![Effect::LoadChatProjects]);
}

#[test]
fn a_chat_opened_opens_its_task() {
    let mut a = app();
    a.screen = Screen::Chats;
    assert_eq!(a.open_chat(Chat::Global), Effect::OpenChat(Chat::Global, 2));
    let fx = a.update(Msg::ChatOpened(2, Ok("900".into())));
    assert_eq!(
        fx,
        vec![
            Effect::StopFollow,
            Effect::LoadTask {
                id: "900".into(),
                generation: 1
            }
        ]
    );
    assert_eq!(a.back, Screen::Chats);
    a.show(Screen::Chats);
    a.open_chat(Chat::Global);
    a.update(Msg::ChatOpened(
        3,
        Err(ApiError::GraphQL(vec!["project not configured".into()])),
    ));
    assert_eq!(
        told(&a),
        Some((Level::Error, "project not configured".into()))
    );
}

#[test]
fn a_chat_answering_after_its_screen_was_left_is_dropped() {
    let mut a = app();
    a.show(Screen::Chats);
    a.open_chat(Chat::Global);
    a.show(Screen::Inbox);
    a.show(Screen::Chats);
    assert!(a.update(Msg::ChatOpened(2, Ok("900".into()))).is_empty());
    assert_eq!((a.screen, a.task.is_none()), (Screen::Chats, true));
}

#[test]
fn only_the_newest_chat_asked_for_opens() {
    let mut a = app();
    a.show(Screen::Chats);
    a.open_chat(Chat::Global);
    a.open_chat(Chat::Project("gordon".into()));
    assert!(a.update(Msg::ChatOpened(2, Ok("900".into()))).is_empty());
    a.update(Msg::ChatOpened(3, Ok("901".into())));
    assert_eq!(a.task.as_ref().map(|t| t.id.as_str()), Some("901"));
}

#[test]
fn refresh_reads_only_the_lists_shown_and_the_notifications() {
    let mut a = app();
    assert_eq!(
        a.update(Msg::Refresh),
        vec![Effect::LoadInbox(2), Effect::LoadNotifications(2)]
    );
    a.screen = Screen::Board;
    a.board.project = Some("gordon".into());
    assert_eq!(
        a.update(Msg::Refresh),
        vec![
            Effect::LoadProjects(1),
            Effect::LoadBoard(Some("gordon".into()), 3),
            Effect::LoadNotifications(3)
        ]
    );
    a.screen = Screen::Chats;
    assert_eq!(a.update(Msg::Refresh), vec![Effect::LoadNotifications(4)]);
    let mut t = on_task(&["ASK"]);
    assert_eq!(t.update(Msg::Refresh), vec![Effect::LoadNotifications(2)]);
}

fn sending(a: &mut App) {
    let t = a.task.as_mut().unwrap();
    t.open_compose("key-1".into(), None);
    let c = t.compose.as_mut().unwrap();
    c.input.set_text("why?");
    c.sending = true;
}

#[test]
fn a_send_received_closes_the_box() {
    let mut a = on_task(&["ASK"]);
    sending(&mut a);
    let receipt = CommandReceipt {
        task: "151".into(),
        command: "ask".into(),
        duplicate: false,
    };
    a.update(Msg::Sent(1, Ok(receipt.clone())));
    assert_eq!(a.task.as_ref().unwrap().compose, None);
    assert_eq!(told(&a), Some((Level::Success, "ask sent".into())));
    notice_timer(&mut a);
    sending(&mut a);
    a.update(Msg::Sent(
        1,
        Ok(CommandReceipt {
            duplicate: true,
            ..receipt
        }),
    ));
    assert_eq!(told(&a), Some((Level::Success, "ask already sent".into())));
}

#[test]
fn a_transient_failure_keeps_the_text_and_the_key_for_the_retry() {
    let mut a = on_task(&["ASK"]);
    sending(&mut a);
    a.update(Msg::Sent(1, Err(ApiError::Transport("reset".into()))));
    let c = a.task.as_ref().unwrap().compose.clone().unwrap();
    assert_eq!(
        (c.input.text(), c.key.as_str(), c.sending),
        ("why?", "key-1", false)
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "not sent (cannot reach Gordon: reset): Enter retries".into()
        ))
    );
}

/// After a transient failure, Enter on a text and mode already sent
/// resends under that send's key, however many edits came between; any
/// other text or mode takes a new key, so the edit is not dropped as an
/// earlier send's duplicate.
#[test]
fn a_retry_keeps_the_key_of_the_text_and_mode_sent() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(2);
    fn counted_key() -> String {
        format!("key-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    }
    let press = |a: &mut App, code| a.key(KeyEvent::new(code, KeyModifiers::NONE));
    let send_failing = |a: &mut App| {
        let fx = work(press(a, KeyCode::Enter));
        a.update(Msg::Sent(1, Err(ApiError::Transport("reset".into()))));
        match &fx[..] {
            [
                Effect::Send {
                    key, text, mode, ..
                },
            ] => (key.clone(), text.clone(), mode.clone()),
            other => panic!("{other:?}"),
        }
    };
    let sent = |k: &str, t: &str, m: &str| (k.to_string(), t.to_string(), m.to_string());
    let mut a = on_task(&["ASK", "DO"]);
    press(&mut a, KeyCode::Char('a'));
    a.new_key = counted_key;
    press(&mut a, KeyCode::Char('x'));
    assert_eq!(send_failing(&mut a), sent("key-1", "x", "ASK"));
    assert_eq!(
        send_failing(&mut a),
        sent("key-1", "x", "ASK"),
        "an unchanged retry is the same send"
    );
    press(&mut a, KeyCode::Char('y'));
    assert_eq!(send_failing(&mut a), sent("key-2", "xy", "ASK"));
    press(&mut a, KeyCode::Backspace);
    assert_eq!(
        send_failing(&mut a),
        sent("key-1", "x", "ASK"),
        "the text sent first, back after an edit, is still the first send"
    );
    press(&mut a, KeyCode::Tab);
    assert_eq!(send_failing(&mut a), sent("key-3", "x", "DO"));
    press(&mut a, KeyCode::Char('y'));
    press(&mut a, KeyCode::Tab);
    assert_eq!(send_failing(&mut a), sent("key-2", "xy", "ASK"));
}

/// A refusal drops only the refused attempt: the other sends whose answer
/// was lost keep their keys.
#[test]
fn a_refusal_forgets_only_its_own_attempt() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    fn other_key() -> String {
        "key-2".into()
    }
    let press = |a: &mut App, code| a.key(KeyEvent::new(code, KeyModifiers::NONE));
    let mut a = on_task(&["ASK"]);
    press(&mut a, KeyCode::Char('a'));
    a.new_key = other_key;
    press(&mut a, KeyCode::Char('x'));
    press(&mut a, KeyCode::Enter);
    a.update(Msg::Sent(1, Err(ApiError::Transport("reset".into()))));
    press(&mut a, KeyCode::Char('y'));
    press(&mut a, KeyCode::Enter);
    a.update(Msg::Sent(
        1,
        Err(ApiError::GraphQL(vec!["bad command: empty text".into()])),
    ));
    let c = a.task.as_ref().unwrap().compose.clone().unwrap();
    assert_eq!(
        c.sent,
        vec![super::thread::Attempt {
            text: "x".into(),
            mode: 0,
            key: "key-1".into()
        }]
    );
    assert_eq!(c.key, "key-2");
}

/// After a refusal the box keeps its text under a fresh key, and the
/// next Enter on that same text sends it under the fresh key, not the
/// refused one.
#[test]
fn a_refusal_keeps_the_text_and_resends_it_with_a_fresh_key() {
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    fn other_key() -> String {
        "key-2".into()
    }
    let mut a = on_task(&["ASK"]);
    a.new_key = other_key;
    sending(&mut a);
    a.update(Msg::Sent(
        1,
        Err(ApiError::GraphQL(vec!["bad command: empty text".into()])),
    ));
    let c = a.task.as_ref().unwrap().compose.clone().unwrap();
    assert_eq!((c.input.text(), c.key.as_str()), ("why?", "key-2"));
    assert_eq!(c.sent, vec![]);
    assert_eq!(
        told(&a),
        Some((Level::Error, "refused: bad command: empty text".into()))
    );
    let fx = a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    match &fx[..] {
        [Effect::Send { key, text, .. }] => {
            assert_eq!((key.as_str(), text.as_str()), ("key-2", "why?"));
        }
        other => panic!("{other:?}"),
    }
    let c = a.task.as_ref().unwrap().compose.clone().unwrap();
    assert_eq!(
        c.sent,
        vec![super::thread::Attempt {
            text: "why?".into(),
            mode: 0,
            key: "key-2".into()
        }],
        "the refused attempt under key-1 is not remembered"
    );
}

/// A reload finding no task closes the box while a send is in flight;
/// the send's answer is still told, without a retry hint since no box
/// is left.
#[test]
fn a_send_answer_after_its_box_closed_is_still_told() {
    let mut a = on_task(&["ASK"]);
    sending(&mut a);
    a.update(Msg::Task(1, Ok(None)));
    notice_timer(&mut a);
    a.update(Msg::Sent(
        1,
        Ok(CommandReceipt {
            task: "151".into(),
            command: "ask".into(),
            duplicate: false,
        }),
    ));
    assert_eq!(told(&a), Some((Level::Success, "ask sent".into())));
    notice_timer(&mut a);
    a.update(Msg::Sent(1, Err(ApiError::Transport("reset".into()))));
    assert_eq!(
        told(&a),
        Some((Level::Error, "not sent (cannot reach Gordon: reset)".into()))
    );
    notice_timer(&mut a);
    a.update(Msg::Sent(1, Err(ApiError::GraphQL(vec!["no task".into()]))));
    assert_eq!(told(&a), Some((Level::Error, "refused: no task".into())));
    assert_eq!(a.task.as_ref().unwrap().compose, None);
}

#[test]
fn a_send_answer_for_an_older_page_is_dropped() {
    let mut a = on_task(&["ASK"]);
    sending(&mut a);
    a.update(Msg::Sent(9, Err(ApiError::Transport("x".into()))));
    assert!(a.task.as_ref().unwrap().compose.as_ref().unwrap().sending);
    assert_eq!(told(&a), None);
}
