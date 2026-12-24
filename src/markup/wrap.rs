//! Styled text wrapped at a width: words break at whitespace, a word
//! wider than the line at its characters.

use ratatui::style::Style;
use ratatui::text::Span;
use unicode_width::UnicodeWidthChar;

/// A piece of a block's text: styled text, or a line break.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Text(String, Style),
    Break,
}

/// A wrapped line: its text runs by style.
pub type Runs = Vec<(String, Style)>;

/// pieces wrapped at width columns (at least one): one line per row,
/// whitespace between words kept as one space and dropped at a wrap.
pub fn wrap(pieces: &[Piece], width: usize) -> Vec<Vec<Span<'static>>> {
    wrap_runs(pieces, width)
        .into_iter()
        .map(|l| l.into_iter().map(|(t, s)| Span::styled(t, s)).collect())
        .collect()
}

/// The widest line of pieces when only its breaks end lines.
pub fn natural_width(pieces: &[Piece]) -> usize {
    wrap_runs(pieces, usize::MAX)
        .iter()
        .map(|l| l.iter().map(|(t, _)| text_width(t)).sum())
        .max()
        .unwrap_or(0)
}

/// The columns text takes.
pub fn text_width(text: &str) -> usize {
    text.chars().map(char_width).sum()
}

fn char_width(c: char) -> usize {
    c.width().unwrap_or(0)
}

/// Whitespace a line may wrap at; a no-break space is not.
fn breaks_at(c: char) -> bool {
    c.is_whitespace() && c != '\u{a0}'
}

fn wrap_runs(pieces: &[Piece], width: usize) -> Vec<Runs> {
    let mut w = Wrapper::new(width.max(1));
    for p in pieces {
        match p {
            Piece::Text(text, style) => text.chars().for_each(|c| w.char(c, *style)),
            Piece::Break => w.line_break(),
        }
    }
    w.finish()
}

struct Wrapper {
    width: usize,
    lines: Vec<Runs>,
    line: Runs,
    line_width: usize,
    word: Vec<(char, Style)>,
    word_width: usize,
    /// Whitespace seen since the last word, with its style.
    space: Option<Style>,
}

impl Wrapper {
    fn new(width: usize) -> Self {
        Self {
            width,
            lines: Vec::new(),
            line: Vec::new(),
            line_width: 0,
            word: Vec::new(),
            word_width: 0,
            space: None,
        }
    }

    fn char(&mut self, c: char, style: Style) {
        if breaks_at(c) {
            self.end_word();
            self.space = Some(style);
        } else {
            self.word.push((c, style));
            self.word_width += char_width(c);
        }
    }

    fn line_break(&mut self) {
        self.end_word();
        self.new_line();
    }

    /// Places the word read: after a space on this line when it fits,
    /// else on the next, cut at its characters when no line holds it.
    fn end_word(&mut self) {
        if self.word.is_empty() {
            return;
        }
        let space = self.space.take().filter(|_| self.line_width > 0);
        let gap = usize::from(space.is_some());
        // A wide character alone on a narrow line leaves it past the width.
        let room = self.width.saturating_sub(self.line_width);
        if self.line_width > 0 && gap + self.word_width > room {
            self.new_line();
        } else if let Some(style) = space {
            push(&mut self.line, ' ', style);
            self.line_width += 1;
        }
        for (c, style) in std::mem::take(&mut self.word) {
            let w = char_width(c);
            if self.line_width > 0 && self.line_width + w > self.width {
                self.new_line();
            }
            push(&mut self.line, c, style);
            self.line_width += w;
        }
        self.word_width = 0;
    }

    fn new_line(&mut self) {
        self.lines.push(std::mem::take(&mut self.line));
        self.line_width = 0;
        self.space = None;
    }

    fn finish(mut self) -> Vec<Runs> {
        self.end_word();
        if !self.line.is_empty() {
            self.new_line();
        }
        self.lines
    }
}

/// Adds c to line, in its last run when that has the same style.
fn push(line: &mut Runs, c: char, style: Style) {
    match line.last_mut() {
        Some((text, s)) if *s == style => text.push(c),
        _ => line.push((c.to_string(), style)),
    }
}

#[cfg(test)]
#[path = "wrap_test.rs"]
mod tests;
