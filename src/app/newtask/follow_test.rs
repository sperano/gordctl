use crossterm::event::KeyCode;

use super::super::{MAX_CREATE_POLLS, NewTaskEffect, Stage};
use super::*;
use crate::app::newtask::testing::*;
use crate::app::{Msg, Screen};
use crate::fixtures::told;

#[test]
fn a_stored_task_is_followed_until_gordon_decides() {
    let (mut a, key) = saved("Fix it");
    let fx = update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    assert_eq!(fx, vec![poll_of(&key)]);
    assert_eq!(nt(&a).stage, Stage::Waiting { polls: 0 });
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "“Fix it” is stored in gordon: waiting for Gordon to create it".into()
        ))
    );
    let fx = update(
        &mut a,
        Msg::CreateOutcome(key.clone(), outcome("WAITING", None)),
    );
    assert_eq!(fx, vec![poll_of(&key)]);
    let fx = update(&mut a, Msg::CreateOutcome(key.clone(), Err(lost())));
    assert_eq!(fx, vec![poll_of(&key)], "a lost read is read again");
    let fx = update(
        &mut a,
        Msg::CreateOutcome(key.clone(), outcome("LATER", None)),
    );
    assert_eq!(fx, vec![poll_of(&key)], "a state this client does not know");
    assert_eq!(nt(&a).stage, Stage::Waiting { polls: 3 });
}

#[test]
fn past_the_last_poll_the_task_is_left_to_the_board() {
    let (mut a, key) = saved("Fix it");
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    a.new_task.as_mut().unwrap().stage = Stage::Waiting {
        polls: MAX_CREATE_POLLS - 1,
    };
    let fx = update(&mut a, Msg::CreateOutcome(key, outcome("WAITING", None)));
    assert_eq!(fx, vec![]);
    assert_eq!(a.new_task, None);
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "“Fix it” is on its way to gordon, but Gordon has not said whether it created it: look on the board".into()
        ))
    );
}

#[test]
fn a_created_task_is_found_by_its_title_and_opened() {
    let (mut a, key, fx) = recorded("Fix it");
    assert_eq!(
        fx,
        vec![Effect::NewTask(NewTaskEffect::Find {
            key: key.clone(),
            project: "gordon".into(),
            title: "Fix it".into(),
        })]
    );
    assert_eq!(nt(&a).stage, Stage::Finding);
    let fx = update(&mut a, Msg::CreatedFound(key, Ok(Some("321".into()))));
    assert_eq!(a.new_task, None);
    assert_eq!(a.screen, Screen::Task);
    assert_eq!(a.back, Screen::Inbox);
    assert_eq!(a.task.as_ref().unwrap().id, "321");
    assert!(fx.contains(&Effect::LoadTask {
        id: "321".into(),
        generation: a.task.as_ref().unwrap().generation
    }));
    assert_eq!(
        told(&a),
        Some((
            Level::Success,
            "“Fix it” was created in gordon as #321".into()
        ))
    );
}

#[test]
fn a_created_task_not_found_is_left_to_the_board() {
    let (mut a, key, _) = recorded("Fix it");
    assert_eq!(update(&mut a, Msg::CreatedFound(key, Ok(None))), vec![]);
    assert_eq!((a.new_task.is_none(), a.screen), (true, Screen::Inbox));
    assert_eq!(
        told(&a),
        Some((
            Level::Success,
            "“Fix it” was created in gordon: look on the board".into()
        ))
    );
    let (mut a, key, _) = recorded("Fix it");
    update(&mut a, Msg::CreatedFound(key, Err(lost())));
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "“Fix it” was created in gordon, but cannot find it (cannot reach Gordon: reset): look on the board".into()
        ))
    );
}

#[test]
fn a_refusal_keeps_the_form_with_its_reason_and_the_next_save_a_new_key() {
    let (mut a, key) = saved("Fix it");
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    let fx = update(
        &mut a,
        Msg::CreateOutcome(key.clone(), outcome("REFUSED", Some("no-ask-lane"))),
    );
    assert_eq!(fx, vec![]);
    let n = nt(&a);
    assert_eq!(n.stage, Stage::Editing);
    assert_eq!(
        n.problem.as_deref(),
        Some("not created in gordon: no-ask-lane")
    );
    assert_eq!(n.held, None);
    assert_eq!(
        told(&a),
        Some((Level::Error, "not created in gordon: no-ask-lane".into()))
    );
    let (next, _) = created(&press(&mut a, KeyCode::Enter));
    assert_ne!(next, key, "a decided key is not sent again");
    assert_eq!(nt(&a).problem, None, "a new save clears it");
}

#[test]
fn a_failure_keeps_the_form_with_its_reason() {
    let (mut a, key) = saved("Fix it");
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    update(
        &mut a,
        Msg::CreateOutcome(key, outcome("FAILED", Some("dead-lettered"))),
    );
    assert_eq!(
        nt(&a).problem.as_deref(),
        Some("not created in gordon: dead-lettered")
    );
}

