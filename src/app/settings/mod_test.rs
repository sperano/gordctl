use super::*;
use crate::api::model::RunSummary;
use crate::fixtures::settings_read;

use Setting::{Account, Agent, Mode, Priority, Resources, Snooze, Tags, Unsnooze};

fn live_run() -> RunSummary {
    RunSummary {
        family: "task-implement".into(),
        state: "active".into(),
        phase: None,
        restartable: false,
    }
}

#[test]
fn an_open_task_takes_every_setting_it_has_choices_for() {
    let s = settings_read("BACKLOG");
    assert_eq!(
        offered(&s),
        [Agent, Mode, Account, Resources, Priority, Tags, Snooze]
    );
}

#[test]
fn a_setting_without_choices_is_left_out() {
    let mut s = settings_read("BACKLOG");
    s.task.agents.clear();
    s.task.ops_targets.clear();
    s.task.account_choices.clear();
    s.task.core_choices.clear();
    s.task.memory_choices.clear();
    s.task.tags.clear();
    s.tags.clear();
    assert_eq!(offered(&s), [Priority, Snooze]);
}

#[test]
fn resources_stay_with_only_cores_or_only_memory_choices() {
    let mut s = settings_read("BACKLOG");
    s.task.memory_choices.clear();
    assert!(offered(&s).contains(&Resources));
    s.task.core_choices.clear();
    s.task.memory_choices = settings_read("BACKLOG").task.memory_choices;
    assert!(offered(&s).contains(&Resources));
}

#[test]
fn tags_stay_when_the_task_has_tags_and_no_other_tag_exists() {
    let mut s = settings_read("BACKLOG");
    s.tags.clear();
    assert!(offered(&s).contains(&Tags));
}

#[test]
fn a_live_agent_run_keeps_the_agent_and_the_mode() {
    let mut s = settings_read("RUNNING");
    s.task.runs = vec![live_run()];
    assert_eq!(offered(&s), [Account, Resources, Priority, Tags, Snooze]);
}

#[test]
fn an_ask_task_takes_no_mode() {
    let mut s = settings_read("BACKLOG");
    s.task.mode = "ASK".into();
    assert!(!offered(&s).contains(&Mode));
}

#[test]
fn a_closed_task_takes_only_its_priority_and_tags() {
    for status in ["DONE", "WONT_DO"] {
        assert_eq!(
            offered(&settings_read(status)),
            [Priority, Tags],
            "{status}"
        );
    }
}

#[test]
fn a_closed_snoozed_task_also_takes_the_end_of_its_snooze() {
    let mut s = settings_read("DONE");
    s.task.snoozed_until_unblocked = true;
    assert_eq!(offered(&s), [Priority, Tags, Unsnooze]);
}

#[test]
fn an_archived_or_deleted_task_takes_only_the_end_of_its_snooze() {
    let mut s = settings_read("BACKLOG");
    s.task.archived = true;
    assert_eq!(offered(&s), []);
    s.task.snoozed_until_unblocked = true;
    assert_eq!(offered(&s), [Unsnooze]);
    s.task.archived = false;
    s.task.deleted = true;
    assert_eq!(offered(&s), [Unsnooze]);
}

#[test]
fn a_snoozed_task_also_takes_the_end_of_its_snooze() {
    let mut s = settings_read("BACKLOG");
    s.task.snoozed_until = Some("2027-01-04T08:00:00Z".into());
    assert_eq!(offered(&s).last(), Some(&Unsnooze));
    assert!(offered(&s).contains(&Snooze));
}

#[test]
fn notes_show_each_settings_value_now() {
    let mut s = settings_read("BACKLOG");
    let t = &mut s.task;
    assert_eq!(note(t, Agent), "claude-opus");
    assert_eq!(note(t, Mode), "do");
    assert_eq!(note(t, Account), "default");
    assert_eq!(note(t, Resources), "cores default · memory default");
    assert_eq!(note(t, Priority), "none");
    assert_eq!(note(t, Tags), "ux");
    assert_eq!(note(t, Snooze), "");
    t.agent = None;
    t.mode = "OPS".into();
    t.ops_target = Some("AWS".into());
    t.account = Some("spare".into());
    t.cores = Some("large".into());
    t.memory = Some("8Gi".into());
    t.priority = Some("URGENT".into());
    t.tags.clear();
    t.snoozed_until = Some("2027-01-04T08:00:00Z".into());
    t.snoozed_until_unblocked = true;
    assert_eq!(note(t, Agent), "none");
    assert_eq!(note(t, Mode), "ops · aws");
    assert_eq!(note(t, Account), "spare");
    assert_eq!(note(t, Resources), "cores large · memory 8Gi");
    assert_eq!(note(t, Priority), "urgent");
    assert_eq!(note(t, Tags), "none");
    assert_eq!(note(t, Unsnooze), "until 2027-01-04 08:00 or unblocked");
    t.snoozed_until = None;
    assert_eq!(note(t, Snooze), "until unblocked");
    t.snoozed_until = Some("2027-01-04T08:00:00Z".into());
    t.snoozed_until_unblocked = false;
    assert_eq!(note(t, Snooze), "until 2027-01-04 08:00");
}
