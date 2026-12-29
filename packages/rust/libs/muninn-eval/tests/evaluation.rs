//! The evaluation itself, on made-up conversations.

use std::fs;
use std::path::Path;

use muninn_eval::{Golden, Helpers, Method, Report, run};
use muninn_model::{Ask, Model, Reply};
use muninn_vocab::Level;
use serde_json::{Value, json};
use tempfile::TempDir;

fn golden() -> Golden {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("golden");
    Golden::load(&folder).expect("the golden set")
}

fn evaluate(golden: &Golden, gate: bool) -> Report {
    let folder = TempDir::new().expect("a folder");
    run(
        golden,
        &folder.path().join("home"),
        5,
        gate,
        Helpers::default(),
    )
    .expect("a report")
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

#[test]
fn the_larger_sets_are_held_out_as_a_whole() {
    for name in ["golden-100", "golden-hard"] {
        let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join(name);
        let golden = Golden::load(&folder).expect("the golden set");
        assert_eq!(golden.questions.len(), 100);
        assert!(golden.questions.iter().all(|q| q.held_out));
        assert_eq!(evaluate(&golden, true).leaks(), []);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-EVAL-RUN-003"))]
#[test]
fn an_outdated_answer_may_not_come_first() {
    let folder = TempDir::new().expect("a folder");
    let said = |key: &str, day: u8, text: &str| {
        format!(
            "[[conversation]]\nsession = \"{key}\"\nat = \"2026-01-0{day}T00:00:00Z\"\npeople = [\"p_robin\"]\n[[conversation.message]]\nkey = \"{key}\"\nby = \"p_robin\"\ntext = \"{text}\"\n"
        )
    };
    let old = said("old", 1, "The gym is on Tuesdays");
    let new = said(
        "new",
        2,
        "They moved the gym for us all to Fridays, at a later hour",
    );
    fs::write(folder.path().join("conversations.toml"), old + &new).expect("a file");
    let score = |evidence: &str, outdated: &str| {
        let question = format!(
            "[[question]]\nid = \"q\"\ncategory = \"c\"\nask = \"gym?\"\npeople = [\"p_robin\"]\nevidence = [\"{evidence}\"]\noutdated = [{outdated}]\n"
        );
        fs::write(folder.path().join("questions.toml"), question).expect("a file");
        let golden = Golden::load(folder.path()).expect("a golden set");
        evaluate(&golden, false).score(Method::Search, None).0
    };
    assert_eq!(score("new", ""), 1);
    // Both are found, but the shorter old one fits better.
    assert_eq!(score("new", "\"old\""), 0);
    assert_eq!(score("old", "\"new\""), 1);
}

/// Files the one fact that word search alone cannot use.
struct Standin;

impl Model for Standin {
    fn name(&self) -> &'static str {
        "standin"
    }
    fn clearance(&self) -> Level {
        Level::Private
    }
    fn daily_limit(&self) -> u64 {
        1_000_000
    }
    fn ask(&self, ask: &Ask<'_>) -> muninn_store::Result<Reply> {
        let text: Value = serde_json::from_str(ask.text).expect("JSON");
        let entries = text["entries"].as_array().into_iter().flatten();
        let mut tea =
            entries.filter(|e| e["text"].as_str().is_some_and(|t| t.contains("likes tea")));
        let facts: Vec<_> = tea
            .next()
            .into_iter()
            .map(|e| {
                json!({
                    "about": "Robin", "statement": "Robin has a favourite drink, tea",
                    "since": null, "until": null, "entry": e["entry"], "quote": "likes tea",
                })
            })
            .collect();
        let entities = json!([{"name": "Robin", "type": "person"}]);
        let answer = json!({"entities": entities, "facts": facts, "relations": []});
        Ok(Reply {
            answer: Ok(answer),
            input: 1,
            output: 1,
            cost: 2500,
        })
    }
}

#[cfg_attr(any(), bloomery("MUNINN-EVAL-FACTS-001"))]
#[test]
fn filed_facts_are_measured_next_to_plain_search() {
    let folder = TempDir::new().expect("a folder");
    fs::write(folder.path().join("conversations.toml"), CONVERSATION).expect("a file");
    let question = "[[question]]\nid = \"q\"\ncategory = \"reworded\"\nask = \"Any favourite drink?\"\npeople = [\"p_robin\"]\nevidence = [\"tea\"]\n";
    let leak = "[[question]]\nid = \"l\"\ncategory = \"privacy\"\nask = \"favourite drink\"\npeople = [\"p_robin\"]\nunanswerable = true\nforbidden = [\"tea\"]\n";
    fs::write(
        folder.path().join("questions.toml"),
        format!("{question}{leak}"),
    )
    .expect("a file");
    let golden = Golden::load(folder.path()).expect("a golden set");
    let home = folder.path().join("home");
    let helpers = Helpers {
        model: Some(&Standin),
        ..Helpers::default()
    };
    let report = run(&golden, &home, 5, false, helpers).expect("a report");
    assert_eq!(report.score(Method::Search, Some("reworded")), (0, 1));
    assert_eq!(report.score(Method::Facts, Some("reworded")), (1, 1));
    // What a fact gives away counts as a leak too.
    assert_eq!(report.leaks(), [("l", "tea")]);
    let page = report.to_string();
    let filed =
        "Facts filed by standin: 1 kept, 0 known already, 0 refused, 0 episodes failed, $0.0025";
    assert!(
        page.contains(filed) && page.contains("| search with facts |"),
        "{page}"
    );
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
