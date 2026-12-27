use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};

use super::*;
use crate::api::model::{CommandOutcome, CommandReceipt, Inbox};
use crate::api::subtasks::ParentRef;
use crate::app::{Msg, rows};
use crate::fixtures::{app, on_task, summary, told, work};

fn press(a: &mut App, code: KeyCode) -> Vec<Effect> {
    work(a.key(KeyEvent::new(code, KeyModifiers::NONE)))
}

fn proposal(id: &str, title: &str, state: &str) -> SubtaskProposal {
    SubtaskProposal {
        id: id.into(),
        title: title.into(),
        mode: "DO".into(),
        state: state.into(),
        task: None,
        blocked_by: vec![],
        outcome: None,
        failure: None,
    }
}

fn own(state: &str, parent: Option<&str>) -> OwnProposal {
    OwnProposal {
        id: "p9".into(),
        state: state.into(),
        parent: parent.map(|id| ParentRef {
            id: id.into(),
            title: "Parent".into(),
        }),
    }
}

/// Task 151's page whose agent proposed proposals and which may itself
/// be own's proposal.
fn page(proposals: Vec<SubtaskProposal>, own: Option<OwnProposal>) -> App {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.agent_subtasks.proposals = proposals;
    t.own_proposal = own;
    a
}

fn target(id: &str, title: &str) -> Target {
    Target {
        id: id.into(),
        label: format!("#{id} {title}"),
    }
}

fn picker(a: &App) -> &Picker {
    match &a.modal {
        Some(Modal::Picker(p)) => p,
        other => panic!("{other:?}"),
    }
}

fn confirm(a: &App) -> (&str, &str) {
    match &a.modal {
        Some(Modal::Confirm(c)) => (c.action.as_str(), c.task.as_str()),
        other => panic!("{other:?}"),
    }
}

fn sent(id: &str, command: Command) -> Effect {
    Effect::Command {
        id: id.into(),
        key: "key-1".into(),
        command,
    }
}

#[test]
fn a_page_offers_its_own_proposal_then_its_agents_waiting_ones() {
    let mut closed = proposal("p3", "Closed", PROPOSED);
    closed.outcome = Some("done".into());
    let a = page(
        vec![
            proposal("p1", "First", PROPOSED),
            proposal("p2", "Approved", "APPROVED"),
            closed,
            proposal("p4", "Last", PROPOSED),
        ],
        Some(own(PROPOSED, Some("100"))),
    );
    let got = page_candidates(a.task.as_ref().unwrap());
    let here = target("151", "Rust TUI");
    let want = [
        Candidate {
            parent: target("100", "Parent"),
            proposal: "p9".into(),
            title: "Rust TUI".into(),
        },
        Candidate {
            parent: here.clone(),
            proposal: "p1".into(),
            title: "First".into(),
        },
        Candidate {
            parent: here,
            proposal: "p4".into(),
            title: "Last".into(),
        },
    ];
    assert_eq!(got, want);
}

#[test]
fn an_own_proposal_decided_closed_or_without_its_parent_is_not_offered() {
    for (state, parent, status) in [
        ("APPROVED", Some("100"), "BACKLOG"),
        (PROPOSED, None, "BACKLOG"),
        (PROPOSED, Some("100"), "DONE"),
        (PROPOSED, Some("100"), "WONT_DO"),
    ] {
        let mut a = page(vec![], Some(own(state, parent)));
        a.task.as_mut().unwrap().task.as_mut().unwrap().status = status.into();
        assert_eq!(
            page_candidates(a.task.as_ref().unwrap()),
            [],
            "{state} {parent:?} {status}"
        );
    }
}

#[test]
fn v_with_nothing_waiting_says_so() {
    let mut a = page(vec![proposal("p1", "Done", "APPROVED")], None);
    assert_eq!(press(&mut a, KeyCode::Char('v')), vec![]);
    assert_eq!(a.modal, None);
    assert_eq!(told(&a), Some((Level::Info, NOTHING_TO_DECIDE.into())));
}

#[test]
fn one_proposal_goes_to_the_decision_then_a_confirm_then_its_parent() {
    let mut a = page(vec![], Some(own(PROPOSED, Some("100"))));
    press(&mut a, KeyCode::Char('v'));
    let p = picker(&a);
    assert_eq!(p.title, "Decide · Rust TUI");
    assert_eq!(p.items, ["Approve", "Reject"]);
    assert!(!p.multi);
    assert_eq!(press(&mut a, KeyCode::Enter), vec![], "asks first");
    assert_eq!(confirm(&a), ("Approve “Rust TUI”", "of #100 Parent"));
    let fx = press(&mut a, KeyCode::Char('y'));
    assert_eq!(
        fx,
        [sent("100", Command::ApproveSubtasks(vec!["p9".into()]))]
    );
    assert_eq!(a.outbox[0].task, target("100", "Parent"));
}

