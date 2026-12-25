use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::newtask::NewTaskProject;
use crate::fixtures::new_task_project;

fn form(projects: &[NewTaskProject], at: Option<&str>) -> Form {
    Form::new(projects.to_vec(), at).unwrap()
}

/// The form on projects gordon and gordctl, the first chosen.
fn two() -> Form {
    form(
        &[new_task_project("gordon"), new_task_project("gordctl")],
        None,
    )
}

fn key(f: &mut Form, code: KeyCode, mods: KeyModifiers) -> Done {
    let k = KeyEvent::new(code, mods);
    let action = crate::app::keymap::lookup(&[&crate::app::keymap::FORM], &k);
    f.key(action, k)
}

fn press(f: &mut Form, code: KeyCode) -> Done {
    key(f, code, KeyModifiers::NONE)
}

fn typed(f: &mut Form, s: &str) {
    for c in s.chars() {
        press(f, KeyCode::Char(c));
    }
}

#[test]
fn the_form_opens_at_the_projects_defaults_on_the_title() {
    let f = form(
        &[new_task_project("gordon"), new_task_project("gordctl")],
        Some("gordctl"),
    );
    assert_eq!(f.value(Field::Project), "gordctl");
    assert_eq!(f.focus, Field::Title);
    assert_eq!((f.mode.as_str(), f.auto_merge), ("DO", true));
    assert_eq!(f.agent, "");
    assert_eq!(
        form(&[new_task_project("gordon")], Some("nope")).value(Field::Project),
        "gordon",
        "a project the options lack falls back to the first"
    );
    assert_eq!(Form::new(vec![], None), None);
}

#[test]
fn only_the_fields_with_something_to_choose_are_shown() {
    let mut f = two();
    assert_eq!(
        f.fields(),
        [
            Field::Project,
            Field::Title,
            Field::Description,
            Field::Mode,
            Field::Agent,
            Field::Effort,
            Field::Cores,
            Field::Account,
            Field::Local,
            Field::ManualSteps,
            Field::AutoMerge,
        ],
        "no memory choice, no ops target for a DO task"
    );
    f.agent = "codex".into();
    let fields = f.fields();
    assert!(!fields.contains(&Field::Effort) && !fields.contains(&Field::Account));
}

#[test]
fn defaults_are_named_by_what_they_take() {
    let mut f = two();
    assert_eq!(f.shown(Field::Agent), "default (claude-opus)");
    assert_eq!(f.shown(Field::Effort), "default (high)");
    assert_eq!(f.shown(Field::Cores), "default (small)");
    assert_eq!(f.shown(Field::Account), "default (primary)");
    assert_eq!(f.shown(Field::Mode), "do");
    f.agent = "claude-opus".into();
    assert_eq!(
        f.shown(Field::Effort),
        "the agent's own",
        "the project's effort is its default agent's"
    );
    f.options[0].default_agent = None;
    f.agent.clear();
    assert_eq!(f.shown(Field::Agent), "none: pick one");
    f.options[0].cores[0].default = false;
    assert_eq!(f.shown(Field::Cores), "default");
}

#[test]
fn choices_cycle_round_with_the_default_first() {
    let mut f = two();
    f.focus = Field::Agent;
    assert_eq!(f.choices(Field::Agent), ["", "claude-opus", "codex"]);
    f.cycle(1);
    assert_eq!(f.agent, "claude-opus");
    f.cycle(1);
    f.cycle(1);
    assert_eq!(f.agent, "", "round to the default");
    f.cycle(-1);
    assert_eq!(f.agent, "codex");
    f.focus = Field::Local;
    f.cycle(-1);
    assert!(f.local, "a yes/no field flips either way");
    f.focus = Field::Title;
    f.cycle(1);
    assert_eq!(f.title.text(), "", "a typed field has no choice");
}

#[test]
fn a_choice_the_new_agent_does_not_take_goes_back_to_its_default() {
    let mut f = two();
    f.effort = "low".into();
    f.account = "spare".into();
    f.focus = Field::Agent;
    f.cycle(-1);
    assert_eq!(f.agent, "codex");
    assert_eq!((f.effort.as_str(), f.account.as_str()), ("", ""));
}

