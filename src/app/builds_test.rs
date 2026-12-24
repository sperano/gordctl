use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::app::notice::Notices;
use crate::app::{Modal, Msg, Screen};
use crate::fixtures::{app, build, builds, told, work};

fn press(a: &mut App, c: char) -> Vec<Effect> {
    work(a.key(KeyEvent::new(KeyCode::Char(c), KeyModifiers::NONE)))
}

/// app on the builds screen, the subscription's first answer read.
fn on_builds() -> App {
    let mut a = app();
    assert_eq!(press(&mut a, '5'), vec![Effect::FollowBuilds(1)]);
    a.update(Msg::Builds(1, BuildsUpdate::Builds(builds())));
    a
}

fn selected(a: &App) -> Option<&str> {
    a.ops.builds.selected_build().map(|b| b.id.as_str())
}

fn outcome(state: &str, reason: Option<&str>) -> CommandOutcome {
    CommandOutcome {
        state: state.into(),
        unchanged: false,
        reason: reason.map(str::to_owned),
    }
}

fn receipt() -> CancelBuildReceipt {
    CancelBuildReceipt {
        build: "3".into(),
        duplicate: false,
    }
}

/// The effects of msg on a, its notices cleared first so the one msg
/// tells is shown.
fn now(a: &mut App, msg: Msg) -> Vec<Effect> {
    a.notices = Notices::default();
    work(a.update(msg))
}

/// a with the cancel of build 3 confirmed, under key-1.
fn cancelling(a: &mut App) -> Vec<Effect> {
    a.notices = Notices::default();
    press(a, 'x');
    press(a, 'y')
}

#[test]
fn the_subscription_is_followed_while_shown_and_its_older_updates_dropped() {
    let mut a = on_builds();
    assert_eq!(a.ops.builds.builds, Some(builds()));
    a.update(Msg::Builds(1, BuildsUpdate::Status(Status::Open)));
    assert_eq!(a.ops.builds.stream, Some(Status::Open));
    let fx = press(&mut a, '1');
    assert!(fx.contains(&Effect::StopBuilds), "{fx:?}");
    let mut late = builds();
    late.snapshot.queues.clear();
    a.update(Msg::Builds(1, BuildsUpdate::Builds(late.clone())));
    assert_eq!(a.ops.builds.builds, Some(builds()), "the ended one's");
    assert_eq!(press(&mut a, '5'), vec![Effect::FollowBuilds(3)]);
    assert_eq!(a.ops.builds.stream, None, "a new one starts connecting");
    a.update(Msg::Builds(3, BuildsUpdate::Builds(late.clone())));
    assert_eq!(a.ops.builds.builds, Some(late));
}

#[test]
fn a_new_snapshot_keeps_the_selected_build_where_it_moved() {
    let mut a = on_builds();
    assert_eq!(
        listed(&builds())
            .iter()
            .map(|b| b.id.as_str())
            .collect::<Vec<_>>(),
        ["3", "4", "2"]
    );
    assert_eq!(selected(&a), Some("3"));
    press(&mut a, 'j');
    assert_eq!(selected(&a), Some("4"));
    let mut next = builds();
    let q = &mut next.snapshot.queues[0];
    q.finished.insert(0, q.running.take().unwrap());
    a.update(Msg::Builds(1, BuildsUpdate::Builds(next)));
    assert_eq!(selected(&a), Some("4"), "now first");
    assert_eq!(a.ops.builds.selected, 0);
    let mut gone = builds();
    gone.snapshot.queues[0].pending.clear();
    press(&mut a, 'G');
    a.update(Msg::Builds(1, BuildsUpdate::Builds(gone)));
    assert_eq!(selected(&a), Some("2"), "still listed, so kept by id");
    press(&mut a, 'g');
    assert_eq!(selected(&a), Some("3"));
    press(&mut a, 'k');
    assert_eq!(selected(&a), Some("3"));
}

