//! A selectable list of tasks under section headers: the inbox's and the
//! board's.

use std::ops::Range;

use crate::api::model::{Board, Inbox, TaskSummary};

/// One row of a list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Row {
    /// A section's title and its count (the total, which may pass the rows shown).
    Header(String, u32),
    Task(TaskSummary),
}

/// Rows and the selected task row.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rows {
    pub rows: Vec<Row>,
    /// The selected row's index; always a task row while there is one.
    pub selected: Option<usize>,
}

impl Rows {
    /// rows, the selection kept on the same task when it is still listed,
    /// else at its place in the same section (the nearest task left
    /// there), else on the first task.
    pub fn replace(&mut self, rows: Vec<Row>) {
        let keep = self.task().map(|t| t.id.clone());
        let place = self.place();
        self.rows = rows;
        self.selected = keep
            .and_then(|id| {
                self.rows
                    .iter()
                    .position(|r| matches!(r, Row::Task(t) if t.id == id))
            })
            .or_else(|| place.and_then(|(title, at)| self.in_section(title.as_deref(), at)))
            .or_else(|| self.first_task());
    }

    /// The task rows of each section, as ranges of row indexes; a section
    /// without a task is left out.
    pub fn sections(&self) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        let mut open = false;
        for (i, r) in self.rows.iter().enumerate() {
            match r {
                Row::Header(..) => open = false,
                Row::Task(_) if open => {
                    if let Some(last) = out.last_mut() {
                        last.end = i + 1;
                    }
                }
                Row::Task(_) => {
                    out.push(i..i + 1);
                    open = true;
                }
            }
        }
        out
    }

    /// The title and total of the section s of `sections()`, if it has a
    /// header.
    pub fn section_header(&self, s: &Range<usize>) -> Option<(&str, u32)> {
        match self.rows.get(s.start.checked_sub(1)?) {
            Some(Row::Header(title, total)) => Some((title, *total)),
            _ => None,
        }
    }

    /// The selected task's section, by its place in `sections()`, and the
    /// task's place in it.
    pub fn selected_place(&self) -> Option<(usize, usize)> {
        let sel = self.selected?;
        self.sections()
            .iter()
            .enumerate()
            .find(|(_, r)| r.contains(&sel))
            .map(|(s, r)| (s, sel - r.start))
    }

    /// The selected task's section title and its place in it.
    fn place(&self) -> Option<(Option<String>, usize)> {
        let (s, at) = self.selected_place()?;
        let title = self
            .section_header(&self.sections()[s])
            .map(|(t, _)| t.to_owned());
        Some((title, at))
    }

    /// The task row at place at of the section titled title, the last
    /// one when it holds fewer.
    fn in_section(&self, title: Option<&str>, at: usize) -> Option<usize> {
        let s = self
            .sections()
            .into_iter()
            .find(|s| self.section_header(s).map(|(t, _)| t) == title)?;
        Some((s.start + at).min(s.end - 1))
    }

    /// Moves the selection by delta tasks within its section, stopping at
    /// either end.
    pub fn step_within(&mut self, delta: isize) {
        let Some((s, at)) = self.selected_place() else {
            self.selected = self.first_task();
            return;
        };
        let r = &self.sections()[s];
        let to = at.saturating_add_signed(delta).min(r.len() - 1);
        self.selected = Some(r.start + to);
    }

    /// Selects the first or the last task of the selection's section.
    pub fn jump_within(&mut self, last: bool) {
        let step = if last { isize::MAX } else { isize::MIN };
        self.step_within(step);
    }

    /// Moves the selection to the section delta sections away, at the
    /// same place (the last task when it holds fewer), stopping at the
    /// first and the last section.
    pub fn cross(&mut self, delta: isize) {
        let sections = self.sections();
        let Some((s, at)) = self.selected_place() else {
            self.selected = self.first_task();
            return;
        };
        let to = s.saturating_add_signed(delta).min(sections.len() - 1);
        let r = &sections[to];
        self.selected = Some((r.start + at).min(r.end - 1));
    }

    /// The selected task.
    pub fn task(&self) -> Option<&TaskSummary> {
        match self.rows.get(self.selected?) {
            Some(Row::Task(t)) => Some(t),
            _ => None,
        }
    }

    /// Moves the selection by delta task rows, stopping at either end.
    pub fn step(&mut self, delta: isize) {
        let tasks: Vec<usize> = self.task_indices().collect();
        let Some(at) = self
            .selected
            .and_then(|s| tasks.iter().position(|&i| i == s))
        else {
            self.selected = tasks.first().copied();
            return;
        };
        let to = at.saturating_add_signed(delta).min(tasks.len() - 1);
        self.selected = Some(tasks[to]);
    }

    /// Selects the first or the last task row.
    pub fn jump(&mut self, last: bool) {
        self.selected = if last {
            self.task_indices().last()
        } else {
            self.first_task()
        };
    }

    fn first_task(&self) -> Option<usize> {
        self.task_indices().next()
    }

    fn task_indices(&self) -> impl Iterator<Item = usize> + '_ {
        self.rows
            .iter()
            .enumerate()
            .filter(|(_, r)| matches!(r, Row::Task(_)))
            .map(|(i, _)| i)
    }
}

/// The inbox's sections, in the web app's order; an empty one is left out.
pub fn inbox_rows(inbox: &Inbox) -> Vec<Row> {
    let sections = [
        ("Waiting on you", &inbox.waiting_on_you),
        ("Awaiting approval", &inbox.awaiting_approval),
        ("Ready to merge", &inbox.ready_to_merge),
        ("In review", &inbox.review),
    ];
    let mut rows = Vec::new();
    for (title, tasks) in sections {
        section(
            &mut rows,
            title,
            u32::try_from(tasks.len()).unwrap_or(u32::MAX),
            tasks,
        );
    }
    rows
}

/// The board's columns as sections, the tasks awaiting approval first; an
/// empty one is left out.
pub fn board_rows(board: &Board) -> Vec<Row> {
    let mut rows = Vec::new();
    let lane = &board.needs_approval;
    section(&mut rows, "Needs approval", lane.total, &lane.tasks);
    for c in &board.columns {
        section(&mut rows, &status_label(&c.status), c.total, &c.tasks);
    }
    rows
}

fn section(rows: &mut Vec<Row>, title: &str, total: u32, tasks: &[TaskSummary]) {
    if tasks.is_empty() {
        return;
    }
    rows.push(Row::Header(title.to_string(), total));
    rows.extend(tasks.iter().cloned().map(Row::Task));
}

/// A status as words: `WAITING_ON_YOU` reads "waiting on you".
pub fn status_label(status: &str) -> String {
    status.to_ascii_lowercase().replace('_', " ")
}

#[cfg(test)]
#[path = "rows_test.rs"]
mod tests;