#[test]
fn the_confirm_declined_sends_nothing() {
    let mut a = page(vec![proposal("p1", "First", PROPOSED)], None);
    press(&mut a, KeyCode::Char('v'));
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert_eq!(confirm(&a).0, "Reject “First”");
    assert_eq!(press(&mut a, KeyCode::Char('n')), vec![]);
    assert_eq!(a.modal, None);
    assert!(a.outbox.is_empty());
}

#[test]
fn several_proposals_are_picked_all_marked_and_decided_at_once() {
    let mut a = page(
        vec![
            proposal("p1", "First", PROPOSED),
            proposal("p2", "Second", PROPOSED),
            proposal("p3", "Third", PROPOSED),
        ],
        None,
    );
    press(&mut a, KeyCode::Char('v'));
    let p = picker(&a);
    assert_eq!(p.title, "Proposals · 3 wait for your go");
    assert_eq!(p.items, ["First", "Second", "Third"]);
    assert_eq!(p.note(0), "of #151 Rust TUI");
    assert!(p.multi);
    assert_eq!(p.marked.iter().copied().collect::<Vec<_>>(), [0, 1, 2]);
    // Unmarks the second.
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Enter);
    assert_eq!(picker(&a).title, "Decide · 2 proposals");
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Enter);
    assert_eq!(confirm(&a), ("Reject 2 proposals", "of #151 Rust TUI"));
    let fx = press(&mut a, KeyCode::Enter);
    assert_eq!(
        fx,
        [sent(
            "151",
            Command::RejectSubtasks(vec!["p1".into(), "p3".into()])
        )]
    );
}

#[test]
fn every_mark_taken_off_chooses_nothing() {
    let mut a = page(
        vec![
            proposal("p1", "First", PROPOSED),
            proposal("p2", "Second", PROPOSED),
        ],
        None,
    );
    press(&mut a, KeyCode::Char('v'));
    press(&mut a, KeyCode::Tab);
    press(&mut a, KeyCode::Down);
    press(&mut a, KeyCode::Tab);
    assert_eq!(press(&mut a, KeyCode::Enter), vec![]);
    assert_eq!(a.modal, None, "the picker closes without a choice");
}

