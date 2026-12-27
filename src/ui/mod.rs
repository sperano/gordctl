//! Draws the app: a tab bar, the screen, a status line of the notice
//! and the keys, and any dialog or help over them.

mod board;
mod builds;
mod cache;
mod details;
mod edits;
mod graph;
mod help;
mod limits;
mod lists;
mod newtask;
mod overlay;
mod pods;
mod proposals;
mod run;
mod search;
pub(crate) mod task;
mod thread;

use std::ffi::OsStr;

use ratatui::Frame;
use ratatui::buffer::Buffer;
use ratatui::layout::{Constraint, Layout, Rect};
use ratatui::style::{Color, Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Paragraph, Wrap};

use crate::app::notice::Level;
use crate::app::{App, Modal, Screen, keymap};
pub use cache::Cache;

/// The smallest terminal the screens are laid out for.
pub const MIN_WIDTH: u16 = 120;
pub const MIN_HEIGHT: u16 = 30;

/// Whether colours are used, given the value of `NO_COLOR`: any
/// non-empty value turns them off (no-color.org).
pub fn color_enabled(no_color: Option<&OsStr>) -> bool {
    no_color.is_none_or(OsStr::is_empty)
}

/// Draws app on frame, in colour unless color is false, the task
/// thread's bodies kept in cache between frames; a terminal smaller than
/// `MIN_WIDTH` by `MIN_HEIGHT` gets a message instead.
pub fn draw(frame: &mut Frame, app: &App, color: bool, cache: &mut Cache) {
    let area = frame.area();
    if area.width < MIN_WIDTH || area.height < MIN_HEIGHT {
        too_small(frame, area);
    } else {
        draw_app(frame, app, cache);
    }
    if !color {
        strip_colors(frame.buffer_mut());
    }
}

fn too_small(frame: &mut Frame, area: Rect) {
    let text = format!(
        "gordctl needs a terminal of at least {MIN_WIDTH}x{MIN_HEIGHT}; this one is {}x{}.",
        area.width, area.height
    );
    frame.render_widget(Paragraph::new(text).wrap(Wrap { trim: true }), area);
}

/// Takes every colour off buf, keeping bold, dim, reversed and the rest.
fn strip_colors(buf: &mut Buffer) {
    for cell in &mut buf.content {
        cell.set_fg(Color::Reset).set_bg(Color::Reset);
    }
}

fn draw_app(frame: &mut Frame, app: &App, cache: &mut Cache) {
    let [top, main, bottom] = Layout::vertical([
        Constraint::Length(1),
        Constraint::Min(1),
        Constraint::Length(1),
    ])
    .areas(frame.area());
    frame.render_widget(tabs(app, usize::from(top.width)), top);
    match app.screen {
        Screen::Inbox => lists::filtered(frame, main, "Inbox", &app.inbox, &app.inbox_filter),
        Screen::Board => board::draw(frame, main, &app.board),
        Screen::Chats => lists::chats(frame, main, &app.chats),
        Screen::Notifications => lists::notifications(frame, main, &app.notifications),
        Screen::Task => task::draw(frame, main, app.task.as_ref(), cache),
        Screen::Search => search::draw(frame, main, &app.search),
        Screen::Builds => builds::draw(frame, main, &app.ops.builds, &app.zone),
        Screen::Pods => pods::draw(frame, main, &app.ops.pods),
        Screen::Limits => limits::draw(frame, main, &app.ops.limits, &app.zone),
    }
    frame.render_widget(status(app, bottom), bottom);
    if let Some(nt) = &app.new_task {
        newtask::draw(frame, main, nt);
    }
    if let Some(d) = &app.description {
        edits::description(frame, main, d);
    }
    match &app.modal {
        Some(Modal::Confirm(c)) => overlay::confirm(frame, main, c),
        Some(Modal::Picker(p)) => overlay::picker(frame, main, p),
        Some(Modal::Prompt(p)) => overlay::prompt(frame, main, p),
        Some(Modal::Finder(f)) => edits::finder(frame, main, f),
        None => {}
    }
    help::draw(frame, main, app);
}

