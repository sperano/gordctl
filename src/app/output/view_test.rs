use serde_json::json;

use super::*;
use crate::fixtures::raw_event;
use crate::runevent::{Kind, Line};

/// An output drawn width wide and height high, its stream having sent
/// events (position, event) in order.
fn output(width: usize, height: usize, events: &[(u64, serde_json::Value)]) -> Output {
    let mut o = Output::new("u".into(), true, true);
    o.width.set(width);
    o.height.set(height);
    for (pos, e) in events {
        o.streamed(*pos, e);
    }
    o
}

fn texts(o: &Output) -> Vec<String> {
    o.visible().into_iter().map(|(_, t)| t).collect()
}

fn numbered(n: u64) -> Vec<(u64, serde_json::Value)> {
    (1..=n).map(|p| (p, raw_event(&format!("e{p}")))).collect()
}

fn tool(pos: u64, output: &str) -> (u64, serde_json::Value) {
    (
        pos,
        json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": output}}),
    )
}

#[test]
fn a_folded_tool_says_what_it_hides_and_unfolded_shows_it_indented() {
    let item = Item {
        pos: 1,
        line: Line {
            kind: Kind::Result,
            text: "◂ ok: a".into(),
            detail: Some("a\nb".into()),
        },
    };
    assert_eq!(rows_of(&item, 40, false), vec!["◂ ok: a [+2 lines]"]);
    assert_eq!(rows_of(&item, 40, true), vec!["◂ ok: a", "  a", "  b"]);
    let one = Item {
        line: Line {
            detail: Some("x".into()),
            ..item.line.clone()
        },
        ..item.clone()
    };
    assert_eq!(rows_of(&one, 40, false), vec!["◂ ok: a [+1 line]"]);
    let empty = Item {
        line: Line {
            text: String::new(),
            detail: None,
            ..item.line
        },
        ..item
    };
    assert_eq!(
        rows_of(&empty, 0, false),
        vec![String::new()],
        "at least one row"
    );
}

#[test]
fn following_shows_the_last_rows_and_scrolling_up_stops_it() {
    let mut o = output(40, 3, &numbered(10));
    assert_eq!(texts(&o), ["e8", "e9", "e10"]);
    o.scroll_up(2);
    assert!(!o.follow);
    assert_eq!(texts(&o), ["e6", "e7", "e8"]);
    o.streamed(11, &raw_event("e11"));
    assert_eq!(texts(&o), ["e6", "e7", "e8"], "what is shown stays");
    o.scroll_up(100);
    assert_eq!(texts(&o), ["e1", "e2", "e3"], "no further than the top");
    o.scroll_down(1);
    assert_eq!(texts(&o), ["e2", "e3", "e4"]);
    o.scroll_down(100);
    assert_eq!(
        texts(&o),
        ["e9", "e10", "e11"],
        "no further than the bottom"
    );
    assert!(!o.follow, "only the tail key follows again");
    o.jump_tail();
    o.streamed(12, &raw_event("e12"));
    assert_eq!(texts(&o), ["e10", "e11", "e12"]);
    o.scroll_down(1);
    assert!(o.follow, "scrolling down while following changes nothing");
}

#[test]
fn scrolling_moves_row_by_row_through_an_unfolded_tool() {
    let mut events = numbered(2);
    events.push(tool(3, "a\nb\nc"));
    events.push((4, raw_event("e4")));
    let mut o = output(40, 2, &events);
    o.toggle_fold();
    assert_eq!(texts(&o), ["  c", "e4"]);
    o.scroll_up(1);
    assert_eq!(texts(&o), ["  b", "  c"]);
    o.scroll_up(3);
    assert_eq!(texts(&o), ["e2", "◂ ok: a"]);
    assert_eq!(o.top, Some(Anchor { pos: 2, line: 0 }));
    o.scroll_down(2);
    assert_eq!(o.top, Some(Anchor { pos: 3, line: 1 }));
    o.toggle_fold();
    assert_eq!(
        o.top,
        Some(Anchor { pos: 3, line: 0 }),
        "folding keeps the event"
    );
    assert_eq!(texts(&o), ["◂ ok: a [+3 lines]", "e4"]);
}

#[test]
fn an_anchor_whose_event_went_falls_back_to_the_first() {
    let mut o = output(40, 2, &numbered(5));
    o.top = Some(Anchor { pos: 99, line: 3 });
    o.follow = false;
    assert_eq!(texts(&o), ["e1", "e2"]);
    assert_eq!(o.anchor_index(), 0);
    let empty = output(40, 2, &[]);
    assert!(empty.visible().is_empty());
}

#[test]
fn a_short_output_shows_from_its_first_row() {
    let mut o = output(40, 5, &numbered(2));
    assert_eq!(texts(&o), ["e1", "e2"]);
    o.scroll_up(1);
    assert_eq!(texts(&o), ["e1", "e2"]);
    o.scroll_down(1);
    assert_eq!(o.top, Some(Anchor { pos: 1, line: 0 }));
}
