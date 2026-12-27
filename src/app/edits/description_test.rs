use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::super::testing::{choose, ctrl, menu_of, press, typed, update};
use super::super::{EditsEffect, EditsMsg};
use super::*;
use crate::api::settings::Settings;
use crate::app::{Modal, Msg};
use crate::fixtures::{settings_read, told};

/// The fixture's description as Gordon holds it.
fn held(text: &str, format: &str) -> TaskDescription {
    TaskDescription {
        id: "151".into(),
        description: Some(text.into()),
        description_format: format.into(),
    }
}

/// Task 151's page with the editor of the description of s open.
fn editing(s: Settings) -> App {
    let mut a = menu_of(s);
    assert_eq!(choose(&mut a, "Description"), []);
    a
}

fn editor(a: &App) -> &DescriptionEditor {
    a.description.as_ref().expect("the editor is open")
}

/// The fixture's editor with " more" typed at the end.
fn changed() -> App {
    let mut a = editing(settings_read("BACKLOG"));
    typed(&mut a, " more");
    a
}

/// Ctrl+S on a: the read of the description it checks first.
fn save(a: &mut App) -> u64 {
    match &ctrl(a, 's')[..] {
        [Effect::Edits(EditsEffect::ReadDescription { id, request })] if id == "151" => *request,
        other => panic!("{other:?}"),
    }
}

/// The write the editor sends.
fn written(a: &App, fx: &[Effect]) -> u64 {
    let text = editor(a).input.text().to_owned();
    match fx {
        [
            Effect::Edits(EditsEffect::SaveDescription {
                id,
                text: t,
                request,
            }),
        ] if id == "151" && *t == text => *request,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_editor_opens_markdown_as_it_is() {
    let a = editing(settings_read("BACKLOG"));
    let d = editor(&a);
    assert_eq!(d.input.text(), "GraphQL for *views*");
    assert_eq!(d.task.label, "#151 Rust TUI");
    assert!(!d.converted);
    assert_eq!(a.modal, None, "the menu closed");
}

#[test]
fn an_imported_html_description_opens_converted_and_says_so() {
    let mut s = settings_read("BACKLOG");
    s.task.description = Some("<p>Do <em>it</em></p><ul><li>a_b</li></ul>".into());
    s.task.description_format = "HTML".into();
    let a = editing(s);
    let d = editor(&a);
    assert_eq!(d.input.text(), "Do *it*\n\n- a\\_b");
    assert!(d.converted);
}

#[test]
fn saved_unchanged_nothing_is_sent_so_html_is_never_rewritten_unasked() {
    let mut s = settings_read("BACKLOG");
    s.task.description = Some("<p>x</p>".into());
    s.task.description_format = "HTML".into();
    let mut a = editing(s);
    assert_eq!(ctrl(&mut a, 's'), []);
    assert_eq!(a.description, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, "description unchanged: nothing sent".into()))
    );
}

#[test]
fn a_save_checks_gordons_description_first_and_writes_it_when_unchanged() {
    let mut a = changed();
    let n = save(&mut a);
    assert_eq!(editor(&a).stage, Stage::Checking(n));
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(
            n,
            Ok(Some(held("GraphQL for *views*", "MARKDOWN"))),
        )),
    );
    let w = written(&a, &fx);
    assert_eq!(editor(&a).stage, Stage::Saving(w));
    let stored = held("GraphQL for *views* more", "MARKDOWN");
    update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionSaved(w, Ok(stored))),
    );
    assert_eq!(a.description, None);
    let t = a.task.as_ref().unwrap().task.as_ref().unwrap();
    assert_eq!(t.description.as_deref(), Some("GraphQL for *views* more"));
    assert_eq!(t.description_format, "MARKDOWN");
    assert_eq!(
        told(&a),
        Some((Level::Success, "description of #151 Rust TUI saved".into()))
    );
}

#[test]
fn a_description_changed_on_gordon_asks_before_it_is_overwritten() {
    let mut a = changed();
    let n = save(&mut a);
    let now = held("someone else's", "MARKDOWN");
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(now)))),
    );
    assert_eq!(fx, []);
    let Some(Modal::Confirm(c)) = &a.modal else {
        panic!("{:?}", a.modal)
    };
    assert_eq!(
        (c.action.as_str(), c.task.as_str()),
        (OVERWRITE, "#151 Rust TUI")
    );
    assert_eq!(editor(&a).problem.as_deref(), Some(CHANGED));
    let fx = press(&mut a, KeyCode::Char('y'));
    written(&a, &fx);
    assert_eq!(editor(&a).problem, None);
}

