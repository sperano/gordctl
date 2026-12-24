//! A multi-line text input: the reply box's, and any form's that needs
//! one. The cursor moves and edits by grapheme cluster (a letter and its
//! combining accents, a flag, an emoji sequence are one step), and its
//! column counts terminal cells, so wide characters line up.

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// The cells a tab takes: it is drawn as one space.
const TAB_CELLS: usize = 1;

/// The text and its cursor.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct TextInput {
    text: String,
    /// The cursor's byte offset into text, always on a grapheme boundary.
    cursor: usize,
    /// The column Up and Down aim for, kept across a run of them so a
    /// short line passed over does not pull the cursor left for good.
    goal: Option<usize>,
}

/// The text cut into rows of a width, and where the cursor is in them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wrapped {
    pub rows: Vec<String>,
    /// The cursor's row and its column in cells.
    pub cursor: (usize, usize),
}

impl TextInput {
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Replaces the text (cleaned as a paste is), the cursor at its end.
    pub fn set_text(&mut self, text: &str) {
        self.text = clean(text);
        self.cursor = self.text.len();
        self.goal = None;
    }

    /// Inserts text at the cursor, which moves past it. Line ends of any
    /// kind become newlines and a tab is kept; other control characters
    /// are dropped, so an escape sequence pasted does not reach the
    /// terminal.
    pub fn insert(&mut self, text: &str) {
        let text = clean(text);
        self.text.insert_str(self.cursor, &text);
        self.cursor += text.len();
        self.goal = None;
    }

    /// Applies an editing key; false when it is not one (Enter, Tab, Esc
    /// and the owner's other keys).
    pub fn key(&mut self, k: KeyEvent) -> bool {
        let m = k.modifiers;
        let ctrl = m.contains(KeyModifiers::CONTROL);
        let alt = m.contains(KeyModifiers::ALT);
        match k.code {
            KeyCode::Char(c) if types_text(m) => self.insert(c.encode_utf8(&mut [0; 4])),
            KeyCode::Enter if alt || m.contains(KeyModifiers::SHIFT) => self.insert("\n"),
            KeyCode::Char('j') if ctrl => self.insert("\n"),
            KeyCode::Char(c) if ctrl => return self.control_key(c),
            KeyCode::Char(c) if alt => return self.alt_key(c),
            KeyCode::Backspace if ctrl || alt => self.delete_to(self.word_left()),
            KeyCode::Backspace => self.delete_to(self.prev()),
            KeyCode::Delete if ctrl || alt => self.delete_to(self.word_right()),
            KeyCode::Delete => self.delete_to(self.next()),
            KeyCode::Left if ctrl || alt => self.move_to(self.word_left()),
            KeyCode::Right if ctrl || alt => self.move_to(self.word_right()),
            KeyCode::Left => self.move_to(self.prev()),
            KeyCode::Right => self.move_to(self.next()),
            KeyCode::Home if ctrl => self.move_to(0),
            KeyCode::End if ctrl => self.move_to(self.text.len()),
            KeyCode::Home => self.move_to(self.line_start()),
            KeyCode::End => self.move_to(self.line_end()),
            KeyCode::Up => self.vertical(false),
            KeyCode::Down => self.vertical(true),
            _ => return false,
        }
        true
    }

    /// The Ctrl keys of a shell's line editor.
    fn control_key(&mut self, c: char) -> bool {
        match c {
            'a' => self.move_to(self.line_start()),
            'e' => self.move_to(self.line_end()),
            'b' => self.move_to(self.prev()),
            'f' => self.move_to(self.next()),
            'p' => self.vertical(false),
            'n' => self.vertical(true),
            'h' => self.delete_to(self.prev()),
            'd' => self.delete_to(self.next()),
            'w' => self.delete_to(self.word_left()),
            'u' => self.delete_to(self.line_start()),
            'k' => self.delete_to(self.line_end()),
            _ => return false,
        }
        true
    }

    /// The Alt (Meta) word keys of a shell's line editor.
    fn alt_key(&mut self, c: char) -> bool {
        match c {
            'b' => self.move_to(self.word_left()),
            'f' => self.move_to(self.word_right()),
            'd' => self.delete_to(self.word_right()),
            _ => return false,
        }
        true
    }

    fn move_to(&mut self, at: usize) {
        self.cursor = at;
        self.goal = None;
    }

    /// Deletes between the cursor and at, on either side of it.
    fn delete_to(&mut self, at: usize) {
        let (from, to) = (self.cursor.min(at), self.cursor.max(at));
        self.text.replace_range(from..to, "");
        self.cursor = from;
        self.goal = None;
    }

    /// The grapheme boundary before the cursor (0 at the start).
    fn prev(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }

    /// The grapheme boundary after the cursor (the end at the end).
    fn next(&self) -> usize {
        self.text[self.cursor..]
            .graphemes(true)
            .next()
            .map_or(self.cursor, |g| self.cursor + g.len())
    }

