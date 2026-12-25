use crossterm::event::KeyCode;

use super::*;
use crate::app::newtask::testing::*;
use crate::app::{Modal, Msg, Screen};
use crate::fixtures::{app, new_task_project, on_form, told};

#[test]
fn n_reads_the_options_then_opens_the_form_at_the_boards_project() {
    let mut a = app();
    a.board.project = Some("gordctl".into());
    let n = options_read(&mut a);
    assert_eq!(
        told(&a),
        Some((Level::Info, "reading what a new task may take…".into()))
    );
    assert_eq!(a.new_task, None, "not before the options are read");
    let options = vec![new_task_project("gordon"), new_task_project("gordctl")];
    update(&mut a, Msg::NewTaskOptions(n, Ok(options)));
    assert_eq!(form(&mut a).value(Field::Project), "gordctl");
    assert_eq!(nt(&a).stage, Stage::Editing);
}

#[test]
fn an_older_read_a_failed_one_or_no_project_opens_no_form() {
    let mut a = app();
    let first = options_read(&mut a);
    let second = options_read(&mut a);
    update(
        &mut a,
        Msg::NewTaskOptions(first, Ok(vec![new_task_project("g")])),
    );
    assert_eq!(a.new_task, None, "the first read was superseded");
    update(&mut a, Msg::NewTaskOptions(second, Err(lost())));
    assert_eq!(a.new_task, None);
    assert_eq!(
        told(&a),
        Some((Level::Error, "cannot reach Gordon: reset".into()))
    );
    let third = options_read(&mut a);
    update(&mut a, Msg::NewTaskOptions(third, Ok(vec![])));
    assert_eq!(a.new_task, None);
    assert_eq!(
        told(&a),
        Some((Level::Error, "no project takes new tasks".into()))
    );
}

#[test]
fn the_form_is_not_opened_over_a_dialog_opened_meanwhile_and_says_so() {
    let mut a = app();
    let n = options_read(&mut a);
    crate::fixtures::confirming(&mut a);
    update(
        &mut a,
        Msg::NewTaskOptions(n, Ok(vec![new_task_project("g")])),
    );
    assert_eq!(a.new_task, None);
    assert_eq!(told(&a), Some((Level::Info, FORM_NOT_OPENED.into())));
}

#[test]
fn a_save_with_a_problem_stays_with_it() {
    let mut a = on_form(&["gordon"]);
    assert_eq!(press(&mut a, KeyCode::Enter), vec![]);
    assert_eq!(nt(&a).problem.as_deref(), Some("Give the task a title."));
    assert_eq!(nt(&a).held, None, "no key is taken");
    assert_eq!(
        told(&a),
        Some((Level::Error, "Give the task a title.".into()))
    );
}

#[test]
fn a_save_sends_under_a_new_key_and_takes_no_key_while_sent() {
    let mut a = on_form(&["gordon"]);
    typed(&mut a, "Fix it");
    let (key, task) = created(&ctrl(&mut a, 's'));
    assert_eq!(key, "key-1");
    assert_eq!((task.title.as_str(), task.fields.send), ("Fix it", true));
    assert_eq!(nt(&a).stage, Stage::Sending);
    assert_eq!(typed(&mut a, "x"), vec![]);
    assert_eq!(press(&mut a, KeyCode::Enter), vec![]);
    assert_eq!(
        form(&mut a).title.text(),
        "Fix it",
        "the form is read-only once sent"
    );
}

#[test]
fn another_project_after_a_lost_answer_asks_first() {
    let mut a = on_form(&["gordon", "gordctl"]);
    typed(&mut a, "Fix it");
    let (key, _) = created(&press(&mut a, KeyCode::Enter));
    update(&mut a, Msg::CreateSent(key.clone(), Err(lost())));
    let f = form(&mut a);
    f.focus = Field::Project;
    f.cycle(1);
    assert_eq!(press(&mut a, KeyCode::Enter), vec![]);
    let Some(Modal::Confirm(c)) = &a.modal else {
        panic!("{:?}", a.modal)
    };
    assert_eq!(c.action, "Save in gordctl anyway");
    assert_eq!(
        c.task,
        "an earlier attempt may be stored in gordon: it could be created twice"
    );
    assert_eq!(press(&mut a, KeyCode::Char('n')), vec![]);
    assert!(
        a.modal.is_none() && a.new_task.is_some(),
        "no: back to the form"
    );
    press(&mut a, KeyCode::Enter);
    let (other, task) = created(&press(&mut a, KeyCode::Char('y')));
    assert_ne!(other, key);
    assert_eq!(task.project, "gordctl");
}

#[test]
fn another_project_after_a_sure_refusal_takes_a_new_key_at_once() {
    let mut a = on_form(&["gordon", "gordctl"]);
    typed(&mut a, "Fix it");
    let (key, _) = created(&press(&mut a, KeyCode::Enter));
    update(
        &mut a,
        Msg::CreateSent(key.clone(), Err(ApiError::GraphQL(vec!["no".into()]))),
    );
    let f = form(&mut a);
    f.focus = Field::Project;
    f.cycle(1);
    let (other, _) = created(&press(&mut a, KeyCode::Enter));
    assert_ne!(other, key);
}