#[test]
fn declining_the_overwrite_keeps_the_editor_and_its_text() {
    let mut a = changed();
    let n = save(&mut a);
    let now = held("GraphQL for *views*", "HTML");
    update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(now)))),
    );
    assert_eq!(
        press(&mut a, KeyCode::Char('n')),
        [],
        "a format change is a change"
    );
    assert_eq!(a.modal, None);
    let d = editor(&a);
    assert_eq!(
        (d.input.text(), d.stage),
        ("GraphQL for *views* more", Stage::Editing)
    );
    assert_eq!(d.problem.as_deref(), Some(CHANGED));
}

#[test]
fn a_failed_check_or_a_task_gone_writes_nothing() {
    let mut a = changed();
    let n = save(&mut a);
    let e = crate::api::ApiError::Transport("connection refused".into());
    let fx = update(&mut a, Msg::Edits(EditsMsg::DescriptionRead(n, Err(e))));
    assert_eq!(fx, []);
    assert_eq!(
        editor(&a).problem.as_deref(),
        Some(
            "cannot check Gordon's description (cannot reach Gordon: connection refused): Ctrl+S tries again"
        )
    );
    assert_eq!(editor(&a).stage, Stage::Editing);
    let n = save(&mut a);
    assert_eq!(
        update(&mut a, Msg::Edits(EditsMsg::DescriptionRead(n, Ok(None)))),
        []
    );
    assert_eq!(editor(&a).problem.as_deref(), Some("no such task"));
}

#[test]
fn a_lost_save_keeps_the_text_for_a_retry_and_a_refusal_says_why() {
    let mut a = changed();
    let n = save(&mut a);
    let base = held("GraphQL for *views*", "MARKDOWN");
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(base.clone())))),
    );
    let w = written(&a, &fx);
    let lost = crate::api::ApiError::Transport("timed out".into());
    assert!(lost.is_transient());
    update(&mut a, Msg::Edits(EditsMsg::DescriptionSaved(w, Err(lost))));
    let d = editor(&a);
    assert_eq!(d.stage, Stage::Editing);
    assert_eq!(d.input.text(), "GraphQL for *views* more");
    assert_eq!(
        d.problem.as_deref(),
        Some(
            "not saved: no answer from Gordon (cannot reach Gordon: timed out): Ctrl+S tries again"
        )
    );
    let n = save(&mut a);
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(base)))),
    );
    let w = written(&a, &fx);
    let refused = crate::api::ApiError::GraphQL(vec!["task archived".into()]);
    assert!(!refused.is_transient());
    update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionSaved(w, Err(refused))),
    );
    assert_eq!(
        editor(&a).problem.as_deref(),
        Some("refused: task archived")
    );
}

#[test]
fn a_lost_save_that_landed_is_no_change_on_gordon_when_retried() {
    let mut a = changed();
    let n = save(&mut a);
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(
            n,
            Ok(Some(held("GraphQL for *views*", "MARKDOWN"))),
        )),
    );
    let w = written(&a, &fx);
    let lost = crate::api::ApiError::Transport("timed out".into());
    update(&mut a, Msg::Edits(EditsMsg::DescriptionSaved(w, Err(lost))));
    typed(&mut a, "!");
    let n = save(&mut a);
    let landed = held("GraphQL for *views* more", "MARKDOWN");
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(landed.clone())))),
    );
    written(&a, &fx);
    assert_eq!(a.modal, None, "nothing to confirm");
    assert_eq!(editor(&a).base, landed);
}

#[test]
fn a_lost_saves_text_in_another_format_is_still_a_change() {
    let mut a = changed();
    let n = save(&mut a);
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(
            n,
            Ok(Some(held("GraphQL for *views*", "MARKDOWN"))),
        )),
    );
    let w = written(&a, &fx);
    let lost = crate::api::ApiError::Transport("timed out".into());
    update(&mut a, Msg::Edits(EditsMsg::DescriptionSaved(w, Err(lost))));
    let n = save(&mut a);
    let html = held("GraphQL for *views* more", "HTML");
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(html)))),
    );
    assert_eq!(fx, []);
    assert_eq!(editor(&a).problem.as_deref(), Some(CHANGED));
}

