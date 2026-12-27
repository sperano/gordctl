use crossterm::event::KeyCode;

use super::*;
use crate::api::model::{CommandOutcome, CommandReceipt, TaskTag};
use crate::app::Msg;
use crate::app::outbox::OUTCOME_POLL_INTERVAL;
use crate::app::settings::testing::*;
use crate::fixtures::{app, on_task, settings_read, task, told};

#[test]
fn the_menu_lists_the_settings_with_their_values_now() {
    let a = menu_of(settings_read("BACKLOG"));
    let p = shown(&a);
    assert_eq!(p.title, "Settings · #151 Rust TUI");
    assert_eq!(
        p.items,
        [
            "Agent",
            "Mode",
            "Account",
            "Cores and memory",
            "Priority",
            "Tags",
            "Snooze",
            "Description",
            "Add a relation"
        ]
    );
    assert_eq!(
        p.notes,
        [
            "claude-opus",
            "do",
            "default",
            "cores default · memory default",
            "none",
            "ux",
            "",
            "",
            ""
        ]
    );
}

#[test]
fn an_older_read_or_one_after_a_dialog_opened_is_dropped() {
    let mut a = on_task(&["DO"]);
    let fx = press(&mut a, KeyCode::Char('s'));
    let [Effect::LoadSettings { request: first, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    let fx = press(&mut a, KeyCode::Char('s'));
    let [
        Effect::LoadSettings {
            request: second, ..
        },
    ] = fx[..]
    else {
        panic!("{fx:?}")
    };
    let read = || Ok(Some(Box::new(settings_read("BACKLOG"))));
    update(&mut a, Msg::Settings(first, read()));
    assert_eq!(a.modal, None);
    a.confirm_on(
        "Cancel the task's run",
        "#151".into(),
        crate::app::Confirmed::Discard,
    );
    update(&mut a, Msg::Settings(second, read()));
    assert!(matches!(a.modal, Some(Modal::Confirm(_))));
}

#[test]
fn a_failed_settings_read_is_told_and_opens_no_menu() {
    let mut a = on_task(&["DO"]);
    let fx = press(&mut a, KeyCode::Char('s'));
    let [Effect::LoadSettings { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    let lost = Err(ApiError::Transport("reset".into()));
    update(&mut a, Msg::Settings(request, lost));
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Error, "cannot reach Gordon: reset".into()))
    );
}

#[test]
fn no_task_or_no_setting_is_told() {
    let mut a = on_task(&["DO"]);
    let fx = press(&mut a, KeyCode::Char('s'));
    let [Effect::LoadSettings { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    update(&mut a, Msg::Settings(request, Ok(None)));
    assert_eq!(told(&a), Some((Level::Error, "no such task".into())));
    let fx = press(&mut a, KeyCode::Char('s'));
    let [Effect::LoadSettings { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    let mut s = settings_read("BACKLOG");
    s.task.archived = true;
    update(&mut a, Msg::Settings(request, Ok(Some(Box::new(s)))));
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, "no setting fits #151 Rust TUI now".into()))
    );
}

#[test]
fn an_agent_chosen_is_queued_and_followed_to_its_outcome() {
    let mut a = setting(settings_read("BACKLOG"), "Agent");
    assert_eq!(items(&a), ["claude-opus", "codex"]);
    assert_eq!(notes(&a), ["now", ""]);
    let fx = choose(&mut a, "codex");
    assert_eq!(fx, sent(Command::SetAgent("codex".into())));
    let receipt = CommandReceipt {
        task: "151".into(),
        command: "setAgent".into(),
        duplicate: false,
    };
    let fx = update(&mut a, Msg::CommandSent("key-1".into(), Ok(receipt)));
    assert_eq!(
        fx,
        [Effect::PollOutcome {
            id: "151".into(),
            key: "key-1".into(),
            after: OUTCOME_POLL_INTERVAL,
        }]
    );
    let outcome = CommandOutcome {
        state: "RECORDED".into(),
        unchanged: false,
        reason: None,
    };
    update(&mut a, Msg::Outcome("key-1".into(), Ok(outcome)));
    assert_eq!(
        told(&a),
        Some((Level::Success, "agent change on #151 Rust TUI done".into()))
    );
}

#[test]
fn a_mode_is_do_or_ops_with_each_target_the_task_takes() {
    let mut s = settings_read("BACKLOG");
    s.task.mode = "OPS".into();
    s.task.ops_target = Some("AWS".into());
    let mut a = setting(s, "Mode");
    assert_eq!(items(&a), ["do", "ops · cluster", "ops · aws"]);
    assert_eq!(highlighted(&a), "ops · aws");
    assert_eq!(
        choose(&mut a, "cluster"),
        sent(Command::SetMode {
            mode: "OPS".into(),
            ops_target: Some("CLUSTER".into())
        })
    );
    let mut a = setting(settings_read("BACKLOG"), "Mode");
    assert_eq!(highlighted(&a), "do");
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        sent(Command::SetMode {
            mode: "DO".into(),
            ops_target: None
        })
    );
}

#[test]
fn an_account_is_one_the_runner_lists_or_the_default() {
    let mut a = setting(settings_read("BACKLOG"), "Account");
    assert_eq!(items(&a), ["default", "team", "spare"]);
    assert_eq!(notes(&a), ["now", "the default", ""]);
    assert_eq!(
        choose(&mut a, "spare"),
        sent(Command::SetAccount("spare".into()))
    );
    let mut s = settings_read("BACKLOG");
    s.task.account = Some("team".into());
    let mut a = setting(s, "Account");
    assert_eq!(notes(&a), ["", "now, the default", ""]);
    assert_eq!(highlighted(&a), "team");
    assert_eq!(
        choose(&mut a, "default"),
        sent(Command::SetAccount(String::new()))
    );
}

#[test]
fn resources_are_the_cores_then_the_memory_sent_together() {
    let mut a = setting(settings_read("BACKLOG"), "Cores");
    assert_eq!(shown(&a).title, "Cores · #151 Rust TUI");
    assert_eq!(items(&a), ["default", "small", "large"]);
    assert_eq!(choose(&mut a, "large"), []);
    assert_eq!(shown(&a).title, "Memory · #151 Rust TUI");
    assert_eq!(items(&a), ["default", "8Gi"]);
    assert_eq!(
        choose(&mut a, "8Gi"),
        sent(Command::SetResources {
            cores: "large".into(),
            memory: "8Gi".into()
        })
    );
}

#[test]
fn a_resource_without_choices_keeps_the_tasks_own() {
    let mut s = settings_read("BACKLOG");
    s.task.memory_choices.clear();
    s.task.memory = Some("4Gi".into());
    let mut a = setting(s, "Cores");
    assert_eq!(
        choose(&mut a, "small"),
        sent(Command::SetResources {
            cores: "small".into(),
            memory: "4Gi".into()
        })
    );
    let mut s = settings_read("BACKLOG");
    s.task.core_choices.clear();
    s.task.cores = Some("2".into());
    let mut a = setting(s, "Cores");
    assert_eq!(shown(&a).title, "Memory · #151 Rust TUI");
    assert_eq!(
        choose(&mut a, "default"),
        sent(Command::SetResources {
            cores: "2".into(),
            memory: String::new()
        })
    );
}

#[test]
fn a_priority_is_written_and_the_page_shows_the_task_returned() {
    let mut a = setting(settings_read("BACKLOG"), "Priority");
    assert_eq!(items(&a), ["none", "low", "normal", "high", "urgent"]);
    let edit = TaskEdit::Priority(Some("HIGH".into()));
    assert_eq!(choose(&mut a, "high"), edited(&a, edit.clone()));
    let answer = EditedTask {
        id: "151".into(),
        priority: Some("HIGH".into()),
        tags: vec![TaskTag {
            name: "api".into(),
            color: "#00ff00".into(),
        }],
        snoozed_until: Some("2027-01-04T08:00:00Z".into()),
        snoozed_until_unblocked: true,
    };
    let n = a.requests;
    update(
        &mut a,
        Msg::TaskEdited(n, target(), edit, Ok(answer.clone())),
    );
    let t = a.task.as_ref().unwrap().task.as_ref().unwrap();
    assert_eq!(t.priority, answer.priority);
    assert_eq!(t.tags, answer.tags);
    assert_eq!(t.snoozed_until, answer.snoozed_until);
    assert!(t.snoozed_until_unblocked);
    assert_eq!(
        told(&a),
        Some((Level::Success, "priority on #151 Rust TUI done".into()))
    );
}

#[test]
fn an_older_edit_answering_last_leaves_the_newer_answer_shown() {
    let mut a = setting(settings_read("BACKLOG"), "Priority");
    choose(&mut a, "low");
    let older = a.requests;
    a = reopen(a, "Priority");
    choose(&mut a, "high");
    let newer = a.requests;
    assert!(older < newer, "each edit is its own request");
    let answer = |p: &str| {
        Ok(EditedTask {
            id: "151".into(),
            priority: Some(p.into()),
            tags: vec![],
            snoozed_until: None,
            snoozed_until_unblocked: false,
        })
    };
    let edit = TaskEdit::Priority(None);
    update(
        &mut a,
        Msg::TaskEdited(newer, target(), edit.clone(), answer("HIGH")),
    );
    update(
        &mut a,
        Msg::TaskEdited(older, target(), edit, answer("LOW")),
    );
    let t = a.task.as_ref().unwrap().task.as_ref().unwrap();
    assert_eq!(t.priority.as_deref(), Some("HIGH"));
    assert_eq!(
        told(&a),
        Some((Level::Success, "priority on #151 Rust TUI done".into())),
        "the older edit is still told"
    );
}

#[test]
fn a_newer_edit_of_another_task_does_not_hide_this_tasks_answer() {
    let mut a = app();
    a.open_task("9".into());
    let g = a.task.as_ref().unwrap().generation;
    update(
        &mut a,
        Msg::Task(g, Ok(Some((Box::new(task("9", &["DO"], vec![])), false)))),
    );
    let other = Target {
        id: "9".into(),
        label: "#9 Other".into(),
    };
    let answer = |id: &str, p: &str| {
        Ok(EditedTask {
            id: id.into(),
            priority: Some(p.into()),
            tags: vec![],
            snoozed_until: None,
            snoozed_until_unblocked: false,
        })
    };
    let edit = TaskEdit::Priority(None);
    update(
        &mut a,
        Msg::TaskEdited(4, other, edit.clone(), answer("9", "HIGH")),
    );
    a.open_task("151".into());
    let g = a.task.as_ref().unwrap().generation;
    update(
        &mut a,
        Msg::Task(g, Ok(Some((Box::new(task("151", &["DO"], vec![])), false)))),
    );
    update(
        &mut a,
        Msg::TaskEdited(3, target(), edit, answer("151", "LOW")),
    );
    let t = a.task.as_ref().unwrap().task.as_ref().unwrap();
    assert_eq!(t.priority.as_deref(), Some("LOW"));
}

#[test]
fn the_priority_picker_starts_on_the_tasks_and_none_clears_it() {
    let mut s = settings_read("BACKLOG");
    s.task.priority = Some("URGENT".into());
    let mut a = setting(s, "Priority");
    assert_eq!(highlighted(&a), "urgent");
    assert_eq!(choose(&mut a, "none"), edited(&a, TaskEdit::Priority(None)));
}

#[test]
fn an_edit_of_another_task_leaves_the_page_as_it_is() {
    let mut a = on_task(&["DO"]);
    let answer = EditedTask {
        id: "9".into(),
        priority: Some("LOW".into()),
        tags: vec![],
        snoozed_until: None,
        snoozed_until_unblocked: false,
    };
    let other = Target {
        id: "9".into(),
        label: "#9 Other".into(),
    };
    update(
        &mut a,
        Msg::TaskEdited(1, other, TaskEdit::Priority(None), Ok(answer)),
    );
    let t = a.task.as_ref().unwrap().task.as_ref().unwrap();
    assert_eq!(t.priority, None);
}

#[test]
fn a_refused_or_lost_edit_is_told() {
    let mut a = on_task(&["DO"]);
    let refused = Err(ApiError::GraphQL(vec!["archived".into()]));
    update(
        &mut a,
        Msg::TaskEdited(1, target(), TaskEdit::Unsnooze, refused),
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "end of the snooze on #151 Rust TUI refused: archived".into()
        ))
    );
    let lost = Err(ApiError::Transport("reset".into()));
    update(
        &mut a,
        Msg::TaskEdited(1, target(), TaskEdit::Tags(vec![]), lost),
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "tags on #151 Rust TUI: no answer from Gordon (cannot reach Gordon: reset): choose it again"
                .into()
        ))
    );
}

