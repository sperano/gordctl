//! How the output is laid out in the pane and scrolled: each event's
//! rows at the pane's width, and the first row shown, anchored to an
//! event's position so that chunks read or dropped at either end do not
//! move what is shown.

use std::fmt::Write;

use super::{Item, Output};
use crate::text::wrap;

/// The first row shown: row line of the event at pos.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Anchor {
    pub pos: u64,
    pub line: usize,
}

/// The indent of a tool's unfolded input or output.
const DETAIL_INDENT: &str = "  ";

/// The rows of item at width (at least one): its line, then, unfolded,
/// its detail indented; folded, its line says how many lines it hides.
pub fn rows_of(item: &Item, width: usize, unfolded: bool) -> Vec<String> {
    let width = width.max(1);
    let mut text = item.line.text.clone();
    let detail = item.line.detail.as_deref();
    if let Some(d) = detail.filter(|_| !unfolded) {
        let n = d.lines().count();
        let s = if n == 1 { "" } else { "s" };
        let _ = write!(text, " [+{n} line{s}]");
    }
    let mut out = wrap(&text, width);
    if let Some(d) = detail.filter(|_| unfolded) {
        let inner = width.saturating_sub(DETAIL_INDENT.len()).max(1);
        out.extend(
            wrap(d, inner)
                .into_iter()
                .map(|l| format!("{DETAIL_INDENT}{l}")),
        );
    }
    if out.is_empty() {
        out.push(String::new());
    }
    out
}

impl Output {
    /// The rows of the shown event at index i at the pane's width.
    fn rows(&self, i: usize) -> Vec<String> {
        self.item(i)
            .map_or_else(Vec::new, |it| rows_of(it, self.width.get(), self.unfolded))
    }

    fn row_count(&self, i: usize) -> usize {
        self.rows(i).len().max(1)
    }

    /// The index of the event the first row shown is of: the end while
    /// following, the anchor's event, else the first.
    pub fn anchor_index(&self) -> usize {
        if self.follow {
            return self.len();
        }
        self.top.and_then(|a| self.index_of(a.pos)).unwrap_or(0)
    }

    /// The anchor as an index and a row, the anchor's event gone falling
    /// back to the first row.
    fn anchor(&self) -> (usize, usize) {
        match self.top.and_then(|a| Some((self.index_of(a.pos)?, a.line))) {
            Some((i, line)) => (i, line.min(self.row_count(i) - 1)),
            None => (0, 0),
        }
    }

    /// The anchor that shows the last rows: the end of the output at the
    /// pane's bottom; None when it holds nothing.
    fn bottom_anchor(&self) -> Option<(usize, usize)> {
        let height = self.height.get().max(1);
        let mut rows = 0;
        for i in (0..self.len()).rev() {
            rows += self.row_count(i);
            if rows >= height {
                return Some((i, rows - height));
            }
        }
        (self.len() > 0).then_some((0, 0))
    }

    fn set_anchor(&mut self, (i, line): (usize, usize)) {
        self.top = self.item(i).map(|it| Anchor { pos: it.pos, line });
    }

    /// The rows shown, with the index of the event each is of: from the
    /// anchor, or the last rows while following or when fewer rows than
    /// the pane's are left below the anchor.
    pub fn visible(&self) -> Vec<(usize, String)> {
        let height = self.height.get().max(1);
        let start = if self.follow {
            self.bottom_anchor()
        } else {
            Some(self.anchor())
        };
        let Some((i, line)) = start else {
            return Vec::new();
        };
        let out = self.rows_from(i, line, height);
        if out.len() < height
            && !self.follow
            && let Some((bi, bl)) = self.bottom_anchor()
            && (bi, bl) < (i, line)
        {
            return self.rows_from(bi, bl, height);
        }
        out
    }

    fn rows_from(&self, mut i: usize, mut line: usize, height: usize) -> Vec<(usize, String)> {
        let mut out = Vec::with_capacity(height);
        while out.len() < height && i < self.len() {
            out.extend(self.rows(i).into_iter().skip(line).map(|r| (i, r)));
            i += 1;
            line = 0;
        }
        out.truncate(height);
        out
    }

    /// Scrolls up n rows: following stops there.
    pub fn scroll_up(&mut self, mut n: usize) {
        let (mut i, mut line) = if self.follow {
            match self.bottom_anchor() {
                Some(a) => a,
                None => return,
            }
        } else {
            self.anchor()
        };
        self.follow = false;
        while n > 0 {
            if line > 0 {
                let d = line.min(n);
                line -= d;
                n -= d;
            } else if i > 0 {
                i -= 1;
                line = self.row_count(i) - 1;
                n -= 1;
            } else {
                break;
            }
        }
        self.set_anchor((i, line));
    }

    /// Scrolls down n rows, no further than the last rows at the pane's
    /// bottom; following stays as it is.
    pub fn scroll_down(&mut self, mut n: usize) {
        if self.follow {
            return;
        }
        let (mut i, mut line) = self.anchor();
        while n > 0 && i < self.len() {
            let rows = self.row_count(i);
            if line + 1 < rows {
                let d = (rows - 1 - line).min(n);
                line += d;
                n -= d;
            } else if i + 1 < self.len() {
                i += 1;
                line = 0;
                n -= 1;
            } else {
                break;
            }
        }
        if let Some(bottom) = self.bottom_anchor()
            && bottom < (i, line)
        {
            (i, line) = bottom;
        }
        self.set_anchor((i, line));
    }

    /// Shows the event at pos at the top, following stopped.
    pub fn show_pos(&mut self, pos: u64) {
        self.follow = false;
        self.top = Some(Anchor { pos, line: 0 });
    }

    /// Folds or unfolds every tool call and result, the anchor kept on
    /// its event's first row.
    pub fn toggle_fold(&mut self) {
        self.unfolded = !self.unfolded;
        if let Some(a) = self.top.as_mut() {
            a.line = 0;
        }
    }
}

#[cfg(test)]
#[path = "view_test.rs"]
mod tests;
