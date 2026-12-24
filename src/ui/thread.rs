//! The task thread and the run pane as wrapped lines.

use std::rc::Rc;

use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};

use super::cache::Cache;
use crate::api::model::TranscriptEntry;
use crate::app::thread::{RunPane, TaskView};
use crate::markup::{self, Format};
use crate::runevent::Kind;
use crate::text::{short_time, wrap};

/// Before each line of a body, under its header.
const BODY_INDENT: &str = "  ";

/// Lines in blocks: a pane's lines without copying them all on each frame.
pub type Blocks = Vec<Rc<[Line<'static>]>>;

/// The thread of t at width, in blocks: its description, its entries,
/// then the asks' replies still streaming. Bodies come from cache,
/// rendered when they are not there.
pub fn blocks(t: &TaskView, width: usize, cache: &mut Cache) -> Blocks {
    cache.page(t.generation, width);
    let mut out = Blocks::new();
    if let Some(task) = &t.task
        && let Some(d) = task.description.as_deref().filter(|d| !d.trim().is_empty())
    {
        let format = Format::of_description(&task.description_format);
        out.push(cache.get(&format!("description:{format:?}"), d, || {
            let mut lines = vec![Line::from("Description").bold()];
            lines.extend(body(d, format, width));
            lines.push(Line::default());
            lines
        }));
    }
    if t.truncated {
        out.push(Rc::from(vec![
            Line::from("(older entries than these are not shown)").dim(),
        ]));
    }
    for e in &t.entries {
        // An entry's fields never change under its id: only its body is
        // compared.
        out.push(cache.get(&format!("entry:{}", e.id), &e.body, || {
            entry_lines(e, width)
        }));
    }
    for d in t.drafts.values() {
        out.push(cache.get(&format!("draft:{}", d.key), &d.body, || {
            let mut lines = vec![
                Line::from(format!("{} {} (writing…)", short_time(&d.at), d.author))
                    .italic()
                    .green(),
            ];
            lines.extend(body(&d.body, Format::Markdown, width));
            lines.push(Line::default());
            lines
        }));
    }
    out
}

fn entry_lines(e: &TranscriptEntry, width: usize) -> Vec<Line<'static>> {
    let mut lines = vec![entry_header(e)];
    lines.extend(body(&e.body, Format::of_entry(&e.source), width));
    lines.push(Line::default());
    lines
}

fn entry_header(e: &TranscriptEntry) -> Line<'static> {
    let what = if e.detail.is_empty() {
        e.kind.clone()
    } else {
        format!("{} {}", e.kind, e.detail)
    };
    let style = match e.kind.as_str() {
        "owner_message" => Style::new().bold().cyan(),
        "agent_reply" => Style::new().bold().green(),
        "notice" => Style::new().yellow(),
        _ => Style::new().bold(),
    };
    Line::styled(
        format!("{} {} · {what}", short_time(&e.at), e.author),
        style,
    )
}

/// A body rendered within width, indented under its header.
fn body(text: &str, format: Format, width: usize) -> Vec<Line<'static>> {
    markup::render(text, format, width.saturating_sub(BODY_INDENT.len()))
        .into_iter()
        .map(|mut l| {
            if l.width() > 0 {
                l.spans.insert(0, Span::raw(BODY_INDENT));
            }
            l
        })
        .collect()
}

/// A run pane's lines at width.
pub fn run_lines(p: &RunPane, width: usize) -> Vec<Line<'static>> {
    let mut out = Vec::new();
    for l in &p.lines {
        let style = kind_style(l.kind);
        out.extend(
            wrap(&l.text, width)
                .into_iter()
                .map(|w| Line::styled(w, style)),
        );
    }
    out
}

/// The style of a run line of kind.
pub fn kind_style(kind: Kind) -> Style {
    match kind {
        Kind::Assistant => Style::new(),
        Kind::Reasoning => Style::new().italic().dim(),
        Kind::User => Style::new().cyan(),
        Kind::Tool => Style::new().blue(),
        Kind::Failure => Style::new().red(),
        Kind::Result | Kind::Lifecycle | Kind::Other => Style::new().dim(),
    }
}

/// The number of lines of blocks.
pub fn line_count(blocks: &[Rc<[Line<'static>]>]) -> usize {
    blocks.iter().map(|b| b.len()).sum()
}

/// The visible slice of blocks' lines in height rows, scrolled up from
/// the bottom by scroll (clamped to the top); only those are copied.
pub fn window(blocks: &[Rc<[Line<'static>]>], height: usize, scroll: usize) -> Vec<Line<'static>> {
    let len = line_count(blocks);
    let end = len.saturating_sub(scroll).max(height.min(len));
    let start = end.saturating_sub(height);
    blocks
        .iter()
        .flat_map(|b| b.iter())
        .skip(start)
        .take(end - start)
        .cloned()
        .collect()
}

#[cfg(test)]
#[path = "thread_test.rs"]
mod tests;
