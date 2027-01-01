//! How something changed, by hand and for an agent.

use serde_json::{Value, json};

use crate::common::Household;
use crate::skills::talk;

const BOTH: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];

/// Robin lived in Bergen and then moved. Returns the IDs of both facts.
fn moved(household: &Household) -> (String, String) {
    let message = |key, text| json!({"key": key, "by": "person", "text": text});
    let say = |key, text| {
        let messages = json!({"messages": [message(key, text)]});
        ("save_messages", messages)
    };
    let calls = [
        say("1", "I live in Bergen."),
        ("keep_fact", json!({"text": "I live in Bergen."})),
    ];
    let old = talk(household, &["--vouch"], &calls)[1].1["id"].clone();
    let calls = [
        say("2", "I live in Oslo."),
        (
            "keep_fact",
            json!({"text": "I live in Oslo.", "replaces": old}),
        ),
    ];
    let new = talk(household, &["--vouch", "--session", "two"], &calls)[1].1["id"].clone();
    let id = |id: Value| id.as_str().expect("an ID").to_owned();
    (id(old), id(new))
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-010"))]
#[test]
fn an_agent_asks_about_the_past() {
    let household = Household::new();
    let (old, new) = moved(&household);
    let calls = [
        ("timeline", json!({"about": "robin"})),
        ("timeline", json!({"about": "Robin", "on": "1999"})),
        ("timeline", json!({"about": "Robin", "on": "last year"})),
    ];
    let answers = talk(&household, &["--session", "three"], &calls);
    let facts = &answers[0].1["facts"];
    assert_eq!(
        (&facts[0]["id"], &facts[1]["id"]),
        (&json!(old), &json!(new))
    );
    assert_eq!(facts[0]["replaced by"], json!(new));
    assert_eq!(
        (&facts[1]["sure"], &answers[0].1["left out"]),
        (&json!(true), &json!(0))
    );
    // Nobody said since when, so for 1999 nothing is sure.
    let then = answers[1].1["facts"].as_array().expect("a list");
    assert!(!then.is_empty() && then.iter().all(|fact| fact["sure"] == false));
    assert!(answers[2].0, "{answers:?}");
}

#[cfg_attr(any(), bloomery("MUNINN-CLI-LOOK-004"))]
#[test]
fn a_person_asks_about_the_past() {
    let household = Household::new();
    moved(&household);
    let ask =
        |more: &[&str]| household.run(&[&["timeline", "Robin"], &BOTH[..], more].concat(), "");
    let (status, out, _) = ask(&[]);
    let place = |words: &str| out.find(words).expect("the words");
    assert!(status == 0 && place("Bergen") < place("Oslo"), "{out}");
    assert!(
        out.contains("known since ") && out.contains(" to now"),
        "{out}"
    );
    assert!(ask(&["--on", "1999-12"]).1.contains("(perhaps)"));
    assert_eq!(ask(&["--on", "soon"]).0, 2);
    let hidden = ["timeline", "Robin", "--people", "p_robin,p_sam,a_muninn"];
    let (status, out, _) = household.run(&hidden, "");
    assert!(status == 1 && !out.contains("Bergen"), "{out}");
}
