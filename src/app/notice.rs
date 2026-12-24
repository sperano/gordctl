//! The status line's notices: info, success or error, each shown long
//! enough to be read. A notice is fresh for `MIN_SHOWN`, while a newer
//! one waits instead of replacing it; it then stays for the rest of its
//! level's lifetime, which a newer notice cuts short. The clock is the
//! runtime's: every timer is a `(id, after)` the app turns into an
//! effect, answered by `Notices::timer`.

use std::time::Duration;

/// How long a notice is shown before a newer one may replace it.
pub const MIN_SHOWN: Duration = Duration::from_secs(2);
/// How long an info or a success notice is shown in all.
pub const INFO_SHOWN: Duration = Duration::from_secs(6);
/// How long an error is shown in all.
pub const ERROR_SHOWN: Duration = Duration::from_secs(15);

/// What a notice tells.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Level {
    Info,
    Success,
    Error,
}

impl Level {
    /// How long a notice of this level is shown in all.
    pub fn shown(self) -> Duration {
        match self {
            Self::Info | Self::Success => INFO_SHOWN,
            Self::Error => ERROR_SHOWN,
        }
    }
}

/// One notice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Notice {
    pub id: u64,
    pub level: Level,
    pub text: String,
    /// Shown for less than `MIN_SHOWN`: a newer notice waits.
    fresh: bool,
}

/// The notice shown, the one waiting for it, and the timers to start.
#[derive(Debug, Default)]
pub struct Notices {
    current: Option<Notice>,
    /// The notice told while the current one was fresh: the newest, but
    /// an error is not dropped for a newer info or success.
    next: Option<(Level, String)>,
    last_id: u64,
    timers: Vec<(u64, Duration)>,
}

impl Notices {
    /// The notice shown.
    pub fn current(&self) -> Option<&Notice> {
        self.current.as_ref()
    }

    /// Tells text at level: shown now, or once the fresh notice shown has
    /// had its `MIN_SHOWN`.
    pub fn tell(&mut self, level: Level, text: String) {
        if !self.current.as_ref().is_some_and(|n| n.fresh) {
            self.show(level, text);
            return;
        }
        let keep_waiting = self
            .next
            .as_ref()
            .is_some_and(|(l, _)| *l == Level::Error && level != Level::Error);
        if !keep_waiting {
            self.next = Some((level, text));
        }
    }

    fn show(&mut self, level: Level, text: String) {
        self.last_id += 1;
        let id = self.last_id;
        self.current = Some(Notice {
            id,
            level,
            text,
            fresh: true,
        });
        self.timers.push((id, MIN_SHOWN));
    }

    /// The timer of notice id fired: a fresh notice gives way to the one
    /// waiting or becomes replaceable; a replaceable one goes. A timer of
    /// a notice no longer shown is dropped.
    pub fn timer(&mut self, id: u64) {
        let Some(n) = self.current.as_mut().filter(|n| n.id == id) else {
            return;
        };
        if !n.fresh {
            self.current = None;
            return;
        }
        if let Some((level, text)) = self.next.take() {
            self.show(level, text);
            return;
        }
        n.fresh = false;
        let rest = n.level.shown().saturating_sub(MIN_SHOWN);
        self.timers.push((id, rest));
    }

    /// The timers to start since the last call: (notice id, after).
    pub fn take_timers(&mut self) -> Vec<(u64, Duration)> {
        std::mem::take(&mut self.timers)
    }
}

#[cfg(test)]
#[path = "notice_test.rs"]
mod tests;
