//! The limits screen: each subscription account's limits (the stops its
//! runs met and its provider's share used of each window), then GitHub's
//! budgets, every time in the local zone.

use jiff::tz::TimeZone;
use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, Paragraph};

use crate::api::infra::model::{AccountLimit, AccountUsage, GitHubRateLimit, LimitWindow};
use crate::app::ops::LimitsView;
use crate::text::local_time;

/// The usage state of a provider that could not be asked.
const USAGE_ERROR: &str = "ERROR";
/// What a section says before its first answer.
const READING: &str = "  reading…";

/// Draws the limits screen, scrolled.
pub fn draw(frame: &mut Frame, area: Rect, v: &LimitsView, zone: &TimeZone) {
    let mut all = vec![Line::from("Accounts").bold().cyan()];
    match &v.accounts {
        None => all.push(Line::from(READING).dim()),
        Some(a) if a.is_empty() => all.push(Line::from("  No subscription account.").dim()),
        Some(a) => all.extend(a.iter().flat_map(|x| account(x, zone))),
    }
    all.push(Line::default());
    all.push(Line::from("GitHub").bold().cyan());
    match &v.github {
        None => all.push(Line::from(READING).dim()),
        Some(g) if g.is_empty() => {
            all.push(Line::from("  Not read yet (or the worker's reads are off).").dim());
        }
        Some(g) => all.extend(g.iter().map(|x| github(x, zone))),
    }
    let height = usize::from(area.height.saturating_sub(2));
    v.max.set(all.len().saturating_sub(height));
    let scroll = v.scroll.min(v.max.get());
    let block = Block::bordered().title(" Limits ");
    let body: Vec<Line> = all.into_iter().skip(scroll).collect();
    frame.render_widget(Paragraph::new(body).block(block), area);
}

/// The style of a limit or usage state.
fn state_style(state: &str) -> Style {
    match state {
        "CLEAR" | "OK" => Style::new().green(),
        "WARNING" | "INACTIVE" => Style::new().yellow(),
        "LIMITED" | "ERROR" => Style::new().red().bold(),
        _ => Style::new().dim(),
    }
}

/// An account's lines: its name and state, its provider's windows, then
/// its limit stops, each marked still in force or not.
fn account(a: &AccountLimit, zone: &TimeZone) -> Vec<Line<'static>> {
    let name = match (&a.account, a.default) {
        (Some(acc), true) => format!("{} ({acc}, default)", a.credential),
        (Some(acc), false) => format!("{} ({acc})", a.credential),
        (None, true) => format!("{} (default)", a.credential),
        (None, false) => a.credential.clone(),
    };
    let success = a.last_success_at.as_deref().map_or_else(
        || "no success in 8 days".to_string(),
        |t| format!("last success {}", local_time(t, zone)),
    );
    let mut out = vec![Line::from(vec![
        Span::from(format!("  {name} · {} · ", a.runner)),
        Span::styled(a.state.to_ascii_lowercase(), state_style(&a.state)),
        Span::from(format!(" · {success}")).dim(),
    ])];
    if let Some(u) = &a.usage {
        out.extend(usage(u, zone));
    }
    out.extend(a.windows.iter().map(|w| stop(w, zone)));
    out
}

fn usage(u: &AccountUsage, zone: &TimeZone) -> Vec<Line<'static>> {
    let mut head = vec![
        Span::from("    usage "),
        Span::styled(u.state.to_ascii_lowercase(), state_style(&u.state)),
    ];
    if !u.plan.is_empty() {
        head.push(Span::from(format!(" · plan {}", u.plan)));
    }
    head.push(Span::from(format!(" · read {}", local_time(&u.read_at, zone))).dim());
    if u.state == USAGE_ERROR {
        head.push(Span::from(format!(" · {}", u.error)).red());
    }
    let mut out = vec![Line::from(head)];
    for w in &u.windows {
        let kind = if w.kind.is_empty() { "window" } else { &w.kind };
        let resets = w.resets_at.as_deref().map_or_else(
            || "reset not given".to_string(),
            |t| format!("resets {}", local_time(t, zone)),
        );
        out.push(Line::from(format!(
            "      {kind} {:.0}% used · {resets}",
            w.used_percent
        )));
    }
    out
}

/// A limit stop, marked still in force or passed by a later run.
fn stop(w: &LimitWindow, zone: &TimeZone) -> Line<'static> {
    let kind = if w.kind.is_empty() { "limit" } else { &w.kind };
    let resets = if w.reset_known {
        format!("resets {}", local_time(&w.resets_at, zone))
    } else {
        format!(
            "resets about {} (not reported)",
            local_time(&w.resets_at, zone)
        )
    };
    let (state, style) = if w.active {
        ("stopped runs", Style::new().red())
    } else {
        ("a run succeeded since", Style::new().dim())
    };
    Line::from(vec![
        Span::from(format!("    stop {kind} · {resets} · ")),
        Span::styled(state, style),
    ])
}

/// A GitHub budget: its use, what is left and when it resets.
fn github(g: &GitHubRateLimit, zone: &TimeZone) -> Line<'static> {
    let left = Span::styled(
        format!("{} left", g.remaining),
        if g.remaining == 0 {
            Style::new().red().bold()
        } else {
            Style::new()
        },
    );
    Line::from(vec![
        Span::from(format!(
            "  {:<8} {}/{} used · ",
            g.resource, g.used, g.limit
        )),
        left,
        Span::from(format!(" · resets {}", local_time(&g.resets_at, zone))),
        Span::from(format!(" · read {}", local_time(&g.read_at, zone))).dim(),
    ])
}

#[cfg(test)]
#[path = "limits_test.rs"]
mod tests;