#[test]
fn another_project_settles_the_choices_and_takes_its_auto_merge_default() {
    let mut other = new_task_project("gordctl");
    other.default_auto_merge = false;
    other.modes = vec!["DO".into()];
    other.agents.truncate(1);
    other.cores.clear();
    let mut f = form(&[new_task_project("gordon"), other], None);
    f.mode = "ASK".into();
    f.agent = "codex".into();
    f.cores = "large".into();
    f.auto_merge = false;
    f.focus = Field::Project;
    f.cycle(1);
    assert_eq!(f.value(Field::Project), "gordctl");
    assert_eq!(f.mode, "DO", "a mode the project lacks is its default");
    assert_eq!(f.agent, "", "an agent it lacks is its default");
    assert_eq!(f.cores, "");
    assert!(!f.auto_merge);
    f.cycle(1);
    assert!(f.auto_merge, "back on gordon, its default");
}

#[test]
fn cycling_onto_the_same_project_keeps_the_auto_merge_chosen() {
    let mut f = form(&[new_task_project("gordon")], None);
    f.auto_merge = false;
    f.focus = Field::Project;
    f.cycle(1);
    assert_eq!(f.value(Field::Project), "gordon");
    assert!(!f.auto_merge);
}

#[test]
fn an_ops_task_takes_the_projects_first_target_and_another_mode_none() {
    let mut p = new_task_project("gordon");
    p.modes.push("OPS".into());
    p.ops_targets = vec!["CLUSTER".into(), "AWS".into()];
    let mut f = form(&[p], None);
    f.focus = Field::Mode;
    f.cycle(-1);
    assert_eq!((f.mode.as_str(), f.ops_target.as_str()), ("OPS", "CLUSTER"));
    assert!(f.fields().contains(&Field::OpsTarget));
    assert_eq!(f.shown(Field::OpsTarget), "cluster");
    f.focus = Field::OpsTarget;
    f.cycle(1);
    assert_eq!(f.ops_target, "AWS");
    f.focus = Field::Mode;
    f.cycle(1);
    assert_eq!((f.mode.as_str(), f.ops_target.as_str()), ("DO", ""));
}

#[test]
fn a_draft_that_cannot_be_saved_says_why() {
    let mut f = two();
    assert_eq!(f.problem().as_deref(), Some("Give the task a title."));
    f.title.set_text("   ");
    assert_eq!(f.problem().as_deref(), Some("Give the task a title."));
    f.title.set_text(&"t".repeat(MAX_TITLE_BYTES));
    assert_eq!(f.problem(), None, "a title at the limit");
    f.title.set_text(&"t".repeat(MAX_TITLE_BYTES + 1));
    assert_eq!(
        f.problem().as_deref(),
        Some("The title is longer than 250 bytes.")
    );
    f.title.set_text("Fix it");
    f.description.set_text(&"d".repeat(MAX_DESCRIPTION_BYTES));
    assert_eq!(f.problem(), None, "a description at the limit");
    f.description
        .set_text(&"d".repeat(MAX_DESCRIPTION_BYTES + 1));
    assert_eq!(
        f.problem().as_deref(),
        Some("The description is longer than 16384 bytes.")
    );
    f.description.set_text("");
    f.options[0].default_agent = None;
    assert_eq!(
        f.problem().as_deref(),
        Some("gordon has no default agent: pick one.")
    );
    f.options[0].default_agent = Some("codex".into());
    f.mode = OPS.into();
    assert_eq!(f.problem().as_deref(), Some("Pick an ops target."));
    assert_eq!(f.request(false), Err("Pick an ops target.".into()));
}

#[test]
fn a_request_sends_the_choices_made_and_leaves_the_defaults_out() {
    let mut f = two();
    f.title.set_text("  Fix it  ");
    f.description.set_text("why\n");
    let t = f.request(true).unwrap();
    assert_eq!(
        (t.project.as_str(), t.title.as_str(), t.description.as_str()),
        ("gordon", "Fix it", "why\n")
    );
    assert_eq!(
        t.fields,
        Fields {
            mode: Some("DO".into()),
            auto_merge: true,
            send: true,
            ..Fields::default()
        }
    );
    f.agent = "claude-opus".into();
    f.effort = "low".into();
    f.cores = "large".into();
    f.account = "spare".into();
    f.local = true;
    f.manual_steps = true;
    f.auto_merge = false;
    let fields = f.request(false).unwrap().fields;
    assert_eq!(
        fields,
        Fields {
            agent: Some("claude-opus".into()),
            mode: Some("DO".into()),
            effort: Some("low".into()),
            cores: Some("large".into()),
            account: Some("spare".into()),
            local: true,
            manual_steps: true,
            ..Fields::default()
        }
    );
}

