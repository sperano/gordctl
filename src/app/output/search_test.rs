use serde_json::json;

use super::super::{MAX_HELD_CHUNKS, RUN_EVENT_PAGE};
use super::*;
use crate::fixtures::raw_event;

fn output(texts: &[&str]) -> Output {
    let mut o = Output::new("u".into(), true, true);
    o.width.set(40);
    o.height.set(2);
    for (i, t) in texts.iter().enumerate() {
        o.streamed(i as u64 + 1, &raw_event(t));
    }
    o
}

#[test]
fn a_search_shows_the_first_match_from_the_top_shown_and_wraps() {
    let mut o = output(&["Cargo test", "ok", "cargo build", "done"]);
    o.show_pos(2);
    assert_eq!(o.search("  CARGO "), Some(2));
    assert_eq!((o.current, o.match_index()), (Some(3), Some(2)));
    assert_eq!(o.top.map(|a| a.pos), Some(3));
    assert!(!o.follow);
    assert!(o.next_match(true));
    assert_eq!(o.current, Some(1), "wraps to the first");
    assert!(o.next_match(false));
    assert_eq!(o.current, Some(3), "wraps to the last");
    assert!(o.next_match(false));
    assert_eq!(o.current, Some(1));
}

#[test]
fn a_search_reads_folded_details_and_follows_new_events() {
    let mut o = output(&["start"]);
    o.streamed(
        2,
        &json!({"kind": "tool_result", "toolResult": {"callId": "1", "status": "ok", "output": "line\nneedle here"}}),
    );
    assert_eq!(o.search("needle"), Some(1));
    assert_eq!(o.current, Some(2));
    o.jump_tail();
    o.streamed(3, &raw_event("another needle"));
    assert_eq!(o.matches, vec![2, 3]);
    assert_eq!(o.search("nothing"), Some(0));
    assert_eq!(o.current, None);
    assert!(!o.next_match(true));
    assert_eq!(o.search("  "), None);
    assert_eq!(o.query, None);
}

#[test]
fn matches_follow_the_chunks_held() {
    let n = (MAX_HELD_CHUNKS + 1) * RUN_EVENT_PAGE;
    let mut o = output(&[]);
    o.query = Some("x".into());
    for pos in 1..=n as u64 {
        o.streamed(pos, &raw_event("x"));
    }
    assert_eq!(o.matches.len(), MAX_HELD_CHUNKS * RUN_EVENT_PAGE);
    assert_eq!(o.matches.first(), Some(&(RUN_EVENT_PAGE as u64 + 1)));
    o.current = Some(1);
    o.keep_held_matches();
    assert_eq!(o.current, None, "a match no longer held is not current");
    let mut empty = output(&[]);
    empty.matches = vec![1];
    empty.keep_held_matches();
    assert!(empty.matches.is_empty());
}