#[test]
fn a_refused_saves_text_is_still_a_change_when_retried() {
    let mut a = changed();
    let n = save(&mut a);
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(
            n,
            Ok(Some(held("GraphQL for *views*", "MARKDOWN"))),
        )),
    );
    let w = written(&a, &fx);
    let refused = crate::api::ApiError::GraphQL(vec!["task archived".into()]);
    update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionSaved(w, Err(refused))),
    );
    let n = save(&mut a);
    let typed_text = held("GraphQL for *views* more", "MARKDOWN");
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(typed_text)))),
    );
    assert_eq!(fx, [], "the refused text never landed: nothing is written");
    assert_eq!(editor(&a).problem.as_deref(), Some(CHANGED));
}

#[test]
fn an_answer_to_an_older_check_or_save_is_dropped() {
    let mut a = changed();
    let n = save(&mut a);
    let base = held("GraphQL for *views*", "MARKDOWN");
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n - 1, Ok(Some(base.clone())))),
    );
    assert_eq!(fx, []);
    assert_eq!(editor(&a).stage, Stage::Checking(n));
    let fx = update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionRead(n, Ok(Some(base)))),
    );
    let w = written(&a, &fx);
    update(
        &mut a,
        Msg::Edits(EditsMsg::DescriptionSaved(w + 1, Ok(held("x", "MARKDOWN")))),
    );
    assert_eq!(editor(&a).stage, Stage::Saving(w));
}

#[test]
fn a_text_over_gordons_bound_is_not_sent() {
    let mut a = editing(settings_read("BACKLOG"));
    a.paste(&"x".repeat(MAX_DESCRIPTION_BYTES));
    assert_eq!(ctrl(&mut a, 's'), []);
    let bytes = MAX_DESCRIPTION_BYTES + "GraphQL for *views*".len();
    assert_eq!(
        editor(&a).problem,
        Some(format!(
            "the description is {bytes} bytes, over Gordon's {MAX_DESCRIPTION_BYTES}"
        ))
    );
}

#[test]
fn esc_closes_at_once_unchanged_and_asks_first_with_changes() {
    let mut a = editing(settings_read("BACKLOG"));
    press(&mut a, KeyCode::Esc);
    assert_eq!(a.description, None);
    let mut b = changed();
    press(&mut b, KeyCode::Esc);
    let Some(Modal::Confirm(c)) = &b.modal else {
        panic!("{:?}", b.modal)
    };
    assert_eq!(c.action, DISCARD);
    press(&mut b, KeyCode::Char('n'));
    assert!(b.description.is_some(), "kept on no");
    press(&mut b, KeyCode::Esc);
    press(&mut b, KeyCode::Char('y'));
    assert_eq!((b.description.is_none(), b.modal.is_none()), (true, true));
}

#[test]
fn enter_is_a_new_line_and_the_keys_edit_the_text() {
    let mut a = editing(settings_read("BACKLOG"));
    press(&mut a, KeyCode::Enter);
    typed(&mut a, "x");
    a.key(KeyEvent::new(KeyCode::Enter, KeyModifiers::ALT));
    press(&mut a, KeyCode::Backspace);
    assert_eq!(editor(&a).input.text(), "GraphQL for *views*\nx");
    a.paste("\npasted");
    assert_eq!(editor(&a).input.text(), "GraphQL for *views*\nx\npasted");
}

#[test]
fn ctrl_g_hands_the_text_to_the_editor_and_takes_its_answer() {
    let mut a = changed();
    let fx = ctrl(&mut a, 'g');
    assert_eq!(
        fx,
        [Effect::Edits(EditsEffect::External {
            text: "GraphQL for *views* more".into()
        })]
    );
    update(&mut a, Msg::Edits(EditsMsg::External(Ok("from vi".into()))));
    assert_eq!(editor(&a).input.text(), "from vi");
    update(
        &mut a,
        Msg::Edits(EditsMsg::External(Err("vi: exit 1".into()))),
    );
    assert_eq!(editor(&a).input.text(), "from vi");
    assert_eq!(
        told(&a),
        Some((Level::Error, "editor failed, text kept: vi: exit 1".into()))
    );
}

#[test]
fn keys_and_pastes_wait_while_a_save_is_under_way() {
    let mut a = changed();
    let n = save(&mut a);
    assert_eq!(typed(&mut a, "zz"), []);
    a.paste("p");
    press(&mut a, KeyCode::Esc);
    update(&mut a, Msg::Edits(EditsMsg::External(Ok("late".into()))));
    let d = editor(&a);
    assert_eq!(
        (d.input.text(), d.stage),
        ("GraphQL for *views* more", Stage::Checking(n))
    );
}