/// A tab of the tab bar.
struct Tab {
    key: &'static str,
    name: &'static str,
    screen: Screen,
}

const fn tab(key: &'static str, name: &'static str, screen: Screen) -> Tab {
    Tab { key, name, screen }
}

/// The tab bar's tabs. They fit `MIN_WIDTH` with the widest unread
/// count (`UNREAD_SHOWN_MAX`) and room for the host.
const TABS: [Tab; 8] = [
    tab("1", "Inbox", Screen::Inbox),
    tab("2", "Board", Screen::Board),
    tab("3", "Chats", Screen::Chats),
    tab("4", "Notifications", Screen::Notifications),
    tab("/", "Search", Screen::Search),
    tab("5", "Builds", Screen::Builds),
    tab("6", "Pods", Screen::Pods),
    tab("7", "Limits", Screen::Limits),
];

/// The largest unread count the tab bar spells out; more shows as
/// "99+".
const UNREAD_SHOWN_MAX: u32 = 99;

/// The tab bar, width wide: the host, clipped to leave the tabs room,
/// then the tabs (the pods' only while offered).
fn tabs(app: &App, width: usize) -> Line<'static> {
    let mut spans = tab_spans(app);
    let used: usize = spans.iter().map(|s| s.content.chars().count()).sum();
    let room = width.saturating_sub(used + HOST_FRAME.chars().count());
    let host = crate::text::clip_to(&app.host, room);
    spans.insert(0, Span::from(format!(" Gordon · {host} ")).bold());
    Line::from(spans)
}

/// The tabs' spans, each after a space.
fn tab_spans(app: &App) -> Vec<Span<'static>> {
    let mut spans = Vec::new();
    for t in &TABS {
        if t.screen == Screen::Pods && !app.pods_offered() {
            continue;
        }
        let shown = app.screen == t.screen || (app.screen == Screen::Task && app.back == t.screen);
        let mut style = if shown {
            Style::new().add_modifier(Modifier::REVERSED)
        } else {
            Style::new()
        };
        let mut label = format!("[{}] {}", t.key, t.name);
        if let (Screen::Notifications, Some(n)) = (t.screen, app.notifications.unread) {
            label = format!("{label} ({})", unread_label(n));
            if n > 0 {
                style = style.yellow().bold();
            }
        }
        spans.push(Span::from(" "));
        spans.push(Span::styled(label, style));
    }
    spans
}

/// The unread count n as the tab bar spells it.
fn unread_label(n: u32) -> String {
    if n > UNREAD_SHOWN_MAX {
        format!("{UNREAD_SHOWN_MAX}+")
    } else {
        n.to_string()
    }
}

/// The host's span less the host.
const HOST_FRAME: &str = " Gordon ·  ";

/// Between the notice and the keys.
const SEPARATOR: &str = " - ";

/// The notice's mark and style by level: the mark tells them apart
/// without colour.
fn level_style(level: Level) -> (&'static str, Style) {
    match level {
        Level::Info => ("•", Style::new().blue()),
        Level::Success => ("✓", Style::new().green()),
        Level::Error => ("✗", Style::new().red().bold()),
    }
}

/// The status line: the notice, then the keys taken now when they fit
/// beside it (the notice wins the room).
fn status(app: &App, area: Rect) -> Paragraph<'static> {
    let keys = keymap::hints(&keymap::active(app));
    let width = usize::from(area.width);
    let line = match app.notice() {
        None => Line::from(keys).dim(),
        Some(n) => {
            let (mark, style) = level_style(n.level);
            let told = format!("{mark} {}", n.text);
            let told_chars = told.chars().count();
            if told_chars + SEPARATOR.len() + keys.chars().count() <= width {
                Line::from(vec![
                    Span::styled(told, style),
                    Span::from(SEPARATOR),
                    Span::from(keys).dim(),
                ])
            } else {
                Line::styled(crate::text::clip_to(&told, width), style)
            }
        }
    };
    Paragraph::new(line)
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
