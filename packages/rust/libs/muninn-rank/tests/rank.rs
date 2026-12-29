//! Order, and words.

use muninn_rank::{join, nearest, plain, terms};

#[test]
fn what_stands_high_in_several_lists_comes_first() {
    let list = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
    let lists = [list(&["a", "b", "a"]), list(&["c", "b"])];
    assert_eq!(join(&lists), ["b", "a", "c"]);
}

#[test]
fn only_what_is_alike_enough_counts_and_only_once() {
    let numbers = |a: f32, b: f32| [a.to_le_bytes(), b.to_le_bytes()].concat();
    let stored = vec![
        (1, numbers(0.0, 1.0)),
        (2, numbers(0.6, 0.8)),
        (1, numbers(1.0, 0.0)),
        (3, numbers(-1.0, 0.0)),
    ];
    let question = [vec![1.0, 0.0]];
    assert_eq!(nearest(&question, stored.clone(), 0.5, 5), [1, 2]);
    assert_eq!(nearest(&question, stored, 0.5, 1), [1]);
}

#[test]
fn words_are_quoted_and_names_are_plain() {
    let asked = terms("Is the \"kiln\" OR kiln* hot?");
    assert_eq!(asked.as_deref(), Some("\"hot\" OR \"kiln\""));
    assert_eq!(terms("What is it?"), None);
    assert_eq!(plain("Garden_Planner "), plain("garden-planner"));
}
