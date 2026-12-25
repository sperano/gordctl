use super::*;
use crate::fixtures::{raw_event, raw_page};

const PAGE: u64 = RUN_EVENT_PAGE as u64;

/// An output of stream "u" drawn 40 wide and 5 rows high.
fn output(follow: bool, streamed: bool) -> Output {
    let o = Output::new("u".into(), follow, streamed);
    o.width.set(40);
    o.height.set(5);
    o
}

/// Sends the read o wants as request and answers it with page; the read.
fn read(o: &mut Output, request: u64, page: RunEventPage) -> Read {
    let r = o.want().expect("a read is wanted");
    o.requested(request, r);
    assert!(o.answered(request, Ok(page)));
    r
}

/// The full page of events after `after`, at positions after+1 on.
fn full_after(after: u64) -> RunEventPage {
    raw_page(after + 1..=after + PAGE, true)
}

fn positions(o: &Output) -> (u64, u64, usize) {
    let first = o.items().next().map_or(0, |i| i.pos);
    let last = o.items().next_back().map_or(0, |i| i.pos);
    (first, last, o.len())
}

#[test]
fn a_finished_run_is_read_from_its_start_a_page_at_a_time_as_scrolled() {
    let mut o = output(false, false);
    let r = read(&mut o, 1, full_after(0));
    assert_eq!(
        r,
        Read {
            after: 0,
            dir: Dir::Next
        }
    );
    assert_eq!(positions(&o), (1, PAGE, RUN_EVENT_PAGE));
    assert_eq!(o.want(), None, "the start is far from the end");
    o.show_pos(PAGE - 10);
    assert_eq!(
        o.want(),
        Some(Read {
            after: PAGE,
            dir: Dir::Next
        })
    );
    read(&mut o, 2, raw_page(PAGE + 1..=PAGE + 3, false));
    assert!(!o.later(), "a short page is the end");
    o.show_pos(PAGE + 3);
    assert_eq!(o.want(), None);
}

#[test]
fn an_answer_to_another_read_changes_nothing() {
    let mut o = output(false, false);
    let r = o.want().unwrap();
    o.requested(1, r);
    assert!(o.reading());
    assert_eq!(o.want(), None, "one read at a time");
    assert!(!o.answered(2, Ok(full_after(0))));
    assert_eq!(o.len(), 0);
    let mut far = output(true, false);
    for i in 0..=MAX_HELD_CHUNKS as u64 {
        read(&mut far, i + 1, full_after(i * PAGE));
    }
    let r = far.want().unwrap();
    far.requested(50, r);
    far.jump_start();
    assert!(
        !far.answered(50, Ok(full_after(r.after))),
        "dropped by the jump"
    );
    assert_eq!(far.len(), 0);
    let mut idle = output(false, false);
    assert!(!idle.answered(1, Ok(full_after(0))), "none in flight");
}

/// Following reads on to the end; past `MAX_HELD_CHUNKS` the oldest
/// chunks go, and scrolling back to the start reads them again from
/// the position they were read after.
#[test]
fn held_chunks_are_bounded_and_read_again_when_scrolled_back() {
    let mut o = output(true, false);
    let chunks = MAX_HELD_CHUNKS as u64 + 2;
    for i in 0..chunks {
        let r = read(&mut o, i + 1, full_after(i * PAGE));
        assert_eq!(r.after, i * PAGE);
    }
    let r = read(&mut o, 99, raw_page([chunks * PAGE + 1], false));
    assert_eq!(r.after, chunks * PAGE);
    assert_eq!(o.want(), None, "the end is held");
    let held = MAX_HELD_CHUNKS * RUN_EVENT_PAGE;
    let (first, last, len) = positions(&o);
    assert!(len <= held + 1, "{len}");
    assert_eq!(last, chunks * PAGE + 1);
    o.scroll_up(1);
    o.show_pos(first);
    let r = o.want().unwrap();
    assert_eq!(
        r,
        Read {
            after: first - 1 - PAGE,
            dir: Dir::Prev
        }
    );
    o.requested(100, r);
    assert!(o.answered(100, Ok(full_after(r.after))));
    let (new_first, new_last, len) = positions(&o);
    assert_eq!(new_first, first - PAGE);
    assert!(len <= held, "{len}");
    assert!(new_last < last, "the newest chunk went");
    assert!(o.later());
}

#[test]
fn the_start_and_the_tail_jump_to_their_chunks() {
    let mut o = output(true, false);
    for i in 0..=MAX_HELD_CHUNKS as u64 {
        read(&mut o, i + 1, full_after(i * PAGE));
    }
    o.jump_start();
    assert!(!o.follow);
    assert_eq!(o.len(), 0, "the held chunks go: chunk 0 is not among them");
    assert_eq!(
        o.want(),
        Some(Read {
            after: 0,
            dir: Dir::Next
        })
    );
    read(&mut o, 20, full_after(0));
    o.jump_tail();
    assert!(o.follow);
    let last_known = MAX_HELD_CHUNKS as u64 * PAGE;
    assert_eq!(
        o.want(),
        Some(Read {
            after: last_known,
            dir: Dir::Next
        }),
        "reading resumes at the newest chunk read"
    );
}

