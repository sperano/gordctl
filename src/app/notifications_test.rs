use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::super::Msg;
use super::*;
use crate::fixtures::{app, notification, notifications, on_task, told, work};

/// The read number the app waits for: the last LoadNotifications of fx.
fn read_of(fx: &[Effect]) -> u64 {
    fx.iter()
        .rev()
        .find_map(|e| match e {
            Effect::LoadNotifications(n) => Some(*n),
            _ => None,
        })
        .expect("a notifications read")
}

/// a after answering a fresh notifications read with items.
fn answer(a: &mut App, items: Vec<Notification>) -> Vec<Effect> {
    let n = read_of(&a.update(Msg::Refresh));
    work(a.update(Msg::Notifications(n, Ok(notifications(items)))))
}

fn press(c: char) -> KeyEvent {
    KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)
}

#[test]
fn the_first_read_never_alerts_and_counts_the_unread() {
    let (mut a, fx) = App::new("h".into(), crate::fixtures::fixed_key);
    assert_eq!(read_of(&fx), 1);
    assert_eq!(a.notifications.unread, None);
    let list = Notifications {
        unread: 7,
        items: vec![notification("40", "1"), notification("39", "2")],
    };
    assert!(work(a.update(Msg::Notifications(1, Ok(list)))).is_empty());
    assert_eq!(a.notifications.unread, Some(7));
    assert_eq!(a.notifications.items.len(), 2);
}

#[test]
fn a_failed_first_read_leaves_the_next_one_as_the_start() {
    let mut a = app();
    a.update(Msg::Notifications(
        1,
        Err(ApiError::Unavailable("busy".into())),
    ));
    assert_eq!(
        told(&a),
        Some((Level::Error, "Gordon is unavailable: busy".into()))
    );
    assert!(a.notifications.failed);
    assert!(answer(&mut a, vec![notification("40", "1")]).is_empty());
    assert!(!a.notifications.failed, "a read that answers clears it");
}

#[test]
fn only_a_notification_above_every_earlier_read_alerts() {
    let mut a = app();
    answer(&mut a, vec![notification("40", "1")]);
    let mut ready = notification("41", "5");
    ready.kind = "READY_TO_MERGE".into();
    ready.title = "Fix the board".into();
    assert_eq!(
        answer(&mut a, vec![ready.clone(), notification("40", "1")]),
        vec![Effect::Alert(
            "ready to merge: Fix the board (gordon)".into()
        )]
    );
    assert!(
        answer(&mut a, vec![ready.clone()]).is_empty(),
        "already alerted"
    );
    assert_eq!(
        answer(
            &mut a,
            vec![notification("43", "7"), notification("42", "6"), ready]
        ),
        vec![Effect::Alert("2 new notifications".into())]
    );
    assert!(
        answer(&mut a, vec![notification("9", "2")]).is_empty(),
        "an id below the highest read is not new"
    );
}

#[test]
fn an_id_that_is_not_a_number_never_alerts() {
    let mut a = app();
    answer(&mut a, vec![]);
    assert!(answer(&mut a, vec![notification("n-1", "1")]).is_empty());
    assert_eq!(a.notifications.unread, Some(1));
}

#[test]
fn an_older_read_answering_late_is_dropped() {
    let mut a = app();
    a.update(Msg::Refresh);
    a.update(Msg::Notifications(
        1,
        Ok(notifications(vec![notification("1", "1")])),
    ));
    assert_eq!(a.notifications.unread, None);
}

#[test]
fn opening_a_task_marks_its_notifications_read_up_to_its_newest() {
    let mut a = app();
    answer(
        &mut a,
        vec![
            notification("45", "9"),
            notification("44", "151"),
            notification("8", "151"),
        ],
    );
    let fx = work(a.open_task("151".into()));
    assert_eq!(
        fx.last(),
        Some(&Effect::MarkRead {
            up_to: "44".into(),
            task: Some("151".into())
        })
    );
    let fx = work(a.open_task("3".into()));
    assert!(
        !fx.iter().any(|e| matches!(e, Effect::MarkRead { .. })),
        "{fx:?}"
    );
}

#[test]
fn a_notification_for_the_open_task_is_marked_once_per_list() {
    let mut a = on_task(&["ASK"]);
    answer(&mut a, vec![]);
    let fx = answer(&mut a, vec![notification("50", "151")]);
    assert_eq!(
        fx,
        [
            Effect::Alert("waiting on you: Task 151 (gordon)".into()),
            Effect::MarkRead {
                up_to: "50".into(),
                task: Some("151".into())
            }
        ]
    );
    a.update(Msg::NotificationsMarked(
        Some("151".into()),
        Err(ApiError::Unavailable("busy".into())),
    ));
    assert!(
        answer(&mut a, vec![notification("50", "151")]).is_empty(),
        "a failed mark is not sent again for the same list"
    );
    assert_eq!(
        answer(&mut a, vec![notification("51", "151")]),
        [
            Effect::Alert("waiting on you: Task 151 (gordon)".into()),
            Effect::MarkRead {
                up_to: "51".into(),
                task: Some("151".into())
            }
        ],
        "a newer one marks the page again"
    );
    a.screen = Screen::Inbox;
    assert_eq!(
        answer(&mut a, vec![notification("52", "151")]),
        [Effect::Alert("waiting on you: Task 151 (gordon)".into())],
        "only the page shown is marked"
    );
}

