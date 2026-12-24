//! The parser's events as styled lines at a width: blocks separated by a
//! blank line, list items and quotes indented under their marker or
//! bar, code blocks kept as written.

use pulldown_cmark::{Alignment, Event, HeadingLevel, Tag, TagEnd};
use ratatui::style::{Color, Modifier, Style};
use ratatui::text::{Line, Span};

use super::table::{self, Row};
use super::wrap::{Piece, text_width, wrap};
use crate::text::printable;

/// Before each line of a quote.
pub const QUOTE_BAR: &str = "│ ";
/// Before each line of a code block.
pub const CODE_INDENT: &str = "  ";
/// The columns a tab of a code block takes.
pub const TAB_WIDTH: usize = 4;
/// A list item's bullet, by the depth of its list.
pub const BULLETS: [&str; 3] = ["• ", "◦ ", "▪ "];
/// After a task item's bullet, done or not.
pub const TASK_DONE: &str = "[x] ";
pub const TASK_OPEN: &str = "[ ] ";
const RULE: char = '─';

/// Inline code and code blocks.
pub fn code_style() -> Style {
    Style::new().fg(Color::Yellow)
}

/// A link's text.
pub fn link_style() -> Style {
    Style::new()
        .fg(Color::Blue)
        .add_modifier(Modifier::UNDERLINED)
}

fn heading_style(level: HeadingLevel) -> Style {
    let bold = Style::new().add_modifier(Modifier::BOLD);
    match level {
        HeadingLevel::H1 => bold.add_modifier(Modifier::UNDERLINED),
        HeadingLevel::H2 => bold,
        _ => bold.add_modifier(Modifier::ITALIC),
    }
}

fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

/// events as lines width columns wide.
pub fn render(
    events: impl IntoIterator<Item = Event<'static>>,
    width: usize,
) -> Vec<Line<'static>> {
    let mut r = Renderer::new(width);
    for e in events {
        r.event(e);
    }
    r.finish()
}

/// A block lines are indented in.
#[derive(Debug)]
enum Block {
    Quote,
    /// A list: the number of its next item, None for a bulleted one.
    List(Option<u64>),
    /// A list item: its marker, shown on its first line only.
    Item {
        marker: String,
        first: bool,
    },
}

/// A table being read.
#[derive(Debug, Default)]
struct TableState {
    aligns: Vec<Alignment>,
    rows: Vec<Row>,
    row: Row,
    head: bool,
    /// Tables open inside this one: their structure is dropped, their
    /// text joins the cell.
    nested: usize,
}

struct Renderer {
    width: usize,
    out: Vec<Line<'static>>,
    blocks: Vec<Block>,
    inline: Vec<Piece>,
    styles: Vec<Style>,
    code: Option<String>,
    table: Option<TableState>,
    /// A blank line goes before the next block.
    gap: bool,
}

impl Renderer {
    fn new(width: usize) -> Self {
        Self {
            width: width.max(1),
            out: Vec::new(),
            blocks: Vec::new(),
            inline: Vec::new(),
            styles: Vec::new(),
            code: None,
            table: None,
            gap: false,
        }
    }

    fn event(&mut self, e: Event<'static>) {
        match e {
            Event::Start(tag) => self.start(&tag),
            Event::End(tag) => self.end(tag),
            Event::Text(s) => match self.code.as_mut() {
                Some(code) => code.push_str(&printable(&s)),
                None => self.text(&s, self.style()),
            },
            Event::Code(s) => self.text(&s, self.style().patch(code_style())),
            Event::InlineMath(s) | Event::DisplayMath(s) => self.text(&s, self.style()),
            Event::FootnoteReference(s) => self.text(&format!("[{s}]"), self.style()),
            Event::SoftBreak => self.text(" ", self.style()),
            Event::HardBreak => self.inline.push(Piece::Break),
            Event::Rule => self.rule(),
            Event::TaskListMarker(done) => self.task_marker(done),
            Event::Html(_) | Event::InlineHtml(_) => {}
        }
    }

    fn style(&self) -> Style {
        self.styles
            .iter()
            .fold(Style::new(), |acc, s| acc.patch(*s))
    }

    fn text(&mut self, s: &str, style: Style) {
        self.inline.push(Piece::Text(printable(s), style));
    }

