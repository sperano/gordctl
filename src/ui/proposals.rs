//! The details pane's proposals: a subtask's own (which parent's agent
//! proposed it, and its state), and a parent's agent subtasks with what
//! became of each and the wake the agent waits for.

use ratatui::style::Stylize;
use ratatui::text::{Line, Span};

use crate::api::model::Task;
use crate::api::subtasks::{AgentSubtasks, OwnProposal, PROPOSED};
use crate::app::proposals::proposal_status;
use crate::text::clip_cols;
use unicode_width::UnicodeWidthStr;

/// The indent of a proposal's row.
const ITEM: &str = "  ";
/// The indent of a proposal's other lines.
const DETAIL: &str = "    ";
/// The hint after a proposal waiting for the go.
const DECIDE_HINT: &str = "v decides";

/// Appends task's proposal lines to out, at width.
pub fn lines(out: &mut Vec<Line<'static>>, task: &Task, width: usize) {
    if let Some(own) = &task.own_proposal {
        own_lines(out, own);
    }
    agent_lines(out, &task.agent_subtasks, width);
}

fn own_lines(out: &mut Vec<Line<'static>>, own: &OwnProposal) {
    out.push(Line::default());
    out.push(Line::from("Proposal").bold());
    let of = own.parent.as_ref().map_or_else(
        || "of a task Gordon no longer holds".into(),
        |p| format!("of #{} {}", p.id, p.title),
    );
    out.push(Line::from(format!("{ITEM}{of}")));
    let state = if own.state == PROPOSED {
        format!("waits for your go · {DECIDE_HINT}")
    } else {
        own.state.to_ascii_lowercase()
    };
    out.push(Line::from(format!("{ITEM}{state}")).dim());
}

fn agent_lines(out: &mut Vec<Line<'static>>, a: &AgentSubtasks, width: usize) {
    if a.proposals.is_empty() {
        return;
    }
    out.push(Line::default());
    let waiting = a.waiting().count();
    let mut head = vec![Span::from("Agent subtasks").bold()];
    if waiting > 0 {
        head.push(Span::from(format!(" · {waiting} wait for your go · {DECIDE_HINT}")).dim());
    }
    out.push(Line::from(head));
    for p in &a.proposals {
        let extra = format!(" · {}", proposal_status(p));
        let room = width.saturating_sub(ITEM.width() + extra.width());
        out.push(Line::from(vec![
            Span::from(ITEM),
            Span::from(clip_cols(&p.title, room)),
            Span::from(extra).dim(),
        ]));
        let after: Vec<String> = p.blocked_by.iter().map(|b| title_of(a, b)).collect();
        if !after.is_empty() {
            out.push(Line::from(format!("{DETAIL}after {}", after.join(", "))).dim());
        }
    }
    if let Some(w) = wake_text(a) {
        out.push(Line::from(format!("{ITEM}{w}")).dim());
    }
}

/// Proposal id's title in quotes, its id when it is not listed.
fn title_of(a: &AgentSubtasks, id: &str) -> String {
    a.proposals
        .iter()
        .find(|p| p.id == id)
        .map_or_else(|| id.to_owned(), |p| format!("“{}”", p.title))
}

/// The pending wake's line: what the agent waits for; None for none
/// (the web app's `wakeText`).
pub fn wake_text(a: &AgentSubtasks) -> Option<String> {
    let w = a.wake.as_ref()?;
    let open: Vec<String> = w
        .members
        .iter()
        .filter(|m| {
            !a.proposals
                .iter()
                .any(|p| &p.id == *m && p.outcome.is_some())
        })
        .map(|m| title_of(a, m))
        .collect();
    if open.is_empty() {
        return Some("The agent is woken now: every subtask it waits for is settled.".into());
    }
    Some(format!(
        "The agent waits for {}: its next run starts once they are settled.",
        open.join(", ")
    ))
}

#[cfg(test)]
#[path = "proposals_test.rs"]
mod tests;
