//! The board: its status columns side by side when each gets
//! `COLUMN_MIN_WIDTH`, one list of sections otherwise; and what a card
//! shows besides its title (priority, tags, agent, open blockers).

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};

use crate::api::model::TaskSummary;
use crate::app::BoardView;
use crate::app::rows::Row;
use crate::text::clip_to;

use super::lists;
use super::overlay::{BORDERS, to_u16};

/// The narrowest a column is drawn: the board falls back to one list
/// when the screen cannot give each column this many cells.
pub const COLUMN_MIN_WIDTH: u16 = 28;

/// Draws the board of its project, recording whether its columns were
/// drawn side by side.
pub fn draw(frame: &mut Frame, area: Rect, b: &BoardView) {
    let title = match &b.project {
        Some(p) => format!("Board · {p}"),
        None => "Board · every project".to_string(),
    };
    let (title, empty) = lists::filter_title(&title, &b.rows, &b.filter);
    let sections = b.rows.sections();
    let inner_width = area.width.saturating_sub(BORDERS);
    let n = to_u16(sections.len());
    let columns = n > 0 && inner_width >= n.saturating_mul(COLUMN_MIN_WIDTH);
    b.columns.set(columns);
    if !columns {
        lists::rows(frame, area, &title, &b.rows, empty);
        return;
    }
    let block = Block::bordered().title(format!(" {title} "));
    let inner = block.inner(area);
    frame.render_widget(block, area);
    let rects =
        Layout::horizontal(vec![Constraint::Ratio(1, u32::from(n)); sections.len()]).split(inner);
    let selected = b.rows.selected_place();
    for (s, (range, rect)) in sections.iter().zip(rects.iter()).enumerate() {
        let (name, total) = b.rows.section_header(range).unwrap_or(("", 0));
        let cursor = selected.filter(|(at, _)| *at == s).map(|(_, i)| i);
        let cards: Vec<ListItem> = b.rows.rows[range.clone()]
            .iter()
            .filter_map(|r| match r {
                Row::Task(t) => Some(card(t, b.project.is_none(), rect.width)),
                Row::Header(..) => None,
            })
            .collect();
        column(frame, *rect, &format!("{name} ({total})"), cards, cursor);
    }
}

fn column(frame: &mut Frame, area: Rect, title: &str, cards: Vec<ListItem>, cursor: Option<usize>) {
    let border = if cursor.is_some() {
        Style::new().cyan()
    } else {
        Style::new().dim()
    };
    let list = List::new(cards)
        .block(
            Block::bordered()
                .title(format!(" {title} "))
                .border_style(border),
        )
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(cursor);
    frame.render_stateful_widget(list, area, &mut state);
}

/// A card of width cells (borders included): its id and title in bold;
/// then its agent ("-" without one), and its project on the board of
/// every project; then its priority and open blockers, and its tags,
/// these two lines only when they have any.
fn card(t: &TaskSummary, with_project: bool, width: u16) -> ListItem<'static> {
    let inner = usize::from(width.saturating_sub(BORDERS));
    let title = clip_to(&format!("#{} {}", t.id, t.title), inner);
    let mut lines = vec![Line::from(title).bold()];
    let mut who = vec![vec![
        Span::from(t.agent.clone().unwrap_or_else(|| "-".into())).dim(),
    ]];
    if with_project {
        who.push(vec![Span::from(t.project.clone()).blue()]);
    }
    lines.push(Line::from(joined(who)));
    let weight: Vec<_> = priority(t)
        .into_iter()
        .chain(blockers(t))
        .map(|s| vec![s])
        .collect();
    if !weight.is_empty() {
        lines.push(Line::from(joined(weight)));
    }
    if !t.tags.is_empty() {
        lines.push(Line::from(tags(t)));
    }
    ListItem::new(lines)
}

/// The groups of spans, " · " between them.
fn joined(groups: Vec<Vec<Span<'static>>>) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, g) in groups.into_iter().enumerate() {
        if i > 0 {
            out.push(Span::from(" · ").dim());
        }
        out.extend(g);
    }
    out
}

/// The priority, the open blockers and the tags, each a group; none of
/// those the task lacks.
fn marks(t: &TaskSummary) -> Vec<Vec<Span<'static>>> {
    let mut out: Vec<Vec<Span>> = priority(t)
        .into_iter()
        .chain(blockers(t))
        .map(|s| vec![s])
        .collect();
    if !t.tags.is_empty() {
        out.push(tags(t));
    }
    out
}

/// What a list row of the board adds after its status, mode and agent:
/// its marks, each led by " · ".
pub fn row_extras(t: &TaskSummary) -> Vec<Span<'static>> {
    marks(t)
        .into_iter()
        .flat_map(|g| std::iter::once(Span::from(" · ").dim()).chain(g))
        .collect()
}

/// The priority, styled by its weight; none without one.
fn priority(t: &TaskSummary) -> Option<Span<'static>> {
    let p = t.priority.as_deref()?;
    let text = p.to_ascii_lowercase();
    Some(match p {
        "URGENT" => Span::from(text).red().bold(),
        "HIGH" => Span::from(text).yellow(),
        "LOW" => Span::from(text).dim(),
        _ => Span::from(text),
    })
}

/// The open blockers; none when nothing open blocks the task.
fn blockers(t: &TaskSummary) -> Option<Span<'static>> {
    (t.open_blockers > 0).then(|| Span::from(format!("blocked by {}", t.open_blockers)).red())
}

/// The tags, each in its colour, a space between them.
fn tags(t: &TaskSummary) -> Vec<Span<'static>> {
    let mut out = Vec::new();
    for (i, tag) in t.tags.iter().enumerate() {
        if i > 0 {
            out.push(Span::from(" "));
        }
        let style = rgb(&tag.color).map_or_else(Style::new, |c| Style::new().fg(c));
        out.push(Span::styled(format!("[{}]", tag.name), style));
    }
    out
}

/// The colour of a #rrggbb; None for anything else.
fn rgb(hex: &str) -> Option<Color> {
    let h = hex.strip_prefix('#').filter(|h| h.len() == 6)?;
    let byte = |i: usize| u8::from_str_radix(h.get(i..i + 2)?, 16).ok();
    Some(Color::Rgb(byte(0)?, byte(2)?, byte(4)?))
}

#[cfg(test)]
#[path = "board_test.rs"]
mod tests;
