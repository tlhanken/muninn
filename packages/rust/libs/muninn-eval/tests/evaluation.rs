//! The evaluation itself, on made-up conversations.

use std::fs;
use std::path::Path;

use muninn_eval::{Golden, Method, Report, run};
use tempfile::TempDir;

fn golden() -> Golden {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("golden");
    Golden::load(&folder).expect("the golden set")
}

fn evaluate(golden: &Golden, gate: bool) -> Report {
    let folder = TempDir::new().expect("a folder");
    run(golden, &folder.path().join("home"), 5, gate).expect("a report")
}

#[cfg_attr(any(), bloomery("MUNINN-EVAL-RUN-001"))]
#[cfg_attr(any(), bloomery("MUNINN-EVAL-RUN-002"))]
#[cfg_attr(any(), bloomery("MUNINN-EVAL-BASELINE-001"))]
#[cfg_attr(any(), bloomery("MUNINN-EVAL-BASELINE-002"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-LEAK-001"))]
#[test]
fn plain_search_beats_no_memory_and_leaks_nothing() {
    let golden = golden();
    let report = evaluate(&golden, true);
    assert_eq!(report.leaks(), []);
    let all = golden.questions.len();
    assert_eq!(report.score(Method::Search, None).1, all);
    let right = |method, category| report.score(method, category).0;
    assert!(right(Method::Search, None) > right(Method::Nothing, None));
    assert_eq!(right(Method::Nothing, Some("direct")), 0);
    // Word search must at least answer what repeats the words.
    let (right, asked) = report.score(Method::Search, Some("direct"));
    assert_eq!(right, asked);
    let page = report.to_string();
    for expected in [
        &format!("revision {}", golden.revision),
        "Answering model: none. Judging model: none",
        "- Leaks: 0",
        "| direct | 0 of ",
        "| privacy | ",
    ] {
        assert!(page.contains(expected), "{expected} is not in:\n{page}");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-EVAL-GOLDEN-004"))]
#[test]
fn held_out_questions_wait_for_the_gate() {
    let golden = golden();
    let held_out = golden.questions.iter().filter(|q| q.held_out).count();
    assert!(held_out > 0);
    let count = |gate| evaluate(&golden, gate).score(Method::Search, None).1;
    assert_eq!(count(true) - count(false), held_out);
}

const CONVERSATION: &str = "[[conversation]]\nsession = \"1\"\nat = \"2026-01-01T00:00:00Z\"\npeople = [\"p_robin\"]\n[[conversation.message]]\nkey = \"tea\"\nby = \"p_robin\"\ntext = \"likes tea\"\n";

#[cfg_attr(any(), bloomery("MUNINN-EVAL-GOLDEN-001"))]
#[cfg_attr(any(), bloomery("MUNINN-EVAL-GOLDEN-002"))]
#[cfg_attr(any(), bloomery("MUNINN-EVAL-GOLDEN-003"))]
#[test]
fn questions_that_cannot_be_scored_are_refused() {
    let folder = TempDir::new().expect("a folder");
    fs::write(folder.path().join("conversations.toml"), CONVERSATION).expect("a file");
    let load = |end: &str| {
        let question =
            "[[question]]\nid = \"q\"\ncategory = \"c\"\nask = \"tea?\"\npeople = [\"p_robin\"]\n";
        fs::write(
            folder.path().join("questions.toml"),
            format!("{question}{end}"),
        )
        .expect("a file");
        Golden::load(folder.path())
    };
    let first = load("evidence = [\"tea\"]").expect("a golden set");
    let second = load("unanswerable = true").expect("a golden set");
    assert_ne!(first.revision, second.revision);
    for (end, code) in [
        ("", "NoEvidence"),
        ("unanswerable = true\nevidence = [\"tea\"]", "NoEvidence"),
        ("evidence = [\"coffee\"]", "UnknownKey"),
        ("evidence = [\"tea\"]\nclearance = \"top\"", "UnknownWord"),
        ("evidense = [\"tea\"]", "Unreadable"),
    ] {
        assert_eq!(load(end).expect_err(code).code(), code);
    }
}

#[test]
fn a_leak_is_reported() {
    let mut golden = golden();
    for question in &mut golden.questions {
        if question.id == "nas-name" {
            question.forbidden.push("nas".to_owned());
        }
    }
    let report = evaluate(&golden, false);
    assert_eq!(report.leaks(), [("nas-name", "nas"); 2]);
    assert!(report.to_string().contains("- LEAK: nas-name showed nas"));
}
