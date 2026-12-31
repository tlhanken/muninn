//! The night, and what a person decides afterwards.

use std::fs;

use serde_json::{Value, json};

use crate::commands::provider;
use crate::common::Household;
use crate::skills::talk;

const ALL: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];

fn asked(household: &Household, words: &[&str]) -> Value {
    let out = household.ok(&[words, &["--json"]].concat(), "");
    serde_json::from_str(&out).expect("JSON")
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-NIGHT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-NIGHT-002"))]
#[test]
fn a_night_ends_with_a_question() {
    let household = Household::new();
    let by = ["--by", "p_robin"];
    let said = "The garden pump is old. The pump is loud.";
    household.ok(&[&["remember", said], &by[..], &ALL[..]].concat(), "");
    let out = household.ok(&["night"], "");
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
    let night = asked(&household, &["night"]);
    assert_eq!((&night["new"], &night["left"]), (&json!(2), &json!([])));
    let id = night["proposed"][0].as_str().expect("a proposal");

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
