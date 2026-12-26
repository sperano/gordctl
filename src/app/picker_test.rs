use super::*;

fn items() -> Vec<String> {
    ["every project", "gordon", "Gordctl", "puckdb"]
        .map(String::from)
        .to_vec()
}

fn picker(multi: bool) -> Picker {
    Picker::new("Project".into(), items(), multi, 0, Pick::Project)
}

#[test]
fn the_filter_keeps_items_holding_it_in_any_case() {
    let mut p = picker(false);
    p.step(2);
    for c in "GORD".chars() {
        p.push(c);
    }
    assert_eq!(p.visible(), vec![1, 2]);
    assert_eq!(
        p.highlighted(),
        Some(1),
        "a new filter highlights the first"
    );
    p.push('x');
    assert_eq!((p.visible(), p.highlighted()), (vec![], None));
    p.pop();
    assert_eq!(p.visible(), vec![1, 2]);
}

#[test]
fn moving_stops_at_either_end_of_the_items_kept() {
    let mut p = picker(false);
    p.step(-1);
    assert_eq!(p.cursor, 0);
    p.step(10);
    assert_eq!(p.highlighted(), Some(3));
    p.push('g');
    p.step(10);
    assert_eq!(p.highlighted(), Some(2));
}

#[test]
fn an_empty_filter_left_as_is_keeps_the_highlight() {
    let mut p = picker(false);
    p.step(2);
    p.pop();
    assert_eq!(p.highlighted(), Some(2));
}

#[test]
fn it_opens_on_the_item_asked_within_the_items() {
    let p = Picker::new("P".into(), items(), false, 2, Pick::Project);
    assert_eq!(p.highlighted(), Some(2));
    let p = Picker::new("P".into(), items(), false, 9, Pick::Project);
    assert_eq!(p.highlighted(), Some(3));
}

#[test]
fn one_choice_is_the_highlighted_item_and_marking_does_nothing() {
    let mut p = picker(false);
    p.step(1);
    p.toggle();
    assert!(p.marked.is_empty());
    assert_eq!(p.chosen(), vec![1]);
    p.push('z');
    assert_eq!(p.chosen(), Vec::<usize>::new(), "the filter kept nothing");
}

#[test]
fn several_choices_are_the_marked_items_even_filtered_out() {
    let mut p = picker(true);
    assert_eq!(p.chosen(), vec![0], "nothing marked: the highlighted one");
    p.step(3);
    p.toggle();
    p.step(-2);
    p.toggle();
    p.push('g');
    p.toggle();
    assert_eq!(p.chosen(), vec![3], "gordon unmarked, puckdb kept");
    p.push('z');
    assert_eq!(p.chosen(), vec![3]);
}

#[test]
fn several_choices_are_none_once_every_mark_is_taken_off() {
    let mut p = picker(true);
    p.step(2);
    p.toggle();
    p.toggle();
    assert!(p.marked.is_empty());
    assert_eq!(p.chosen(), Vec::<usize>::new(), "not the highlighted one");
}
