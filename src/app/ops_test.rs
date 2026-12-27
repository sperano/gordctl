use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::infra::model::{AccountLimit, GitHubRateLimit};
use crate::app::Msg;
use crate::fixtures::{app, pods, told, work};

fn press(a: &mut App, c: char) -> Vec<Effect> {
    work(a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)))
}

fn key(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn github() -> Vec<GitHubRateLimit> {
    vec![GitHubRateLimit {
        resource: "core".into(),
        limit: 5000,
        remaining: 4000,
        used: 1000,
        resets_at: "2026-12-23T11:00:00Z".into(),
        read_at: "2026-12-23T10:00:00Z".into(),
    }]
}

fn account() -> AccountLimit {
    AccountLimit {
        credential: "claude-oauth".into(),
        runner: "claude-code".into(),
        account: None,
        default: false,
        state: "CLEAR".into(),
        windows: vec![],
        last_success_at: None,
        usage: None,
    }
}

fn busy() -> ApiError {
    ApiError::Unavailable("busy".into())
}

#[test]
fn the_pods_are_read_when_shown_then_again_after_each_answer_while_shown() {
    let mut a = app();
    assert_eq!(press(&mut a, '6'), vec![Effect::LoadPods(2)]);
    assert_eq!(a.screen, Screen::Pods);
    let fx = a.update(Msg::Pods(2, Ok(pods())));
    assert_eq!(
        fx,
        vec![Effect::PollTimer {
            poll: 1,
            after: PODS_POLL
        }]
    );
    assert_eq!(a.ops.pods.pods, Some(pods()));
    assert_eq!(a.update(Msg::PollTimer(1)), vec![Effect::LoadPods(3)]);
}

#[test]
fn a_reload_supersedes_the_poll_under_way_so_one_chain_of_reads_remains() {
    let mut a = app();
    press(&mut a, '6');
    a.update(Msg::Pods(2, Ok(pods())));
    assert_eq!(press(&mut a, 'r'), vec![Effect::LoadPods(3)]);
    assert_eq!(
        a.update(Msg::PollTimer(1)),
        vec![],
        "the older poll's timer"
    );
    assert_eq!(a.update(Msg::Pods(2, Ok(pods()))), vec![], "an older read");
    assert_eq!(
        a.update(Msg::Pods(3, Ok(pods()))),
        vec![Effect::PollTimer {
            poll: 2,
            after: PODS_POLL
        }]
    );
}

#[test]
fn a_screen_left_reads_nothing_more() {
    let mut a = app();
    press(&mut a, '6');
    a.update(Msg::Pods(2, Ok(pods())));
    press(&mut a, '1');
    assert_eq!(a.update(Msg::PollTimer(1)), vec![]);
    let mut b = app();
    press(&mut b, '6');
    press(&mut b, '1');
    assert_eq!(b.update(Msg::Pods(2, Ok(pods()))), vec![], "no timer");
    assert_eq!(b.ops.pods.pods, Some(pods()), "the answer is still kept");
}

#[test]
fn a_failed_pods_read_is_told_and_polled_again() {
    let mut a = app();
    press(&mut a, '6');
    let fx = work(a.update(Msg::Pods(2, Err(busy()))));
    assert_eq!(told(&a), Some((Level::Error, busy().to_string())));
    assert_eq!(
        fx,
        vec![Effect::PollTimer {
            poll: 1,
            after: PODS_POLL
        }]
    );
}

#[test]
fn pods_off_hide_the_screen_its_tab_key_and_leave_it_when_shown() {
    let mut a = app();
    assert!(a.pods_offered(), "offered before Gordon said");
    press(&mut a, '6');
    let mut off = pods();
    off.status = PODS_OFF.into();
    off.pods.clear();
    let fx = work(a.update(Msg::Pods(2, Ok(off))));
    assert_eq!(a.screen, Screen::Inbox);
    assert_eq!(fx, vec![Effect::LoadInbox(3)]);
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "this Gordon lists no pods: the pods screen is off".into()
        ))
    );
    assert!(!a.pods_offered());
    assert_eq!(press(&mut a, '6'), vec![], "the key is not taken");
    assert_eq!(a.screen, Screen::Inbox);
}

#[test]
fn the_startup_status_hides_the_pods_and_its_failure_leaves_them_offered() {
    let mut a = app();
    a.update(Msg::PodsStatus(Err(busy())));
    assert!(a.pods_offered());
    assert_eq!(told(&a), None, "the probe's failure is not told");
    a.update(Msg::PodsStatus(Ok("UP".into())));
    assert!(a.pods_offered());
    a.update(Msg::PodsStatus(Ok(PODS_OFF.into())));
    assert!(!a.pods_offered());
}

