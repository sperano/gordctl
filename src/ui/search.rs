//! The search screen: the query box, and the tasks found under it.

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use crate::api::ops::SEARCH_LIMIT;
use crate::app::search::SearchView;

use super::lists;

/// The query box's height, its borders included.
const QUERY_HEIGHT: u16 = 3;

/// Draws the search: the query with its cursor, then what it found.
pub fn draw(frame: &mut Frame, area: Rect, s: &SearchView) {
    let [query, found] =
        Layout::vertical([Constraint::Length(QUERY_HEIGHT), Constraint::Min(1)]).areas(area);
    let line = Line::from(format!("› {}▏", s.query));
    let block = Block::bordered()
        .title(" Search every project: words of a title or description, or a task id ");
    frame.render_widget(Paragraph::new(line).block(block), query);
    let answered = s.found_for.as_deref() == Some(s.query.trim());
    let empty = if answered && !s.pending() {
        "No task matches."
    } else {
        ""
    };
    lists::rows(frame, found, &title(s), &s.rows, empty);
}

/// The results' title: what they are, and what Enter opens.
fn title(s: &SearchView) -> String {
    let t = if s.pending() {
        "Searching…".to_owned()
    } else if s.found_for.is_none() {
        "Found".to_owned()
    } else if s.cut {
        format!("The first {SEARCH_LIMIT} tasks found")
    } else {
        let n = s.rows.rows.len();
        format!("{n} task{} found", if n == 1 { "" } else { "s" })
    };
    match s.direct_id() {
        Some(id) => format!("{t} · Enter opens #{id}"),
        None => t,
    }
}

#[cfg(test)]
#[path = "search_test.rs"]
mod tests;