#[test]
fn a_selected_build_no_longer_listed_leaves_the_selection_at_its_place_or_the_last() {
    let mut a = on_builds();
    press(&mut a, 'j');
    assert_eq!(selected(&a), Some("4"));
    let mut no_pending = builds();
    no_pending.snapshot.queues[0].pending.clear();
    a.update(Msg::Builds(1, BuildsUpdate::Builds(no_pending)));
    assert_eq!(a.ops.builds.selected, 1, "the same place");
    assert_eq!(selected(&a), Some("2"));
    let mut no_finished = builds();
    no_finished.snapshot.queues[0].pending.clear();
    no_finished.snapshot.queues[0].finished.clear();
    a.update(Msg::Builds(1, BuildsUpdate::Builds(no_finished)));
    assert_eq!(a.ops.builds.selected, 0, "the last, clamped");
    assert_eq!(selected(&a), Some("3"));
}

#[test]
fn cancel_asks_first_naming_the_build_then_sends_it_under_a_new_key() {
    let mut a = on_builds();
    assert_eq!(press(&mut a, 'x'), vec![]);
    let Some(Modal::Confirm(c)) = &a.modal else {
        panic!("no confirm: {:?}", a.modal)
    };
    assert_eq!(c.action, "Cancel the build");
    assert_eq!(c.task, "build 3 · web · prod · main");
    assert_eq!(
        press(&mut a, 'y'),
        vec![Effect::CancelBuild {
            id: "3".into(),
            key: "key-1".into()
        }]
    );
    assert_eq!(told(&a), Some((Level::Info, "cancelling build 3…".into())));
    assert_eq!(cancelling(&mut a), vec![], "not sent twice");
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "the cancel of build 3 is already sent: waiting for Gordon".into()
        ))
    );
}

#[test]
fn a_build_that_ended_is_not_offered_a_cancel() {
    let mut a = on_builds();
    press(&mut a, 'G');
    assert_eq!(press(&mut a, 'x'), vec![]);
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "build 2 is succeeded: nothing to cancel".into()
        ))
    );
}

#[test]
fn a_stored_cancel_is_followed_until_decided() {
    let mut a = on_builds();
    cancelling(&mut a);
    let poll = Effect::PollCancelBuild {
        key: "key-1".into(),
        after: CANCEL_POLL_INTERVAL,
    };
    let fx = work(now(
        &mut a,
        Msg::CancelBuildSent("key-1".into(), Ok(receipt())),
    ));
    assert_eq!(fx, vec![poll.clone()]);
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "the cancel of build 3 stored: waiting for Gordon's decision".into()
        ))
    );
    let again = CancelBuildReceipt {
        duplicate: true,
        ..receipt()
    };
    now(&mut a, Msg::CancelBuildSent("key-1".into(), Ok(again)));
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "the cancel of build 3 already stored: waiting for Gordon's decision".into()
        ))
    );
    let waiting = Msg::CancelBuildOutcome("key-1".into(), Ok(outcome("WAITING", None)));
    assert_eq!(now(&mut a, waiting), vec![poll.clone()]);
    let lost = Msg::CancelBuildOutcome("key-1".into(), Err(ApiError::Transport("reset".into())));
    assert_eq!(now(&mut a, lost), vec![poll]);
    let done = Msg::CancelBuildOutcome("key-1".into(), Ok(outcome("RECORDED", None)));
    assert_eq!(now(&mut a, done), vec![]);
    assert_eq!(told(&a), Some((Level::Success, "build 3 cancelled".into())));
    assert!(a.ops.builds.cancels.is_empty());
}

#[test]
fn each_decision_is_told_in_the_web_apps_words() {
    let cases = [
        (
            outcome("REFUSED", Some("build-finished")),
            Level::Info,
            "build 3 already finished",
        ),
        (
            outcome("REFUSED", Some("build-not-found")),
            Level::Info,
            "build 3 not found",
        ),
        (
            outcome("REFUSED", Some("image-builds-off")),
            Level::Info,
            "image builds are off: build 3 was not cancelled",
        ),
        (
            outcome("REFUSED", Some("other")),
            Level::Error,
            "the cancel of build 3 refused: other",
        ),
        (
            outcome("REFUSED", None),
            Level::Error,
            "the cancel of build 3 refused: no reason given",
        ),
        (
            outcome("REFUSED", Some("")),
            Level::Error,
            "the cancel of build 3 refused: no reason given",
        ),
        (
            outcome("FAILED", None),
            Level::Error,
            "could not cancel build 3: no reason given",
        ),
        (
            outcome("FAILED", Some("dead-lettered")),
            Level::Error,
            "could not cancel build 3: dead-lettered",
        ),
    ];
    for (o, level, text) in cases {
        let mut a = on_builds();
        cancelling(&mut a);
        now(&mut a, Msg::CancelBuildSent("key-1".into(), Ok(receipt())));
        now(&mut a, Msg::CancelBuildOutcome("key-1".into(), Ok(o)));
        assert_eq!(told(&a), Some((level, text.into())));
        assert!(a.ops.builds.cancels.is_empty(), "{text}");
    }
}

