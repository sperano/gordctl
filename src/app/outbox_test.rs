use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::{Inbox, MergedPullRequest};
use crate::app::{Msg, rows};
use crate::fixtures::{app, command_task, on_task, summary, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn typed(a: &mut App, s: &str) {
    for c in s.chars() {
        press(a, KeyCode::Char(c));
    }
}

/// The app on the inbox, task 151 selected.
fn on_inbox() -> App {
    let mut a = app();
    let inbox = Inbox {
        waiting_on_you: vec![summary("151", "Rust TUI")],
        ..Inbox::default()
    };
    a.inbox.replace(rows::inbox_rows(&inbox));
    a
}

/// Presses x and answers its read with t: the menu of what fits t.
fn menu(a: &mut App, t: CommandTask) {
    let fx = press(a, KeyCode::Char('x'));
    let [Effect::LoadCommandTask { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    update(a, Msg::CommandTask(request, Ok(Some(t))));
}

/// Applies msg after clearing the notices, so the one it tells is shown.
fn update(a: &mut App, msg: Msg) -> Vec<Effect> {
    a.notices = crate::app::notice::Notices::default();
    work(a.update(msg))
}

fn items(a: &App) -> Vec<String> {
    match &a.modal {
        Some(Modal::Picker(p)) => p.items.clone(),
        other => panic!("{other:?}"),
    }
}

/// Chooses the item labelled label in the picker shown.
fn choose(a: &mut App, label: &str) -> Vec<Effect> {
    typed(a, label);
    press(a, KeyCode::Enter)
}

fn sent(id: &str, key: &str, command: Command) -> Effect {
    Effect::Command {
        id: id.into(),
        key: key.into(),
        command,
    }
}

fn poll(key: &str) -> Effect {
    Effect::PollOutcome {
        id: "151".into(),
        key: key.into(),
        after: OUTCOME_POLL_INTERVAL,
    }
}

#[allow(clippy::unnecessary_wraps)] // the answer Msg::CommandSent carries
fn receipt(duplicate: bool) -> Result<CommandReceipt, ApiError> {
    Ok(CommandReceipt {
        task: "151".into(),
        command: "re-review".into(),
        duplicate,
    })
}

#[allow(clippy::unnecessary_wraps)] // the answer Msg::Outcome carries
fn outcome(state: &str, unchanged: bool, reason: Option<&str>) -> Result<CommandOutcome, ApiError> {
    Ok(CommandOutcome {
        state: state.into(),
        unchanged,
        reason: reason.map(str::to_owned),
    })
}

/// A task in review with a pull request: a re-review sends at once.
fn in_review() -> CommandTask {
    let mut t = command_task("REVIEW");
    t.pull_requests = vec![MergedPullRequest {
        number: 4,
        merge_sha: None,
    }];
    t
}

/// The app on the inbox with a re-review of 151 sent under key-1.
fn rereview_sent() -> App {
    let mut a = on_inbox();
    menu(&mut a, in_review());
    let fx = choose(&mut a, "Re-review");
    assert_eq!(fx, [sent("151", "key-1", Command::Rereview)]);
    a
}

#[test]
fn x_reads_the_task_selected_or_shown() {
    let mut a = on_inbox();
    let fx = press(&mut a, KeyCode::Char('x'));
    assert_eq!(
        fx,
        [Effect::LoadCommandTask {
            id: "151".into(),
            request: 2
        }]
    );
    let mut b = on_task(&["ASK"]);
    let fx = press(&mut b, KeyCode::Char('x'));
    assert!(
        matches!(&fx[..], [Effect::LoadCommandTask { id, .. }] if id == "151"),
        "{fx:?}"
    );
    let mut empty = app();
    empty.screen = Screen::Board;
    assert_eq!(press(&mut empty, KeyCode::Char('x')), [], "no row selected");
}

#[test]
fn the_menu_lists_what_fits_under_the_tasks_name() {
    let mut a = on_inbox();
    menu(&mut a, command_task("BACKLOG"));
    let Some(Modal::Picker(p)) = &a.modal else {
        panic!()
    };
    assert_eq!(p.title, "Commands · #151 Rust TUI");
    assert_eq!(
        p.items,
        [
            "Start",
            "Merge when green",
            "Fix review suggestions: turn on",
            "Close as done",
            "Close as won't do",
            "Delete the task"
        ]
    );
}

#[test]
fn a_menu_read_answering_late_or_after_leaving_is_dropped() {
    let mut a = on_inbox();
    press(&mut a, KeyCode::Char('x'));
    let fx = press(&mut a, KeyCode::Char('x'));
    let [Effect::LoadCommandTask { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    update(
        &mut a,
        Msg::CommandTask(request - 1, Ok(Some(command_task("BACKLOG")))),
    );
    assert_eq!(a.modal, None, "an older read");
    press(&mut a, KeyCode::Char('2'));
    update(
        &mut a,
        Msg::CommandTask(request, Ok(Some(command_task("BACKLOG")))),
    );
    assert_eq!(a.modal, None, "the screen was left");
}

#[test]
fn a_menu_with_nothing_to_offer_or_no_task_says_so() {
    let mut a = on_inbox();
    let mut deleted = command_task("DONE");
    deleted.deleted = true;
    menu(&mut a, deleted);
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, "no command fits #151 Rust TUI now".into()))
    );
    let fx = press(&mut a, KeyCode::Char('x'));
    let [Effect::LoadCommandTask { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    update(&mut a, Msg::CommandTask(request, Ok(None)));
    assert_eq!(told(&a), Some((Level::Error, "no such task".into())));
    let fx = press(&mut a, KeyCode::Char('x'));
    let [Effect::LoadCommandTask { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    update(
        &mut a,
        Msg::CommandTask(request, Err(ApiError::Unavailable("busy".into()))),
    );
    assert_eq!(
        told(&a),
        Some((Level::Error, "Gordon is unavailable: busy".into()))
    );
}

#[test]
fn a_menu_read_does_not_replace_a_dialog_opened_meanwhile() {
    let mut a = on_inbox();
    a.screen = Screen::Board;
    let fx = press(&mut a, KeyCode::Char('x'));
    assert_eq!(fx, [], "the board shows no row yet");
    a.board.rows = a.inbox.clone();
    let fx = press(&mut a, KeyCode::Char('x'));
    let [Effect::LoadCommandTask { request, .. }] = fx[..] else {
        panic!("{fx:?}")
    };
    press(&mut a, KeyCode::Char('p'));
    update(
        &mut a,
        Msg::CommandTask(request, Ok(Some(command_task("BACKLOG")))),
    );
    assert_eq!(items(&a)[0], "every project");
}

#[test]
fn a_command_hard_to_undo_asks_first_naming_the_task() {
    let mut ready = command_task("READY_TO_MERGE");
    ready.pull_requests = vec![crate::api::model::MergedPullRequest {
        number: 4,
        merge_sha: None,
    }];
    for (label, question, command, task) in [
        (
            "Close as won't do",
            "Close as won't do, its runs cancelled",
            Command::Close,
            command_task("BACKLOG"),
        ),
        (
            "Close as done",
            "Close as done, its runs cancelled",
            Command::Complete,
            command_task("BACKLOG"),
        ),
        (
            "Merge when green",
            "Merge the pull request once it is green",
            Command::MergeWhenGreen,
            command_task("BACKLOG"),
        ),
        (
            "Merge the pull request now",
            "Merge the pull request now",
            Command::MergePullRequest,
            ready,
        ),
        (
            "Delete the task",
            commands::DELETE_QUESTION,
            Command::Delete,
            command_task("DONE"),
        ),
    ] {
        let mut a = on_inbox();
        menu(&mut a, task.clone());
        assert_eq!(choose(&mut a, label), []);
        let Some(Modal::Confirm(c)) = &a.modal else {
            panic!("{:?}", a.modal)
        };
        assert_eq!(
            (c.action.as_str(), c.task.as_str()),
            (question, "#151 Rust TUI")
        );
        press(&mut a, KeyCode::Char('n'));
        assert_eq!(
            (a.modal.is_none(), a.outbox.len()),
            (true, 0),
            "no sends nothing"
        );
        menu(&mut a, task);
        choose(&mut a, label);
        let fx = press(&mut a, KeyCode::Char('y'));
        assert_eq!(fx, [sent("151", "key-1", command)]);
    }
}

#[test]
fn a_start_of_a_task_without_agent_picks_one_first() {
    let mut t = command_task("BACKLOG");
    t.agent = None;
    let mut a = on_inbox();
    menu(&mut a, t.clone());
    assert_eq!(choose(&mut a, "Start"), []);
    assert_eq!(items(&a), [DEFAULT_AGENT, "claude-opus", "codex"]);
    let fx = choose(&mut a, "codex");
    let agent = Some("codex".to_string());
    assert_eq!(fx, [sent("151", "key-1", Command::Start { agent })]);
    let mut a = on_inbox();
    menu(&mut a, t);
    choose(&mut a, "Start");
    let fx = press(&mut a, KeyCode::Enter);
    assert_eq!(fx, [sent("151", "key-1", Command::Start { agent: None })]);
}

#[test]
fn a_start_of_a_task_with_an_agent_or_none_to_pick_sends_at_once() {
    let mut a = on_inbox();
    menu(&mut a, command_task("BACKLOG"));
    let fx = choose(&mut a, "Start");
    assert_eq!(fx, [sent("151", "key-1", Command::Start { agent: None })]);
    let mut t = command_task("BACKLOG");
    t.agent = None;
    t.agents = vec![];
    let mut a = on_inbox();
    menu(&mut a, t);
    let fx = choose(&mut a, "Start");
    assert_eq!(fx, [sent("151", "key-1", Command::Start { agent: None })]);
}

#[test]
fn a_receipt_is_not_success_the_outcome_is_read_next() {
    let mut a = rereview_sent();
    assert_eq!(told(&a), Some((Level::Info, "sending re-review…".into())));
    let fx = update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    assert_eq!(fx, [poll("key-1")]);
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "re-review on #151 Rust TUI stored: waiting for Gordon's decision".into()
        ))
    );
    assert_eq!(a.outbox[0].state, SentState::Stored { polls: 0 });
    let mut b = rereview_sent();
    update(&mut b, Msg::CommandSent("key-1".into(), receipt(true)));
    assert_eq!(
        told(&b).map(|(_, t)| t),
        Some("re-review on #151 Rust TUI already stored: waiting for Gordon's decision".into())
    );
}

#[test]
fn each_decided_outcome_is_told_with_its_reason_and_reloads_the_list() {
    for (o, want) in [
        (outcome("RECORDED", false, None), (Level::Success, "done")),
        (
            outcome("REFUSED", false, Some("pull-request-closed")),
            (Level::Error, "refused: pull-request-closed"),
        ),
        (
            outcome("REFUSED", true, Some("relation-set")),
            (Level::Info, "changed nothing: relation-set"),
        ),
        (
            outcome("FAILED", false, Some("dead-lettered")),
            (Level::Error, "failed: dead-lettered"),
        ),
    ] {
        let mut a = rereview_sent();
        update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
        let fx = update(&mut a, Msg::Outcome("key-1".into(), o));
        assert_eq!(fx, [Effect::LoadInbox(3)], "{want:?}");
        let text = format!("re-review on #151 Rust TUI {}", want.1);
        assert_eq!(told(&a), Some((want.0, text)));
        assert_eq!(a.outbox, []);
    }
}

#[test]
fn a_decision_on_the_board_reads_the_board_again() {
    let mut a = on_inbox();
    a.screen = Screen::Board;
    a.board.rows = a.inbox.clone();
    menu(&mut a, in_review());
    choose(&mut a, "Re-review");
    update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    let fx = update(
        &mut a,
        Msg::Outcome("key-1".into(), outcome("RECORDED", false, None)),
    );
    assert_eq!(fx, [Effect::LoadProjects(1), Effect::LoadBoard(None, 3)]);
}

#[test]
fn outcomes_are_read_every_3_s_for_10_minutes() {
    const SPEC_INTERVAL: Duration = Duration::from_secs(3);
    const SPEC_LIMIT: Duration = Duration::from_secs(10 * 60);
    assert_eq!(OUTCOME_POLL_INTERVAL, SPEC_INTERVAL);
    assert_eq!(OUTCOME_POLL_INTERVAL * MAX_OUTCOME_POLLS, SPEC_LIMIT);
}

#[test]
fn a_decision_on_the_task_page_reads_nothing_more() {
    let mut a = on_task(&["ASK"]);
    menu(&mut a, in_review());
    choose(&mut a, "Re-review");
    update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    let fx = update(
        &mut a,
        Msg::Outcome("key-1".into(), outcome("RECORDED", false, None)),
    );
    assert_eq!(fx, [], "the page follows its stream");
}

#[test]
fn waiting_reads_again_until_the_limit_then_says_to_look() {
    let mut a = rereview_sent();
    update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    let fx = update(
        &mut a,
        Msg::Outcome("key-1".into(), outcome("WAITING", false, None)),
    );
    assert_eq!(fx, [poll("key-1")]);
    let lost = Err(ApiError::Transport("reset".into()));
    let fx = update(&mut a, Msg::Outcome("key-1".into(), lost));
    assert_eq!(fx, [poll("key-1")], "a lost read is read again");
    assert_eq!(a.outbox[0].state, SentState::Stored { polls: 2 });
    for _ in 2..MAX_OUTCOME_POLLS - 1 {
        update(
            &mut a,
            Msg::Outcome("key-1".into(), outcome("WAITING", false, None)),
        );
    }
    assert_eq!(a.outbox.len(), 1);
    let fx = update(
        &mut a,
        Msg::Outcome("key-1".into(), outcome("WAITING", false, None)),
    );
    assert_eq!(fx, []);
    assert_eq!(a.outbox, []);
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "re-review on #151 Rust TUI: sent, but Gordon has not said what became of it: look at the task".into()
        ))
    );
}