#[test]
fn tags_start_marked_as_the_task_has_them_and_send_the_marked_set() {
    let mut a = setting(settings_read("BACKLOG"), "Tags");
    let p = shown(&a);
    assert!(p.multi);
    assert_eq!(p.items, ["no tags", "api", "ux"]);
    assert_eq!(p.marked.iter().copied().collect::<Vec<_>>(), [2]);
    assert_eq!(highlighted(&a), "api");
    press(&mut a, KeyCode::Tab);
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        edited(&a, TaskEdit::Tags(vec!["api".into(), "ux".into()]))
    );
}

#[test]
fn no_tags_chosen_clears_them() {
    let mut a = setting(settings_read("BACKLOG"), "Tags");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Up);
    press(&mut a, KeyCode::Up);
    assert_eq!(highlighted(&a), "no tags");
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        edited(&a, TaskEdit::Tags(vec![]))
    );
}

#[test]
fn unmarking_every_tag_clears_them_whatever_is_highlighted() {
    let mut a = setting(settings_read("BACKLOG"), "Tags");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Up);
    assert_eq!(highlighted(&a), "api");
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        edited(&a, TaskEdit::Tags(vec![]))
    );
}

#[test]
fn no_tags_marked_clears_them_even_with_other_tags_marked() {
    let mut a = setting(settings_read("BACKLOG"), "Tags");
    press(&mut a, KeyCode::Up);
    assert_eq!(highlighted(&a), "no tags");
    press(&mut a, KeyCode::Tab);
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        edited(&a, TaskEdit::Tags(vec![]))
    );
}

