use super::*;

fn shown(n: &Notices) -> Option<(Level, &str)> {
    n.current().map(|c| (c.level, c.text.as_str()))
}

fn id(n: &Notices) -> u64 {
    n.current().unwrap().id
}

#[test]
fn a_notice_shows_at_once_and_goes_after_its_levels_time() {
    let mut n = Notices::default();
    n.tell(Level::Info, "reading".into());
    assert_eq!(shown(&n), Some((Level::Info, "reading")));
    assert_eq!(n.take_timers(), vec![(1, MIN_SHOWN)]);
    assert_eq!(n.take_timers(), vec![], "each timer is taken once");
    n.timer(1);
    assert_eq!(shown(&n), Some((Level::Info, "reading")));
    assert_eq!(n.take_timers(), vec![(1, Duration::from_secs(4))]);
    n.timer(1);
    assert_eq!(shown(&n), None);
    assert_eq!(n.take_timers(), vec![]);
}

#[test]
fn an_error_stays_longer_than_an_info_or_a_success() {
    assert_eq!(Level::Success.shown(), INFO_SHOWN);
    assert!(ERROR_SHOWN > INFO_SHOWN);
    let mut n = Notices::default();
    n.tell(Level::Error, "refused".into());
    n.take_timers();
    n.timer(1);
    assert_eq!(n.take_timers(), vec![(1, Duration::from_secs(13))]);
}

#[test]
fn a_newer_notice_waits_for_a_fresh_one_then_replaces_it() {
    let mut n = Notices::default();
    n.tell(Level::Info, "sending ask…".into());
    n.tell(Level::Success, "ask sent".into());
    assert_eq!(shown(&n), Some((Level::Info, "sending ask…")));
    n.take_timers();
    n.timer(1);
    assert_eq!(shown(&n), Some((Level::Success, "ask sent")));
    assert_eq!(n.take_timers(), vec![(2, MIN_SHOWN)], "fresh in its turn");
}

#[test]
fn a_notice_past_its_minimum_is_replaced_at_once() {
    let mut n = Notices::default();
    n.tell(Level::Error, "refused".into());
    n.timer(1);
    n.tell(Level::Info, "sending ask…".into());
    assert_eq!(shown(&n), Some((Level::Info, "sending ask…")));
    n.take_timers();
    n.timer(1);
    assert_eq!(id(&n), 2, "the replaced notice's timer is dropped");
    assert_eq!(n.take_timers(), vec![]);
}

#[test]
fn a_waiting_error_is_not_dropped_for_a_newer_info_but_for_a_newer_error() {
    let mut n = Notices::default();
    n.tell(Level::Info, "sending ask…".into());
    n.tell(Level::Error, "first".into());
    n.tell(Level::Success, "ask sent".into());
    n.timer(1);
    assert_eq!(shown(&n), Some((Level::Error, "first")));
    n.tell(Level::Error, "second".into());
    n.tell(Level::Error, "third".into());
    n.timer(id(&n));
    assert_eq!(shown(&n), Some((Level::Error, "third")));
}

#[test]
fn a_waiting_info_gives_way_to_a_newer_one() {
    let mut n = Notices::default();
    n.tell(Level::Error, "refused".into());
    n.tell(Level::Info, "a".into());
    n.tell(Level::Success, "b".into());
    n.timer(1);
    assert_eq!(shown(&n), Some((Level::Success, "b")));
}