#[test]
fn an_outcome_read_refused_is_told_and_dropped() {
    let mut a = rereview_sent();
    update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    let e = Err(ApiError::GraphQL(vec!["invalid key".into()]));
    update(&mut a, Msg::Outcome("key-1".into(), e));
    assert_eq!(a.outbox, []);
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "re-review on #151 Rust TUI cannot read what became of it: invalid key".into()
        ))
    );
}

#[test]
fn a_lost_answer_is_retried_under_the_same_key() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    static NEXT: AtomicUsize = AtomicUsize::new(1);
    fn counted_key() -> String {
        format!("key-{}", NEXT.fetch_add(1, Ordering::Relaxed))
    }
    let (mut a, _) = App::new("h".into(), counted_key);
    a.screen = Screen::Task;
    a.open_task("151".into());
    menu(&mut a, in_review());
    let fx = choose(&mut a, "Re-review");
    assert_eq!(fx, [sent("151", "key-1", Command::Rereview)]);
    update(
        &mut a,
        Msg::CommandSent("key-1".into(), Err(ApiError::Transport("reset".into()))),
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "re-review on #151 Rust TUI: no answer from Gordon (cannot reach Gordon: reset), it may or may not have arrived: choose it again to resend under the same key".into()
        ))
    );
    assert_eq!(a.outbox[0].state, SentState::Lost);
    menu(&mut a, in_review());
    let fx = choose(&mut a, "Re-review");
    assert_eq!(
        fx,
        [sent("151", "key-1", Command::Rereview)],
        "the same key"
    );
    menu(&mut a, in_review());
    assert_eq!(
        choose(&mut a, "Re-review"),
        [],
        "one on its way is not sent twice"
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Info,
            "re-review on #151 Rust TUI already sent: waiting for Gordon".into()
        ))
    );
    update(
        &mut a,
        Msg::CommandSent(
            "key-1".into(),
            Err(ApiError::GraphQL(vec!["bad id".into()])),
        ),
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Error,
            "re-review on #151 Rust TUI refused: bad id".into()
        ))
    );
    assert_eq!(a.outbox, []);
    menu(&mut a, in_review());
    let fx = choose(&mut a, "Re-review");
    assert_eq!(
        fx,
        [sent("151", "key-2", Command::Rereview)],
        "a refused send is not retried"
    );
}

