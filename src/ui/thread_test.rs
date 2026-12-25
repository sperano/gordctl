use std::rc::Rc;

use ratatui::text::Line;

use super::*;
use crate::api::model::Draft;
use crate::app::thread::TaskView;
use crate::fixtures::{entry, task};

fn text(lines: &[Line]) -> Vec<String> {
    lines
        .iter()
        .map(|l| l.spans.iter().map(|s| s.content.as_ref()).collect())
        .collect()
}

/// Every line of t's thread at width, rendered afresh.
fn lines(t: &TaskView, width: usize) -> Vec<String> {
    let all = blocks(t, width, &mut Cache::default());
    text(&window(&all, usize::MAX, 0))
}

#[test]
fn imported_html_is_rendered_and_bodies_wrap() {
    let mut e = entry("1", "comment", "<p>one</p><p>two <b>words</b></p>", None);
    e.source = "vikunja".into();
    let mut t = TaskView::new("1".into(), 1);
    let mut read = task("1", &[], vec![e]);
    read.description = Some("<ul><li>desc</li></ul>".into());
    read.description_format = "HTML".into();
    t.loaded(read, true);
    assert_eq!(
        lines(&t, 9),
        vec![
            "Description",
            "  • desc",
            "",
            "(older entries than these are not shown)",
            "2026-12-23 10:00 owner · comment",
            "  one",
            "",
            "  two",
            "  words",
            ""
        ]
    );
}

#[test]
fn markdown_bodies_are_rendered_not_shown_as_source() {
    let mut t = TaskView::new("1".into(), 1);
    let mut read = task(
        "1",
        &[],
        vec![entry("1", "comment", "# Plan\n\n- **a**", None)],
    );
    read.description = Some("`x` and *y*".into());
    t.loaded(read, false);
    let all = blocks(&t, 40, &mut Cache::default());
    let shown = window(&all, usize::MAX, 0);
    assert_eq!(
        text(&shown),
        vec![
            "Description",
            "  x and y",
            "",
            "2026-12-23 10:00 owner · comment",
            "  Plan",
            "",
            "  • a",
            ""
        ]
    );
    let bold = &shown[6].spans[2];
    assert_eq!(bold.content, "a");
    assert!(
        bold.style
            .add_modifier
            .contains(ratatui::style::Modifier::BOLD)
    );
}

#[test]
fn an_entrys_detail_follows_its_kind() {
    let mut e = entry("1", "owner_message", "go", None);
    e.detail = "ask".into();
    let mut t = TaskView::new("1".into(), 1);
    let mut read = task("1", &[], vec![e]);
    read.description = None;
    t.loaded(read, false);
    assert_eq!(
        lines(&t, 40),
        vec!["2026-12-23 10:00 owner · owner_message ask", "  go", ""]
    );
}

#[test]
fn an_entry_is_rendered_once_for_a_page_and_a_width() {
    let mut t = TaskView::new("1".into(), 1);
    let mut read = task("1", &[], vec![entry("1", "comment", "one", None)]);
    read.description = None;
    t.loaded(read, false);
    let mut cache = Cache::default();
    let first = blocks(&t, 40, &mut cache);
    let again = blocks(&t, 40, &mut cache);
    assert!(Rc::ptr_eq(&first[0], &again[0]));
    let wider = blocks(&t, 50, &mut cache);
    assert!(!Rc::ptr_eq(&first[0], &wider[0]));
    let mut other_page = t.clone();
    other_page.generation = 2;
    let reread = blocks(&other_page, 50, &mut cache);
    assert!(!Rc::ptr_eq(&wider[0], &reread[0]));
}

#[test]
fn a_streaming_draft_is_rendered_again_when_its_text_grows() {
    let mut t = TaskView::new("1".into(), 1);
    let mut read = task("1", &[], vec![]);
    read.description = None;
    t.loaded(read, false);
    let draft = |body: &str| Draft {
        key: "k".into(),
        author: "ask".into(),
        body: body.into(),
        at: "2026-12-23T10:00:00Z".into(),
    };
    t.drafts.insert("k".into(), draft("Hel"));
    let mut cache = Cache::default();
    let shown = blocks(&t, 40, &mut cache);
    assert_eq!(text(&shown[0])[1], "  Hel");
    t.drafts.insert("k".into(), draft("Hello **you**"));
    let shown = blocks(&t, 40, &mut cache);
    assert_eq!(text(&shown[0])[1], "  Hello you");
}

#[test]
fn window_shows_the_tail_scrolled_up_and_clamped_to_the_top() {
    let one: Vec<Line<'static>> = (0..4).map(|i| Line::from(i.to_string())).collect();
    let two: Vec<Line<'static>> = (4..10).map(|i| Line::from(i.to_string())).collect();
    let all: Blocks = vec![Rc::from(one), Rc::from(two)];
    assert_eq!(text(&window(&all, 3, 0)), vec!["7", "8", "9"]);
    assert_eq!(text(&window(&all, 3, 2)), vec!["5", "6", "7"]);
    assert_eq!(text(&window(&all, 3, 50)), vec!["0", "1", "2"]);
    assert_eq!(
        text(&window(&all, 20, 5)),
        (0..10).map(|i| i.to_string()).collect::<Vec<_>>()
    );
    assert_eq!(line_count(&all), 10);
    assert!(window(&[], 3, 0).is_empty());
}