#[test]
fn a_streamed_live_run_is_taken_from_the_stream_and_bounded() {
    let mut o = output(true, true);
    assert_eq!(o.want(), None);
    let n = (MAX_HELD_CHUNKS as u64 + 1) * PAGE + 5;
    for pos in 1..=n {
        o.streamed(pos, &raw_event("x"));
    }
    o.streamed(3, &raw_event("replayed"));
    let (first, last, len) = positions(&o);
    assert_eq!(last, n);
    assert_eq!(first, 2 * PAGE + 1);
    assert_eq!(len, (MAX_HELD_CHUNKS - 1) * RUN_EVENT_PAGE + 5);
    o.show_pos(first);
    assert_eq!(
        o.want(),
        Some(Read {
            after: PAGE,
            dir: Dir::Prev
        })
    );
}

/// Scrolled up with its window full, the pane lets the end go rather
/// than the events shown; it is read again when scrolled to.
#[test]
fn scrolled_up_a_full_window_lets_the_streams_end_go() {
    let mut o = output(true, true);
    let n = MAX_HELD_CHUNKS as u64 * PAGE;
    for pos in 1..=n {
        o.streamed(pos, &raw_event("x"));
    }
    o.show_pos(1);
    o.streamed(n + 1, &raw_event("x"));
    assert_eq!(positions(&o), (1, n, MAX_HELD_CHUNKS * RUN_EVENT_PAGE));
    assert!(o.later());
    o.show_pos(n);
    assert_eq!(
        o.want(),
        Some(Read {
            after: n,
            dir: Dir::Next
        })
    );
}

#[test]
fn stream_events_during_a_read_are_applied_once_it_reaches_the_end() {
    let mut o = output(true, false);
    let r = o.want().unwrap();
    o.requested(1, r);
    o.streamed(3, &raw_event("x"));
    o.streamed(4, &raw_event("x"));
    assert!(o.answered(1, Ok(raw_page(1..=3, false))));
    assert_eq!(positions(&o), (1, 4, 4));
    assert_eq!(o.want(), None);
    o.streamed(5, &raw_event("x"));
    assert_eq!(positions(&o), (1, 5, 5), "at the end, the stream appends");

    let mut full = output(true, false);
    let r = full.want().unwrap();
    full.requested(1, r);
    full.streamed(PAGE + 1, &raw_event("x"));
    assert!(full.answered(1, Ok(full_after(0))));
    assert_eq!(
        positions(&full),
        (1, PAGE, RUN_EVENT_PAGE),
        "not at the end: read by pages"
    );

    let mut over = output(true, false);
    let r = over.want().unwrap();
    over.requested(1, r);
    for pos in 2..=MAX_BUFFERED as u64 + 2 {
        over.streamed(pos, &raw_event("x"));
    }
    assert!(over.answered(1, Ok(raw_page([1], false))));
    assert_eq!(positions(&over), (1, 1, 1));
    assert_eq!(
        over.want(),
        Some(Read {
            after: 1,
            dir: Dir::Next
        }),
        "past the buffer: read"
    );
}

#[test]
fn a_failed_read_waits_for_a_retry() {
    let mut o = output(false, false);
    let r = o.want().unwrap();
    o.requested(1, r);
    assert!(o.answered(1, Err("502".into())));
    assert_eq!(o.error.as_deref(), Some("502"));
    assert_eq!(o.want(), None);
    o.retry();
    assert_eq!(o.want(), Some(r));
}

#[test]
fn unreadable_events_are_shown_and_bad_positions_skipped() {
    let mut o = output(false, false);
    let page = RunEventPage {
        events: vec![
            crate::api::model::StoredRunEvent {
                pos: "1".into(),
                event: "{not json".into(),
            },
            crate::api::model::StoredRunEvent {
                pos: "x".into(),
                event: raw_event("bad pos").to_string(),
            },
            crate::api::model::StoredRunEvent {
                pos: "2".into(),
                event: serde_json::json!({"kind": "tool_progress", "toolProgress": {}}).to_string(),
            },
        ],
        next: None,
    };
    read(&mut o, 1, page);
    let lines: Vec<_> = o.items().map(|i| (i.pos, i.line.text.as_str())).collect();
    assert_eq!(lines, vec![(1, UNREADABLE)]);
    assert!(!o.later());
}

