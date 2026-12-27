//! The edit menu's dialogs over the task page: the description editor,
//! and the finder of the task a new relation goes to.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use super::newtask::text_rows;
use super::overlay::{BORDERS, centred, full_hints, to_u16};
use crate::app::edits::{DescriptionEditor, FIND_HINT, Finder, Stage};
use crate::app::keymap;
use crate::app::search::task_id;
use crate::text::clip_to;

/// The widest the description editor grows.
const EDITOR_WIDTH: u16 = 100;
/// The tallest the description editor grows.
const EDITOR_HEIGHT: u16 = 40;
/// The widest the finder grows.
const FINDER_WIDTH: u16 = 76;
/// The tasks found the finder shows at most, around the highlighted one.
pub const FOUND_ROWS: usize = 10;
/// What the finder's line starts with.
const FINDER_MARK: &str = "› ";
/// What an imported HTML description says it opened as.
pub const CONVERTED: &str =
    "Imported HTML, opened as Markdown: saving writes it as Markdown, unchanged nothing.";

/// The description editor: what it opened, the text around its cursor,
/// why the last save wrote nothing, and its keys.
pub fn description(frame: &mut Frame, area: Rect, d: &DescriptionEditor) {
    let stage = match d.stage {
        Stage::Editing => "",
        Stage::Checking(_) => "· checking Gordon's… ",
        Stage::Saving(_) => "· saving… ",
    };
    let keys = format!(" {} ", keymap::hints(&[&keymap::DESCRIPTION]));
    let block = Block::bordered()
        .title(format!(" Description · {} {stage}", d.task.label))
        .title_bottom(keys)
        .border_style(Style::new().cyan());
    let rect = centred(area, EDITOR_WIDTH, EDITOR_HEIGHT);
    let inner = block.inner(rect);
    let width = usize::from(inner.width);
    let mut lines = Vec::new();
    if d.converted {
        lines.push(Line::from(clip_to(CONVERTED, width)).yellow());
    }
    let foot = Line::from(
        d.problem
            .as_deref()
            .map_or(String::new(), |p| clip_to(&format!("✗ {p}"), width)),
    )
    .red()
    .bold();
    let rows = usize::from(inner.height)
        .saturating_sub(lines.len() + 1)
        .max(1);
    let (shown, (row, col)) = text_rows(&d.input, width.max(1), rows);
    let top = lines.len();
    lines.extend(shown.into_iter().map(Line::from));
    lines.push(foot);
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    if d.stage == Stage::Editing {
        let (x, y) = (to_u16(col), to_u16(top + row));
        if y < inner.height && x < inner.width {
            frame.set_cursor_position((inner.x + x, inner.y + y));
        }
    }
}

/// The finder: its line, what it is doing, the tasks found with the
/// highlighted one marked, and its keys.
pub fn finder(frame: &mut Frame, area: Rect, f: &Finder) {
    let inner = usize::from(FINDER_WIDTH - BORDERS);
    let mark = FINDER_MARK.chars().count();
    let (line, (_, col)) = text_rows(&f.input, inner.saturating_sub(mark).max(1), 1);
    let mut lines = vec![
        Line::from(vec![
            Span::from(FINDER_MARK).cyan().bold(),
            Span::from(line.into_iter().next().unwrap_or_default()),
        ]),
        state_line(f, inner),
        Line::default(),
    ];
    lines.extend(found_lines(f, inner));
    lines.push(Line::from(full_hints(&[&keymap::FINDER])).dim());
    let rect = centred(area, FINDER_WIDTH, to_u16(lines.len()) + BORDERS);
    let block = Block::bordered()
        .title(format!(" Relate as {} · {} ", f.kind.label(), f.task.label))
        .border_style(Style::new().cyan());
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    let x = to_u16(mark + col);
    if rect.height > BORDERS && x < rect.width.saturating_sub(BORDERS) {
        frame.set_cursor_position((rect.x + 1 + x, rect.y + 1));
    }
}

/// Why the last Enter sent nothing, the read under way, the id Enter
/// takes, or what the line takes.
fn state_line(f: &Finder, width: usize) -> Line<'static> {
    let clip = |s: &str| clip_to(s, width);
    if let Some(e) = &f.error {
        return Line::from(clip(&format!("✗ {e}"))).red();
    }
    if f.searching {
        return Line::from("searching…").dim();
    }
    match task_id(f.input.text()).filter(|_| !f.moved) {
        Some(id) => Line::from(clip(&format!("Enter relates #{id}"))).cyan(),
        None => Line::from(clip(FIND_HINT)).dim(),
    }
}

/// The tasks found, `FOUND_ROWS` at most around the highlighted one.
fn found_lines(f: &Finder, width: usize) -> Vec<Line<'static>> {
    if f.found.is_empty() {
        let nothing = !f.searching
            && f.error.is_none()
            && task_id(f.input.text()).is_none()
            && !f.input.text().trim().is_empty();
        return vec![if nothing {
            Line::from("No task found.").dim()
        } else {
            Line::default()
        }];
    }
    let first = (f.cursor + 1).saturating_sub(FOUND_ROWS);
    let mut out: Vec<Line<'static>> = f
        .found
        .iter()
        .enumerate()
        .skip(first)
        .take(FOUND_ROWS)
        .map(|(i, t)| {
            let text = clip_to(&format!("#{} {} · {}", t.id, t.title, t.project), width);
            let style = if i == f.cursor && (f.moved || task_id(f.input.text()).is_none()) {
                Style::new().add_modifier(Modifier::REVERSED)
            } else {
                Style::new()
            };
            Line::styled(text, style)
        })
        .collect();
    if f.cut {
        out.push(Line::from("More were found: type more words.").dim());
    }
    out
}

#[cfg(test)]
#[path = "edits_test.rs"]
mod tests;
