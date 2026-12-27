use ratatui::Terminal;
use ratatui::backend::TestBackend;

use super::*;
use crate::api::model::{PullRequest, RunEnd, TaskTag};
use crate::app::App;
use crate::fixtures::{on_task, summary};
use crate::stream::Event;

const NARROW: u16 = 100;
const WIDE: u16 = 140;
/// The narrowest page that shows the details beside the thread.
const WIDE_FROM: u16 = 120;
const HEIGHT: u16 = 30;
const PANE: usize = 40;

fn run(name: &str, state: &str, phase: Option<&str>, end: Option<RunEnd>) -> Run {
    Run {
        name: name.into(),
        family: "task".into(),
        agent: None,
        state: state.into(),
        phase: phase.map(str::to_owned),
        created_at: "2026-12-23T10:00:00Z".into(),
        end,
    }
}

fn end(phase: &str, message: Option<&str>, seconds: Option<i64>) -> RunEnd {
    RunEnd {
        phase: phase.into(),
        message: message.map(str::to_owned),
        duration_seconds: seconds,
        head_sha: None,
        exit_code: None,
        reason: None,
    }
}

/// Task 151's page with every field of the pane set.
fn full() -> App {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    t.effort = Some("high".into());
    t.priority = Some("URGENT".into());
    t.tags = vec![
        TaskTag {
            name: "ui".into(),
            color: "#ff0000".into(),
        },
        TaskTag {
            name: "cli".into(),
            color: "not a colour".into(),
        },
    ];
    t.local = true;
    t.auto_merge = true;
    t.snoozed_until = Some("2026-12-25T08:00:00Z".into());
    t.open_blockers = 2;
    t.cost = TaskCost {
        status: "PARTIAL".into(),
        cost_usd: Some("1.25".into()),
        omitted_runs: 0,
    };
    t.pull_requests = vec![PullRequest {
        repository: "sperano/gordctl".into(),
        number: 4,
        url: "https://github.com/sperano/gordctl/pull/4".into(),
    }];
    t.relations.blocked_by = vec![summary("150", "Shared UI")];
    t.relations.subtasks = vec![summary("152", "Sub")];
    t.runs = vec![
        run("r2", "active", Some("Running"), None),
        run(
            "r1",
            "finished",
            Some("Failed"),
            Some(end("Failed", Some("pod evicted"), Some(75))),
        ),
    ];
    a
}

fn texts(lines: &[Line]) -> Vec<String> {
    lines.iter().map(ToString::to_string).collect()
}

#[test]
fn the_pane_lists_fields_links_and_runs() {
    let a = full();
    let (lines, items) = super::lines(a.task.as_ref().unwrap(), PANE);
    let rows = texts(&lines);
    let want = [
        "status   running",
        "mode     do",
        "agent    claude-opus",
        "effort   high",
        "priority urgent",
        "tags     ui cli",
        "flags    local, merge when green",
        "snoozed  until 2026-12-25 08:00",
        "blockers 2 open",
        "cost     $1.25 (partial)",
        "",
        "Pull requests",
        "  sperano/gordctl#4",
        "",
        "Subtasks",
        "  #152 Sub · waiting on you",
        "",
        "Blocked by",
        "  #150 Shared UI · waiting on you",
        "",
        "Runs",
        "r2 active · Running",
        "r1 Failed · 1m 15s",
        "  pod evicted",
    ];
    assert_eq!(rows, want);
    assert_eq!(items, [12, 15, 18], "in links' order");
    assert_eq!(
        lines[5].spans[1].style.fg,
        Some(Color::Rgb(0xff, 0, 0)),
        "a tag in its colour"
    );
    assert_eq!(lines[5].spans[3].style.fg, Some(Color::Reset));
}

#[test]
fn unset_fields_show_a_dash_and_the_optional_rows_go() {
    let a = on_task(&["ASK"]);
    let (lines, items) = super::lines(a.task.as_ref().unwrap(), PANE);
    assert_eq!(
        texts(&lines),
        [
            "status   running",
            "mode     do",
            "agent    claude-opus",
            "effort   —",
            "priority —",
            "cost     unknown",
        ]
    );
    assert!(items.is_empty());
}

