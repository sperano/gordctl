//! The pods screen: the agents' live pods, what each is for and what it
//! uses against its limits.

use ratatui::Frame;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style, Stylize};
use ratatui::text::{Line, Span};
use ratatui::widgets::{Block, List, ListItem, ListState, Paragraph};

use crate::api::infra::model::{Pod, PodResources, Pods};
use crate::app::ops::PodsView;
use crate::text::clip_to;

/// The pods' status when Kubernetes or the database did not answer.
const DOWN: &str = "DOWN";
/// What the screen says before the first answer.
const READING: &str = "Reading the pods…";
/// What a DOWN answer says.
const DOWN_TEXT: &str = "Kubernetes or the database did not answer: no pod is listed.";
/// What an answer without a pod says.
const NO_POD: &str = "No live pod.";
/// The columns of a pod's name.
const NAME_WIDTH: usize = 28;
const MILLIS_PER_CORE: i64 = 1000;
const MIB: i64 = 1 << 20;
const GIB: i64 = 1 << 30;

/// Draws the pods screen.
pub fn draw(frame: &mut Frame, area: Rect, v: &PodsView) {
    let Some(p) = &v.pods else {
        let block = Block::bordered().title(" Pods ");
        frame.render_widget(Paragraph::new(READING).dim().block(block), area);
        return;
    };
    let block = Block::bordered().title(title(p));
    let items: Vec<ListItem> = if p.status == DOWN {
        vec![ListItem::new(Line::from(DOWN_TEXT).red())]
    } else if p.pods.is_empty() {
        vec![ListItem::new(Line::from(NO_POD).dim())]
    } else {
        p.pods.iter().map(|x| ListItem::new(row(x))).collect()
    };
    let selected = (!p.pods.is_empty()).then_some(v.selected);
    let list = List::new(items)
        .block(block)
        .highlight_style(Style::new().add_modifier(Modifier::REVERSED));
    let mut state = ListState::default().with_selected(selected);
    frame.render_stateful_widget(list, area, &mut state);
}

fn title(p: &Pods) -> String {
    let mut parts = vec![
        format!("Pods · {}", p.namespace),
        format!("{} live", p.pods.len()),
    ];
    if !p.metrics {
        parts.push("no metrics".into());
    }
    if p.truncated {
        parts.push("more pods than listed".into());
    }
    format!(" {} ", parts.join(" · "))
}

/// A pod's row: name, kind, phase, readiness and restarts, its use of
/// CPU and memory against its limits, then its node and what it is for.
fn row(p: &Pod) -> Line<'static> {
    let phase = match p.phase.as_str() {
        "Running" => Style::new().green(),
        "Pending" => Style::new().yellow(),
        _ => Style::new().red(),
    };
    let what = p.detail.as_deref().unwrap_or(&p.description);
    let mut tail = vec![];
    if !p.node.is_empty() {
        tail.push(p.node.clone());
    }
    if !what.is_empty() {
        tail.push(what.to_string());
    }
    Line::from(vec![
        Span::from(format!(
            "{:<NAME_WIDTH$} {:<8}",
            clip_to(&p.name, NAME_WIDTH),
            p.kind.to_ascii_lowercase()
        )),
        Span::styled(format!("{:<8}", p.phase), phase),
        Span::from(format!(
            " {}/{} ↻{} cpu {} mem {}  ",
            p.ready,
            p.containers,
            p.restarts,
            used(p.usage, p.limits, |r| r.cpu_millis, cpu),
            used(p.usage, p.limits, |r| r.memory_bytes, memory),
        )),
        Span::from(tail.join(" · ")).dim(),
    ])
}

/// "use/limit" of one resource: - for no reading or no limit.
fn used(
    usage: Option<PodResources>,
    limits: PodResources,
    of: fn(&PodResources) -> i64,
    show: fn(i64) -> String,
) -> String {
    let now = usage.map_or_else(|| "-".to_string(), |u| show(of(&u)));
    let max = match of(&limits) {
        0 => "-".to_string(),
        n => show(n),
    };
    format!("{now}/{max}")
}

/// CPU millicores as Kubernetes writes them: 250m, or cores past one.
pub fn cpu(millis: i64) -> String {
    if millis < MILLIS_PER_CORE {
        return format!("{millis}m");
    }
    decimal(millis, MILLIS_PER_CORE)
}

/// Memory in MiB, or GiB past one.
pub fn memory(bytes: i64) -> String {
    if bytes < GIB {
        return format!("{}Mi", bytes / MIB);
    }
    format!("{}Gi", decimal(bytes, GIB))
}

/// n / unit rounded to one decimal, without a trailing .0.
fn decimal(n: i64, unit: i64) -> String {
    let tenths = n.saturating_mul(10).saturating_add(unit / 2) / unit;
    match tenths % 10 {
        0 => format!("{}", tenths / 10),
        d => format!("{}.{d}", tenths / 10),
    }
}

#[cfg(test)]
#[path = "pods_test.rs"]
mod tests;
