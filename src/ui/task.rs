//! The task page: its header, its thread, its run pane, its details and
//! the reply box.

use std::cell::Cell;
use std::rc::Rc;

use ratatui::Frame;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use super::cache::Cache;
use super::details;
use super::thread::{blocks, line_count, window};
use crate::app::rows::status_label;
use crate::app::thread::{Focus, TaskView};
use crate::stream::Status;

/// The reply box's most text rows.
pub(crate) const COMPOSE_ROWS: u16 = 6;
/// The run pane's share of the page, in percent, while the task has runs.
const RUN_PANE_PERCENT: u16 = 40;
/// The narrowest page that shows the details beside the thread; a
/// narrower one shows them in its place while they have the focus.
pub const WIDE_WIDTH: u16 = 120;
/// The details pane's width beside the thread, borders included.
pub const DETAILS_WIDTH: u16 = 44;

/// Draws the page of t, or that it is being read, or that it is gone;
/// the thread's bodies come from cache.
pub fn draw(frame: &mut Frame, area: Rect, t: Option<&TaskView>, cache: &mut Cache) {
    let Some(t) = t else { return };
    let Some((title, status, mode, agent)) = t.header() else {
        let what = if t.gone {
            format!("No task {}. Esc goes back.", t.id)
        } else {
            format!("Reading task {}…", t.id)
        };
        let reading = Paragraph::new(what).block(Block::bordered());
        frame.render_widget(reading, area);
        return;
    };
    let [head, body, compose] = Layout::vertical([
        Constraint::Length(2),
        Constraint::Min(3),
        Constraint::Length(compose_height(t, area.width)),
    ])
    .areas(area);
    frame.render_widget(header(t, &title, &status, &mode, &agent), head);
    if let Some(v) = &t.graph {
        super::graph::draw(frame, body, v);
    } else if t.expanded {
        panes(frame, body, t, cache);
    } else if body.width >= WIDE_WIDTH {
        let [left, right] =
            Layout::horizontal([Constraint::Min(1), Constraint::Length(DETAILS_WIDTH)]).areas(body);
        panes(frame, left, t, cache);
        details_pane(frame, right, t);
    } else if t.focus == Focus::Details {
        details_pane(frame, body, t);
    } else {
        panes(frame, body, t, cache);
    }
    compose_box(frame, compose, t);
}

/// The reply box's rows, borders included: its text's, up to
/// `COMPOSE_ROWS`; none while it is closed.
fn compose_height(t: &TaskView, width: u16) -> u16 {
    t.compose.as_ref().map_or(0, |c| {
        let rows = c.input.wrap(inner_width_of(width)).rows.len();
        u16::try_from(rows)
            .unwrap_or(COMPOSE_ROWS)
            .min(COMPOSE_ROWS)
            + 2
    })
}

/// The thread, and below it the run pane while the task has runs; the
/// run pane alone while it is expanded.
fn panes(frame: &mut Frame, area: Rect, t: &TaskView, cache: &mut Cache) {
    let search_rows = if t.search.is_some() {
        super::run::SEARCH_ROWS
    } else {
        0
    };
    let [area, search] =
        Layout::vertical([Constraint::Min(3), Constraint::Length(search_rows)]).areas(area);
    if let Some(text) = &t.search {
        super::run::search_box(frame, search, text);
    }
    if !t.has_runs() {
        thread_pane(frame, area, t, cache);
        return;
    }
    if t.expanded {
        super::run::draw(frame, area, t);
        return;
    }
    let [thread, run] = Layout::vertical([
        Constraint::Percentage(100 - RUN_PANE_PERCENT),
        Constraint::Percentage(RUN_PANE_PERCENT),
    ])
    .areas(area);
    thread_pane(frame, thread, t, cache);
    super::run::draw(frame, run, t);
}

fn thread_pane(frame: &mut Frame, area: Rect, t: &TaskView, cache: &mut Cache) {
    let all = blocks(t, inner_width(area), cache);
    pane(
        frame,
        area,
        " Thread ",
        &all,
        (t.thread_scroll, &t.thread_max),
        t.focus == Focus::Thread,
    );
}

