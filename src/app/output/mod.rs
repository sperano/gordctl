//! The run pane's output of one stream, read by pages (`runEvents`) and
//! kept live by the task stream, within a bounded window: at most
//! `MAX_HELD_CHUNKS` chunks of `RUN_EVENT_PAGE` events are held (one
//! more while the oldest holds the first row shown). Gordon
//! pages forward only (after a position), so the position each chunk was
//! read after is remembered: a chunk dropped off either end is read
//! again from it when the pane is scrolled back to it.

mod search;
mod view;

use std::cell::Cell;
use std::collections::VecDeque;

use serde_json::Value;

use crate::api::model::RunEventPage;
use crate::api::ops::RUN_EVENT_PAGE;
use crate::runevent::{self, Kind, Line};
pub use view::Anchor;

/// The most chunks held: the oldest go when a newer one is read (one
/// more stays while it holds the first row shown), the newest when an
/// older one is.
pub const MAX_HELD_CHUNKS: usize = 5;
/// How close to either end of what is held the pane may come before the
/// next chunk that way is read, in events shown.
pub const LOOKAHEAD_ITEMS: usize = 50;
/// The stream's events held while a read is in flight, at most: past it
/// they are read again by pages.
pub const MAX_BUFFERED: usize = RUN_EVENT_PAGE;
/// The line of an event Gordon stored that this client cannot read.
pub const UNREADABLE: &str = "(an event this client cannot read)";

/// One shown event: its position in the stream and its line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub pos: u64,
    pub line: Line,
}

/// The events of one page, as read again: those after `after`, up to
/// `RUN_EVENT_PAGE` of them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Chunk {
    after: u64,
    /// The position of its last event; after while it has none.
    last: u64,
    /// Its events, those the pane leaves out (a tool's progress) included.
    count: usize,
    items: Vec<Item>,
}

impl Chunk {
    fn new(after: u64) -> Self {
        Self {
            after,
            last: after,
            count: 0,
            items: Vec::new(),
        }
    }

    fn full(&self) -> bool {
        self.count >= RUN_EVENT_PAGE
    }
}

/// Which way a read goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Dir {
    /// The events after the last held.
    Next,
    /// The chunk before the first held, read again.
    Prev,
}

/// A read the output needs: the events after position after.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Read {
    pub after: u64,
    pub dir: Dir,
}

/// The stream's events held while a read is in flight, and whether
/// more came than `MAX_BUFFERED`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Buffer {
    events: Vec<(u64, Option<Line>)>,
    overflow: bool,
}

/// One stream's output in the run pane.
#[derive(Debug, Clone, PartialEq)]
pub struct Output {
    pub uid: String,
    /// The position chunk i of the stream was read after: chunk i is the
    /// `RUN_EVENT_PAGE` events after `starts[i]`.
    starts: Vec<u64>,
    /// The index in starts of the first chunk held.
    first: usize,
    chunks: VecDeque<Chunk>,
    /// Events may be stored after the last held: not known to be at the
    /// end.
    more: bool,
    /// The read in flight: its request number and way.
    pending: Option<(u64, Dir)>,
    /// The stream's events that came while a read was in flight.
    buffer: Buffer,
    /// The last read failed; no read starts until a key retries.
    pub error: Option<String>,
    /// Following the tail: the newest events are shown as they come.
    pub follow: bool,
    /// The first row shown while not following; None: the first held.
    pub top: Option<Anchor>,
    /// Tool calls and results show their input and output in full.
    pub unfolded: bool,
    /// The search: its text, lowercased, the held events matching it,
    /// by position, and the one shown.
    pub query: Option<String>,
    pub matches: Vec<u64>,
    pub current: Option<u64>,
    /// The pane's text width and rows, as last drawn (written by the view).
    pub width: Cell<usize>,
    pub height: Cell<usize>,
}

impl Output {
    /// The output of stream uid, following its tail with follow, else
    /// from its start. streamed says the task stream will send it from
    /// its first event: nothing is read but older chunks.
    pub fn new(uid: String, follow: bool, streamed: bool) -> Self {
        Self {
            uid,
            starts: vec![0],
            first: 0,
            chunks: VecDeque::from([Chunk::new(0)]),
            more: !streamed,
            pending: None,
            buffer: Buffer::default(),
            error: None,
            follow,
            top: None,
            unfolded: false,
            query: None,
            matches: Vec::new(),
            current: None,
            width: Cell::new(0),
            height: Cell::new(0),
        }
    }

