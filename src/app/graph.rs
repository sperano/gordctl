//! The parent's dependency view on its task page: its subtasks as a tree
//! of their blocked-by edges (`taskGraph`), each with its status and its
//! last message, the selected one opened with Enter. A subtask blocked by
//! several is drawn under the first of them, all of them named on it; a
//! blocked-by cycle, which no root reaches, is drawn after the rest from
//! its first member, with the subtasks that wait on it under it.

use std::collections::HashSet;

use super::keymap::Action;
use super::keys::page;
use super::notice::Level;
use super::proposals::SubtasksEffect;
use super::{App, Effect};
use crate::api::ApiError;
use crate::api::subtasks::TaskGraph;

/// The dependency view of a task page.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct GraphView {
    /// The read the view waits for: an older one's answer is dropped.
    pub request: u64,
    pub graph: Option<TaskGraph>,
    /// The tree of the graph, in drawing order.
    pub nodes: Vec<Node>,
    /// The selected node, by index in nodes.
    pub selected: usize,
    /// Why the last read failed; None once a read answered.
    pub error: Option<String>,
}

/// A subtask in the tree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// Its index in the graph's subtasks.
    pub index: usize,
    /// How many ancestors it is drawn under.
    pub depth: usize,
    /// The ids of the subtasks it waits for, in the edges' order.
    pub blockers: Vec<String>,
}

/// The subtasks of g as a tree, in drawing order: each one once, under
/// the first of its blockers (in subtask order), its children in subtask
/// order.
pub fn tree(g: &TaskGraph) -> Vec<Node> {
    let ids: Vec<&str> = g.subtasks.iter().map(|s| s.id.as_str()).collect();
    let position = |id: &str| ids.iter().position(|&x| x == id);
    let blockers: Vec<Vec<String>> = ids
        .iter()
        .map(|&id| {
            g.edges
                .iter()
                .filter(|e| e.task == id && position(&e.blocked_by).is_some())
                .map(|e| e.blocked_by.clone())
                .collect()
        })
        .collect();
    let primary: Vec<Option<usize>> = blockers
        .iter()
        .map(|b| b.iter().filter_map(|id| position(id)).min())
        .collect();
    let mut out = Vec::with_capacity(ids.len());
    let mut seen = HashSet::new();
    let roots = (0..ids.len()).filter(|&i| primary[i].is_none());
    // Cycles come last, each from its first member: no root reaches them.
    let cycles = (0..ids.len()).filter(|&i| on_cycle(&primary, i));
    for root in roots.chain(cycles).collect::<Vec<_>>() {
        let mut stack = vec![(root, 0)];
        while let Some((i, depth)) = stack.pop() {
            if !seen.insert(i) {
                continue;
            }
            out.push(Node {
                index: i,
                depth,
                blockers: blockers[i].clone(),
            });
            let children = (0..ids.len()).filter(|&c| primary[c] == Some(i));
            stack.extend(children.rev().map(|c| (c, depth + 1)));
        }
    }
    out
}

/// Whether following i's first blockers comes back to i.
fn on_cycle(primary: &[Option<usize>], i: usize) -> bool {
    let mut at = primary[i];
    for _ in 0..primary.len() {
        match at {
            Some(j) if j == i => return true,
            Some(j) => at = primary[j],
            None => return false,
        }
    }
    false
}

impl GraphView {
    /// The selected subtask's id.
    pub fn selected_id(&self) -> Option<&str> {
        let g = self.graph.as_ref()?;
        let n = self.nodes.get(self.selected)?;
        Some(g.subtasks[n.index].id.as_str())
    }

    /// The graph read: its tree, the selection kept on the same subtask
    /// when it is still there.
    fn loaded(&mut self, g: TaskGraph) {
        let keep = self.selected_id().map(str::to_owned);
        self.nodes = tree(&g);
        self.selected = keep
            .and_then(|id| self.nodes.iter().position(|n| g.subtasks[n.index].id == id))
            .unwrap_or(0);
        self.graph = Some(g);
        self.error = None;
    }

    /// Moves the selection by delta subtasks, stopping at either end.
    fn step(&mut self, delta: isize) {
        let last = self.nodes.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(delta).min(last);
    }
}

impl App {
    /// Opens the page's dependency view, or closes it.
    pub(crate) fn toggle_graph(&mut self) -> Vec<Effect> {
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        if t.graph.take().is_some() {
            return vec![];
        }
        t.graph = Some(Box::default());
        self.load_graph().into_iter().collect()
    }

    /// The read of the page's dependency view, the newest from now on;
    /// None while it is closed or the task not read.
    pub(crate) fn load_graph(&mut self) -> Option<Effect> {
        let t = self.task.as_ref().filter(|t| t.graph.is_some())?;
        let id = t.gordon_id()?.to_owned();
        let generation = t.generation;
        let request = self.next_request();
        self.task.as_mut()?.graph.as_mut()?.request = request;
        Some(Effect::Subtasks(SubtasksEffect::LoadGraph {
            id,
            generation,
            request,
        }))
    }

    /// The answer to page generation's graph read request.
    pub(crate) fn graph_read(
        &mut self,
        generation: u64,
        request: u64,
        r: Result<Option<TaskGraph>, ApiError>,
    ) {
        let Some(view) = self
            .page(generation)
            .and_then(|t| t.graph.as_mut())
            .filter(|v| v.request == request)
        else {
            return;
        };
        match r {
            Ok(Some(g)) => view.loaded(g),
            Ok(None) => view.error = Some("no such task".into()),
            Err(e) => {
                let text = e.to_string();
                view.error = Some(text.clone());
                self.tell(Level::Error, text);
            }
        }
    }

    /// A key while the dependency view is shown.
    pub(crate) fn graph_key(&mut self, action: Action) -> Vec<Effect> {
        if action == Action::Decide {
            return self.decide_proposals();
        }
        let Some(t) = self.task.as_mut() else {
            return vec![];
        };
        let here = t.gordon_id().unwrap_or(&t.id).to_owned();
        let Some(v) = t.graph.as_mut() else {
            return vec![];
        };
        match action {
            Action::Down => v.step(1),
            Action::Up => v.step(-1),
            Action::PageDown => v.step(page()),
            Action::PageUp => v.step(-page()),
            Action::First => v.selected = 0,
            Action::Last => v.step(isize::MAX),
            Action::Back | Action::Graph => t.graph = None,
            Action::Open => {
                if let Some(id) = v.selected_id().map(str::to_owned) {
                    self.visited.push(here);
                    return self.open_page(id);
                }
            }
            _ => {}
        }
        vec![]
    }
}

#[cfg(test)]
#[path = "graph_test.rs"]
mod tests;
