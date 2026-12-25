//! The help overlay: every key the screen shown takes, by section, laid
//! out in as many columns as the screen needs and has room for, and
//! scrolled when even that is too tall.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use super::overlay::{BORDERS, MARGIN, centred, full_hints, to_u16};
use crate::app::App;
use crate::app::keymap::{self, Section};

/// The columns between two columns of sections.
const GAP: usize = 3;
/// The columns before a binding's keys.
const INDENT: usize = 2;
/// The columns between a binding's keys and its help.
const KEY_GAP: usize = 2;

/// One row of a column: its text, and whether it is a section's title.
type Row = (String, bool);

/// Draws the help of the screen shown over area, when it is open.
pub fn draw(frame: &mut Frame, area: Rect, app: &App) {
    let Some(h) = &app.help else { return };
    let sections = keymap::screen_sections(app);
    let room_w = usize::from(area.width.saturating_sub(2 * MARGIN + BORDERS));
    let room_h = usize::from(area.height.saturating_sub(2 * MARGIN + BORDERS));
    let lines = lines(&sections, room_w, room_h);
    let width = lines.iter().map(Line::width).max().unwrap_or(0) + usize::from(BORDERS);
    let rect = centred(area, to_u16(width), to_u16(lines.len()) + BORDERS);
    let shown = usize::from(rect.height.saturating_sub(BORDERS));
    h.max.set(lines.len().saturating_sub(shown));
    let scroll = h.scroll.min(h.max.get());
    let block = Block::bordered()
        .title(" Keys ")
        .title_bottom(format!(" {} ", full_hints(&[&keymap::HELP])))
        .border_style(Style::new().cyan());
    let body: Vec<Line> = lines.into_iter().skip(scroll).collect();
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(body).block(block), rect);
}

/// The help's lines: its sections in columns of at most height rows
/// when they fit in width (filled in order, else split however fits
/// narrowest), else in one column (which then scrolls).
pub fn lines(sections: &[&Section], width: usize, height: usize) -> Vec<Line<'static>> {
    let blocks: Vec<Vec<Row>> = sections
        .iter()
        .map(|s| block(s, key_width(sections)))
        .collect();
    let cols = columns(&blocks, height);
    let widths: Vec<usize> = cols.iter().map(|c| col_width(c)).collect();
    let total = widths.iter().sum::<usize>() + GAP * widths.len().saturating_sub(1);
    if total <= width {
        return join(&cols, &widths);
    }
    if let Some(cols) = narrowest_split(&blocks, width, height) {
        let w: Vec<usize> = cols.iter().map(|c| col_width(c)).collect();
        return join(&cols, &w);
    }
    let one = columns(&blocks, usize::MAX);
    let w = one.iter().map(|c| col_width(c)).collect::<Vec<_>>();
    join(&one, &w)
}

/// The widest keys of sections.
fn key_width(sections: &[&Section]) -> usize {
    sections
        .iter()
        .flat_map(|s| s.bindings)
        .map(|b| b.keys_label().chars().count())
        .max()
        .unwrap_or(0)
}

/// A section's rows: its title, then each binding's keys and help.
fn block(s: &Section, key_width: usize) -> Vec<Row> {
    let mut rows = vec![(s.title.to_string(), true)];
    for b in s.bindings {
        let keys = b.keys_label();
        let pad = " ".repeat(key_width - keys.chars().count() + KEY_GAP);
        let indent = " ".repeat(INDENT);
        rows.push((format!("{indent}{keys}{pad}{}", b.help), false));
    }
    rows
}

/// The blocks in columns of at most height rows, a blank row between two
/// blocks of a column; a block is never split, so one taller than height
/// makes its column taller.
fn columns(blocks: &[Vec<Row>], height: usize) -> Vec<Vec<Row>> {
    let mut cols: Vec<Vec<Row>> = vec![Vec::new()];
    for b in blocks {
        let col = cols.last_mut().expect("never empty");
        if col.is_empty() {
            col.extend(b.iter().cloned());
        } else if col.len() + 1 + b.len() <= height {
            col.push((String::new(), false));
            col.extend(b.iter().cloned());
        } else {
            cols.push(b.clone());
        }
    }
    cols
}

/// The most blocks `narrowest_split` splits: it tries every split, 2
/// to the power of one less.
const MOST_SPLIT: usize = 12;

/// The blocks in the narrowest columns of at most height rows that fit
/// in width, trying every split into runs of blocks in order (the
/// greedy `columns` fills the first columns and can leave the last too
/// wide); None when no split fits.
fn narrowest_split(blocks: &[Vec<Row>], width: usize, height: usize) -> Option<Vec<Vec<Row>>> {
    if blocks.is_empty() || blocks.len() > MOST_SPLIT {
        return None;
    }
    let cuts = blocks.len() - 1;
    (0..1usize << cuts)
        .map(|mask| split(blocks, mask))
        .filter(|cols| cols.iter().all(|c| c.len() <= height))
        .map(|cols| {
            let w = cols.iter().map(|c| col_width(c)).sum::<usize>() + GAP * (cols.len() - 1);
            (w, cols)
        })
        .filter(|(w, _)| *w <= width)
        .min_by_key(|(w, _)| *w)
        .map(|(_, cols)| cols)
}

/// The blocks in columns, a new column after block i where bit i of
/// mask is set, a blank row between two blocks of a column.
fn split(blocks: &[Vec<Row>], mask: usize) -> Vec<Vec<Row>> {
    let mut cols: Vec<Vec<Row>> = vec![Vec::new()];
    for (i, b) in blocks.iter().enumerate() {
        let col = cols.last_mut().expect("never empty");
        if !col.is_empty() {
            col.push((String::new(), false));
        }
        col.extend(b.iter().cloned());
        if mask & (1 << i) != 0 {
            cols.push(Vec::new());
        }
    }
    cols
}

fn col_width(col: &[Row]) -> usize {
    col.iter()
        .map(|(t, _)| t.chars().count())
        .max()
        .unwrap_or(0)
}

/// The columns side by side, each padded to its width.
fn join(cols: &[Vec<Row>], widths: &[usize]) -> Vec<Line<'static>> {
    let height = cols.iter().map(Vec::len).max().unwrap_or(0);
    (0..height)
        .map(|y| {
            let mut spans = Vec::new();
            for (i, (col, w)) in cols.iter().zip(widths).enumerate() {
                if i > 0 {
                    spans.push(Span::from(" ".repeat(GAP)));
                }
                let (text, title) = col.get(y).cloned().unwrap_or_default();
                let padded = format!("{text:<w$}");
                spans.push(if title {
                    Span::from(padded).bold()
                } else {
                    Span::from(padded)
                });
            }
            Line::from(spans)
        })
        .collect()
}

#[cfg(test)]
#[path = "help_test.rs"]
mod tests;