#[test]
fn answers_for_keys_not_sent_are_dropped() {
    let mut a = rereview_sent();
    assert_eq!(
        update(&mut a, Msg::CommandSent("other".into(), receipt(false))),
        []
    );
    assert_eq!(
        update(
            &mut a,
            Msg::Outcome("key-1".into(), outcome("RECORDED", false, None))
        ),
        [],
        "not stored yet"
    );
    assert_eq!(a.outbox[0].state, SentState::Sending);
}

#[test]
fn a_move_picks_the_project_among_those_gordon_takes_then_sends_at_once() {
    let mut t = command_task("BACKLOG");
    t.move_projects = vec!["gordon".into(), "puckdb".into()];
    let mut a = on_inbox();
    menu(&mut a, t);
    assert_eq!(choose(&mut a, "Move to another project"), []);
    let Some(Modal::Picker(p)) = &a.modal else {
        panic!("{:?}", a.modal)
    };
    assert_eq!(p.title, "Move to · #151 Rust TUI");
    assert_eq!(p.items, ["gordon", "puckdb"]);
    let fx = choose(&mut a, "puck");
    assert_eq!(fx, [sent("151", "key-1", Command::Move("puckdb".into()))]);
    assert_eq!(a.modal, None);
}

/// Task 151's page with command sent under key-1 and stored.
fn stored_on_page(command: Command) -> App {
    let mut a = on_task(&["ASK"]);
    let target = Target {
        id: "151".into(),
        label: "#151 Rust TUI".into(),
    };
    assert_eq!(
        work(a.send_command(target, command.clone())),
        [sent("151", "key-1", command)]
    );
    update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    a
}

