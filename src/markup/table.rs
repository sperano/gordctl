//! A table as lines: columns at their natural width when the table fits,
//! else narrowed (the widest first) with their cells wrapped, or, when
//! not even one column each fits, each row's cells stacked.

use pulldown_cmark::Alignment;
use ratatui::style::{Modifier, Style};
use ratatui::text::Span;

use super::wrap::{Piece, natural_width, text_width, wrap};

/// Between two columns.
pub const SEPARATOR: &str = " │ ";
/// Under the header, where a separator crosses it.
const RULE_CROSS: &str = "─┼─";
const RULE: char = '─';

/// A row of cells; a header row is drawn bold, with a rule under the last.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Row {
    pub head: bool,
    pub cells: Vec<Vec<Piece>>,
}

/// The lines of rows in width columns, cells aligned as aligns says (left
/// past its end).
pub fn lines(rows: &[Row], aligns: &[Alignment], width: usize) -> Vec<Vec<Span<'static>>> {
    let columns = rows.iter().map(|r| r.cells.len()).max().unwrap_or(0);
    if columns == 0 {
        return Vec::new();
    }
    let natural: Vec<usize> = (0..columns)
        .map(|c| {
            rows.iter()
                .filter_map(|r| r.cells.get(c))
                .map(|cell| natural_width(cell))
                .max()
                .unwrap_or(0)
                .max(1)
        })
        .collect();
    let budget = width.saturating_sub(text_width(SEPARATOR) * (columns - 1));
    if budget < columns {
        return stacked(rows, width);
    }
    let widths = fit(&natural, budget);
    let last_head = rows.iter().rposition(|r| r.head);
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        out.extend(row_lines(row, &widths, aligns));
        if Some(i) == last_head {
            out.push(rule(&widths));
        }
    }
    out
}

/// Column widths within budget: natural ones when they fit, else each
/// column, the narrowest first, takes its natural width or its even
/// share of what is left, whichever is less (at least one column).
pub fn fit(natural: &[usize], budget: usize) -> Vec<usize> {
    if natural.iter().sum::<usize>() <= budget {
        return natural.to_vec();
    }
    let mut order: Vec<usize> = (0..natural.len()).collect();
    order.sort_by_key(|&c| natural[c]);
    let mut widths = vec![0; natural.len()];
    let mut left = budget;
    for (done, &c) in order.iter().enumerate() {
        let share = left / (natural.len() - done);
        widths[c] = natural[c].min(share).max(1);
        left = left.saturating_sub(widths[c]);
    }
    widths
}

/// rows with their cells one under the other, each wrapped at width, a
/// rule between two rows: a table too wide to be drawn as one.
fn stacked(rows: &[Row], width: usize) -> Vec<Vec<Span<'static>>> {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    let mut out = Vec::new();
    for (i, row) in rows.iter().enumerate() {
        if i > 0 {
            out.push(rule(&[width.max(1)]));
        }
        for cell in &row.cells {
            for line in wrap(cell, width) {
                out.push(if row.head {
                    line.into_iter().map(|s| s.patch_style(bold)).collect()
                } else {
                    line
                });
            }
        }
    }
    out
}

fn row_lines(row: &Row, widths: &[usize], aligns: &[Alignment]) -> Vec<Vec<Span<'static>>> {
    let cells: Vec<Vec<Vec<Span<'static>>>> = widths
        .iter()
        .enumerate()
        .map(|(c, &w)| row.cells.get(c).map_or_else(Vec::new, |cell| wrap(cell, w)))
        .collect();
    let height = cells.iter().map(Vec::len).max().unwrap_or(0).max(1);
    let bold = Style::new().add_modifier(Modifier::BOLD);
    (0..height)
        .map(|i| {
            let mut line = Vec::new();
            for (c, &w) in widths.iter().enumerate() {
                if c > 0 {
                    line.push(Span::styled(SEPARATOR, separator_style()));
                }
                let mut spans = cells[c].get(i).cloned().unwrap_or_default();
                if row.head {
                    spans = spans.into_iter().map(|s| s.patch_style(bold)).collect();
                }
                let align = aligns.get(c).copied().unwrap_or(Alignment::None);
                line.extend(pad(spans, w, align));
            }
            line
        })
        .collect()
}

/// spans padded with spaces to width columns, as align places them.
fn pad(spans: Vec<Span<'static>>, width: usize, align: Alignment) -> Vec<Span<'static>> {
    let used: usize = spans.iter().map(|s| text_width(&s.content)).sum();
    let free = width.saturating_sub(used);
    let (before, after) = match align {
        Alignment::Right => (free, 0),
        Alignment::Center => (free / 2, free - free / 2),
        Alignment::Left | Alignment::None => (0, free),
    };
    let mut out = Vec::with_capacity(spans.len() + 2);
    if before > 0 {
        out.push(Span::raw(" ".repeat(before)));
    }
    out.extend(spans);
    if after > 0 {
        out.push(Span::raw(" ".repeat(after)));
    }
    out
}

fn rule(widths: &[usize]) -> Vec<Span<'static>> {
    let text = widths
        .iter()
        .map(|&w| RULE.to_string().repeat(w))
        .collect::<Vec<_>>()
        .join(RULE_CROSS);
    vec![Span::styled(text, separator_style())]
}

fn separator_style() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

#[cfg(test)]
#[path = "table_test.rs"]
mod tests;
