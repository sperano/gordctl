//! The task page's details pane: the task's fields, its pull requests,
//! its related tasks (selectable), its runs and its cost.

use std::fmt::Write;
use std::str::FromStr;

use ratatui::style::{Color, Style, Stylize};
use ratatui::text::{Line, Span};

use crate::api::model::{Run, Task, TaskCost, TaskSummary};
use crate::app::details::relation_groups;
use crate::app::rows::status_label;
use crate::app::thread::{Focus, TaskView};
use crate::text::{clip_cols, short_time};
use unicode_width::UnicodeWidthStr;

/// The width of a field's name, its value aligned after it.
const LABEL_WIDTH: usize = 9;
/// What an unset field shows.
const UNSET: &str = "—";
/// The mark of the selected item while the pane has the focus.
const SELECTED: &str = "▸ ";
/// The indent of an item not selected, as wide as the mark.
const ITEM: &str = "  ";
const SECONDS_PER_MINUTE: u64 = 60;
const SECONDS_PER_HOUR: u64 = 3600;

/// The pane's lines at width, and the line of each selectable item
/// (`TaskView::detail_links`' order).
pub fn lines(t: &TaskView, width: usize) -> (Vec<Line<'static>>, Vec<usize>) {
    let Some(task) = &t.task else {
        return (vec![], vec![]);
    };
    let mut out = fields(t, task);
    let mut items = Vec::new();
    let focused = t.focus == Focus::Details;
    let mut item = |out: &mut Vec<Line<'static>>, text: String, extra: Option<String>| {
        let selected = focused && items.len() == t.details_selected;
        items.push(out.len());
        out.push(item_line(&text, extra, selected, width));
    };
    if !task.pull_requests.is_empty() {
        out.push(Line::default());
        out.push(Line::from("Pull requests").bold());
        for p in &task.pull_requests {
            item(&mut out, format!("{}#{}", p.repository, p.number), None);
        }
    }
    for (title, tasks) in relation_groups(&task.relations) {
        if tasks.is_empty() {
            continue;
        }
        out.push(Line::default());
        out.push(Line::from(title).bold());
        for s in tasks {
            item(&mut out, related(s), Some(status_label(&s.status)));
        }
    }
    super::proposals::lines(&mut out, task, width);
    runs(&mut out, &task.runs, width);
    let out = out
        .into_iter()
        .map(|l| clip_line(l, width))
        .collect::<Vec<_>>();
    (out, items)
}

/// The task's fields, the live ones from the stream's summary.
fn fields(t: &TaskView, task: &Task) -> Vec<Line<'static>> {
    let (_, status, mode, agent) = t.header().unwrap_or_default();
    let or_unset = |v: Option<&str>| v.filter(|v| !v.is_empty()).unwrap_or(UNSET).to_string();
    let mut out = vec![
        field("status", status_label(&status)),
        field("mode", mode.to_ascii_lowercase()),
        field("agent", or_unset(Some(&agent))),
        field("effort", or_unset(task.effort.as_deref())),
        field(
            "priority",
            or_unset(task.priority.as_deref()).to_ascii_lowercase(),
        ),
    ];
    if !task.tags.is_empty() {
        let mut spans = vec![label("tags")];
        for (i, tag) in task.tags.iter().enumerate() {
            if i > 0 {
                spans.push(Span::from(" "));
            }
            let color = Color::from_str(&tag.color).unwrap_or(Color::Reset);
            spans.push(Span::styled(tag.name.clone(), Style::new().fg(color)));
        }
        out.push(Line::from(spans));
    }
    let flags = flags(task);
    if !flags.is_empty() {
        out.push(field("flags", flags.join(", ")));
    }
    if let Some(s) = snooze(task) {
        out.push(field("snoozed", s));
    }
    if task.open_blockers > 0 {
        out.push(field("blockers", format!("{} open", task.open_blockers)));
    }
    out.push(field("cost", cost(&task.cost)));
    out
}

fn label(name: &str) -> Span<'static> {
    Span::from(format!("{name:<LABEL_WIDTH$}")).dim()
}

fn field(name: &str, value: String) -> Line<'static> {
    Line::from(vec![label(name), Span::from(value)])
}

/// The flags set on the task, in words.
fn flags(task: &Task) -> Vec<&'static str> {
    [
        (task.local, "local"),
        (task.manual_steps, "manual steps"),
        (task.fix_suggestions, "fix suggestions"),
        (task.auto_merge, "merge when green"),
    ]
    .into_iter()
    .filter_map(|(set, name)| set.then_some(name))
    .collect()
}

