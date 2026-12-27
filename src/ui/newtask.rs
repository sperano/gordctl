//! The new task form and the quick-add line, drawn over the screen: the
//! form's fields with the focused one marked, the line with Gordon's
//! reading under it, and where the task is once saved.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Clear, Paragraph};

use super::overlay::{BORDERS, centred, to_u16};
use crate::api::newtask::QuickAdd;
use crate::app::input::TextInput;
use crate::app::keymap;
use crate::app::newtask::{Entry, Field, Form, NewTask, Quick, Stage};
use crate::text::clip_to;

/// The widest the form and the line grow.
const WIDTH: u16 = 76;
/// The columns of a field's label, its marker included.
const LABEL: usize = 16;
/// The rows of the description shown, around its cursor.
pub const DESCRIPTION_ROWS: usize = 3;
/// What marks the focused field.
const FOCUS: &str = "› ";
/// The quick-add line's prompt.
const PROMPT: &str = "› ";
/// What the quick-add line takes, shown while it is blank.
const SYNTAX: &str = "Tokens: +project @agent *ask *do *local *manual-steps *auto-merge \
     *no-auto-merge !effort #12 #parent:12 #blocked:12 cores:<choice> mem:<choice>";

/// Draws the entry of nt over area.
pub fn draw(frame: &mut Frame, area: Rect, nt: &NewTask) {
    let inner = usize::from(WIDTH - BORDERS);
    let (title, section, mut lines, cursor) = match &nt.entry {
        Entry::Form(f) => {
            let (lines, cursor) = form_lines(f, inner, nt.stage == Stage::Editing);
            (" New task ", &keymap::FORM, lines, cursor)
        }
        Entry::Quick(q) => {
            let (lines, cursor) = quick_lines(q, inner, nt.stage == Stage::Editing);
            (" Quick add ", &keymap::QUICK_ADD, lines, cursor)
        }
    };
    lines.push(state_line(nt, inner));
    let keys = format!(" {} ", keymap::hints(&[section]));
    let rect = centred(area, WIDTH, to_u16(lines.len()) + BORDERS);
    let block = Block::bordered()
        .title(format!("{title}{}", stage_label(nt.stage)))
        .title_bottom(keys)
        .border_style(Style::new().cyan());
    frame.render_widget(Clear, rect);
    frame.render_widget(Paragraph::new(lines).block(block), rect);
    if let Some((x, y)) = cursor {
        let (x, y) = (to_u16(x), to_u16(y));
        if y < rect.height.saturating_sub(BORDERS) {
            frame.set_cursor_position((rect.x + 1 + x, rect.y + 1 + y));
        }
    }
}

/// The title's addition naming where a saved task is.
fn stage_label(stage: Stage) -> &'static str {
    match stage {
        Stage::Editing => "",
        Stage::Sending => "· saving… ",
        Stage::Waiting { .. } => "· waiting for Gordon… ",
        Stage::Finding => "· created, opening it… ",
    }
}

/// The last line: why the last save failed, else what Esc does once
/// sent.
fn state_line(nt: &NewTask, width: usize) -> Line<'static> {
    if let Some(p) = &nt.problem {
        return Line::from(clip_to(&format!("✗ {p}"), width)).red().bold();
    }
    match nt.stage {
        Stage::Editing => Line::default(),
        _ => Line::from("Esc leaves it to Gordon: it shows on the board once created.").dim(),
    }
}

/// The form's lines and, while it is edited, where the cursor is in
/// them.
fn form_lines(
    f: &Form,
    width: usize,
    editing: bool,
) -> (Vec<Line<'static>>, Option<(usize, usize)>) {
    let value_width = width.saturating_sub(LABEL).max(1);
    let mut lines = Vec::new();
    let mut cursor = None;
    for field in f.fields() {
        let focused = f.focus == field;
        let label = format!(
            "{}{:<w$}",
            if focused { FOCUS } else { "  " },
            field.label(),
            w = LABEL - FOCUS.chars().count()
        );
        let label = Span::styled(label, label_style(focused));
        if field.is_text() {
            let input = if field == Field::Title {
                &f.title
            } else {
                &f.description
            };
            let rows = if field == Field::Title {
                1
            } else {
                DESCRIPTION_ROWS
            };
            // A text row starts with a space after its label.
            let text_width = value_width.saturating_sub(1).max(1);
            let (shown, at) = text_rows(input, text_width, rows);
            if focused && editing {
                cursor = Some((LABEL + 1 + at.1, lines.len() + at.0));
            }
            for (i, row) in shown.into_iter().enumerate() {
                let head = if i == 0 {
                    label.clone()
                } else {
                    Span::from(" ".repeat(LABEL))
                };
                lines.push(Line::from(vec![head, Span::from(format!(" {row}"))]));
            }
        } else {
            let value = clip_to(&f.shown(field), value_width.saturating_sub(2));
            let value = if focused {
                Span::styled(
                    format!("‹{value}›"),
                    Style::new().add_modifier(Modifier::REVERSED),
                )
            } else {
                Span::from(format!(" {value}"))
            };
            lines.push(Line::from(vec![label, value]));
        }
    }
    (lines, cursor)
}