    /// The events shown, oldest first.
    pub fn items(&self) -> impl DoubleEndedIterator<Item = &Item> + '_ {
        self.chunks.iter().flat_map(|c| c.items.iter())
    }

    /// How many events are shown.
    pub fn len(&self) -> usize {
        self.chunks.iter().map(|c| c.items.len()).sum()
    }

    /// The shown event at index i.
    pub fn item(&self, mut i: usize) -> Option<&Item> {
        for c in &self.chunks {
            if i < c.items.len() {
                return c.items.get(i);
            }
            i -= c.items.len();
        }
        None
    }

    /// The index of the shown event at pos.
    pub fn index_of(&self, pos: u64) -> Option<usize> {
        self.items().position(|it| it.pos == pos)
    }

    /// Newer events than those held may be stored.
    pub fn later(&self) -> bool {
        self.more
    }

    /// A read is in flight.
    pub fn reading(&self) -> bool {
        self.pending.is_some()
    }

    /// The position of the last event held.
    fn end_pos(&self) -> u64 {
        self.chunks.back().map_or(0, |c| c.last)
    }

    /// The read the pane needs now: newer events near the end (or while
    /// following), the chunk before near the start; None while one is in
    /// flight or the last failed.
    pub fn want(&self) -> Option<Read> {
        if self.pending.is_some() || self.error.is_some() {
            return None;
        }
        let at = self.anchor_index();
        let after_at = self.len().saturating_sub(at);
        if self.more && (self.follow || after_at <= LOOKAHEAD_ITEMS) {
            return Some(Read {
                after: self.end_pos(),
                dir: Dir::Next,
            });
        }
        if self.first > 0 && !self.follow && at <= LOOKAHEAD_ITEMS {
            return Some(Read {
                after: self.starts[self.first - 1],
                dir: Dir::Prev,
            });
        }
        None
    }

    /// Read went out as request.
    pub fn requested(&mut self, request: u64, read: Read) {
        self.pending = Some((request, read.dir));
    }

    /// The answer to request; false when it is not the read in flight
    /// (one dropped by a jump), which changes nothing.
    pub fn answered(&mut self, request: u64, answer: Result<RunEventPage, String>) -> bool {
        let Some((r, dir)) = self.pending else {
            return false;
        };
        if r != request {
            return false;
        }
        self.pending = None;
        let page = match answer {
            Ok(p) => p,
            Err(e) => {
                self.error = Some(e);
                self.drop_buffer();
                return true;
            }
        };
        let full = page.next.is_some() || page.events.len() >= RUN_EVENT_PAGE;
        let events = decode(page);
        match dir {
            Dir::Next => {
                for (pos, line) in events {
                    self.append(pos, line);
                }
                self.more = full;
                self.trim_front();
            }
            Dir::Prev => {
                self.prepend(events);
                self.trim_back();
            }
        }
        self.drain_buffer();
        true
    }

    /// An event of the stream the task stream sent.
    pub fn streamed(&mut self, pos: u64, event: &Value) {
        let line = runevent::line(event);
        if self.pending.is_some() {
            if self.buffer.events.len() < MAX_BUFFERED {
                self.buffer.events.push((pos, line));
            } else {
                self.buffer.overflow = true;
            }
            return;
        }
        self.append_streamed(pos, line);
    }

    /// Clears a failed read, so the pane reads again.
    pub fn retry(&mut self) {
        self.error = None;
    }

    /// Shows the stream from its first event: the chunks held go unless
    /// the first is among them.
    pub fn jump_start(&mut self) {
        self.follow = false;
        self.top = None;
        if self.first > 0 {
            self.reset_to(0);
        }
    }

    /// Follows the tail: reading goes on from the newest chunk known
    /// when the held ones are far from it.
    pub fn jump_tail(&mut self) {
        self.follow = true;
        self.top = None;
        let last_known = self.starts.len() - 1;
        if self.more && self.first + self.chunks.len() - 1 < last_known {
            self.reset_to(last_known);
        }
    }

    /// Holds nothing but an empty chunk i, its events to read; a read in
    /// flight is dropped.
    fn reset_to(&mut self, i: usize) {
        self.chunks = VecDeque::from([Chunk::new(self.starts[i])]);
        self.first = i;
        self.more = true;
        self.pending = None;
        self.buffer = Buffer::default();
        self.matches.clear();
    }

    /// Adds an event the stream sent, at the end while the end is held;
    /// while the pane is scrolled up with its window full, the end is let
    /// go instead (read again when scrolled to), so the events shown stay.
    fn append_streamed(&mut self, pos: u64, line: Option<Line>) {
        if self.more || pos <= self.end_pos() {
            return;
        }
        let full =
            self.chunks.len() >= MAX_HELD_CHUNKS && self.chunks.back().is_some_and(Chunk::full);
        if !self.follow && full {
            self.more = true;
            return;
        }
        self.append(pos, line);
        self.trim_front();
    }

    /// Adds the event at pos after the last held, in a new chunk when the
    /// last is full.
    fn append(&mut self, pos: u64, line: Option<Line>) {
        if pos <= self.end_pos() {
            return;
        }
        if self.chunks.back().is_none_or(Chunk::full) {
            let after = self.end_pos();
            let index = self.first + self.chunks.len();
            if index < self.starts.len() {
                self.starts[index] = after;
            } else {
                self.starts.push(after);
            }
            self.chunks.push_back(Chunk::new(after));
        }
        let Some(c) = self.chunks.back_mut() else {
            return;
        };
        c.count += 1;
        c.last = pos;
        if let Some(line) = line {
            let item = Item { pos, line };
            self.note_match(&item);
            if let Some(c) = self.chunks.back_mut() {
                c.items.push(item);
            }
        }
    }

    /// Puts the chunk before the first held back in front, its events
    /// past the first held left out (Gordon dropped older ones since).
    fn prepend(&mut self, events: Vec<(u64, Option<Line>)>) {
        let Some(limit) = self.chunks.front().map(|c| c.after) else {
            return;
        };
        let mut chunk = Chunk::new(self.starts[self.first - 1]);
        for (pos, line) in events.into_iter().filter(|(p, _)| *p <= limit) {
            chunk.count += 1;
            chunk.last = pos;
            chunk.items.extend(line.map(|line| Item { pos, line }));
        }
        let found = self.found_in(&chunk.items);
        self.matches.splice(0..0, found);
        self.chunks.push_front(chunk);
        self.first -= 1;
    }

    /// Applies the stream's events that came while the read was in
    /// flight, once it reached the end; past the buffer's bound they are
    /// read by pages instead.
    fn drain_buffer(&mut self) {
        let buffer = std::mem::take(&mut self.buffer);
        if self.more {
            return;
        }
        if buffer.overflow {
            self.more = true;
            return;
        }
        for (pos, line) in buffer.events {
            self.append_streamed(pos, line);
        }
    }

    /// Lets the stream's events held during a failed read go: when any
    /// came, they are read by pages after the retry.
    fn drop_buffer(&mut self) {
        let buffer = std::mem::take(&mut self.buffer);
        if buffer.overflow || !buffer.events.is_empty() {
            self.more = true;
        }
    }

    /// Drops the oldest chunks past the bound, keeping one more while
    /// the oldest holds the first row shown, so a read does not move it;
    /// past that, the first row shown moves to the first event left.
    fn trim_front(&mut self) {
        while self.chunks.len() > MAX_HELD_CHUNKS + 1
            || (self.chunks.len() > MAX_HELD_CHUNKS && !self.front_shown())
        {
            let shown = self.front_shown();
            self.chunks.pop_front();
            self.first += 1;
            if shown {
                let first = self.items().next().map(|it| it.pos);
                self.top = first.map(|pos| Anchor { pos, line: 0 });
            }
        }
        self.keep_held_matches();
    }

    /// The oldest chunk held holds the first row shown (scrolled up).
    fn front_shown(&self) -> bool {
        let Some(front) = self.chunks.front().filter(|_| !self.follow) else {
            return false;
        };
        match self.top {
            Some(a) => front.items.iter().any(|it| it.pos == a.pos),
            None => !front.items.is_empty(),
        }
    }

    fn trim_back(&mut self) {
        while self.chunks.len() > MAX_HELD_CHUNKS {
            self.chunks.pop_back();
            self.more = true;
        }
        self.keep_held_matches();
    }
}

/// A page's events with their lines; an event at a position that is no
/// number is left out, one that is no JSON shown as unreadable.
fn decode(page: RunEventPage) -> Vec<(u64, Option<Line>)> {
    page.events
        .into_iter()
        .filter_map(|e| {
            let pos = e.pos.parse::<u64>().ok()?;
            let line = match serde_json::from_str::<Value>(&e.event) {
                Ok(v) => runevent::line(&v),
                Err(_) => Some(Line {
                    kind: Kind::Failure,
                    text: UNREADABLE.into(),
                    detail: None,
                }),
            };
            Some((pos, line))
        })
        .collect()
}

#[cfg(test)]
#[path = "mod_test.rs"]
mod tests;