/// The details, scrolled to keep the selected item in view while they
/// have the focus.
fn details_pane(frame: &mut Frame, area: Rect, t: &TaskView) {
    let focused = t.focus == Focus::Details;
    let (all, items) = details::lines(t, inner_width(area));
    let height = usize::from(area.height.saturating_sub(2));
    let selected = items.get(t.details_selected).copied().filter(|_| focused);
    let start = details::first_shown(all.len(), height, selected);
    let shown: Vec<Line> = all.into_iter().skip(start).take(height).collect();
    let border = if focused {
        Style::new().cyan()
    } else {
        Style::new().dim()
    };
    let block = Block::bordered().title(" Details ").border_style(border);
    frame.render_widget(Paragraph::new(shown).block(block), area);
}

/// The reply box: the rows around its cursor, which the terminal shows
/// unless a send is in flight.
fn compose_box(frame: &mut Frame, area: Rect, t: &TaskView) {
    let Some(c) = &t.compose else { return };
    let mode = t.compose_mode().unwrap_or_default().to_ascii_lowercase();
    let state = if c.sending { " · sending…" } else { "" };
    let block = Block::bordered()
        .title(format!(" {mode}{state} (Tab: mode, Ctrl+G: editor) "))
        .border_style(Style::new().cyan());
    let wrapped = c.input.wrap(inner_width_of(area.width));
    let (row, col) = wrapped.cursor;
    let shown = usize::from(area.height.saturating_sub(2)).max(1);
    let first = (row + 1).saturating_sub(shown);
    let rows: Vec<Line> = wrapped
        .rows
        .into_iter()
        .skip(first)
        .take(shown)
        .map(Line::from)
        .collect();
    frame.render_widget(Paragraph::new(rows).block(block), area);
    if !c.sending {
        let x = u16::try_from(col).unwrap_or(u16::MAX);
        let y = u16::try_from(row - first).unwrap_or(u16::MAX);
        frame.set_cursor_position((
            area.x.saturating_add(1).saturating_add(x),
            area.y.saturating_add(1).saturating_add(y),
        ));
    }
}

/// The text width inside a box width wide.
fn inner_width_of(width: u16) -> usize {
    usize::from(width.saturating_sub(2)).max(1)
}

fn inner_width(a: Rect) -> usize {
    inner_width_of(a.width)
}

fn header(t: &TaskView, title: &str, status: &str, mode: &str, agent: &str) -> Paragraph<'static> {
    let project = t
        .task
        .as_ref()
        .map(|x| x.project.clone())
        .unwrap_or_default();
    let id = t.gordon_id().unwrap_or(&t.id).to_string();
    let prs = t
        .task
        .as_ref()
        .map(|x| {
            x.pull_requests
                .iter()
                .map(|p| format!("{}#{}", p.repository, p.number))
                .collect::<Vec<_>>()
                .join(" ")
        })
        .unwrap_or_default();
    let mut second = vec![
        Span::from(project).blue(),
        Span::from(format!(
            " · {} · {}",
            status_label(status),
            mode.to_ascii_lowercase()
        )),
    ];
    if !agent.is_empty() {
        second.push(Span::from(format!(" · {agent}")));
    }
    if !prs.is_empty() {
        second.push(Span::from(format!(" · {prs}")).dim());
    }
    second.push(Span::from(format!(" · {}", stream_label(t.stream.as_ref()))).dim());
    Paragraph::new(vec![
        Line::from(format!("#{id} {title}")).bold(),
        Line::from(second),
    ])
}

/// The stream's state in words.
pub fn stream_label(s: Option<&Status>) -> String {
    match s {
        None | Some(Status::Connecting) => "connecting".into(),
        Some(Status::Open) => "live".into(),
        Some(Status::Retrying { wait, reason }) => {
            format!("reconnecting in {}s ({reason})", wait.as_secs())
        }
        Some(Status::Stopped(why)) => format!("stopped: {why}"),
    }
}

fn pane(
    frame: &mut Frame,
    area: Rect,
    title: &str,
    all: &[Rc<[Line<'static>]>],
    (scroll, max): (usize, &Cell<usize>),
    focused: bool,
) {
    let height = usize::from(area.height.saturating_sub(2));
    max.set(line_count(all).saturating_sub(height));
    let border = if focused {
        Style::new().cyan()
    } else {
        Style::new().dim()
    };
    let block = Block::bordered()
        .title(title.to_string())
        .border_style(border);
    frame.render_widget(
        Paragraph::new(window(all, height, scroll)).block(block),
        area,
    );
}