#[test]
fn a_move_relation_or_delete_done_reads_the_page_shown_again() {
    let relation = Command::SetRelation {
        kind: "RELATED".into(),
        other: "12".into(),
        remove: false,
    };
    for command in [Command::Move("gordon".into()), Command::Delete, relation] {
        let mut a = stored_on_page(command.clone());
        let g = a.task.as_ref().unwrap().generation;
        let fx = update(
            &mut a,
            Msg::Outcome("key-1".into(), outcome("RECORDED", false, None)),
        );
        assert_eq!(
            fx,
            [Effect::LoadTask {
                id: "151".into(),
                generation: g
            }],
            "{command:?}"
        );
    }
}

#[test]
fn a_move_refused_or_on_another_page_reads_no_page() {
    let mut a = stored_on_page(Command::Move("gordon".into()));
    let fx = update(
        &mut a,
        Msg::Outcome("key-1".into(), outcome("REFUSED", false, Some("task-live"))),
    );
    assert_eq!(fx, []);
    let mut b = stored_on_page(Command::Move("gordon".into()));
    b.open_page("152".into());
    let fx = update(
        &mut b,
        Msg::Outcome("key-1".into(), outcome("RECORDED", false, None)),
    );
    assert_eq!(fx, [], "the page shown is another task's");
}

