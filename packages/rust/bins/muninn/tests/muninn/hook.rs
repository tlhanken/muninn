//! What the Hermes adapter sends and gets back.

use serde_json::{Value, json};

use crate::common::Household;

fn call(session: &str, people: &Value, tool: &str, arguments: &Value) -> Value {
    json!({
        "op": "call", "session": session, "people": people, "agent": "a_muninn",
        "clearance": "private", "tool": tool, "arguments": arguments,
    })
}

fn piano(session: &str, people: &Value) -> Value {
    let message = json!({"key": "k1", "by": "person", "text": "Piano is on Thursdays"});
    call(
        session,
        people,
        "save_messages",
        &json!({"messages": [message]}),
    )
}

#[cfg_attr(any(), bloomery("MUNINN-HERMES-HOOK-001"))]
#[test]
fn a_turn_is_saved_once_and_recalled_later() {
    let household = Household::new();
    let people = json!(["p_robin", "a_muninn"]);
    let first = &household.hook(&piano("1", &people))["result"];
    assert_eq!(first["stored"].as_array().map(Vec::len), Some(1), "{first}");
    let again = household.hook(&piano("1", &people));
    assert_eq!(again["result"]["duplicates"], 1);
    let recall = |session: &str, people: &Value, clearance: &str| {
        let mut request = call(
            session,
            people,
            "recall",
            &json!({"question": "When is piano?"}),
        );
        request["clearance"] = json!(clearance);
        household.hook(&request)["result"]["entries"].clone()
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
    let nobody = household.hook(&piano("1", &json!(["a_muninn", "p_nobody"])));
    assert_eq!(nobody["error"]["retry"], false, "{nobody}");
    let absent = household.hook(&piano("1", &json!(["p_robin"])));
    assert_eq!(absent["error"]["code"], "NotAnAgent");
    let (status, out, _) = household.run(&["hook"], "{\"op\": \"dance\"}");
    assert_eq!(status, 1);
    assert!(out.contains("InvalidRequest"), "{out}");
    // The disk is full, or in this case the folder is in the way.
    let spaces = household.path("home/spaces");
    std::fs::remove_dir_all(&spaces).expect("removed");
    std::fs::write(&spaces, "").expect("a file");
    let broken = household.hook(&piano("1", &json!(["p_robin", "a_muninn"])));
    assert_eq!(broken["error"]["retry"], true, "{broken}");
}

#[cfg_attr(any(), bloomery("MUNINN-HERMES-HOOK-003"))]
#[test]
fn a_request_that_fails_does_not_stop_the_next() {
    let household = Household::new();
    let people = json!(["p_robin", "a_muninn"]);
    let end = json!({"op": "end", "session": "1", "people": people});
    let lines = [
        "not JSON".to_owned(),
        call("1", &people, "dance", &json!({})).to_string(),
        piano("1", &people).to_string(),
        end.to_string(),
        end.to_string(),
    ];
    let (status, out, _) = household.run(&["hook"], &lines.join("\n"));
    let answers: Vec<Value> = out
        .lines()
        .map(|line| serde_json::from_str(line).expect("JSON"))
        .collect();
    let fine: Vec<_> = answers.iter().map(|answer| answer["ok"] == true).collect();
    assert_eq!((status, fine), (1, vec![false, false, true, true, true]));
    assert_eq!(
        (&answers[3]["closed"], &answers[4]["closed"]),
        (&json!(1), &json!(0))
    );
}

#[cfg_attr(any(), bloomery("MUNINN-HERMES-HOOK-001"))]
#[test]
fn a_turn_is_saved_even_when_the_search_is_broken() {
    let household = Household::new();
    let people = json!(["p_robin", "a_muninn"]);
    std::fs::write(household.path("home/registry/qmd.toml"), "nonsense").expect("written");
    let recall = call("1", &people, "recall", &json!({"question": "piano"}));
    assert_eq!(household.hook(&recall)["ok"], false);
    assert_eq!(household.hook(&piano("1", &people))["ok"], true);
}