#[test]
fn proposals_of_two_parents_send_one_decision_on_each() {
    let mut a = page(
        vec![proposal("p1", "First", PROPOSED)],
        Some(own(PROPOSED, Some("100"))),
    );
    press(&mut a, KeyCode::Char('v'));
    press(&mut a, KeyCode::Enter);
    assert_eq!(picker(&a).title, "Decide · 2 proposals");
    press(&mut a, KeyCode::Enter);
    assert_eq!(
        confirm(&a),
        ("Approve 2 proposals", "of #100 Parent, #151 Rust TUI")
    );
    let fx = press(&mut a, KeyCode::Char('y'));
    let commands: Vec<(String, Command)> = fx
        .into_iter()
        .map(|e| match e {
            Effect::Command { id, command, .. } => (id, command),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        commands,
        [
            ("100".into(), Command::ApproveSubtasks(vec!["p9".into()])),
            ("151".into(), Command::ApproveSubtasks(vec!["p1".into()])),
        ]
    );
}

/// The app on the inbox, task 152 selected in its awaiting-approval section.
fn on_inbox() -> App {
    let mut a = app();
    let inbox = Inbox {
        awaiting_approval: vec![summary("152", "Sub")],
        ..Inbox::default()
    };
    a.inbox.replace(rows::inbox_rows(&inbox));
    a
}

/// Presses v on the inbox: the request of the read it starts.
fn read_row(a: &mut App) -> u64 {
    let fx = press(a, KeyCode::Char('v'));
    let [Effect::Subtasks(SubtasksEffect::LoadProposal { ref id, request })] = fx[..] else {
        panic!("{fx:?}")
    };
    assert_eq!(id, "152");
    request
}

fn row_task(own: Option<OwnProposal>) -> ProposalTask {
    ProposalTask {
        id: "152".into(),
        title: "Sub".into(),
        status: "BACKLOG".into(),
        own_proposal: own,
    }
}

/// Answers the row read request with r, the notices cleared first so
/// the one it tells is shown.
fn answer(a: &mut App, request: u64, r: Result<Option<ProposalTask>, ApiError>) -> Vec<Effect> {
    a.notices = crate::app::notice::Notices::default();
    work(a.update(Msg::Subtasks(SubtasksMsg::Proposal(request, r))))
}

#[test]
fn v_on_an_inbox_row_reads_its_proposal_and_decides_it_on_its_parent() {
    let mut a = on_inbox();
    let n = read_row(&mut a);
    answer(
        &mut a,
        n,
        Ok(Some(row_task(Some(own(PROPOSED, Some("100")))))),
    );
    assert_eq!(picker(&a).title, "Decide · Sub");
    press(&mut a, KeyCode::Enter);
    assert_eq!(confirm(&a), ("Approve “Sub”", "of #100 Parent"));
    assert_eq!(
        press(&mut a, KeyCode::Char('y')),
        [sent("100", Command::ApproveSubtasks(vec!["p9".into()]))]
    );
}

#[test]
fn v_on_a_board_row_reads_its_proposal() {
    let mut a = app();
    a.screen = Screen::Board;
    let board = crate::api::model::Board {
        project: None,
        columns: vec![],
        needs_approval: crate::api::model::BoardLane {
            total: 1,
            tasks: vec![summary("152", "Sub")],
        },
    };
    a.board.rows.replace(rows::board_rows(&board));
    let fx = press(&mut a, KeyCode::Char('v'));
    assert!(
        matches!(&fx[..], [Effect::Subtasks(SubtasksEffect::LoadProposal { id, .. })] if id == "152"),
        "{fx:?}"
    );
}

#[test]
fn a_row_without_a_proposal_waiting_says_so() {
    let mut a = on_inbox();
    let n = read_row(&mut a);
    answer(
        &mut a,
        n,
        Ok(Some(row_task(Some(own("REJECTED", Some("100")))))),
    );
    assert_eq!(a.modal, None);
    assert_eq!(
        told(&a),
        Some((Level::Info, format!("#152 Sub: {NOTHING_TO_DECIDE}")))
    );
    let n = read_row(&mut a);
    answer(&mut a, n, Ok(Some(row_task(None))));
    assert_eq!(a.modal, None);
    let n = read_row(&mut a);
    answer(&mut a, n, Ok(None));
    assert_eq!(told(&a), Some((Level::Error, "no such task".into())));
}

#[test]
fn a_stale_or_failed_row_read_opens_nothing() {
    let mut a = on_inbox();
    let first = read_row(&mut a);
    let second = read_row(&mut a);
    let own = Some(own(PROPOSED, Some("100")));
    answer(&mut a, first, Ok(Some(row_task(own.clone()))));
    assert_eq!(a.modal, None, "superseded by the second read");
    answer(&mut a, second, Err(ApiError::Transport("reset".into())));
    assert_eq!(a.modal, None);
    assert_eq!(told(&a).map(|(l, _)| l), Some(Level::Error));
    let n = read_row(&mut a);
    a.show(Screen::Board);
    answer(&mut a, n, Ok(Some(row_task(own))));
    assert_eq!(a.modal, None, "the inbox was left");
}

#[test]
fn a_decision_decided_on_a_task_page_reads_the_page_again() {
    let mut a = page(vec![proposal("p1", "First", PROPOSED)], None);
    press(&mut a, KeyCode::Char('v'));
    press(&mut a, KeyCode::Enter);
    press(&mut a, KeyCode::Char('y'));
    let receipt = CommandReceipt {
        task: "151".into(),
        command: "approve-subtasks".into(),
        duplicate: false,
    };
    work(a.update(Msg::CommandSent("key-1".into(), Ok(receipt))));
    let recorded = CommandOutcome {
        state: "RECORDED".into(),
        unchanged: false,
        reason: None,
    };
    a.notices = crate::app::notice::Notices::default();
    let fx = work(a.update(Msg::Outcome("key-1".into(), Ok(recorded))));
    assert_eq!(
        fx,
        [Effect::LoadTask {
            id: "151".into(),
            generation: a.task.as_ref().unwrap().generation,
        }]
    );
    assert_eq!(
        told(&a),
        Some((
            Level::Success,
            "approval of a proposal on #151 Rust TUI done".into()
        ))
    );
}

#[test]
fn another_command_decided_on_a_task_page_reads_nothing() {
    let mut a = on_task(&["ASK"]);
    let fx = a.send_command(target("151", "Rust TUI"), Command::Rereview);
    assert_eq!(fx.len(), 1);
    let receipt = CommandReceipt {
        task: "151".into(),
        command: "rereview".into(),
        duplicate: false,
    };
    work(a.update(Msg::CommandSent("key-1".into(), Ok(receipt))));
    let recorded = CommandOutcome {
        state: "RECORDED".into(),
        unchanged: false,
        reason: None,
    };
    assert_eq!(
        work(a.update(Msg::Outcome("key-1".into(), Ok(recorded)))),
        []
    );
}

#[test]
fn a_proposals_status_is_its_outcome_else_its_state_with_why_it_failed() {
    let mut p = proposal("p1", "First", PROPOSED);
    assert_eq!(proposal_status(&p), "waits for your go");
    p.state = "APPROVED".into();
    assert_eq!(proposal_status(&p), "approved");
    p.outcome = Some("waiting_on_you".into());
    assert_eq!(proposal_status(&p), "waiting on you");
    let mut f = proposal("p2", "Second", "FAILED");
    assert_eq!(proposal_status(&f), "could not be created");
    f.failure = Some("dead-lettered".into());
    assert_eq!(proposal_status(&f), "could not be created: dead-lettered");
}

#[test]
fn a_row_read_answered_under_a_dialog_opened_since_leaves_the_dialog() {
    let mut a = on_inbox();
    let n = read_row(&mut a);
    let other = Picker::new("Other".into(), vec![], false, 0, Pick::Project);
    a.modal = Some(Modal::Picker(other));
    let fx = answer(
        &mut a,
        n,
        Ok(Some(row_task(Some(own(PROPOSED, Some("100")))))),
    );
    assert_eq!(fx, []);
    assert_eq!(picker(&a).title, "Other");
}
