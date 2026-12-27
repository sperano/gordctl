//! Deciding an agent's subtask proposals: on a parent's page (its
//! agent's proposals), on a proposal's own page (`ownProposal`), and on
//! an inbox or board row (its own proposal, read first). One or several
//! proposals are chosen, then the go or the no-go, then a confirm; the
//! decision is a command on each proposal's parent, followed through the
//! outbox as the menu's commands are.

use super::commands::OPEN;
use super::notice::Level;
use super::outbox::Target;
use super::picker::{Pick, Picker};
use super::thread::TaskView;
use super::{App, Confirmed, Effect, Modal, Screen};
use crate::api::ApiError;
use crate::api::commands::Command;
use crate::api::subtasks::{
    AgentSubtasks, OwnProposal, PROPOSED, ProposalTask, SubtaskProposal, TaskGraph,
};

/// The decision picker's items, in `DECISIONS` order.
const DECISION_ITEMS: [&str; 2] = ["Approve", "Reject"];
/// What the decision picker's items do.
const DECISIONS: [Decision; 2] = [Decision::Approve, Decision::Reject];
/// Told when nothing waits for the owner's go.
pub const NOTHING_TO_DECIDE: &str = "no proposal waits for your go";

/// A read of an agent's subtasks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SubtasksEffect {
    /// Read task id's own proposal, answering with the request's number.
    LoadProposal { id: String, request: u64 },
    /// Read task id's subtask graph for page generation, answering with
    /// the request's number.
    LoadGraph {
        id: String,
        generation: u64,
        request: u64,
    },
}

/// The answer to a `SubtasksEffect`.
#[derive(Debug)]
pub enum SubtasksMsg {
    /// The answer to a row's proposal read of that number.
    Proposal(u64, Result<Option<ProposalTask>, ApiError>),
    /// The subtask graph of page generation's task, for its read request.
    Graph {
        generation: u64,
        request: u64,
        result: Result<Option<TaskGraph>, ApiError>,
    },
}

/// A proposal one may decide: its parent (where the decision is sent),
/// its id and its title.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub parent: Target,
    pub proposal: String,
    pub title: String,
}

/// The proposals of one parent a decision is sent for, with their titles.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Batch {
    pub parent: Target,
    pub proposals: Vec<String>,
    pub titles: Vec<String>,
}

/// The owner's go or no-go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Decision {
    Approve,
    Reject,
}

impl Decision {
    /// The command that sends it for proposals.
    pub fn command(self, proposals: Vec<String>) -> Command {
        match self {
            Self::Approve => Command::ApproveSubtasks(proposals),
            Self::Reject => Command::RejectSubtasks(proposals),
        }
    }

    fn verb(self) -> &'static str {
        DECISION_ITEMS[self as usize]
    }
}

/// "#151 Rust TUI".
fn label(id: &str, title: &str) -> String {
    format!("#{id} {title}")
}

/// The candidate of a task's own proposal: one still proposed, of a task
/// still open, whose parent Gordon holds.
fn own_candidate(own: Option<&OwnProposal>, title: &str, status: &str) -> Option<Candidate> {
    let own = own.filter(|o| o.state == PROPOSED && OPEN.contains(&status))?;
    let parent = own.parent.as_ref()?;
    Some(Candidate {
        parent: Target {
            id: parent.id.clone(),
            label: label(&parent.id, &parent.title),
        },
        proposal: own.id.clone(),
        title: title.to_owned(),
    })
}

/// The candidates of parent's agent proposals still waiting for the go.
fn agent_candidates(parent: &Target, a: &AgentSubtasks) -> Vec<Candidate> {
    a.waiting()
        .map(|p| Candidate {
            parent: parent.clone(),
            proposal: p.id.clone(),
            title: p.title.clone(),
        })
        .collect()
}

/// What the page t lets one decide: its own proposal, then its agent's.
pub fn page_candidates(t: &TaskView) -> Vec<Candidate> {
    let (Some(task), Some((title, status, _, _))) = (&t.task, t.header()) else {
        return vec![];
    };
    let here = Target {
        id: task.id.clone(),
        label: label(&task.id, &title),
    };
    let mut out: Vec<Candidate> = own_candidate(task.own_proposal.as_ref(), &title, &status)
        .into_iter()
        .collect();
    out.extend(agent_candidates(&here, &task.agent_subtasks));
    out
}

/// The candidates grouped by parent, in their first proposal's order.
fn batches(candidates: Vec<Candidate>) -> Vec<Batch> {
    let mut out: Vec<Batch> = Vec::new();
    for c in candidates {
        match out.iter_mut().find(|b| b.parent.id == c.parent.id) {
            Some(b) => {
                b.proposals.push(c.proposal);
                b.titles.push(c.title);
            }
            None => out.push(Batch {
                parent: c.parent,
                proposals: vec![c.proposal],
                titles: vec![c.title],
            }),
        }
    }
    out
}

/// A proposal's line: what happened to it, else its state; why, for one
/// that could not be created (the web app's `proposalStatus`).
pub fn proposal_status(p: &SubtaskProposal) -> String {
    let line = match (&p.outcome, p.state.as_str()) {
        (Some(o), _) => o.replace('_', " "),
        (None, "PROPOSED") => "waits for your go".into(),
        (None, "FAILED") => "could not be created".into(),
        (None, other) => other.to_ascii_lowercase(),
    };
    match &p.failure {
        Some(f) => format!("{line}: {f}"),
        None => line,
    }
}