#[test]
fn enter_opens_the_selected_pods_task_and_back_returns_to_the_pods() {
    let mut a = app();
    press(&mut a, '6');
    a.update(Msg::Pods(2, Ok(pods())));
    let fx = key(&mut a, KeyCode::Enter);
    assert!(
        fx.contains(&Effect::LoadTask {
            id: "151".into(),
            generation: 1
        }),
        "{fx:?}"
    );
    assert_eq!(
        key(&mut a, KeyCode::Esc),
        vec![Effect::StopFollow, Effect::LoadPods(3)]
    );
    assert_eq!(a.screen, Screen::Pods);
    press(&mut a, 'j');
    assert_eq!(a.ops.pods.selected, 1);
    press(&mut a, 'j');
    assert_eq!(a.ops.pods.selected, 1, "stops at the last");
    assert_eq!(key(&mut a, KeyCode::Enter), vec![]);
    assert_eq!(told(&a), Some((Level::Info, NO_TASK.into())));
    press(&mut a, 'g');
    assert_eq!(a.ops.pods.selected, 0);
    press(&mut a, 'G');
    assert_eq!(a.ops.pods.selected, 1);
}

#[test]
fn enter_without_a_pod_listed_tells_nothing() {
    let mut a = app();
    press(&mut a, '6');
    assert_eq!(key(&mut a, KeyCode::Enter), vec![], "not read yet");
    let mut none = pods();
    none.pods.clear();
    a.update(Msg::Pods(2, Ok(none)));
    assert_eq!(key(&mut a, KeyCode::Enter), vec![]);
    assert_eq!(told(&a), None);
}

#[test]
fn a_shorter_pods_answer_keeps_the_selection_within_it() {
    let mut a = app();
    press(&mut a, '6');
    a.update(Msg::Pods(2, Ok(pods())));
    press(&mut a, 'G');
    let mut one = pods();
    one.pods.truncate(1);
    a.update(Msg::PollTimer(1));
    a.update(Msg::Pods(3, Ok(one)));
    assert_eq!(a.ops.pods.selected, 0);
}

#[test]
fn the_limits_are_read_apart_a_failure_keeping_what_the_other_read() {
    let mut a = app();
    assert_eq!(press(&mut a, '7'), vec![Effect::LoadLimits(2)]);
    let fx = work(a.update(Msg::Limits(2, Ok(vec![account()]), Ok(github()))));
    assert_eq!(
        fx,
        vec![Effect::PollTimer {
            poll: 1,
            after: LIMITS_POLL
        }]
    );
    assert_eq!(a.update(Msg::PollTimer(1)), vec![Effect::LoadLimits(3)]);
    a.update(Msg::Limits(3, Err(busy()), Ok(vec![])));
    assert_eq!(a.ops.limits.accounts, Some(vec![account()]), "kept");
    assert_eq!(a.ops.limits.github, Some(vec![]), "the other one applied");
    assert_eq!(told(&a), Some((Level::Error, busy().to_string())));
    assert_eq!(
        a.update(Msg::Limits(2, Ok(vec![]), Ok(github()))),
        vec![],
        "an older read is dropped"
    );
    assert_eq!(a.ops.limits.github, Some(vec![]));
}

#[test]
fn the_limits_scroll_within_what_the_view_drew() {
    let mut a = app();
    press(&mut a, '7');
    a.ops.limits.max.set(12);
    press(&mut a, 'j');
    assert_eq!(a.ops.limits.scroll, 1);
    key(&mut a, KeyCode::PageDown);
    assert_eq!(a.ops.limits.scroll, 11);
    key(&mut a, KeyCode::PageDown);
    assert_eq!(a.ops.limits.scroll, 12, "clamped to the most");
    press(&mut a, 'k');
    assert_eq!(a.ops.limits.scroll, 11);
    press(&mut a, 'g');
    assert_eq!(a.ops.limits.scroll, 0);
    press(&mut a, 'k');
    assert_eq!(a.ops.limits.scroll, 0);
    press(&mut a, 'G');
    assert_eq!(a.ops.limits.scroll, 12);
}

#[test]
fn the_refresh_clock_reads_only_the_notifications_on_the_operations_screens() {
    for c in ['5', '6', '7'] {
        let mut a = app();
        press(&mut a, c);
        // The startup's read was 1: the screen's own reads go to its poll.
        assert_eq!(
            a.update(Msg::Refresh),
            vec![Effect::LoadNotifications(2)],
            "screen {c}"
        );
    }
}

#[test]
fn step_stops_at_either_end_and_an_empty_list_stays_at_zero() {
    assert_eq!(step(0, 3, -1), 0);
    assert_eq!(step(1, 3, 1), 2);
    assert_eq!(step(2, 3, 5), 2);
    assert_eq!(step(0, 0, 1), 0);
}