#[test]
fn a_lost_answer_is_resent_under_the_same_key() {
    let (mut a, key) = saved("Fix it");
    assert_eq!(
        update(&mut a, Msg::CreateSent(key.clone(), Err(lost()))),
        vec![]
    );
    let n = nt(&a);
    assert_eq!(n.stage, Stage::Editing);
    assert!(n.held.as_ref().unwrap().uncertain);
    let why = "no answer from Gordon (cannot reach Gordon: reset): it may or may not have arrived, Enter resends it under the same key";
    assert_eq!(n.problem.as_deref(), Some(why));
    assert_eq!(told(&a), Some((Level::Error, why.into())));
    let (again, _) = created(&press(&mut a, KeyCode::Enter));
    assert_eq!(again, key);
}

#[test]
fn a_refused_save_stored_nothing_so_the_next_takes_a_new_key() {
    let (mut a, key) = saved("Fix it");
    let refused = ApiError::GraphQL(vec!["effort huge: unknown".into()]);
    update(&mut a, Msg::CreateSent(key.clone(), Err(refused)));
    assert_eq!(
        nt(&a).problem.as_deref(),
        Some("refused: effort huge: unknown")
    );
    assert_eq!(nt(&a).held, None);
    let (next, _) = created(&press(&mut a, KeyCode::Enter));
    assert_ne!(next, key);
}

#[test]
fn a_refusal_after_a_lost_answer_keeps_the_uncertain_key() {
    let (mut a, key) = saved("Fix it");
    update(&mut a, Msg::CreateSent(key.clone(), Err(lost())));
    press(&mut a, KeyCode::Enter);
    let refused = ApiError::GraphQL(vec!["no".into()]);
    update(&mut a, Msg::CreateSent(key.clone(), Err(refused)));
    let (again, _) = created(&press(&mut a, KeyCode::Enter));
    assert_eq!(again, key, "the first attempt may be stored under it");
}

#[test]
fn an_unreadable_outcome_is_asked_again_under_the_same_key() {
    let (mut a, key) = saved("Fix it");
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    let bad = ApiError::Decode("nope".into());
    update(&mut a, Msg::CreateOutcome(key.clone(), Err(bad)));
    let n = nt(&a);
    assert_eq!(n.stage, Stage::Editing);
    assert_eq!(
        n.problem.as_deref(),
        Some(
            "cannot read what became of it (unreadable answer from Gordon: nope): Enter asks again under the same key"
        )
    );
    let (again, _) = created(&press(&mut a, KeyCode::Enter));
    assert_eq!(again, key);
}

#[test]
fn a_duplicate_is_found_by_the_title_gordon_holds() {
    let (mut a, key) = saved("First");
    update(&mut a, Msg::CreateSent(key.clone(), Err(lost())));
    form(&mut a).title.set_text("Second");
    created(&press(&mut a, KeyCode::Enter));
    update(&mut a, Msg::CreateSent(key.clone(), receipt(true)));
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "Gordon already had “First” from an earlier attempt: anything changed since was not sent".into()
        ))
    );
    let fx = update(
        &mut a,
        Msg::CreateOutcome(key.clone(), outcome("RECORDED", None)),
    );
    assert!(
        matches!(&fx[..], [Effect::NewTask(NewTaskEffect::Find { title, .. })] if title == "First"),
        "{fx:?}"
    );
}

#[test]
fn a_first_receipt_after_a_lost_answer_holds_the_title_sent_last() {
    let (mut a, key) = saved("First");
    update(&mut a, Msg::CreateSent(key.clone(), Err(lost())));
    form(&mut a).title.set_text("Second");
    created(&press(&mut a, KeyCode::Enter));
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    let fx = update(&mut a, Msg::CreateOutcome(key, outcome("RECORDED", None)));
    assert!(
        matches!(&fx[..], [Effect::NewTask(NewTaskEffect::Find { title, .. })] if title == "Second"),
        "{fx:?}"
    );
}

#[test]
fn answers_for_another_key_or_stage_are_dropped() {
    let (mut a, key) = saved("Fix it");
    assert_eq!(
        update(&mut a, Msg::CreateSent("other".into(), receipt(false))),
        vec![]
    );
    assert_eq!(
        update(
            &mut a,
            Msg::CreateOutcome(key.clone(), outcome("RECORDED", None))
        ),
        vec![],
        "no outcome before the receipt"
    );
    assert_eq!(
        update(&mut a, Msg::CreatedFound(key.clone(), Ok(Some("1".into())))),
        vec![]
    );
    assert_eq!(nt(&a).stage, Stage::Sending);
    a.new_task = None;
    assert_eq!(update(&mut a, Msg::CreateSent(key, receipt(false))), vec![]);
}

#[test]
fn esc_once_sent_leaves_the_task_to_gordon() {
    let (mut a, key) = saved("Fix it");
    update(&mut a, Msg::CreateSent(key.clone(), receipt(false)));
    a.notices = crate::app::notice::Notices::default();
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.new_task, None);
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "“Fix it” is on its way to gordon: it shows on the board once Gordon created it".into()
        ))
    );
    assert_eq!(
        update(&mut a, Msg::CreateOutcome(key, outcome("RECORDED", None))),
        vec![]
    );
}