#[test]
fn a_request_sends_the_memory_and_the_ops_target_chosen() {
    let mut p = new_task_project("gordon");
    p.modes.push(OPS.into());
    p.ops_targets = vec!["CLUSTER".into(), "AWS".into()];
    p.memory = vec![crate::api::newtask::Choice {
        name: "8G".into(),
        default: false,
    }];
    let mut f = form(&[p], None);
    f.title.set_text("Fix it");
    f.mode = OPS.into();
    f.ops_target = "AWS".into();
    f.memory = "8G".into();
    let fields = f.request(false).unwrap().fields;
    assert_eq!(
        fields,
        Fields {
            mode: Some(OPS.into()),
            ops_target: Some("AWS".into()),
            memory: Some("8G".into()),
            auto_merge: true,
            ..Fields::default()
        }
    );
}

#[test]
fn tab_moves_round_the_fields_shown_and_shift_tab_back() {
    let mut f = two();
    press(&mut f, KeyCode::Tab);
    assert_eq!(f.focus, Field::Description);
    key(&mut f, KeyCode::BackTab, KeyModifiers::SHIFT);
    key(&mut f, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(f.focus, Field::Project);
    key(&mut f, KeyCode::BackTab, KeyModifiers::SHIFT);
    assert_eq!(f.focus, Field::AutoMerge, "round to the last");
    press(&mut f, KeyCode::Tab);
    assert_eq!(f.focus, Field::Project);
}

#[test]
fn text_fields_take_typing_and_only_the_description_new_lines() {
    let mut f = two();
    typed(&mut f, "a b");
    press(&mut f, KeyCode::Left);
    assert_eq!(
        key(&mut f, KeyCode::Enter, KeyModifiers::ALT),
        Done::Nothing
    );
    key(&mut f, KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert_eq!(
        key(&mut f, KeyCode::Enter, KeyModifiers::SHIFT),
        Done::Save { send: false },
        "Shift+Enter in the title saves"
    );
    typed(&mut f, "x");
    assert_eq!(f.title.text(), "a xb", "space typed, the cursor moved left");
    press(&mut f, KeyCode::Tab);
    typed(&mut f, "one");
    key(&mut f, KeyCode::Enter, KeyModifiers::ALT);
    key(&mut f, KeyCode::Char('j'), KeyModifiers::CONTROL);
    assert_eq!(
        key(&mut f, KeyCode::Enter, KeyModifiers::SHIFT),
        Done::Nothing
    );
    assert_eq!(f.description.text(), "one\n\n\n");
}

#[test]
fn enter_saves_ctrl_s_saves_and_sends_esc_closes() {
    let mut f = two();
    assert_eq!(press(&mut f, KeyCode::Enter), Done::Save { send: false });
    assert_eq!(
        key(&mut f, KeyCode::Char('s'), KeyModifiers::CONTROL),
        Done::Save { send: true }
    );
    assert_eq!(press(&mut f, KeyCode::Esc), Done::Close);
}

#[test]
fn the_arrows_and_space_change_a_choice() {
    let mut f = two();
    f.focus = Field::Mode;
    press(&mut f, KeyCode::Right);
    assert_eq!(f.mode, "ASK");
    press(&mut f, KeyCode::Char(' '));
    assert_eq!(f.mode, "DO");
    press(&mut f, KeyCode::Left);
    assert_eq!(f.mode, "ASK");
    typed(&mut f, "zz");
    assert_eq!((f.mode.as_str(), f.title.text()), ("ASK", ""));
}

#[test]
fn has_text_reads_the_title_and_the_description() {
    let mut f = two();
    f.title.set_text(" ");
    assert!(!f.has_text());
    f.description.set_text("d");
    assert!(f.has_text());
}