/// Events Gordon dropped since a chunk was read make its new read run
/// into the next chunk: those are not shown twice.
#[test]
fn a_chunk_read_again_stops_at_the_first_held() {
    let mut o = output(true, true);
    let n = (MAX_HELD_CHUNKS as u64 + 1) * PAGE;
    for pos in 1..=n {
        o.streamed(pos, &raw_event("x"));
    }
    o.show_pos(PAGE + 1);
    let r = o.want().unwrap();
    assert_eq!(
        r,
        Read {
            after: 0,
            dir: Dir::Prev
        }
    );
    o.requested(1, r);
    assert!(o.answered(1, Ok(raw_page(PAGE / 2..PAGE + PAGE / 2, true))));
    let (first, _, _) = positions(&o);
    assert_eq!(first, PAGE / 2);
    let shown: Vec<u64> = o.items().map(|i| i.pos).collect();
    let last = MAX_HELD_CHUNKS as u64 * PAGE;
    let want: Vec<u64> = (PAGE / 2..=PAGE).chain(PAGE + 1..=last).collect();
    assert_eq!(shown, want, "each position once, in order");
}

/// The stream's events that came during a read that failed are read by
/// pages after the retry, not lost.
#[test]
fn stream_events_during_a_failed_read_are_read_again() {
    let mut o = output(true, true);
    let n = (MAX_HELD_CHUNKS as u64 + 1) * PAGE;
    for pos in 1..=n {
        o.streamed(pos, &raw_event("x"));
    }
    assert!(!o.later());
    o.show_pos(PAGE + 1);
    let r = o.want().unwrap();
    assert_eq!(r.dir, Dir::Prev);
    o.requested(1, r);
    o.streamed(n + 1, &raw_event("x"));
    assert!(o.answered(1, Err("502".into())));
    assert!(o.later(), "the buffered event is still to read");
    o.retry();
    o.jump_tail();
    assert_eq!(
        o.want(),
        Some(Read {
            after: n,
            dir: Dir::Next
        })
    );
}

/// The full page after `after` with only its first event shown (the
/// rest a tool's progress).
fn sparse_after(after: u64) -> RunEventPage {
    let progress = serde_json::json!({"kind": "tool_progress", "toolProgress": {}}).to_string();
    let events = (after + 1..=after + PAGE)
        .map(|p| crate::api::model::StoredRunEvent {
            pos: p.to_string(),
            event: if p == after + 1 {
                raw_event("x").to_string()
            } else {
                progress.clone()
            },
        })
        .collect();
    RunEventPage {
        events,
        next: Some((after + PAGE).to_string()),
    }
}

/// A read past the bound keeps the oldest chunk while it holds the first
/// row shown, one chunk over the bound at most; past it, the first row
/// shown moves to the first event left.
#[test]
fn reading_on_keeps_the_chunk_of_the_first_row_shown() {
    let mut o = output(false, false);
    for i in 0..MAX_HELD_CHUNKS as u64 {
        read(&mut o, i + 1, sparse_after(i * PAGE));
    }
    o.show_pos(1);
    let past = MAX_HELD_CHUNKS as u64;
    read(&mut o, past + 1, sparse_after(past * PAGE));
    assert_eq!(positions(&o), (1, past * PAGE + 1, MAX_HELD_CHUNKS + 1));
    read(&mut o, past + 2, sparse_after((past + 1) * PAGE));
    assert_eq!(
        positions(&o),
        (PAGE + 1, (past + 1) * PAGE + 1, MAX_HELD_CHUNKS + 1),
        "one chunk over the bound at most"
    );
    assert_eq!(
        o.top,
        Some(Anchor {
            pos: PAGE + 1,
            line: 0
        })
    );
}

/// With no row anchored (scrolled to the start, not following), the
/// oldest chunk counts as shown: a read past the bound keeps it, one
/// chunk over at most, and the next drops it, the first row shown
/// moving to the first event left.
#[test]
fn reading_on_unanchored_keeps_the_oldest_chunk_once() {
    let mut o = output(false, false);
    for i in 0..MAX_HELD_CHUNKS as u64 {
        read(&mut o, i + 1, sparse_after(i * PAGE));
    }
    assert_eq!(o.top, None);
    let past = MAX_HELD_CHUNKS as u64;
    read(&mut o, past + 1, sparse_after(past * PAGE));
    assert_eq!(positions(&o), (1, past * PAGE + 1, MAX_HELD_CHUNKS + 1));
    read(&mut o, past + 2, sparse_after((past + 1) * PAGE));
    assert_eq!(
        positions(&o),
        (PAGE + 1, (past + 1) * PAGE + 1, MAX_HELD_CHUNKS + 1)
    );
    assert_eq!(
        o.top,
        Some(Anchor {
            pos: PAGE + 1,
            line: 0
        })
    );
}
