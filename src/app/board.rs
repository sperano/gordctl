//! The board: the project shown, the projects to pick from with the
//! owner's marks, and moving between its columns when they are drawn
//! side by side.

use std::cell::Cell;

use super::filter::ListFilter;
use super::keymap::Action;
use super::notice::Level;
use super::picker::{Pick, Picker};
use super::rows::Rows;
use super::{App, Effect, Modal, Screen};
use crate::api::ApiError;
use crate::api::model::{ProjectEntry, ProjectMark};

/// The picker's first item, before the projects.
pub const EVERY_PROJECT: &str = "every project";

/// The board screen: the project shown (None: every project) and its rows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BoardView {
    /// The projects, the favourites first and the archived ones last.
    pub projects: Vec<ProjectEntry>,
    pub project: Option<String>,
    pub rows: Rows,
    pub filter: ListFilter,
    /// Whether the columns were drawn side by side, as last drawn
    /// (written by the view): h/l then move between them and the list's
    /// keys within one.
    pub columns: Cell<bool>,
}

impl BoardView {
    /// The place of the project shown in the picker's items (0: every
    /// project).
    fn project_item(&self) -> usize {
        self.project
            .as_ref()
            .and_then(|p| self.projects.iter().position(|x| &x.name == p))
            .map_or(0, |i| i + 1)
    }

    /// Puts entry in place of the project of its name (or adds it), the
    /// order kept.
    fn set_entry(&mut self, entry: ProjectEntry) {
        match self.projects.iter_mut().find(|p| p.name == entry.name) {
            Some(p) => *p = entry,
            None => self.projects.push(entry),
        }
        sort_projects(&mut self.projects);
    }
}

/// Orders projects as Gordon lists them: the favourites first, then the
/// others, the archived ones last (favourite or not), each part by name.
pub fn sort_projects(projects: &mut [ProjectEntry]) {
    projects.sort_by_key(|p| (p.archived, !p.archived && !p.favorite, p.name.clone()));
}

/// What the picker shows after a project: its marks.
fn note(p: &ProjectEntry) -> String {
    match (p.favorite, p.archived) {
        (true, true) => "★ archived".into(),
        (true, false) => "★".into(),
        (false, true) => "archived".into(),
        (false, false) => String::new(),
    }
}

/// The notice telling the mark set on entry.
fn marked_text(mark: ProjectMark, entry: &ProjectEntry) -> String {
    let name = &entry.name;
    match (mark, entry.favorite, entry.archived) {
        (ProjectMark::Favorite, true, _) => format!("{name} is a favourite"),
        (ProjectMark::Favorite, false, _) => format!("{name} is no longer a favourite"),
        (ProjectMark::Archived, _, true) => format!("{name} archived"),
        (ProjectMark::Archived, _, false) => format!("{name} brought back"),
    }
}

impl App {
    /// Sets the board's project remembered from the last run, or tells
    /// why it could not be read.
    pub fn restore_project(&mut self, r: Result<Option<String>, String>) -> Vec<Effect> {
        match r {
            Ok(p) => self.board.project = p,
            Err(e) => self.tell(Level::Error, format!("cannot read the last project: {e}")),
        }
        self.notice_timers()
    }

    /// The answer to the projects read.
    pub(crate) fn projects_read(&mut self, r: Result<Vec<ProjectEntry>, ApiError>) {
        if let Some(mut p) = self.ok(r) {
            sort_projects(&mut p);
            self.board.projects = p;
            self.refresh_project_picker();
        }
    }

    /// The answer to a mark set on a project: the board of every project
    /// is read again when an archive changed what it leaves out.
    pub(crate) fn marked(
        &mut self,
        mark: ProjectMark,
        r: Result<ProjectEntry, ApiError>,
    ) -> Vec<Effect> {
        // A read sent while the mark was on its way may have been served
        // before the mark was written.
        self.supersede_projects_reads();
        let Some(entry) = self.ok(r) else {
            return vec![];
        };
        self.tell(Level::Success, marked_text(mark, &entry));
        self.board.set_entry(entry);
        self.refresh_project_picker();
        if mark == ProjectMark::Archived
            && self.board.project.is_none()
            && self.screen == Screen::Board
        {
            return vec![self.load_board()];
        }
        vec![]
    }