/// The task's snooze in words, None without one.
fn snooze(task: &Task) -> Option<String> {
    let until = task.snoozed_until.as_deref().map(short_time);
    match (until, task.snoozed_until_unblocked) {
        (Some(u), true) => Some(format!("until {u} or unblocked")),
        (Some(u), false) => Some(format!("until {u}")),
        (None, true) => Some("until unblocked".into()),
        (None, false) => None,
    }
}

/// The cost in words: its sum and how complete it is.
pub fn cost(c: &TaskCost) -> String {
    let mut out = c
        .cost_usd
        .as_deref()
        .map_or_else(|| "unknown".to_string(), |usd| format!("${usd}"));
    if c.cost_usd.is_some() && c.status != "COMPLETE" {
        let _ = write!(out, " ({})", c.status.to_ascii_lowercase());
    }
    if c.omitted_runs > 0 {
        let _ = write!(out, ", {} older runs left out", c.omitted_runs);
    }
    out
}

/// A related task's row.
fn related(s: &TaskSummary) -> String {
    format!("#{} {}", s.id, s.title)
}

/// An item's row, its status kept at the end when it fits.
fn item_line(text: &str, extra: Option<String>, selected: bool, width: usize) -> Line<'static> {
    let mark = if selected { SELECTED } else { ITEM };
    let extra = extra.map(|e| format!(" · {e}")).unwrap_or_default();
    let room = width.saturating_sub(mark.width() + extra.width());
    let line = Line::from(vec![
        Span::from(mark),
        Span::from(clip_cols(text, room)),
        Span::from(extra).dim(),
    ]);
    if selected { line.reversed() } else { line }
}

/// The runs, newest first, with how each ended.
fn runs(out: &mut Vec<Line<'static>>, runs: &[Run], width: usize) {
    if runs.is_empty() {
        return;
    }
    out.push(Line::default());
    out.push(Line::from("Runs").bold());
    for r in runs {
        out.push(Line::from(vec![
            Span::from(format!("{} ", r.name)),
            Span::from(run_outcome(r)).dim(),
        ]));
        if let Some(m) = r.end.as_ref().and_then(|e| e.message.as_deref()) {
            out.push(
                Line::from(format!(
                    "{ITEM}{}",
                    clip_cols(m, width.saturating_sub(ITEM.width()))
                ))
                .dim(),
            );
        }
    }
}

/// How a run ended (its phase and how long it took), or its state while
/// it has not.
pub fn run_outcome(r: &Run) -> String {
    let Some(end) = &r.end else {
        return match &r.phase {
            Some(p) => format!("{} · {p}", r.state),
            None => r.state.clone(),
        };
    };
    match end.duration_seconds.and_then(|s| u64::try_from(s).ok()) {
        Some(s) => format!("{} · {}", end.phase, duration(s)),
        None => end.phase.clone(),
    }
}

/// seconds as `1h 2m`, `2m 3s` or `3s`.
pub fn duration(seconds: u64) -> String {
    let (h, m, s) = (
        seconds / SECONDS_PER_HOUR,
        seconds % SECONDS_PER_HOUR / SECONDS_PER_MINUTE,
        seconds % SECONDS_PER_MINUTE,
    );
    match (h, m) {
        (0, 0) => format!("{s}s"),
        (0, _) => format!("{m}m {s}s"),
        _ => format!("{h}h {m}m"),
    }
}

/// line cut to width columns, its spans' styles kept.
fn clip_line(line: Line<'static>, width: usize) -> Line<'static> {
    if line.width() <= width {
        return line;
    }
    let mut room = width;
    let mut spans = Vec::new();
    for span in line.spans {
        let n = span.width();
        if room == 0 {
            break;
        }
        if n <= room {
            room -= n;
            spans.push(span);
        } else {
            spans.push(Span::styled(clip_cols(&span.content, room), span.style));
            room = 0;
        }
    }
    Line::from(spans).style(line.style)
}

/// The first of total lines a pane height rows high shows to keep the
/// selected line (when there is one) in view, near its middle.
pub fn first_shown(total: usize, height: usize, selected: Option<usize>) -> usize {
    let Some(sel) = selected else { return 0 };
    sel.saturating_sub(height / 2)
        .min(total.saturating_sub(height))
}

#[cfg(test)]
#[path = "details_test.rs"]
mod tests;