/// The confirm's question: the decision and what it is for.
fn question(decision: Decision, batches: &[Batch]) -> String {
    let titles: Vec<&String> = batches.iter().flat_map(|b| &b.titles).collect();
    match titles.as_slice() {
        [one] => format!("{} “{one}”", decision.verb()),
        many => format!("{} {} proposals", decision.verb(), many.len()),
    }
}

impl App {
    /// Applies an answer about an agent's subtasks.
    pub(crate) fn subtasks_answered(&mut self, m: SubtasksMsg) -> Vec<Effect> {
        match m {
            SubtasksMsg::Proposal(n, r) => self.proposal_task_read(n, r),
            SubtasksMsg::Graph {
                generation,
                request,
                result,
            } => {
                self.graph_read(generation, request, result);
                vec![]
            }
        }
    }

    /// The decision key: on a task page, what it shows waiting for the
    /// go; on an inbox or board row, its own proposal, read first.
    pub(crate) fn decide_proposals(&mut self) -> Vec<Effect> {
        let id = match self.screen {
            Screen::Task => {
                let candidates = self.task.as_ref().map(page_candidates).unwrap_or_default();
                return self.offer(candidates);
            }
            Screen::Inbox => self.inbox.task().map(|t| t.id.clone()),
            Screen::Board => self.board.rows.task().map(|t| t.id.clone()),
            Screen::Chats
            | Screen::Notifications
            | Screen::Search
            | Screen::Builds
            | Screen::Pods
            | Screen::Limits => None,
        };
        let Some(id) = id else { return vec![] };
        let request = self.next_request();
        self.menu_read = Some(request);
        vec![Effect::Subtasks(SubtasksEffect::LoadProposal {
            id,
            request,
        })]
    }

    /// The answer to the row's proposal read n, unless the screen was
    /// left or another dialog opened since.
    fn proposal_task_read(
        &mut self,
        n: u64,
        r: Result<Option<ProposalTask>, ApiError>,
    ) -> Vec<Effect> {
        if self.menu_read != Some(n) {
            return vec![];
        }
        self.menu_read = None;
        let Some(read) = self.ok(r) else {
            return vec![];
        };
        let Some(t) = read else {
            self.tell(Level::Error, "no such task");
            return vec![];
        };
        if self.modal.is_some() {
            return vec![];
        }
        let candidates = own_candidate(t.own_proposal.as_ref(), &t.title, &t.status);
        if candidates.is_none() {
            let text = format!("{}: {NOTHING_TO_DECIDE}", label(&t.id, &t.title));
            self.tell(Level::Info, text);
            return vec![];
        }
        self.offer(candidates.into_iter().collect())
    }

    /// Offers candidates: the decision at once for one, else a picker of
    /// them, every one marked.
    fn offer(&mut self, candidates: Vec<Candidate>) -> Vec<Effect> {
        match candidates.len() {
            0 => self.tell(Level::Info, NOTHING_TO_DECIDE),
            1 => self.pick_decision(batches(candidates)),
            n => {
                let items = candidates.iter().map(|c| c.title.clone()).collect();
                let notes = candidates
                    .iter()
                    .map(|c| format!("of {}", c.parent.label))
                    .collect();
                let title = format!("Proposals · {n} wait for your go");
                let mut p = Picker::new(title, items, true, 0, Pick::Proposals(candidates))
                    .with_notes(notes);
                p.marked = (0..n).collect();
                self.modal = Some(Modal::Picker(p));
            }
        }
        vec![]
    }

    /// The proposals chosen in the picker, by index in candidates.
    pub(crate) fn proposals_chosen(&mut self, mut candidates: Vec<Candidate>, chosen: &[usize]) {
        let mut picked = Vec::new();
        for &i in chosen.iter().rev() {
            picked.push(candidates.swap_remove(i));
        }
        picked.reverse();
        if picked.is_empty() {
            return;
        }
        self.pick_decision(batches(picked));
    }

    /// Asks for the go or the no-go of batches.
    fn pick_decision(&mut self, batches: Vec<Batch>) {
        let count: usize = batches.iter().map(|b| b.proposals.len()).sum();
        let title = match (count, batches.first()) {
            (1, Some(b)) => format!("Decide · {}", b.titles[0]),
            _ => format!("Decide · {count} proposals"),
        };
        let items = DECISION_ITEMS.iter().map(|&s| s.to_owned()).collect();
        let p = Picker::new(title, items, false, 0, Pick::Decision(batches));
        self.modal = Some(Modal::Picker(p));
    }

    /// The decision chosen (by index in `DECISIONS`) for batches: asked
    /// once more before it is sent.
    pub(crate) fn decision_chosen(&mut self, batches: Vec<Batch>, chosen: usize) {
        let decision = DECISIONS[chosen];
        let parents: Vec<&str> = batches.iter().map(|b| b.parent.label.as_str()).collect();
        let task = format!("of {}", parents.join(", "));
        let action = question(decision, &batches);
        self.confirm_on(&action, task, Confirmed::Decide(decision, batches));
    }

    /// Sends decision for each batch, on its parent.
    pub(crate) fn send_decision(&mut self, decision: Decision, batches: Vec<Batch>) -> Vec<Effect> {
        batches
            .into_iter()
            .flat_map(|b| self.send_command(b.parent, decision.command(b.proposals)))
            .collect()
    }
}

#[cfg(test)]
#[path = "proposals_test.rs"]
mod tests;
