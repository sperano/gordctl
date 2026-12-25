use crossterm::event::KeyCode;
use jiff::civil::date;

use super::*;
use crate::app::settings::testing::*;
use crate::fixtures::settings_read;

/// The date prompt of task 151, opened from its snooze picker.
fn prompting() -> App {
    let mut a = setting(settings_read("BACKLOG"), "Snooze");
    assert_eq!(choose(&mut a, "date"), []);
    assert!(matches!(a.modal, Some(Modal::Prompt(_))));
    a
}

fn prompt_error(a: &App) -> Option<String> {
    match &a.modal {
        Some(Modal::Prompt(p)) => p.error.clone(),
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_date_prompt_sends_the_date_typed() {
    let mut a = prompting();
    typed(&mut a, "2027-01-04");
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        edited(&a, TaskEdit::Snooze(Snooze::Until(date(2027, 1, 4))))
    );
    assert_eq!(a.modal, None);
}

#[test]
fn the_date_prompt_says_what_it_takes_until_the_line_is_fixed() {
    let mut a = prompting();
    typed(&mut a, "tomorrow");
    assert_eq!(press(&mut a, KeyCode::Enter), []);
    assert_eq!(prompt_error(&a).as_deref(), Some(DATE_HINT));
    press(&mut a, KeyCode::Backspace);
    assert_eq!(prompt_error(&a), None);
    a.paste("x\n30");
    match &mut a.modal {
        Some(Modal::Prompt(p)) => {
            assert_eq!(p.input.text(), "tomorrox 30");
            p.input.set_text("30");
        }
        other => panic!("{other:?}"),
    }
    assert_eq!(
        press(&mut a, KeyCode::Enter),
        edited(&a, TaskEdit::Snooze(Snooze::Days(30)))
    );
}

#[test]
fn esc_closes_the_date_prompt_unsent() {
    let mut a = prompting();
    typed(&mut a, "2027-01-04");
    assert_eq!(press(&mut a, KeyCode::Esc), []);
    assert_eq!(a.modal, None);
}

#[test]
fn the_prompt_reads_a_date_or_days_within_snoozes_bounds() {
    assert_eq!(
        read_snooze(" 2027-01-04 "),
        Some(Snooze::Until(date(2027, 1, 4)))
    );
    assert_eq!(read_snooze("1"), Some(Snooze::Days(1)));
    assert_eq!(read_snooze("365"), Some(Snooze::Days(MAX_SNOOZE_DAYS)));
    assert_eq!(read_snooze("0"), None);
    assert_eq!(read_snooze("366"), None);
    assert_eq!(read_snooze("2027-02-30"), None);
    assert_eq!(read_snooze(""), None);
}