fn label_style(focused: bool) -> Style {
    if focused {
        Style::new().cyan().bold()
    } else {
        Style::new().dim()
    }
}

/// rows rows of input wrapped at width, around its cursor (blank rows
/// past its text), and the cursor's row and column in them.
pub(super) fn text_rows(
    input: &TextInput,
    width: usize,
    rows: usize,
) -> (Vec<String>, (usize, usize)) {
    let wrapped = input.wrap(width);
    let (row, col) = wrapped.cursor;
    let first = (row + 1).saturating_sub(rows);
    let mut shown: Vec<String> = wrapped.rows.into_iter().skip(first).take(rows).collect();
    shown.resize(rows, String::new());
    (shown, (row - first, col))
}

/// The line, Gordon's reading of it, and the cursor while it is edited.
fn quick_lines(
    q: &Quick,
    width: usize,
    editing: bool,
) -> (Vec<Line<'static>>, Option<(usize, usize)>) {
    let prompt = PROMPT.chars().count();
    let (shown, (_, col)) = text_rows(&q.line, width.saturating_sub(prompt).max(1), 1);
    let row = shown.into_iter().next().unwrap_or_default();
    let mut lines = vec![
        Line::from(vec![Span::from(PROMPT).cyan().bold(), Span::from(row)]),
        Line::default(),
    ];
    lines.extend(reading_lines(q, width));
    (lines, editing.then_some((prompt + col, 0)))
}

/// What the line reads as: its project, title and fields, and every
/// problem; the syntax while it is blank.
fn reading_lines(q: &Quick, width: usize) -> Vec<Line<'static>> {
    let clip = |s: &str| clip_to(s, width);
    if q.is_blank() {
        return vec![Line::from(clip(SYNTAX)).dim()];
    }
    if q.too_long() {
        let text = format!(
            "✗ The line is longer than {} bytes.",
            crate::api::newtask::MAX_LINE_BYTES
        );
        return vec![Line::from(clip(&text)).red()];
    }
    if let Some(e) = &q.error {
        return vec![Line::from(clip(&format!("✗ cannot read the line: {e}"))).red()];
    }
    match q.reading() {
        None => vec![Line::from("reading…").dim()],
        Some(p) => parsed_lines(p, width),
    }
}

/// The lines of a reading.
fn parsed_lines(p: &QuickAdd, width: usize) -> Vec<Line<'static>> {
    let clip = |s: &str| clip_to(s, width);
    let mut out = vec![match &p.project {
        Some(project) => Line::from(clip(&format!("Creates in {project}"))).bold(),
        None => Line::from("No project yet: add +project to the line.").red(),
    }];
    out.push(Line::from(clip(&format!("Title: {}", p.title))));
    out.push(Line::from(clip(&fields_text(p))).dim());
    for r in &p.relations {
        let kind = r.kind.to_ascii_lowercase().replace('_', " ");
        out.push(Line::from(clip(&format!("{kind} #{} {}", r.task, r.title))).dim());
    }
    for c in &p.chips {
        if let Some(e) = &c.error {
            out.push(Line::from(clip(&format!("✗ {}: {e}", c.text))).red());
        }
    }
    for problem in &p.problems {
        out.push(Line::from(clip(&format!("✗ {problem}"))).red());
    }
    out
}

/// The fields a reading sets, the project's defaults filled in.
fn fields_text(p: &QuickAdd) -> String {
    let mut parts = vec![
        format!("agent {}", p.agent.as_deref().unwrap_or("none")),
        format!(
            "mode {}",
            p.mode.as_deref().unwrap_or("none").to_ascii_lowercase()
        ),
        format!(
            "effort {}",
            p.effort.as_deref().unwrap_or("the agent's own")
        ),
    ];
    if let Some(c) = &p.cores {
        parts.push(format!("cores {c}"));
    }
    if let Some(m) = &p.memory {
        parts.push(format!("memory {m}"));
    }
    for (on, name) in [(p.local, "local"), (p.manual_steps, "manual steps")] {
        if on {
            parts.push(name.into());
        }
    }
    parts.push(format!(
        "auto merge {}",
        if p.auto_merge { "on" } else { "off" }
    ));
    parts.join(" · ")
}

#[cfg(test)]
#[path = "newtask_test.rs"]
mod tests;
