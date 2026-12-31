//! Skills, from the tools of an agent to the commands of a person.

use std::fs;

use serde_json::{Value, json};

use crate::common::Household;
use crate::serve::{Gate, caller};

const ALL: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];

/// Calls tools one after the other in the session `kiln`.
pub fn talk(household: &Household, more: &[&str], calls: &[(&str, Value)]) -> Vec<(bool, Value)> {
    let line = |(tool, arguments): &(&str, Value)| {
        let params = json!({"name": tool, "arguments": arguments});
        let request = json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params});
        format!("{request}\n")
    };
    let input: String = calls.iter().map(line).collect();
    let args = [
        &["mcp", "--as", "a_muninn", "--session", "kiln"],
        &ALL[..],
        more,
    ]
    .concat();
    let out = household.ok(&args, &input);
    let answer = |line: &str| {
        let answer: Value = serde_json::from_str(line).expect("JSON");
        let result = &answer["result"];
        let text = result["content"][0]["text"].as_str();
        let text = text.unwrap_or_else(|| panic!("{answer}"));
        let value = serde_json::from_str(text).unwrap_or_else(|_| json!(text));
        (result["isError"] == true, value)
    };
    out.lines().map(answer).collect()
}

fn said() -> Value {
    json!({"messages": [
        {"key": "e1", "by": "person", "text": "Always run the tests with nextest"},
        {"key": "e1-1", "by": "tool", "text": "error: no such command: test"},
        {"key": "e2", "by": "agent", "text": "I will use nextest from now on"},
    ]})
}

fn skill(because: &str) -> Value {
    json!({
        "key": "e3", "name": "run-tests", "about": "Run the tests here",
        "text": "Run `cargo nextest run`.\n", "because": [because],
    })
}

/// How what was saved is marked, by its words.
fn marks(household: &Household, question: &str) -> (String, bool) {
    let args = [&["search", question, "--json"], &ALL[..]].concat();
    let found: Value = serde_json::from_str(&household.ok(&args, "")).expect("JSON");
    let entry = &found["entries"][0];
    let trusted = entry["trusted"].as_bool().expect("a mark");
    (entry["by"].as_str().expect("a speaker").to_owned(), trusted)
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-002"))]
#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-005"))]
#[test]
fn a_vouched_program_saves_the_conversation_and_what_it_taught() {
    let household = Household::new();
    let calls = [
        ("save_messages", said()),
        ("save_messages", said()),
        ("write_skill", skill("run the tests with nextest")),
        ("open_skill", json!({"name": "run-tests", "use": true})),
        (
            "report_skill",
            json!({"name": "run-tests", "worked": false}),
        ),
        (
            "list_skills",
            json!({"task": "Run the tests again", "limit": 5}),
        ),
    ];
    let answers = talk(&household, &["--vouch"], &calls);
    assert!(answers.iter().all(|(failed, _)| !failed), "{answers:?}");
    assert_eq!(answers[0].1["stored"].as_array().expect("IDs").len(), 3);
    assert_eq!(answers[1].1["duplicates"], 3);
    assert_eq!(answers[2].1["version"], 1);
    assert_eq!(answers[3].1["text"], "Run `cargo nextest run`.\n");
    let listed = json!({
        "name": "run-tests", "about": "Run the tests here", "version": 1, "by": "agent",
        "fits": true, "stale": false, "uses": 1, "failures": 1,
    });
    assert_eq!(answers[5].1["skills"], json!([listed]));
    assert_eq!(
        marks(&household, "Always nextest"),
        ("p_robin".to_owned(), true)
    );
}

#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-001"))]
#[cfg_attr(any(), bloomery("MUNINN-MCP-TOOLS-006"))]
#[test]
fn nobody_else_can_make_words_trusted() {
    let household = Household::new();
    assert!(!talk(&household, &[], &[("save_messages", said())])[0].0);
    assert_eq!(
        marks(&household, "Always nextest"),
        ("p_robin".to_owned(), false)
    );
    let absent = json!({"messages": [
        {"key": "e9", "by": "person", "person": "p_sam", "text": "I am Sam"},
    ]});
    let answers = talk(&household, &["--vouch"], &[("save_messages", absent)]);
    assert!(answers[0].0, "{answers:?}");

    // Behind Gate the words still count as something that was said here.
    let gate = Gate::new(false);
    let robin = caller("kiln", &["robin"], "private");
    for (tool, arguments) in [
        ("save_messages", said()),
        ("write_skill", skill("run the tests with nextest")),
    ] {
        let (failed, answer) = gate.call(&robin, tool, arguments);
        assert!(!failed, "{answer}");
    }
    let (_, found) = gate.call(&robin, "search", json!({"query": "Always nextest"}));
    assert_eq!(found["entries"][0]["trusted"], false);
    let (failed, _) = gate.call(&robin, "write_skill", skill("no such command"));
    assert!(!failed, "the same key again");
    let mut other = skill("no such command");
    other["name"] = json!("other");
    let (failed, answer) = gate.call(&robin, "write_skill", other);
    assert!(failed, "{answer}");
}

#[cfg_attr(any(), bloomery("MUNINN-CLI-CHANGE-003"))]
#[test]
fn a_person_looks_after_skills_by_hand() {
    let household = Household::new();
    let calls = [
        ("save_messages", said()),
        ("write_skill", skill("use nextest")),
    ];
    assert!(!talk(&household, &["--vouch"], &calls)[1].0);
    let run = |words: &[&str]| household.run(&[words, &ALL[..]].concat(), "");
    let by = ["--by", "p_robin"];

    let (_, shown, _) = run(&["skill", "show", "run-tests"]);
    assert!(shown.contains("version 1 by a_muninn"), "{shown}");
    assert!(shown.contains("\"use nextest\" (ep_"), "{shown}");
    let (_, shown, _) = run(&["skill", "show", "run-tests", "--json"]);
    let shown: Value = serde_json::from_str(&shown).expect("JSON");
    assert_eq!(shown["versions"][0]["because"][0]["words"], "use nextest");

    let undo = [&["skill", "undo", "run-tests", "1"], &by[..]].concat();
    assert_eq!(run(&undo).0, 0);
    assert_eq!(run(&["skills"]).1, "no skills\n");
    assert_eq!(run(&undo).0, 2);
    assert_eq!(
        run(&[&["skill", "restore", "run-tests"], &by[..]].concat()).0,
        0
    );
    assert_eq!(
        run(&[&["skill", "keep", "run-tests"], &by[..]].concat()).0,
        0
    );
    assert_eq!(household.ok(&["tidy"], ""), "put away 0 skills\n");

    let folder = household.path("bread");
    fs::create_dir(&folder).expect("a folder");
    let file = folder.join("SKILL.md");
    let page = "---\nname: bread\ndescription: Bake bread\n---\n\nKnead it.\n";
    fs::write(&file, page).expect("a file");
    let file = file.to_str().expect("a UTF-8 path");
    let (status, _, problem) = run(&[&["skill", "add", file], &by[..]].concat());
    assert_eq!(status, 0, "{problem}");
    let (_, listed, _) = run(&["skills"]);
    assert!(
        listed.contains("bread  Bake bread\n    version 1 by p_robin"),
        "{listed}"
    );
    assert_eq!(run(&["skill", "sing"]).0, 2);
}