    /// The start of the word before the cursor: past the spaces and
    /// punctuation before it, then past the word.
    fn word_left(&self) -> usize {
        let mut at = self.cursor;
        let mut in_word = false;
        for (i, g) in self.text[..self.cursor].grapheme_indices(true).rev() {
            if is_word(g) {
                in_word = true;
            } else if in_word {
                break;
            }
            at = i;
        }
        at
    }

    /// The end of the word after the cursor: past the spaces and
    /// punctuation after it, then past the word.
    fn word_right(&self) -> usize {
        let mut at = self.cursor;
        let mut in_word = false;
        for g in self.text[self.cursor..].graphemes(true) {
            if is_word(g) {
                in_word = true;
            } else if in_word {
                break;
            }
            at += g.len();
        }
        at
    }

    fn line_start(&self) -> usize {
        self.text[..self.cursor].rfind('\n').map_or(0, |i| i + 1)
    }

    fn line_end(&self) -> usize {
        self.text[self.cursor..]
            .find('\n')
            .map_or(self.text.len(), |i| self.cursor + i)
    }

    /// Moves to the line below (or above) at the goal column, or to the
    /// text's end (or start) from its last (or first) line.
    fn vertical(&mut self, down: bool) {
        let start = self.line_start();
        let goal = self
            .goal
            .unwrap_or_else(|| cells(&self.text[start..self.cursor]));
        let line = if down {
            let end = self.line_end();
            (end < self.text.len()).then(|| end + 1)
        } else {
            start
                .checked_sub(1)
                .map(|prev_end| self.text[..prev_end].rfind('\n').map_or(0, |i| i + 1))
        };
        let Some(line) = line else {
            self.move_to(if down { self.text.len() } else { 0 });
            return;
        };
        let end = self.text[line..]
            .find('\n')
            .map_or(self.text.len(), |i| line + i);
        self.cursor = at_column(&self.text, line, end, goal);
        self.goal = Some(goal);
    }

    /// The text cut into rows of width cells (at least one), a grapheme
    /// never split, a tab shown as a space; the cursor past a full row
    /// starts the next.
    pub fn wrap(&self, width: usize) -> Wrapped {
        let width = width.max(1);
        let mut rows = vec![String::new()];
        let mut used = 0;
        let mut cursor = None;
        for (i, g) in self.text.grapheme_indices(true) {
            if g == "\n" {
                if i == self.cursor {
                    cursor = Some((rows.len() - 1, used));
                }
                rows.push(String::new());
                used = 0;
                continue;
            }
            let w = grapheme_cells(g);
            if used + w > width && used > 0 {
                rows.push(String::new());
                used = 0;
            }
            if i == self.cursor {
                cursor = Some((rows.len() - 1, used));
            }
            let row = rows.last_mut().expect("rows start with one");
            row.push_str(if g == "\t" { " " } else { g });
            used += w;
        }
        let (row, col) = cursor.unwrap_or((rows.len() - 1, used));
        let cursor = if col >= width {
            rows.insert(row + 1, String::new());
            (row + 1, 0)
        } else {
            (row, col)
        };
        Wrapped { rows, cursor }
    }
}

/// text with its line ends as newlines and without its other control
/// characters (a tab is kept).
fn clean(text: &str) -> String {
    text.replace("\r\n", "\n")
        .replace('\r', "\n")
        .chars()
        .filter(|c| !c.is_control() || matches!(c, '\n' | '\t'))
        .collect()
}

/// Whether a character typed with modifiers is text: a Ctrl or an Alt
/// chord is not, but both together are AltGr, which types characters
/// ('@' on many layouts).
fn types_text(m: KeyModifiers) -> bool {
    let chord = m & (KeyModifiers::CONTROL | KeyModifiers::ALT);
    chord.is_empty() || chord == KeyModifiers::CONTROL | KeyModifiers::ALT
}

fn is_word(g: &str) -> bool {
    g.chars()
        .next()
        .is_some_and(|c| c.is_alphanumeric() || c == '_')
}

/// The cells a grapheme takes.
fn grapheme_cells(g: &str) -> usize {
    if g == "\t" { TAB_CELLS } else { g.width() }
}

/// The cells a line's text takes.
fn cells(s: &str) -> usize {
    s.graphemes(true).map(grapheme_cells).sum()
}

/// The boundary of text's line start..end nearest goal cells from its
/// start without passing it: a wide character the goal falls inside is
/// stepped before.
fn at_column(text: &str, start: usize, end: usize, goal: usize) -> usize {
    let mut used = 0;
    for (i, g) in text[start..end].grapheme_indices(true) {
        let w = grapheme_cells(g);
        if used + w > goal {
            return start + i;
        }
        used += w;
    }
    end
}

#[cfg(test)]
#[path = "input_test.rs"]
mod tests;
