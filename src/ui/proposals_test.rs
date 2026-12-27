use super::*;
use crate::api::subtasks::{ParentRef, PendingWake, SubtaskProposal};
use crate::fixtures::task;

const WIDTH: usize = 60;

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

fn texts(t: &Task, width: usize) -> Vec<String> {
    let mut out = Vec::new();
    super::lines(&mut out, t, width);
    out.iter().map(ToString::to_string).collect()
}

#[test]
fn a_task_without_proposals_adds_nothing() {
    assert_eq!(
        texts(&task("151", &[], vec![]), WIDTH),
        Vec::<String>::new()
    );
}

#[test]
fn the_agents_subtasks_show_their_state_order_and_the_wake() {
    let mut t = task("151", &[], vec![]);
    let mut second = proposal("p2", "Second", PROPOSED);
    second.blocked_by = vec!["p1".into(), "p9".into()];
    let mut third = proposal("p3", "Third", "APPROVED");
    third.outcome = Some("done".into());
    t.agent_subtasks = AgentSubtasks {
        proposals: vec![proposal("p1", "First", PROPOSED), second, third],
        wake: Some(PendingWake {
            id: "w1".into(),
            members: vec!["p2".into(), "p3".into()],
        }),
    };
    assert_eq!(
        texts(&t, WIDTH),
        [
            "",
            "Agent subtasks · 2 wait for your go · v decides",
            "  First · waits for your go",
            "  Second · waits for your go",
            "    after “First”, p9",
            "  Third · done",
            "  The agent waits for “Second”: its next run starts once they are settled.",
        ]
    );
}

#[test]
fn a_long_proposal_title_is_clipped_to_keep_its_state() {
    let mut t = task("151", &[], vec![]);
    t.agent_subtasks.proposals = vec![proposal("p1", "A rather long title", "REJECTED")];
    let rows = texts(&t, 20);
    assert_eq!(rows[2], "  A rath… · rejected");
}

#[test]
fn a_wake_whose_members_are_all_settled_says_the_agent_is_woken() {
    let mut done = proposal("p1", "First", "APPROVED");
    done.outcome = Some("done".into());
    let a = AgentSubtasks {
        proposals: vec![done],
        wake: Some(PendingWake {
            id: "w1".into(),
            members: vec!["p1".into()],
        }),
    };
    assert_eq!(
        wake_text(&a).as_deref(),
        Some("The agent is woken now: every subtask it waits for is settled.")
    );
    assert_eq!(wake_text(&AgentSubtasks::default()), None);
}

#[test]
fn a_tasks_own_proposal_names_its_parent_and_its_state() {
    let mut t = task("151", &[], vec![]);
    t.own_proposal = Some(OwnProposal {
        id: "p9".into(),
        state: PROPOSED.into(),
        parent: Some(ParentRef {
            id: "100".into(),
            title: "Parent".into(),
        }),
    });
    assert_eq!(
        texts(&t, WIDTH),
        [
            "",
            "Proposal",
            "  of #100 Parent",
            "  waits for your go · v decides"
        ]
    );
    t.own_proposal = Some(OwnProposal {
        id: "p9".into(),
        state: "REJECTED".into(),
        parent: None,
    });
    assert_eq!(
        texts(&t, WIDTH),
        [
            "",
            "Proposal",
            "  of a task Gordon no longer holds",
            "  rejected"
        ]
    );
}
