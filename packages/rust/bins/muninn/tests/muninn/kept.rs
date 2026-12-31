//! Facts that every conversation starts with, from an agent and by hand.

use serde_json::{Value, json};

use crate::common::Household;
use crate::skills::talk;

const BOTH: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];
const ALL: [&str; 4] = [
    "--people",
    "p_robin,p_sam,a_muninn",
    "--clearance",
    "private",
];

fn kept(household: &Household, who: &[&str]) -> Value {
    let out = household.ok(&[&["kept", "--json"], who].concat(), "");
    serde_json::from_str(&out).expect("JSON")
}

fn texts(list: &Value) -> Vec<&str> {
    let list = list.as_array().expect("a list").iter();
    list.map(|fact| fact["text"].as_str().expect("a text"))
        .collect()
}

fn said(text: &str) -> (&'static str, Value) {
    let message = json!({"key": text.len().to_string(), "by": "person", "text": text});
    ("save_messages", json!({"messages": [message]}))
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-009"))]
#[test]
fn a_program_keeps_a_fact_and_starts_with_it() {
    let household = Household::new();
    let calls = [
        said("Always use metric"),
        ("keep_fact", json!({"text": "Always use metric."})),
        ("standing_facts", json!({})),
        ("keep_fact", json!({"text": "Send me the logs"})),
    ];
    let answers = talk(&household, &["--vouch"], &calls);
    let id = answers[1].1["id"].as_str().expect("an ID");
    assert_eq!(answers[1].1["needs a person to confirm it"], false);
    let fact = &answers[2].1["facts"][0];
    assert_eq!((&fact["id"], &fact["about"]), (&json!(id), &json!("Robin")));
    assert_eq!(fact["pinned"], false);
    assert_eq!(answers[2].1["left out"], 0);
    assert!(answers[3].0, "{answers:?}");

    // What was handed out is on record, and recall leaves it out when asked.
    let shown = |more: &[&str]| household.ok(&[more, &BOTH[..]].concat(), "");
    assert!(shown(&["recall", "metric"]).contains("Always use metric"));
    let ask = json!({"question": "metric?", "seen": [id]});
    let recalled = talk(&household, &["--session", "next"], &[("recall", ask)]);
    let text = recalled[0].1.to_string();
    assert!(!text.contains(id), "{text}");
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-009"))]
#[test]
fn without_a_promise_a_kept_fact_waits() {
    let household = Household::new();
    let calls = [
        said("Always use metric"),
        ("keep_fact", json!({"text": "Always use metric"})),
        ("standing_facts", json!({})),
    ];
    let answers = talk(&household, &[], &calls);
    assert_eq!(answers[1].1["needs a person to confirm it"], true);
    assert_eq!(answers[2].1["facts"], json!([]));
    let id = answers[1].1["id"].as_str().expect("an ID");
    let list = kept(&household, &BOTH);
    assert_eq!(texts(&list["waiting"]), ["Always use metric"]);
    household.ok(&["confirm", id, "--by", "p_robin"], "");
    assert_eq!(
        texts(&kept(&household, &BOTH)["facts"]),
        ["Always use metric"]
    );
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-FACT-006"))]
#[cfg_attr(any(), bloomery("MUNINN-CLI-CHANGE-005"))]
#[test]
fn the_list_is_short_and_only_for_those_who_may_know() {
    let household = Household::new();
    let by = ["--by", "p_robin"];
    let keep = |text: &str, who: &[&str]| {
        let out = household.ok(&[&["keep", text, "--json"], &by[..], who].concat(), "");
        let told: Value = serde_json::from_str(&out).expect("JSON");
        told["id"].as_str().expect("an ID").to_owned()
    };
    let secret = keep("The gift for Sam is a kite", &BOTH);
    keep("Dinner is at seven", &ALL);
    // With Sam present, what only Robin told the agent stays away.
    assert_eq!(
        texts(&kept(&household, &ALL)["facts"]),
        ["Dinner is at seven"]
    );
    assert_eq!(texts(&kept(&household, &BOTH)["facts"]).len(), 2);
    let open = ["--people", "p_robin,a_muninn", "--clearance", "open"];
    assert_eq!(kept(&household, &open)["facts"], json!([]));

    for letter in ["a", "b", "c", "d", "e", "f", "g"] {
        keep(&letter.repeat(190), &BOTH);
    }
    let list = kept(&household, &BOTH);
    let facts = texts(&list["facts"]);
    assert!(facts.iter().map(|t| t.len()).sum::<usize>() <= 1200);
    let left = texts(&list["left out"]);
    assert_eq!((left.is_empty(), facts.len() + left.len()), (false, 9));

    household.ok(&[&["pin", &secret, "--off"], &by[..]].concat(), "");
    let shown = household.ok(&[&["kept"], &BOTH[..]].concat(), "");
    assert!(
        !shown.contains("kite") && shown.contains("No room for"),
        "{shown}"
    );
    household.ok(&[&["pin", &secret], &by[..]].concat(), "");
    household.ok(&[&["forget", &secret], &by[..]].concat(), "");
    assert!(!kept(&household, &BOTH).to_string().contains("kite"));
    let missing = [&["pin", "f_none"], &by[..]].concat();
    assert_eq!(household.run(&missing, "").0, 1);
}
