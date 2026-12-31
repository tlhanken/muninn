//! Reminders and reports of use, from an agent and by hand.

use serde_json::{Value, json};

use crate::common::Household;
use crate::skills::talk;

const ALL: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];

fn by_hand(household: &Household, words: &[&str]) -> Value {
    let out = household.ok(&[words, &ALL[..], &["--json"]].concat(), "");
    serde_json::from_str(&out).expect("JSON")
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-007"))]
#[cfg_attr(any(), bloomery("MUNINN-CLI-CHANGE-004"))]
#[test]
fn a_reminder_goes_from_a_person_to_an_agent_and_back() {
    let household = Household::new();
    let by = ["--by", "p_robin"];
    let words = [
        "remind",
        "Order seeds",
        "--due",
        "2020-03-01",
        "--about",
        "garden, Sam",
    ];
    let saved = by_hand(&household, &[&words[..], &by[..]].concat());
    let id = saved["id"].as_str().expect("an ID");
    assert_eq!(saved["about"], json!(["garden", "Sam"]));

    let said = json!({"messages": [
        {"key": "e1", "by": "person", "text": "Remind me to feed the cat"},
    ]});
    let calls = [
        ("recall", json!({"question": "Is the garden ready?"})),
        ("finish_reminder", json!({"id": id})),
        ("save_messages", said),
        (
            "remind",
            json!({"text": "Feed the cat", "about": ["cat"], "because": "feed the cat"}),
        ),
        ("report_used", json!({"ids": []})),
        (
            "remind",
            json!({"text": "Feed the cat", "due": "soon", "because": "feed the cat"}),
        ),
    ];
    let input: Vec<_> = calls[..5].to_vec();
    let answers = talk(&household, &[], &input);
    assert!(answers.iter().all(|(failed, _)| !failed), "{answers:?}");
    let due = &answers[0].1["reminders"][0];
    assert_eq!(
        (&due["text"], &due["why"]),
        (&json!("Order seeds"), &json!("garden came up"))
    );
    // Nobody vouched for the words, so a person has to confirm it.
    assert_eq!(answers[3].1["needs a person to confirm it"], true);

    let open = by_hand(&household, &["reminders"]);
    assert_eq!(open["reminders"].as_array().expect("a list").len(), 1);
    let cat = open["reminders"][0]["id"].as_str().expect("an ID");
    let shown = household.ok(&[&["reminders"], &ALL[..]].concat(), "");
    assert!(
        shown.contains("waits until a person confirms it"),
        "{shown}"
    );
    assert_eq!(
        household.ok(&["confirm", cat, "--by", "p_robin"], ""),
        "confirmed 1\n"
    );
    by_hand(&household, &[&["done", cat], &by[..]].concat());
    assert_eq!(by_hand(&household, &["reminders"])["reminders"], json!([]));
    let wrong = [&["remind", "Sing", "--due", "soon"], &by[..], &ALL[..]].concat();
    assert_eq!(household.run(&wrong, "").0, 2);
}
