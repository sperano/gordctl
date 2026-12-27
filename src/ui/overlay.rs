//! The dialogs drawn over a screen: the confirm dialog and the picker.

use ratatui::Frame;
use ratatui::layout::{Constraint, Flex, Layout, Rect};
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, List, ListItem, ListState, Paragraph};

use crate::app::Confirm;
use crate::app::keymap::{self, Section};
use crate::app::picker::Picker;
use crate::app::settings::{DATE_HINT, Prompt};
use crate::text::clip_to;

/// The widest a dialog grows.
const DIALOG_WIDTH: u16 = 64;
/// The columns between an overlay and the screen's edge, each side.
pub(super) const MARGIN: u16 = 2;
/// A box's borders, across or down.
pub(super) const BORDERS: u16 = 2;
/// The picker's rows besides its items: the filter and a blank.
const PICKER_HEAD: u16 = 2;
/// What the date prompt's line starts with.
const PROMPT_MARK: &str = "> ";
/// The date prompt's row of its line, under the task and the hint.
const PROMPT_LINE: u16 = 2;

/// A width by height box centred in area, shrunk to fit inside its
/// margins.
pub(super) fn centred(area: Rect, width: u16, height: u16) -> Rect {
    let width = width.min(area.width.saturating_sub(2 * MARGIN));
    let height = height.min(area.height.saturating_sub(2 * MARGIN));
    let [row] = Layout::vertical([Constraint::Length(height)])
        .flex(Flex::Center)
        .areas(area);
    let [cell] = Layout::horizontal([Constraint::Length(width)])
        .flex(Flex::Center)
        .areas(row);
    cell
}

/// The hints of sections, every key of each binding named.
pub(super) fn full_hints(sections: &[&Section]) -> String {
    sections
        .iter()
        .flat_map(|s| s.bindings.iter().filter(|b| b.hint))
        .map(|b| format!("{} {}", b.keys_label(), b.help))
        .collect::<Vec<_>>()
        .join(" · ")
}

pub(super) fn to_u16(n: usize) -> u16 {
    u16::try_from(n).unwrap_or(u16::MAX)
}

/// The confirm dialog: the action, the task, and its keys.
pub fn confirm(frame: &mut Frame, area: Rect, c: &Confirm) {
    let inner = usize::from(DIALOG_WIDTH - BORDERS);
    let question = format!("{}?", c.action);
    let keys = full_hints(&[&keymap::CONFIRM]);
    let lines = vec![
        Line::from(clip_to(&question, inner)).bold(),
        Line::from(clip_to(&c.task, inner)),
        Line::default(),
        Line::from(keys).dim(),
    ];
    let rect = centred(area, DIALOG_WIDTH, to_u16(lines.len()) + BORDERS);
    let block = Block::bordered()
        .title(" Confirm ")
        .border_style(Style::new().yellow());
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
}

/// The picker: its filter, the items it keeps (marked ones checked when
/// several may be chosen), and its keys.
pub fn picker(frame: &mut Frame, area: Rect, p: &Picker) {
    let visible = p.visible();
    let rows = to_u16(visible.len().max(1)) + PICKER_HEAD + BORDERS;
    let keys = format!(" {} ", keymap::hints(&keymap::picker_sections(p)));
    // Wide enough for its keys on its bottom border, corners included.
    let width = DIALOG_WIDTH.max(to_u16(keys.chars().count()) + BORDERS);
    let rect = centred(area, width, rows);
    let block = Block::bordered()
        .title(format!(" {} ", p.title))
        .title_bottom(keys)
        .border_style(Style::new().cyan());
    let inner = block.inner(rect);
    frame.render_widget(Clear, rect);
    frame.render_widget(block, rect);
    let [filter, _, list] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Length(1),
        Constraint::Min(1),
    ])
    .areas(inner);
    frame.render_widget(Line::from(format!("› {}▏", p.filter)), filter);
    if visible.is_empty() {
        frame.render_widget(Line::from("No match.").dim(), list);
        return;
    }
    let items: Vec<ListItem> = visible
        .iter()
        .map(|&i| {
            let mark = match (p.multi, p.marked.contains(&i)) {
                (false, _) => "",
                (true, true) => "[x] ",
                (true, false) => "[ ] ",
            };
            let note = match p.note(i) {
                "" => String::new(),
                n => format!("  {n}"),
            };
            ListItem::new(Line::from(vec![
                Span::from(format!("{mark}{}", p.items[i])),
                Span::from(note).dim(),
            ]))
        })
        .collect();
    let list_widget =
        List::new(items).highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(Some(p.cursor));
    frame.render_stateful_widget(list_widget, list, &mut state);
}

/// The date prompt: the task, what it takes, its line (the row of its
/// cursor, which is drawn there), why the last Enter sent nothing, and
/// its keys.
pub fn prompt(frame: &mut Frame, area: Rect, p: &Prompt) {
    let inner = usize::from(DIALOG_WIDTH - BORDERS);
    let w = p.input.wrap(inner.saturating_sub(PROMPT_MARK.len()));
    let (row, col) = w.cursor;
    let line = w.rows.get(row).cloned().unwrap_or_default();
    let mut lines = vec![
        Line::from(clip_to(&p.task.label, inner)),
        Line::from(clip_to(DATE_HINT, inner)).dim(),
        Line::from(format!("{PROMPT_MARK}{line}")),
    ];
    if let Some(e) = &p.error {
        lines.push(Line::from(clip_to(e, inner)).red());
    }
    lines.push(Line::from(full_hints(&[&keymap::PROMPT])).dim());
    let rect = centred(area, DIALOG_WIDTH, to_u16(lines.len()) + BORDERS);
    let block = Block::bordered()
        .title(format!(" {} ", keymap::PROMPT.title))
        .border_style(Style::new().cyan());
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    let x = to_u16(PROMPT_MARK.len() + col);
    if rect.height > PROMPT_LINE + BORDERS {
        frame.set_cursor_position((rect.x + 1 + x, rect.y + 1 + PROMPT_LINE));
    }
}

#[cfg(test)]
#[path = "overlay_test.rs"]
mod tests;