    fn start(&mut self, tag: &Tag<'static>) {
        if self.table_tag(tag) {
            return;
        }
        match tag {
            Tag::Heading { level, .. } => {
                self.flush();
                self.styles.push(heading_style(*level));
            }
            Tag::BlockQuote(_) => {
                self.flush();
                self.block_gap();
                self.blocks.push(Block::Quote);
            }
            Tag::CodeBlock(_) => {
                self.flush();
                self.code = Some(String::new());
            }
            Tag::List(start) => {
                self.flush();
                // A list in an item follows the item's text at once.
                if matches!(self.blocks.last(), Some(Block::Item { .. })) {
                    self.gap = false;
                } else {
                    self.block_gap();
                }
                self.blocks.push(Block::List(*start));
            }
            Tag::Item => self.start_item(),
            Tag::Emphasis | Tag::Image { .. } => {
                self.styles
                    .push(Style::new().add_modifier(Modifier::ITALIC));
            }
            Tag::Strong => self.styles.push(Style::new().add_modifier(Modifier::BOLD)),
            Tag::Strikethrough => self
                .styles
                .push(Style::new().add_modifier(Modifier::CROSSED_OUT)),
            Tag::Link { .. } => self.styles.push(link_style()),
            Tag::Superscript | Tag::Subscript => self.styles.push(Style::new()),
            _ => self.flush(),
        }
    }

    fn end(&mut self, tag: TagEnd) {
        if self.table_end(tag) {
            return;
        }
        match tag {
            TagEnd::Heading(_) => {
                self.flush();
                self.styles.pop();
            }
            TagEnd::BlockQuote(_) | TagEnd::List(_) => {
                self.flush();
                self.blocks.pop();
                self.gap = true;
            }
            TagEnd::Item => {
                self.flush();
                self.blocks.pop();
            }
            TagEnd::CodeBlock => self.code_block(),
            TagEnd::Emphasis
            | TagEnd::Strong
            | TagEnd::Strikethrough
            | TagEnd::Link
            | TagEnd::Image
            | TagEnd::Superscript
            | TagEnd::Subscript => {
                self.styles.pop();
            }
            _ => self.flush(),
        }
    }

    fn start_item(&mut self) {
        self.flush();
        let depth = self
            .blocks
            .iter()
            .filter(|b| matches!(b, Block::List(_)))
            .count();
        let marker = match self.blocks.last_mut() {
            Some(Block::List(Some(n))) => {
                let m = format!("{n}. ");
                *n += 1;
                m
            }
            _ => BULLETS[depth.saturating_sub(1) % BULLETS.len()].to_string(),
        };
        self.blocks.push(Block::Item {
            marker,
            first: true,
        });
        self.gap = false;
    }

    fn task_marker(&mut self, done: bool) {
        if let Some(Block::Item {
            marker,
            first: true,
        }) = self.blocks.last_mut()
        {
            marker.push_str(if done { TASK_DONE } else { TASK_OPEN });
        }
    }

    /// Handles a table's start tags; false for any other tag.
    fn table_tag(&mut self, tag: &Tag<'static>) -> bool {
        match (tag, self.table.as_mut()) {
            (Tag::Table(aligns), None) => {
                self.flush();
                self.table = Some(TableState {
                    aligns: aligns.clone(),
                    ..TableState::default()
                });
            }
            (Tag::Table(_), Some(t)) => t.nested += 1,
            (Tag::TableHead | Tag::TableRow | Tag::TableCell, Some(t)) if t.nested > 0 => {}
            (Tag::TableHead, Some(t)) => t.head = true,
            (Tag::TableRow, Some(_)) => {}
            (Tag::TableCell, Some(_)) => self.inline.clear(),
            (Tag::TableHead | Tag::TableRow | Tag::TableCell, None) => self.flush(),
            (Tag::Paragraph | Tag::Heading { .. }, Some(_)) => self.text(" ", self.style()),
            _ => return false,
        }
        true
    }

    /// Handles a table's end tags; false for any other tag.
    fn table_end(&mut self, tag: TagEnd) -> bool {
        let Some(t) = self.table.as_mut() else {
            let cell = matches!(
                tag,
                TagEnd::TableHead | TagEnd::TableRow | TagEnd::TableCell
            );
            if cell {
                self.flush();
            }
            return cell;
        };
        match tag {
            TagEnd::Table if t.nested > 0 => t.nested -= 1,
            TagEnd::TableHead | TagEnd::TableRow | TagEnd::TableCell if t.nested > 0 => {}
            TagEnd::TableCell => t.row.cells.push(std::mem::take(&mut self.inline)),
            TagEnd::TableRow | TagEnd::TableHead => {
                let head = t.head;
                if tag == TagEnd::TableHead {
                    t.head = false;
                }
                if !t.row.cells.is_empty() {
                    let mut row = std::mem::take(&mut t.row);
                    row.head = head;
                    t.rows.push(row);
                }
            }
            TagEnd::Table => self.table_lines(),
            TagEnd::Paragraph | TagEnd::Heading(_) => self.text(" ", self.style()),
            _ => return false,
        }
        true
    }

