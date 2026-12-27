//! A task page's subtask tree: each subtask under the first subtask it
//! waits for, with its status, the scheduler's state, all the subtasks it
//! waits for (when that is more than the one it is drawn under) and its
//! last message; the selected one is marked. A failed read is told above
//! the tree it read before.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::details::first_shown;
use crate::api::subtasks::TaskGraph;
use crate::app::graph::{GraphView, Node};
use crate::app::rows::status_label;
use crate::text::clip_cols;
use unicode_width::UnicodeWidthStr;

/// The mark of the selected subtask.
const SELECTED: &str = "▸ ";
/// The indent of a subtask not selected, as wide as the mark.
const ITEM: &str = "  ";
/// The columns each level of the tree is indented by.
const LEVEL: &str = "  ";
/// What a subtask's first line starts with below the tree's top level.
const BRANCH: &str = "└ ";
/// The indent of a subtask's other lines under its first.
const DETAIL: &str = "    ";

/// Draws v over area: the tree, or that it is read or could not be.
pub fn draw(frame: &mut Frame, area: Rect, v: &GraphView) {
    let width = usize::from(area.width.saturating_sub(2)).max(1);
    let height = usize::from(area.height.saturating_sub(2));
    let failed = v.error.as_ref().map(|e| {
        Line::from(clip_cols(
            &format!("Cannot read the subtasks: {e}. r reads again."),
            width,
        ))
    });
    let (title, all, selected) = match (&v.graph, failed) {
        (Some(g), failed) => {
            let (lines, first) = lines(g, &v.nodes, v.selected, width);
            let above = usize::from(failed.is_some());
            let all = failed.into_iter().chain(lines).collect();
            (title(g), all, first.map(|f| f + above))
        }
        (None, Some(e)) => (" Subtasks ".into(), vec![e], None),
        (None, None) => (
            " Subtasks ".into(),
            vec![Line::from("Reading the subtasks…")],
            None,
        ),
    };
    let start = first_shown(all.len(), height, selected);
    let shown: Vec<Line> = all.into_iter().skip(start).take(height).collect();
    let block = Block::bordered()
        .title(title)
        .border_style(Style::new().cyan());
    frame.render_widget(Paragraph::new(shown).block(block), area);
}

/// The pane's title: how the scheduler runs the subtasks.
fn title(g: &TaskGraph) -> String {
    let how = if g.schedule.parallel {
        "side by side"
    } else {
        "one at a time"
    };
    format!(
        " Subtasks of #{} · {} · {how} ",
        g.task.id,
        g.subtasks.len()
    )
}

/// The tree's lines at width, and the line of the selected subtask.
pub fn lines(
    g: &TaskGraph,
    nodes: &[Node],
    selected: usize,
    width: usize,
) -> (Vec<Line<'static>>, Option<usize>) {
    if nodes.is_empty() {
        return (vec![Line::from("No subtasks.").dim()], None);
    }
    let mut out = Vec::new();
    let mut first = None;
    for (i, n) in nodes.iter().enumerate() {
        if i == selected {
            first = Some(out.len());
        }
        node(&mut out, g, n, i == selected, width);
    }
    (out, first)
}

/// A subtask's lines: its row, all the subtasks it waits for (when that is
/// more than the one it is drawn under), its last message.
fn node(out: &mut Vec<Line<'static>>, g: &TaskGraph, n: &Node, selected: bool, width: usize) {
    let s = &g.subtasks[n.index];
    let indent = LEVEL.repeat(n.depth.saturating_sub(1));
    let branch = if n.depth > 0 { BRANCH } else { "" };
    let lead = format!("{}{indent}{branch}", if selected { SELECTED } else { ITEM });
    let mut state = status_label(&s.status);
    if let Some(sched) = g.schedule_state(&s.id) {
        state = format!("{state} · {}", status_label(sched));
    }
    let extra = format!(" · {state}");
    let room = width.saturating_sub(lead.width() + extra.width());
    let row = Line::from(vec![
        Span::from(lead),
        Span::from(clip_cols(&format!("#{} {}", s.id, s.title), room)),
        Span::from(extra).dim(),
    ]);
    out.push(if selected { row.reversed() } else { row });
    let under = format!("{ITEM}{indent}{DETAIL}");
    let room = width.saturating_sub(under.width());
    // One blocker of a subtask below the top level is the one it is
    // drawn under; a root drawn so for a cycle has its blockers named.
    if n.blockers.len() > 1 || (n.depth == 0 && !n.blockers.is_empty()) {
        let ids: Vec<String> = n.blockers.iter().map(|b| format!("#{b}")).collect();
        let text = format!("waits for {}", ids.join(", "));
        out.push(Line::from(format!("{under}{}", clip_cols(&text, room))).dim());
    }
    if let Some(e) = g.last_message(&s.id) {
        let body = e.body.lines().find(|l| !l.trim().is_empty()).unwrap_or("");
        let text = format!("{}: {}", e.author, body.trim());
        out.push(Line::from(format!("{under}{}", clip_cols(&text, room))).dim());
    }
}

#[cfg(test)]
#[path = "graph_test.rs"]
mod tests;
