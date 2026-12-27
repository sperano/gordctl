//! The builds screen: the builders' probes, then each queue's running,
//! pending and recent builds, or the output of the build opened.

use std::rc::Rc;

use jiff::tz::TimeZone;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};

use super::run::kind_style;
use super::task::stream_label;
use super::thread::window;
use crate::api::infra::model::{Build, Builder};
use crate::app::buildoutput::OutputView;
use crate::app::builds::BuildsView;
use crate::text::{clip_to, local_time, wrap};

/// What the screen says before the subscription's first answer.
const READING: &str = "Reading the builds…";
/// What a snapshot without a queue says.
const NO_BUILD: &str = "No build is queued, running or recent.";
/// What a snapshot without a builder says.
const NO_BUILDER: &str = "No builder probed yet (or the worker's probes are off).";
/// The columns of a build's id.
const ID_WIDTH: usize = 12;
/// The columns of a build's state.
const STATE_WIDTH: usize = 11;

/// Draws the builds screen: the output opened, else the list.
pub fn draw(frame: &mut Frame, area: Rect, v: &BuildsView, zone: &TimeZone) {
    match &v.output {
        Some(o) => output(frame, area, o, v, zone),
        None => list(frame, area, v, zone),
    }
}

fn list(frame: &mut Frame, area: Rect, v: &BuildsView, zone: &TimeZone) {
    let title = format!(" Image builds · {} ", stream_label(v.stream.as_ref()));
    let block = Block::bordered().title(title);
    let Some(b) = &v.builds else {
        frame.render_widget(Paragraph::new(READING).dim().block(block), area);
        return;
    };
    let mut items: Vec<ListItem> = Vec::new();
    if b.snapshot.builders.is_empty() {
        items.push(ListItem::new(Line::from(NO_BUILDER).dim()));
    }
    items.extend(b.snapshot.builders.iter().map(|x| builder(x, zone)));
    let mut selected = None;
    let mut n = 0;
    for q in &b.snapshot.queues {
        let head = format!("{} · {}", q.image, q.environment);
        items.push(ListItem::new(Line::from(head).bold().cyan()));
        for build in q.running.iter().chain(&q.pending).chain(&q.finished) {
            if n == v.selected {
                selected = Some(items.len());
            }
            let cancelling = v.cancels.iter().any(|c| c.build == build.id);
            items.push(ListItem::new(row(build, cancelling, zone)));
            n += 1;
        }
    }
    if b.snapshot.queues.is_empty() {
        items.push(ListItem::new(Line::from(NO_BUILD).dim()));
    }
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

fn builder(b: &Builder, zone: &TimeZone) -> ListItem<'static> {
    let state = Span::styled(b.state.clone(), state_style(&b.state));
    let mut spans = vec![
        Span::from(format!("builder {} ", b.platform)),
        state,
        Span::from(format!(
            " · {} workers · since {}",
            b.workers,
            local_time(&b.since, zone)
        ))
        .dim(),
    ];
    if let Some(e) = &b.error {
        spans.push(Span::from(format!(" · {e}")).red());
    }
    ListItem::new(Line::from(spans))
}

/// A build's row: its id, state and ref, then what it is and when.
fn row(b: &Build, cancelling: bool, zone: &TimeZone) -> Line<'static> {
    let mut what = b.reference.clone();
    if let Some(sha) = &b.sha {
        what.push('@');
        what.push_str(&clip_to(sha, SHORT_SHA));
    }
    let mut more = vec![format!("{} by {}", b.kind, b.requested_by)];
    if b.attempt > 1 {
        more.push(format!("attempt {}", b.attempt));
    }
    more.push(when(b, zone));
    more.extend(b.reason.iter().cloned());
    more.extend(b.cancelled_by.iter().map(|c| format!("cancelled by {c}")));
    more.extend(b.node.iter().map(|n| format!("on {n}")));
    if cancelling {
        more.push("cancel sent".into());
    }
    Line::from(vec![
        Span::from(format!("  {:<ID_WIDTH$} ", clip_to(&b.id, ID_WIDTH))).dim(),
        Span::styled(format!("{:<STATE_WIDTH$}", b.state), state_style(&b.state)),
        Span::from(format!("{what}  ")),
        Span::from(more.join(" · ")).dim(),
    ])
}

/// The characters of a commit shown.
const SHORT_SHA: usize = 7;

/// When the build ended, started or was asked for, the latest known.
fn when(b: &Build, zone: &TimeZone) -> String {
    let (label, at) = match (&b.finished_at, &b.started_at) {
        (Some(f), _) => ("finished", f),
        (None, Some(s)) => ("started", s),
        (None, None) => ("asked", &b.created_at),
    };
    format!("{label} {}", local_time(at, zone))
}

/// A build's or a builder's state, coloured by what it means.
fn state_style(state: &str) -> Style {
    match state {
        "running" | "waiting" => Style::new().yellow(),
        "succeeded" | "healthy" => Style::new().green(),
        "failed" | "unreachable" | "refused" => Style::new().red(),
        "queued" => Style::new().blue(),
        _ => Style::new().dim(),
    }
}

fn output(frame: &mut Frame, area: Rect, o: &OutputView, v: &BuildsView, zone: &TimeZone) {
    let title = match v.build(&o.build) {
        Some(b) => format!(
            " Build {} · {} · {} · output {} ",
            o.build,
            b.state,
            when(b, zone),
            output_state(o)
        ),
        None => format!(" Build {} · output {} ", o.build, output_state(o)),
    };
    let width = usize::from(area.width.saturating_sub(2));
    let height = usize::from(area.height.saturating_sub(2));
    let mut all = Vec::new();
    if o.dropped > 0 {
        all.push(Line::from(format!("… {} earlier lines dropped", o.dropped)).dim());
    }
    for l in &o.lines {
        let style = kind_style(l.kind);
        all.extend(
            wrap(&l.text, width)
                .into_iter()
                .map(|w| Line::styled(w, style)),
        );
    }
    o.max.set(all.len().saturating_sub(height));
    let block = Block::bordered().title(title);
    frame.render_widget(
        Paragraph::new(window(&[Rc::from(all)], height, o.scroll)).block(block),
        area,
    );
}

/// Where the output stands, in words.
fn output_state(o: &OutputView) -> String {
    if o.task_name.is_none() {
        return "the build started no Task yet".into();
    }
    if !o.loaded {
        return "reading…".into();
    }
    match &o.stream {
        None => "no output stored yet".into(),
        Some(s) if s.ended.is_empty() => "live".into(),
        Some(s) => format!("ended: {}", s.ended),
    }
}

#[cfg(test)]
#[path = "builds_test.rs"]
mod tests;