/// a with command for task 151 sent from a list row and stored.
fn stored_from_list(mut a: App, command: Command) -> App {
    let target = Target {
        id: "151".into(),
        label: "#151 Rust TUI".into(),
    };
    assert_eq!(
        work(a.send_command(target, command.clone())),
        [sent("151", "key-1", command)]
    );
    update(&mut a, Msg::CommandSent("key-1".into(), receipt(false)));
    a
}

#[test]
fn a_move_relation_or_delete_done_from_a_list_row_reads_the_list_again() {
    let relation = Command::SetRelation {
        kind: "BLOCKED_BY".into(),
        other: "12".into(),
        remove: false,
    };
    for command in [Command::Move("gordon".into()), Command::Delete, relation] {
        let mut a = stored_from_list(on_inbox(), command.clone());
        let fx = update(
            &mut a,
            Msg::Outcome("key-1".into(), outcome("RECORDED", false, None)),
        );
        assert_eq!(fx, [Effect::LoadInbox(2)], "{command:?}");
    }
    let mut board = on_inbox();
    board.screen = Screen::Board;
    let mut a = stored_from_list(board, Command::Delete);
    let fx = update(
        &mut a,
        Msg::Outcome("key-1".into(), outcome("RECORDED", false, None)),
    );
    assert_eq!(fx, [Effect::LoadProjects(1), Effect::LoadBoard(None, 2)]);
}
