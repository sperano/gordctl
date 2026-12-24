//! The list screens: the inbox, the board, the chats.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState};

use crate::app::filter::{ListFilter, SYNTAX};
use crate::app::notifications::NotificationsView;
use crate::app::rows::{Row, Rows, status_label};
use crate::app::{BoardView, Chats};
use crate::text::short_time;

/// What a list without a row says.
const NOTHING: &str = "Nothing here.";
/// What a list the filter emptied says.
const NO_MATCH: &str = "No task loaded matches the filter.";

/// Draws rows under title, the selection kept in view; empty is what a
/// list without a row says.
pub fn rows(frame: &mut Frame, area: Rect, title: &str, rows: &Rows, empty: &str) {
    let items: Vec<ListItem> = rows.rows.iter().map(item).collect();
    let none = items.is_empty();
    let list = List::new(items)
        .block(Block::bordered().title(format!(" {title} ")))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(rows.selected);
    frame.render_stateful_widget(list, area, &mut state);
    if none {
        let inner = area.inner(ratatui::layout::Margin::new(2, 1));
        frame.render_widget(Line::from(empty.to_owned()).dim(), inner);
    }
}

fn item(row: &Row) -> ListItem<'static> {
    match row {
        Row::Header(title, total) => {
            ListItem::new(Line::from(format!("{title} ({total})")).bold().cyan())
        }
        Row::Task(t) => {
            let agent = t.agent.as_deref().unwrap_or("-");
            let tags: String = t
                .tags
                .iter()
                .flat_map(|g| [" #", g.name.as_str()])
                .collect();
            ListItem::new(Line::from(vec![
                Span::from(format!("  #{:<6}", t.id)).dim(),
                Span::from(format!("{:<14} ", truncate(&t.project, 14))).blue(),
                Span::from(t.title.clone()),
                Span::from(format!(
                    "  {} · {} · {agent}{tags}",
                    status_label(&t.status),
                    t.mode.to_ascii_lowercase()
                ))
                .dim(),
            ]))
        }
    }
}

fn truncate(s: &str, n: usize) -> String {
    crate::text::clip_to(s, n)
}

/// Draws the board of its project.
pub fn board(frame: &mut Frame, area: Rect, b: &BoardView) {
    let title = match &b.project {
        Some(p) => format!("Board · {p}"),
        None => "Board · every project".to_string(),
    };
    filtered(frame, area, &title, &b.rows, &b.filter);
}

/// Draws a list under its filter: the title names the filter while it
/// is edited or narrows the list, and how many of the tasks loaded it
/// keeps.
pub fn filtered(frame: &mut Frame, area: Rect, title: &str, shown: &Rows, f: &ListFilter) {
    let kept = shown
        .rows
        .iter()
        .filter(|r| matches!(r, Row::Task(_)))
        .count();
    let counts = format!("{kept} of {} loaded", f.loaded());
    let title = match (&f.editing, f.active()) {
        (Some(_), _) if f.line.is_empty() => format!("{title} · filter: ▏ ({SYNTAX})"),
        (Some(_), true) => format!("{title} · filter: {}▏ · {counts}", f.line),
        (Some(_), false) => format!("{title} · filter: {}▏", f.line),
        (None, true) => format!("{title} · filter: {} · {counts}", f.line.trim()),
        (None, false) => title.to_owned(),
    };
    let empty = if f.active() && f.loaded() > 0 {
        NO_MATCH
    } else {
        NOTHING
    };
    rows(frame, area, &title, shown, empty);
}

/// Draws the chats: the global chat, then each project's.
pub fn chats(frame: &mut Frame, area: Rect, c: &Chats) {
    let mut items = vec![ListItem::new("Global chat")];
    items.extend(
        c.projects
            .iter()
            .map(|p| ListItem::new(format!("{p} chat"))),
    );
    let list = List::new(items)
        .block(Block::bordered().title(" Chats: the ask lane, about no task in particular "))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(Some(c.selected));
    frame.render_stateful_widget(list, area, &mut state);
}

/// Draws the unread notifications, newest first.
pub fn notifications(frame: &mut Frame, area: Rect, v: &NotificationsView) {
    let title = match v.unread {
        Some(n) => format!(" Notifications · {n} unread "),
        None => " Notifications ".to_string(),
    };
    let items: Vec<ListItem> = v
        .items
        .iter()
        .map(|n| {
            ListItem::new(Line::from(vec![
                Span::from(format!("  #{:<6}", n.task)).dim(),
                Span::from(format!("{:<14} ", truncate(&n.project, 14))).blue(),
                Span::from(format!("{:<15}", status_label(&n.kind))).yellow(),
                Span::from(n.title.clone()),
                Span::from(format!("  {}", short_time(&n.at))).dim(),
            ]))
        })
        .collect();
    let empty = items.is_empty();
    let list = List::new(items)
        .block(Block::bordered().title(title))
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(v.selected);
    frame.render_stateful_widget(list, area, &mut state);
    if empty {
        let what = if v.failed {
            "Could not read the notifications; read again at the next refresh."
        } else if v.loaded() {
            "Nothing unread."
        } else {
            "Reading…"
        };
        let inner = area.inner(ratatui::layout::Margin::new(2, 1));
        frame.render_widget(Line::from(what).dim(), inner);
    }
}