#[test]
fn the_live_fields_follow_the_streams_summary() {
    let mut a = on_task(&["ASK"]);
    let mut s = summary("151", "Rust TUI");
    s.status = "REVIEW".into();
    s.agent = None;
    a.task.as_mut().unwrap().apply(Event::Task(s));
    let (lines, _) = super::lines(a.task.as_ref().unwrap(), PANE);
    assert_eq!(
        texts(&lines[..3]),
        ["status   review", "mode     do", "agent    —"]
    );
}

#[test]
fn the_selection_is_marked_only_while_focused() {
    let mut a = full();
    let (lines, _) = super::lines(a.task.as_ref().unwrap(), PANE);
    assert!(!texts(&lines).iter().any(|r| r.starts_with(SELECTED)));
    let t = a.task.as_mut().unwrap();
    t.focus = Focus::Details;
    t.details_selected = 1;
    let (lines, items) = super::lines(t, PANE);
    let rows = texts(&lines);
    assert_eq!(rows[items[1]], "▸ #152 Sub · waiting on you");
    assert!(
        lines[items[1]]
            .style
            .add_modifier
            .contains(ratatui::style::Modifier::REVERSED)
    );
    assert_eq!(rows.iter().filter(|r| r.starts_with(SELECTED)).count(), 1);
}

#[test]
fn long_rows_are_cut_to_the_pane() {
    let mut a = full();
    let t = a.task.as_mut().unwrap();
    t.task.as_mut().unwrap().relations.subtasks = vec![summary("152", &"x".repeat(80))];
    let (lines, items) = super::lines(t, PANE);
    for l in &lines {
        assert!(l.width() <= PANE, "{l}");
    }
    let row = lines[items[1]].to_string();
    assert!(row.ends_with("… · waiting on you"), "{row}");
}

#[test]
fn wide_glyphs_are_cut_by_columns() {
    let mut a = full();
    let t = a.task.as_mut().unwrap();
    t.task.as_mut().unwrap().relations.subtasks = vec![summary("152", &"日".repeat(40))];
    let (lines, items) = super::lines(t, PANE);
    for l in &lines {
        assert!(l.width() <= PANE, "{l}");
    }
    let row = lines[items[1]].to_string();
    assert_eq!(row, format!("  #152 {}… · waiting on you", "日".repeat(7)));
    assert_eq!(lines[items[1]].width(), PANE - 1, "no glyph split");
}

#[test]
fn a_run_message_is_cut_by_columns_after_its_mark() {
    let mut a = full();
    let t = a.task.as_mut().unwrap();
    let message = "日".repeat(40);
    t.task.as_mut().unwrap().runs = vec![run(
        "r1",
        "finished",
        Some("Failed"),
        Some(end("Failed", Some(&message), None)),
    )];
    let (lines, _) = super::lines(t, PANE);
    let row = lines
        .iter()
        .find(|l| l.to_string().contains('日'))
        .expect("the run's message row");
    assert_eq!(row.to_string(), format!("  {}…", "日".repeat(18)));
    assert_eq!(row.width(), PANE - 1, "no glyph split");
}

#[test]
fn each_flag_has_its_word() {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    assert!(flags(t).is_empty());
    t.manual_steps = true;
    assert_eq!(flags(t), ["manual steps"]);
    t.manual_steps = false;
    t.fix_suggestions = true;
    assert_eq!(flags(t), ["fix suggestions"]);
    t.local = true;
    t.manual_steps = true;
    t.auto_merge = true;
    assert_eq!(
        flags(t),
        [
            "local",
            "manual steps",
            "fix suggestions",
            "merge when green"
        ]
    );
}

#[test]
fn cost_says_how_complete_it_is() {
    let c = |status: &str, usd: Option<&str>, omitted| {
        cost(&TaskCost {
            status: status.into(),
            cost_usd: usd.map(str::to_owned),
            omitted_runs: omitted,
        })
    };
    assert_eq!(c("COMPLETE", Some("0.42"), 0), "$0.42");
    assert_eq!(
        c("PARTIAL", Some("0.42"), 3),
        "$0.42 (partial), 3 older runs left out"
    );
    assert_eq!(c("UNKNOWN", None, 0), "unknown");
    assert_eq!(c("UNKNOWN", None, 2), "unknown, 2 older runs left out");
}

#[test]
fn runs_say_how_they_ended() {
    assert_eq!(
        run_outcome(&run("r", "submitting", None, None)),
        "submitting"
    );
    assert_eq!(
        run_outcome(&run(
            "r",
            "finished",
            Some("Succeeded"),
            Some(end("Succeeded", None, None))
        )),
        "Succeeded"
    );
    assert_eq!(duration(0), "0s");
    assert_eq!(duration(59), "59s");
    assert_eq!(duration(60), "1m 0s");
    assert_eq!(duration(3599), "59m 59s");
    assert_eq!(duration(3600 + 120 + 5), "1h 2m");
}