#[test]
fn a_tag_picker_never_marked_and_filtered_to_nothing_stays_open() {
    let mut s = settings_read("BACKLOG");
    s.task.tags.clear();
    let mut a = setting(s, "Tags");
    typed(&mut a, "zzz");
    assert_eq!(press(&mut a, KeyCode::Enter), []);
    assert!(matches!(a.modal, Some(Modal::Picker(_))));
}

#[test]
fn a_tag_only_the_task_carries_is_offered_too() {
    let mut s = settings_read("BACKLOG");
    s.tags = vec!["api".into()];
    let a = setting(s, "Tags");
    assert_eq!(items(&a), ["no tags", "api", "ux"]);
}

#[test]
fn a_snooze_is_by_days_until_unblocked_or_until_a_date() {
    let mut a = setting(settings_read("BACKLOG"), "Snooze");
    assert_eq!(
        items(&a),
        [
            "1 day",
            "3 days",
            "7 days",
            "14 days",
            "30 days",
            SNOOZE_DATE
        ]
    );
    assert_eq!(
        choose(&mut a, "3 days"),
        edited(&a, TaskEdit::Snooze(Snooze::Days(3)))
    );
    let mut s = settings_read("BACKLOG");
    s.task.open_blockers = 2;
    let mut a = setting(s, "Snooze");
    assert_eq!(items(&a)[5], "until unblocked");
    assert_eq!(notes(&a)[5], "2 open");
    assert_eq!(
        choose(&mut a, "unblocked"),
        edited(&a, TaskEdit::Snooze(Snooze::UntilUnblocked))
    );
}

#[test]
fn the_end_of_a_snooze_is_written_at_once() {
    let mut s = settings_read("BACKLOG");
    s.task.snoozed_until_unblocked = true;
    let mut a = menu_of(s);
    assert_eq!(choose(&mut a, "End"), edited(&a, TaskEdit::Unsnooze));
    assert_eq!(a.modal, None);
}