#[test]
fn esc_asks_before_dropping_text_and_closes_an_empty_form() {
    let mut a = on_form(&["gordon"]);
    press(&mut a, KeyCode::Esc);
    assert_eq!((a.new_task.is_none(), a.modal.is_none()), (true, true));
    let mut a = on_form(&["gordon"]);
    typed(&mut a, "Fix it");
    press(&mut a, KeyCode::Esc);
    let Some(Modal::Confirm(c)) = &a.modal else {
        panic!("{:?}", a.modal)
    };
    assert_eq!((c.action.as_str(), c.task.as_str()), (DISCARD, "“Fix it”"));
    press(&mut a, KeyCode::Esc);
    assert!(a.new_task.is_some(), "no: the form stays");
    press(&mut a, KeyCode::Esc);
    press(&mut a, KeyCode::Char('y'));
    assert_eq!(a.new_task, None);
}

#[test]
fn quick_add_reads_the_line_once_the_typing_pauses_and_sends_its_reading() {
    let mut a = App::new("h".into(), crate::fixtures::counted_key).0;
    a.board.project = Some("gordctl".into());
    press(&mut a, KeyCode::Char('N'));
    let fx = typed(&mut a, "fix");
    let timers: Vec<u64> = fx
        .iter()
        .map(|e| match e {
            Effect::NewTask(NewTaskEffect::QuickAddTimer { edit, after }) => {
                assert_eq!(*after, quick::PARSE_DEBOUNCE);
                *edit
            }
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(timers.len(), 3);
    let last = *timers.last().unwrap();
    assert_eq!(
        update(&mut a, Msg::QuickAddTimer(timers[0])),
        vec![],
        "an older edit"
    );
    let fx = update(&mut a, Msg::QuickAddTimer(last));
    assert_eq!(
        fx,
        vec![Effect::NewTask(NewTaskEffect::Parse {
            line: "fix".into(),
            project: Some("gordctl".into()),
            edit: last,
        })]
    );
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        vec![],
        "not before its reading"
    );
    assert_eq!(
        nt(&a).problem.as_deref(),
        Some("Wait for Gordon's reading of the line.")
    );
    let reading = crate::fixtures::quick_reading("fix", "fix");
    update(&mut a, Msg::QuickAdd(last, Ok(reading)));
    let (key, task) = created(&press(&mut a, KeyCode::Enter));
    assert_eq!(key, "key-1");
    assert_eq!(
        (task.project.as_str(), task.title.as_str()),
        ("gordctl", "fix")
    );
    assert_eq!(
        update(&mut a, Msg::QuickAddTimer(last)),
        vec![],
        "once sent, no entry is quick"
    );
}

#[test]
fn quick_add_answers_reach_only_the_quick_add_line() {
    let mut a = on_form(&["gordon"]);
    assert_eq!(update(&mut a, Msg::QuickAddTimer(1)), vec![]);
    update(
        &mut a,
        Msg::QuickAdd(1, Ok(crate::fixtures::quick_reading("x", "x"))),
    );
    assert!(matches!(nt(&a).entry, Entry::Form(_)));
}

#[test]
fn esc_on_a_blank_quick_line_closes_it_and_on_text_asks() {
    let mut a = app();
    press(&mut a, KeyCode::Char('N'));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.new_task, None);
    press(&mut a, KeyCode::Char('N'));
    typed(&mut a, "x");
    press(&mut a, KeyCode::Esc);
    assert!(matches!(&a.modal, Some(Modal::Confirm(c)) if c.task == "“x”"));
}

#[test]
fn a_paste_goes_to_the_focused_text_one_line_in_a_title() {
    let mut a = on_form(&["gordon"]);
    assert_eq!(a.paste("one\ntwo"), vec![]);
    assert_eq!(form(&mut a).title.text(), "one two");
    press(&mut a, KeyCode::Tab);
    a.paste("a\nb");
    assert_eq!(form(&mut a).description.text(), "a\nb");
    form(&mut a).focus = Field::Mode;
    a.paste("x");
    assert_eq!(form(&mut a).mode, "DO", "a choice takes no paste");
    let mut a = app();
    press(&mut a, KeyCode::Char('N'));
    let fx = a.paste("fix\r\nit");
    assert!(
        matches!(
            &fx[..],
            [Effect::NewTask(NewTaskEffect::QuickAddTimer { .. })]
        ),
        "{fx:?}"
    );
    let Some(Entry::Quick(q)) = a.new_task.as_ref().map(|nt| &nt.entry) else {
        panic!()
    };
    assert_eq!(q.line.text(), "fix  it");
}

#[test]
fn a_paste_once_sent_or_under_a_dialog_is_dropped() {
    let (mut a, _) = saved("Fix it");
    a.paste("more");
    assert_eq!(form(&mut a).title.text(), "Fix it");
    let mut a = on_form(&["gordon"]);
    crate::fixtures::confirming(&mut a);
    a.paste("more");
    assert_eq!(form(&mut a).title.text(), "");
}

#[test]
fn the_board_takes_n_and_shift_n_and_a_task_page_neither() {
    let mut a = app();
    a.screen = Screen::Board;
    assert!(matches!(
        &press(&mut a, KeyCode::Char('n'))[..],
        [Effect::NewTask(NewTaskEffect::LoadOptions(_))]
    ));
    press(&mut a, KeyCode::Char('N'));
    assert!(matches!(nt(&a).entry, Entry::Quick(_)));
    let mut a = crate::fixtures::on_task(&["ASK"]);
    assert_eq!(press(&mut a, KeyCode::Char('n')), vec![]);
    press(&mut a, KeyCode::Char('N'));
    assert_eq!(a.new_task, None);
}
