//! Dreams, and what a person decides afterwards.

use std::fs;

use serde_json::{Value, json};

use crate::commands::provider;
use crate::common::Household;
use crate::skills::talk;

#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-IMPORT-003"))]
#[cfg_attr(any(), bloomery("MUNINN-ARCHIVE-IMPORT-004"))]
#[test]
fn old_notes_keep_their_day_and_are_confirmed_by_the_page() {
    let household = Household::new();
    let notes = household.path("notes");
    fs::create_dir(&notes).expect("a folder");
    let kiln = "---\ntitle: Kiln\ncreated: 2025-01-02\nupdated: 2025-03-04\n---\n# Kiln\n\nHot.\n\n## Use\n\nWait.\n";
    fs::write(notes.join("kiln.qmd"), kiln).expect("a note");
    fs::write(
        notes.join("odd.md"),
        "---\ndate: 0001-01-01\n---\n# Odd\n\nNo day.\n",
    )
    .expect("a note");
    let folder = notes.to_str().expect("a path");
    household.ok(
        &[&["import", folder, "--source", "s_v1"], &ALL[..2]].concat(),
        "",
    );

    let by = ["--by", "p_robin"];
    let waiting = asked(&household, &[&["review", "notes"], &by[..]].concat());
    let waiting = waiting["notes"].as_array().expect("a list").clone();
    assert_eq!(waiting.len(), 2);
    // Nobody could find a note from before 1970.
    let old = |n: &Value| n["id"].as_str().is_some_and(|id| id.starts_with("ep_0001"));
    assert!(!waiting.iter().any(old), "{waiting:?}");
    let kiln = waiting
        .iter()
        .find(|n| n["title"] == "Kiln")
        .expect("a note");
    let id = kiln["id"].as_str().expect("an ID");
    assert!(id.starts_with("ep_20250304"), "{id}");
    household.ok(&[&["confirm", id], &by[..]].concat(), "");
    let left = household.ok(&[&["review", "notes"], &by[..]].concat(), "");
    assert!(
        left.contains("Odd, 2 parts") && left.contains("1 notes to confirm"),
        "{left}"
    );
}

const ALL: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];

fn asked(household: &Household, words: &[&str]) -> Value {
    let out = household.ok(&[words, &["--json"]].concat(), "");
    serde_json::from_str(&out).expect("JSON")
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-001"))]
#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-002"))]
#[test]
fn a_dream_ends_with_a_question() {
    let household = Household::new();
    let by = ["--by", "p_robin"];
    let said = "The garden pump is old. The pump is loud.";
    household.ok(&[&["remember", said], &by[..], &ALL[..]].concat(), "");
    let out = household.ok(&["dream"], "");
    assert!(out.contains("no model is set up"), "{out}");

    let fact = |about: &str, quote: &str| json!({"about": about, "statement": quote, "since": null, "until": null, "entry": 1, "quote": quote});
    let entity = |name: &str| json!({"name": name, "type": "thing"});
    let (address, _served) = provider(vec![
        json!({
            "entities": [entity("Garden pump"), entity("The pump")],
            "facts": [fact("Garden pump", "garden pump is old"), fact("The pump", "The pump is loud")],
            "relations": [],
        }),
        json!({"pairs": [{"pair": 0, "verdict": "same"}]}),
    ]);
    let settings = format!(
        "address = \"{address}\"\nmodel = \"standin\"\nclearance = \"private\"\n\
         daily_limit_usd = 0.5\ninput_usd = 1.0\noutput_usd = 1.0\n"
    );
    fs::write(household.path("home/registry/model.toml"), settings).expect("the settings");
    let dream = asked(&household, &["dream"]);
    assert_eq!((&dream["new"], &dream["left"]), (&json!(2), &json!([])));
    let id = dream["proposed"][0].as_str().expect("a proposal");

    let log = household.ok(&[&["dream", "log"], &ALL[..]].concat(), "");
    for part in [
        "ended",
        "standin read",
        "The pump is loud",
        id,
        "(open)",
        "`muninn forget ID",
    ] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    let log = asked(
        &household,
        &["dream", "log", "--people", "p_robin,a_muninn"],
    );
    assert_eq!(
        (&log["last"]["ended"], &log["dreams"]),
        (&json!("ended"), &json!([]))
    );
    assert_eq!(household.run(&["dream", "log"], "").0, 2);

    let review = household.ok(&[&["review"], &by[..]].concat(), "");
    assert!(
        review.contains(id) && review.contains("1 to decide"),
        "{review}"
    );
    assert_eq!(
        asked(&household, &[&["pages"], &ALL[..]].concat())["pages"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    asked(&household, &[&["review", "accept", id], &by[..]].concat());
    assert_eq!(
        asked(&household, &[&["pages"], &ALL[..]].concat())["pages"]
            .as_array()
            .map(Vec::len),
        Some(1)
    );
    asked(&household, &[&["review", "undo", id], &by[..]].concat());
    assert_eq!(
        asked(&household, &[&["review"], &by[..]].concat())["merges"],
        json!([])
    );
    assert_eq!(
        household
            .run(&["review", "accept", id, "--by", "p_robin"], "")
            .0,
        2
    );

    household.ok(&[&["known-for", "pumps"], &by[..]].concat(), "");
    let answer = talk(&household, &[], &[("who_knows", json!({"topic": "pumps"}))]);
    assert_eq!(
        answer[0].1["people"],
        json!([{"ask": "Robin", "about": "pumps"}])
    );
    household.ok(&[&["known-for", "pumps", "--off"], &by[..]].concat(), "");
    assert_eq!(
        asked(&household, &["who-knows", "pumps"])["people"],
        json!([])
    );
}