#[test]
fn snooze_reads_both_kinds() {
    let mut a = on_task(&["ASK"]);
    let t = a.task.as_mut().unwrap().task.as_mut().unwrap();
    assert_eq!(snooze(t), None);
    t.snoozed_until_unblocked = true;
    assert_eq!(snooze(t).as_deref(), Some("until unblocked"));
    t.snoozed_until = Some("2026-12-25T08:00:00Z".into());
    assert_eq!(
        snooze(t).as_deref(),
        Some("until 2026-12-25 08:00 or unblocked")
    );
}

#[test]
fn the_window_keeps_the_selection_in_view() {
    assert_eq!(first_shown(50, 10, None), 0, "unfocused: the top");
    assert_eq!(first_shown(50, 10, Some(3)), 0);
    assert_eq!(first_shown(50, 10, Some(20)), 15, "near the middle");
    assert_eq!(first_shown(50, 10, Some(49)), 40, "not past the end");
    assert_eq!(first_shown(5, 10, Some(4)), 0, "all fits");
}

/// The screen app draws at width, one string per row.
fn screen(app: &App, width: u16) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(width, HEIGHT)).unwrap();
    t.draw(|f| crate::ui::draw(f, app, true, &mut crate::ui::Cache::default()))
        .unwrap();
    let buf = t.backend().buffer();
    (0..HEIGHT)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect()
}

/// The task page of app drawn alone at width, one string per row: the
/// whole screen refuses a width under `MIN_WIDTH`, the page does not.
fn page(app: &App, width: u16) -> Vec<String> {
    let mut t = Terminal::new(TestBackend::new(width, HEIGHT)).unwrap();
    t.draw(|f| {
        let area = f.area();
        let cache = &mut crate::ui::Cache::default();
        crate::ui::task::draw(f, area, app.task.as_ref(), cache);
    })
    .unwrap();
    let buf = t.backend().buffer();
    (0..HEIGHT)
        .map(|y| (0..width).map(|x| buf[(x, y)].symbol()).collect::<String>())
        .collect()
}

fn has(rows: &[String], want: &str) -> bool {
    rows.iter().any(|r| r.contains(want))
}

#[test]
fn a_wide_page_shows_the_details_beside_the_thread() {
    let a = full();
    let rows = screen(&a, WIDE);
    assert!(has(&rows, "┌ Thread "), "{rows:#?}");
    assert!(has(&rows, "┌ Details "), "{rows:#?}");
    assert!(has(&rows, "│priority urgent"), "{rows:#?}");
}

#[test]
fn the_details_sit_beside_the_thread_from_120_columns() {
    let a = full();
    let rows = page(&a, WIDE_FROM - 1);
    assert!(!has(&rows, "Details"), "{rows:#?}");
    let rows = page(&a, WIDE_FROM);
    assert!(has(&rows, "┌ Thread "), "{rows:#?}");
    assert!(has(&rows, "┌ Details "), "{rows:#?}");
}

#[test]
fn a_narrow_page_shows_the_details_in_place_of_the_thread_on_demand() {
    let mut a = full();
    let rows = page(&a, NARROW);
    assert!(has(&rows, "┌ Thread "));
    assert!(!has(&rows, "Details"), "{rows:#?}");
    a.task.as_mut().unwrap().focus = Focus::Details;
    let rows = page(&a, NARROW);
    assert!(has(&rows, "┌ Details "), "{rows:#?}");
    assert!(!has(&rows, "Thread"), "{rows:#?}");
    assert!(has(&rows, "│priority urgent"));
}

#[test]
fn a_tall_pane_scrolls_to_the_selection() {
    let mut a = full();
    let t = a.task.as_mut().unwrap();
    let many: Vec<_> = (0..40)
        .map(|i| summary(&format!("{}", 200 + i), "Rel"))
        .collect();
    t.task.as_mut().unwrap().relations.related = many;
    t.focus = Focus::Details;
    t.last_detail();
    let rows = page(&a, NARROW);
    assert!(has(&rows, "▸ #239 Rel"), "{rows:#?}");
    assert!(!has(&rows, "status   "), "the top scrolled away");
}