#[test]
fn a_state_this_client_does_not_know_is_read_again() {
    let mut a = on_builds();
    cancelling(&mut a);
    now(&mut a, Msg::CancelBuildSent("key-1".into(), Ok(receipt())));
    let fx = now(
        &mut a,
        Msg::CancelBuildOutcome("key-1".into(), Ok(outcome("NEW", None))),
    );
    assert!(matches!(work(fx)[..], [Effect::PollCancelBuild { .. }]));
}

#[test]
fn a_cancel_never_decided_stops_being_read_and_says_so() {
    let mut a = on_builds();
    cancelling(&mut a);
    now(&mut a, Msg::CancelBuildSent("key-1".into(), Ok(receipt())));
    for _ in 1..MAX_CANCEL_POLLS {
        let fx = now(
            &mut a,
            Msg::CancelBuildOutcome("key-1".into(), Ok(outcome("WAITING", None))),
        );
        assert_eq!(work(fx).len(), 1);
    }
    let fx = now(
        &mut a,
        Msg::CancelBuildOutcome("key-1".into(), Ok(outcome("WAITING", None))),
    );
    assert_eq!(work(fx), vec![]);
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "the cancel of build 3 is still pending: Gordon has not said yet what became of it"
                .into()
        ))
    );
    assert!(a.ops.builds.cancels.is_empty());
}

#[test]
fn a_lost_send_keeps_its_key_for_the_next_cancel_and_a_refusal_drops_it() {
    let mut a = on_builds();
    cancelling(&mut a);
    let lost = Err(ApiError::Transport("reset".into()));
    assert_eq!(
        work(now(&mut a, Msg::CancelBuildSent("key-1".into(), lost))),
        vec![]
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "the cancel of build 3: no answer from Gordon (cannot reach Gordon: reset), it may or may not have arrived: cancel again to resend under the same key"
                .into()
        ))
    );
    a.new_key = || "key-2".into();
    assert_eq!(
        cancelling(&mut a),
        vec![Effect::CancelBuild {
            id: "3".into(),
            key: "key-1".into()
        }],
        "the same key again"
    );
    let refused = Err(ApiError::Forbidden("no".into()));
    now(&mut a, Msg::CancelBuildSent("key-1".into(), refused));
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "the cancel of build 3 refused: Gordon refused the request: no".into()
        ))
    );
    assert_eq!(
        cancelling(&mut a),
        vec![Effect::CancelBuild {
            id: "3".into(),
            key: "key-2".into()
        }],
        "a new key after a refusal"
    );
}

#[test]
fn an_unreadable_outcome_is_told_and_dropped() {
    let mut a = on_builds();
    cancelling(&mut a);
    now(&mut a, Msg::CancelBuildSent("key-1".into(), Ok(receipt())));
    let e = Err(ApiError::Forbidden("no".into()));
    assert_eq!(
        work(now(&mut a, Msg::CancelBuildOutcome("key-1".into(), e))),
        vec![]
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "cannot read what became of the cancel of build 3: Gordon refused the request: no"
                .into()
        ))
    );
    assert!(a.ops.builds.cancels.is_empty());
}

#[test]
fn answers_of_no_cancel_held_change_nothing() {
    let mut a = on_builds();
    assert_eq!(
        now(&mut a, Msg::CancelBuildSent("nope".into(), Ok(receipt()))),
        vec![]
    );
    let fx = now(
        &mut a,
        Msg::CancelBuildOutcome("nope".into(), Ok(outcome("RECORDED", None))),
    );
    assert_eq!(fx, vec![]);
    assert_eq!(told(&a), None);
}

#[test]
fn a_build_no_longer_listed_cannot_be_cancelled() {
    let mut a = on_builds();
    a.ask_cancel("9");
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, "build 9 is no longer listed".into()))
    );
    assert_eq!(a.ops.builds.build("4"), Some(&build("4", "queued")));
    assert_eq!(a.screen, Screen::Builds);
}
