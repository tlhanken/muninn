//! What the Hermes adapter sends and gets back.

use serde_json::{Value, json};

use crate::common::Household;

fn save(household: &Household, session: &str, people: &Value, by: &str, text: &str) -> Value {
    household.hook(&json!({
        "op": "save", "session": session, "people": people,
        "messages": [{"by": by, "text": text, "key": "k1"}],
    }))
}

#[cfg_attr(any(), bloomery("MUNINN-HERMES-HOOK-001"))]
#[test]
fn a_turn_is_saved_once_and_recalled_later() {
    let household = Household::new();
    let people = json!(["p_robin", "a_muninn"]);
    let first = save(&household, "1", &people, "p_robin", "Piano is on Thursdays");
    assert_eq!(first["stored"].as_array().map(Vec::len), Some(1), "{first}");
    assert_eq!(
        save(&household, "1", &people, "p_robin", "Piano is on Thursdays")["duplicates"],
        1
    );
    let recall = |session: &str, people: &Value, clearance: &str| {
        household.hook(&json!({
            "op": "recall", "session": session, "people": people, "clearance": clearance,
            "question": "When is piano?",
        }))["entries"]
            .clone()
    };
    let found = recall("2", &people, "private");
    assert_eq!(found[0]["text"], "Piano is on Thursdays");
    assert_eq!(
        (&found[0]["trusted"], &found[0]["source"]),
        (&json!(true), &json!("typed"))
    );
    for (session, people, clearance) in [
        ("1", &people, "private"),
        ("2", &people, "open"),
        ("2", &json!(["p_robin", "p_sam", "a_muninn"]), "private"),
    ] {
        assert_eq!(recall(session, people, clearance), json!([]));
    }
}

#[cfg_attr(any(), bloomery("MUNINN-HERMES-HOOK-002"))]
#[test]
fn errors_say_whether_to_try_again() {
    let household = Household::new();
    let refused = save(&household, "1", &json!(["p_robin"]), "p_sam", "hi");
    assert_eq!(refused["error"]["code"], "NotPresent");
    assert_eq!(refused["error"]["retry"], false);
    let (status, out, _) = household.run(&["hook"], "{\"op\": \"dance\"}");
    assert_eq!(status, 1);
    assert!(out.contains("InvalidRequest"), "{out}");
    // The disk is full, or in this case the folder is in the way.
    let spaces = household.path("home/spaces");
    std::fs::remove_dir_all(&spaces).expect("removed");
    std::fs::write(&spaces, "").expect("a file");
    let broken = save(&household, "1", &json!(["p_robin"]), "p_robin", "hi");
    assert_eq!(broken["error"]["retry"], true, "{broken}");
}
