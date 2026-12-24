//! The run pane: the output of the run shown, its title (the run, its
//! state, following or not, the search) and the search box.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::Line;
use ratatui::widgets::{Block, Paragraph};

use crate::app::output::Output;
use crate::app::thread::{Focus, TaskView};
use crate::runevent::Kind;

/// Draws t's run pane in area.
pub fn draw(frame: &mut Frame, area: Rect, t: &TaskView) {
    let border = if t.focus == Focus::Run {
        Style::new().cyan()
    } else {
        Style::new().dim()
    };
    let block = Block::bordered().title(title(t)).border_style(border);
    let inner = block.inner(area);
    let body = match &t.output {
        Some(o) => output_lines(o, inner),
        None => vec![Line::from("Gordon holds no output of this run.").dim()],
    };
    frame.render_widget(Paragraph::new(body).block(block), area);
}

/// The pane's title: the run, its state, then what the output shows.
pub fn title(t: &TaskView) -> String {
    let Some(row) = t.runs.selected_row() else {
        return " Runs ".into();
    };
    let mut parts = vec![format!("Run {}", row.name), row.state_label()];
    if let Some(o) = &t.output {
        parts.extend(output_state(o));
    }
    let count = t.runs.rows.len();
    if count > 1 {
        parts.push(format!("{count} runs (R)"));
    }
    format!(" {} ", parts.join(" · "))
}

/// What the output's title adds: following or scrolled, the tools
/// unfolded, the search, a read in flight or failed.
fn output_state(o: &Output) -> Vec<String> {
    let mut out = vec![if o.follow { "following" } else { "scrolled" }.to_string()];
    if o.unfolded {
        out.push("tools unfolded".into());
    }
    if let Some(q) = &o.query {
        let at = o
            .match_index()
            .map_or_else(|| "-".into(), |i| i.to_string());
        out.push(format!("/{q} {at}/{}", o.matches.len()));
    }
    if o.reading() {
        out.push("reading…".into());
    } else if o.error.is_some() {
        out.push("not read (r retries)".into());
    }
    out
}

/// The rows of o in area, the pane's size written for the scroll keys;
/// a word while nothing is held.
fn output_lines(o: &Output, area: Rect) -> Vec<Line<'static>> {
    o.width.set(usize::from(area.width).max(1));
    o.height.set(usize::from(area.height).max(1));
    if o.len() == 0 {
        let what = if o.reading() || o.later() {
            "Reading the run's output…"
        } else {
            "No output yet."
        };
        return vec![Line::from(what).dim()];
    }
    o.visible()
        .into_iter()
        .map(|(i, text)| {
            let item = o.item(i);
            let mut style = item.map_or_else(Style::new, |it| kind_style(it.line.kind));
            if item.is_some_and(|it| Some(it.pos) == o.current) {
                style = style.add_modifier(Modifier::REVERSED);
            }
            Line::styled(text, style)
        })
        .collect()
}

/// The style of a line of kind.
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

/// The search box's rows, borders included.
pub const SEARCH_ROWS: u16 = 3;

/// Draws the search box of text in area.
pub fn search_box(frame: &mut Frame, area: Rect, text: &str) {
    let block = Block::bordered()
        .title(" search the output held (Enter) ")
        .border_style(Style::new().cyan());
    frame.render_widget(Paragraph::new(format!("/{text}▏")).block(block), area);
}

#[cfg(test)]
#[path = "run_test.rs"]
mod tests;