    /// The board's keys besides the list's moves; None for a key the
    /// list handles.
    pub(crate) fn board_key(&mut self, action: Action) -> Option<Vec<Effect>> {
        let r = &mut self.board.rows;
        let columns = self.board.columns.get();
        match action {
            Action::NextProject => return Some(self.switch_project(1)),
            Action::PrevProject => return Some(self.switch_project(-1)),
            Action::PickProject => self.pick_project(),
            Action::NextColumn if columns => r.cross(1),
            Action::PrevColumn if columns => r.cross(-1),
            Action::Down if columns => r.step_within(1),
            Action::Up if columns => r.step_within(-1),
            Action::PageDown if columns => r.step_within(super::keys::page()),
            Action::PageUp if columns => r.step_within(-super::keys::page()),
            Action::First if columns => r.jump_within(false),
            Action::Last if columns => r.jump_within(true),
            _ => return None,
        }
        Some(vec![])
    }

    /// Shows the next (or previous) project's board; "every project"
    /// comes before the first.
    fn switch_project(&mut self, delta: isize) -> Vec<Effect> {
        let b = &self.board;
        let n = b.projects.len() + 1;
        let to = (b.project_item().cast_signed() + delta)
            .rem_euclid(n.cast_signed())
            .cast_unsigned();
        let project = to.checked_sub(1).map(|i| b.projects[i].name.clone());
        self.show_project(project)
    }

    /// Shows project's board (None: every project's), remembered for the
    /// next run when it changed.
    pub(crate) fn show_project(&mut self, project: Option<String>) -> Vec<Effect> {
        let changed = self.board.project != project;
        self.board.project = project;
        self.board.rows = Rows::default();
        self.board.filter.clear_loaded();
        let mut fx = vec![self.load_board()];
        if changed {
            fx.push(Effect::SaveProject(self.board.project.clone()));
        }
        fx
    }

    /// The project picker's items and notes: every project, then the
    /// projects in their order.
    fn project_items(&self) -> (Vec<String>, Vec<String>) {
        let ps = &self.board.projects;
        let items = std::iter::once(EVERY_PROJECT.to_string())
            .chain(ps.iter().map(|p| p.name.clone()))
            .collect();
        let notes = std::iter::once(String::new())
            .chain(ps.iter().map(note))
            .collect();
        (items, notes)
    }

    /// Opens the picker of the board's project, on the project shown.
    pub(crate) fn pick_project(&mut self) {
        let (items, notes) = self.project_items();
        let at = self.board.project_item();
        let p =
            Picker::new("Board project".into(), items, false, at, Pick::Project).with_notes(notes);
        self.modal = Some(Modal::Picker(p));
    }

    /// Redraws an open project picker from the projects, its filter and
    /// its highlighted project kept.
    fn refresh_project_picker(&mut self) {
        let (items, notes) = self.project_items();
        let Some(Modal::Picker(p)) = self.modal.as_mut().filter(|m| is_project_picker(m)) else {
            return;
        };
        let name = p.highlighted().map(|i| p.items[i].clone());
        p.items = items;
        p.notes = notes;
        let at = name.and_then(|n| p.items.iter().position(|x| *x == n));
        p.highlight(at.unwrap_or(0));
    }

    /// Sets mark on the project the picker highlights to its opposite.
    pub(crate) fn mark_highlighted(&mut self, mark: ProjectMark) -> Vec<Effect> {
        let Some(Modal::Picker(p)) = &self.modal else {
            return vec![];
        };
        let Some(i) = p.highlighted() else {
            return vec![];
        };
        let Some(entry) = i.checked_sub(1).and_then(|i| self.board.projects.get(i)) else {
            self.tell(Level::Info, "every project takes no mark");
            return vec![];
        };
        let on = match mark {
            ProjectMark::Favorite => !entry.favorite,
            ProjectMark::Archived => !entry.archived,
        };
        let project = entry.name.clone();
        self.supersede_projects_reads();
        vec![Effect::MarkProject { project, mark, on }]
    }
}

fn is_project_picker(m: &Modal) -> bool {
    matches!(m, Modal::Picker(p) if p.pick == Pick::Project)
}

#[cfg(test)]
#[path = "board_test.rs"]
mod tests;