    fn table_lines(&mut self) {
        let Some(mut t) = self.table.take() else {
            return;
        };
        self.inline.clear();
        if !t.row.cells.is_empty() {
            t.rows.push(std::mem::take(&mut t.row));
        }
        let lines = table::lines(&t.rows, &t.aligns, self.room());
        if lines.is_empty() {
            return;
        }
        self.block_gap();
        for l in lines {
            self.emit(l);
        }
        self.gap = true;
    }

    fn rule(&mut self) {
        self.flush();
        self.block_gap();
        let rule = RULE.to_string().repeat(self.room());
        self.emit(vec![Span::styled(rule, dim())]);
        self.gap = true;
    }

    fn code_block(&mut self) {
        let Some(code) = self.code.take() else {
            return;
        };
        self.block_gap();
        let code = code.strip_suffix('\n').unwrap_or(&code);
        for line in code.split('\n') {
            let line = expand_tabs(line.strip_suffix('\r').unwrap_or(line));
            self.emit(vec![Span::styled(
                format!("{CODE_INDENT}{line}"),
                code_style(),
            )]);
        }
        self.gap = true;
    }

    /// Wraps the inline text read into lines, unless it is only
    /// whitespace or a table cell is being read.
    fn flush(&mut self) {
        if self.table.is_some() {
            return;
        }
        let pieces = std::mem::take(&mut self.inline);
        let blank = pieces.iter().all(|p| match p {
            Piece::Text(t, _) => t.trim().is_empty(),
            Piece::Break => true,
        });
        if blank {
            return;
        }
        self.block_gap();
        for l in wrap(&pieces, self.room()) {
            self.emit(l);
        }
        self.gap = true;
    }

    /// The blank line before a block, after the one before it.
    fn block_gap(&mut self) {
        if self.gap && !self.out.is_empty() {
            let bars: String = self
                .prefix(false)
                .iter()
                .map(|s| s.content.as_ref())
                .collect();
            let style = if bars.trim().is_empty() {
                Style::new()
            } else {
                dim()
            };
            self.out
                .push(Line::styled(bars.trim_end().to_string(), style));
        }
        self.gap = false;
    }

    /// The columns left for text after the blocks' indent.
    fn room(&self) -> usize {
        let used: usize = self
            .prefix(false)
            .iter()
            .map(|s| text_width(&s.content))
            .sum();
        self.width.saturating_sub(used).max(1)
    }

    /// The indent of the blocks open, the items' markers when markers
    /// is true and they start their first line.
    fn prefix(&self, markers: bool) -> Vec<Span<'static>> {
        self.blocks
            .iter()
            .filter_map(|b| match b {
                Block::Quote => Some(Span::styled(QUOTE_BAR, dim())),
                Block::List(_) => None,
                Block::Item { marker, first } if markers && *first => {
                    Some(Span::raw(marker.clone()))
                }
                Block::Item { marker, .. } => Some(Span::raw(" ".repeat(text_width(marker)))),
            })
            .collect()
    }

    fn emit(&mut self, spans: Vec<Span<'static>>) {
        let mut line = self.prefix(true);
        line.extend(spans);
        self.out.push(Line::from(line));
        for b in &mut self.blocks {
            if let Block::Item { first, .. } = b {
                *first = false;
            }
        }
    }

    fn finish(mut self) -> Vec<Line<'static>> {
        self.table_lines();
        self.code_block();
        self.flush();
        self.out
    }
}

/// line with each tab as the spaces to the next `TAB_WIDTH` stop.
fn expand_tabs(line: &str) -> String {
    let mut out = String::with_capacity(line.len());
    let mut col = 0;
    for c in line.chars() {
        if c == '\t' {
            let n = TAB_WIDTH - col % TAB_WIDTH;
            out.push_str(&" ".repeat(n));
            col += n;
        } else {
            out.push(c);
            col += unicode_width::UnicodeWidthChar::width(c).unwrap_or(0);
        }
    }
    out
}

#[cfg(test)]
#[path = "render_test.rs"]
mod tests;
