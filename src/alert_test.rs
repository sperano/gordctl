use super::*;
use crate::fixtures::Shared;

#[test]
fn each_mode_sends_its_sequence_and_off_sends_nothing() {
    assert_eq!(sequence(Alert::Off, "ready"), None);
    assert_eq!(sequence(Alert::Bell, "ready").as_deref(), Some("\x07"));
    assert_eq!(
        sequence(Alert::Osc9, "ready").as_deref(),
        Some("\x1b]9;Gordon: ready\x07")
    );
    assert_eq!(
        sequence(Alert::Osc777, "ready").as_deref(),
        Some("\x1b]777;notify;Gordon;ready\x07")
    );
}

#[test]
fn control_characters_of_a_title_never_reach_the_terminal() {
    let title = "a\x07b\x1b]0;pwned\x1b\\c\u{9c}d\ne\tf\rg";
    assert_eq!(
        sequence(Alert::Osc9, title).as_deref(),
        Some("\x1b]9;Gordon: ab]0;pwned\\cd e f g\x07")
    );
    assert_eq!(
        sequence(Alert::Osc777, title).as_deref(),
        Some("\x1b]777;notify;Gordon;ab]0;pwned\\cd e f g\x07")
    );
}

#[test]
fn a_long_text_is_clipped() {
    let s = sequence(Alert::Osc777, &"x".repeat(MAX_TEXT_CHARS + 5)).unwrap();
    let want = format!(
        "\x1b]777;notify;Gordon;{}…\x07",
        "x".repeat(MAX_TEXT_CHARS - 1)
    );
    assert_eq!(s, want);
}

#[test]
fn the_default_is_off() {
    assert_eq!(Alert::default(), Alert::Off);
}

#[test]
fn the_alerter_writes_its_modes_sequence() {
    let out = Shared::default();
    let mut a = Alerter::new(Alert::Bell, Box::new(out.clone()));
    a.alert("x");
    assert_eq!(out.written(), b"\x07");
    let off = Shared::default();
    Alerter::new(Alert::Off, Box::new(off.clone())).alert("x");
    assert!(off.written().is_empty());
}