#[test]
fn a_mark_answered_reads_the_list_again() {
    let mut a = app();
    let fx = work(a.update(Msg::NotificationsMarked(Some("151".into()), Ok(1))));
    assert_eq!(fx, vec![Effect::LoadNotifications(2)]);
    assert_eq!(told(&a), None, "a task's mark is not told");
    let fx = work(a.update(Msg::NotificationsMarked(None, Ok(3))));
    assert_eq!(fx, vec![Effect::LoadNotifications(3)]);
    assert_eq!(told(&a), Some((Level::Success, "3 marked read".into())));
}

#[test]
fn the_list_moves_opens_the_task_and_marks_all_read() {
    let mut a = app();
    a.update(Msg::Refresh);
    work(a.key(press('n')));
    assert_eq!(a.screen, Screen::Notifications);
    answer(
        &mut a,
        vec![
            notification("12", "3"),
            notification("11", "2"),
            notification("10", "1"),
        ],
    );
    assert_eq!(a.notifications.selected, Some(0));
    a.key(press('j'));
    a.key(press('j'));
    a.key(press('j'));
    assert_eq!(a.notifications.selected, Some(2), "stops at the end");
    a.key(press('k'));
    a.key(KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT));
    assert_eq!(a.notifications.selected, Some(2));
    a.key(press('g'));
    assert_eq!(a.notifications.selected, Some(0));
    assert_eq!(
        work(a.key(press('m'))),
        vec![Effect::MarkRead {
            up_to: "12".into(),
            task: None
        }]
    );
    a.key(press('j'));
    let fx = work(a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)));
    assert_eq!(a.screen, Screen::Task);
    assert_eq!(a.back, Screen::Notifications);
    assert_eq!(
        fx.last(),
        Some(&Effect::MarkRead {
            up_to: "11".into(),
            task: Some("2".into())
        })
    );
}

#[test]
fn marking_all_with_nothing_listed_says_so() {
    let mut a = app();
    a.screen = Screen::Notifications;
    answer(&mut a, vec![]);
    assert!(work(a.key(press('m'))).is_empty());
    assert_eq!(told(&a), Some((Level::Info, "nothing unread".into())));
    assert!(work(a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE))).is_empty());
    assert_eq!(a.screen, Screen::Notifications);
}

#[test]
fn a_reload_keeps_the_selection_on_the_same_notification() {
    let mut a = app();
    a.screen = Screen::Notifications;
    answer(&mut a, vec![notification("2", "2"), notification("1", "1")]);
    a.key(press('j'));
    answer(
        &mut a,
        vec![
            notification("3", "3"),
            notification("2", "2"),
            notification("1", "1"),
        ],
    );
    assert_eq!(
        a.notifications.selected_item().map(|n| n.id.as_str()),
        Some("1")
    );
    answer(&mut a, vec![notification("3", "3")]);
    assert_eq!(a.notifications.selected, Some(0), "gone: the first");
    answer(&mut a, vec![]);
    assert_eq!(a.notifications.selected, None);
}

#[test]
fn every_screen_reads_the_notifications_on_refresh() {
    for screen in [
        Screen::Inbox,
        Screen::Board,
        Screen::Chats,
        Screen::Notifications,
        Screen::Task,
    ] {
        let mut a = app();
        a.screen = screen;
        let fx = a.update(Msg::Refresh);
        let reads = fx
            .iter()
            .filter(|e| matches!(e, Effect::LoadNotifications(_)))
            .count();
        assert_eq!(reads, 1, "{screen:?}: {fx:?}");
    }
}

/// Every navigation key of the notifications screen moves the selection
/// as its binding names: j/k/g/G, the arrows, PageUp/PageDown and Home/End.
#[test]
fn the_list_keys_move_the_selection_as_named() {
    use crate::app::keys::PAGE_LINES;
    let last = PAGE_LINES + 1;
    let mut a = app();
    a.screen = Screen::Notifications;
    let items = (0..=last)
        .map(|i| notification(&(last - i).to_string(), &i.to_string()))
        .collect();
    answer(&mut a, items);
    let plain = |code| KeyEvent::new(code, KeyModifiers::NONE);
    let shift_g = KeyEvent::new(KeyCode::Char('G'), KeyModifiers::SHIFT);
    for (key, want) in [
        (plain(KeyCode::Down), 1),
        (press('j'), 2),
        (press('k'), 1),
        (plain(KeyCode::Up), 0),
        (plain(KeyCode::PageDown), PAGE_LINES),
        (plain(KeyCode::PageDown), last),
        (plain(KeyCode::PageUp), last - PAGE_LINES),
        (press('g'), 0),
        (shift_g, last),
        (plain(KeyCode::Home), 0),
        (plain(KeyCode::End), last),
    ] {
        a.key(key);
        assert_eq!(a.notifications.selected, Some(want), "{key:?}");
    }
}

#[test]
fn four_and_n_open_the_notifications_and_read_them() {
    for key in ['4', 'n'] {
        let mut a = app();
        assert_eq!(a.screen, Screen::Inbox);
        let fx = work(a.key(press(key)));
        assert_eq!(a.screen, Screen::Notifications, "key {key}");
        assert_eq!(fx, vec![Effect::LoadNotifications(2)], "key {key}");
    }
}
