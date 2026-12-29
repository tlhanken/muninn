//! The commands a person types.

use std::fs;

use serde_json::json;

use crate::common::{Household, run};

fn talk(household: &Household) {
    let answer = household.hook(&json!({
        "op": "save", "session": "1", "people": ["p_robin", "a_muninn"],
        "messages": [
            {"by": "p_robin", "text": "The boiler code is zebra-lamp."},
            {"by": "a_muninn", "text": "The boiler manual is online."},
        ],
    }));
    assert_eq!(answer["ok"], true, "{answer}");
    household.hook(&json!({"op": "end", "session": "1", "people": ["p_robin", "a_muninn"]}));
}

#[test]
fn a_person_can_search_confirm_and_look_after_a_home() {
    let household = Household::new();
    talk(&household);
    let search = [
        "search",
        "boiler",
        "--people",
        "p_robin",
        "--clearance",
        "private",
    ];
    let out = household.ok(&search, "");
    assert!(
        out.contains("transcript.md:11") && out.contains("a_muninn (untrusted)"),
        "{out}"
    );
    // Without a clearance, private entries stay hidden.
    assert_eq!(household.ok(&search[..4], ""), "0 found\n");
    assert_eq!(household.ok(&["verify"], ""), "0 problems\n");

    let entries = household.hook(&json!({
        "op": "recall", "session": "2", "people": ["p_robin"], "clearance": "private",
        "question": "boiler",
    }));
    let id = entries["entries"][0]["id"]
        .as_str()
        .expect("an ID")
        .replace("m_1", "m_2");
    assert_eq!(
        household.ok(&["confirm", &id, "--by", "p_robin"], ""),
        "confirmed 1 entries\n"
    );
    assert!(!household.ok(&search, "").contains("untrusted"));
}

#[cfg_attr(any(), bloomery("MUNINN-CARE-READY-001"))]
#[test]
fn a_home_is_ready_only_with_a_backup_that_holds_everything() {
    let household = Household::new();
    talk(&household);
    let (status, out, _) = household.run(&["ready"], "");
    assert_eq!(status, 1);
    assert!(
        out.contains("yes  every entry") && out.contains("NO   a backup"),
        "{out}"
    );
    let copy = household.path("copy");
    household.ok(&["backup", copy.to_str().expect("a path")], "");
    assert!(household.ok(&["ready"], "").contains("yes  a backup"));
    household.hook(&json!({
        "op": "save", "session": "3", "people": ["p_robin"],
        "messages": [{"by": "p_robin", "text": "new"}],
    }));
    assert_eq!(household.run(&["ready"], "").0, 1);
    let new = household.path("new host");
    let (copy, new) = (
        copy.to_str().expect("a path"),
        new.to_str().expect("a path"),
    );
    assert_eq!(run(&["restore", copy, new], "").0, 0);
    assert_eq!(run(&["verify", "--home", new], "").1, "0 problems\n");
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-003"))]
#[test]
fn a_purge_also_clears_the_index() {
    let household = Household::new();
    talk(&household);
    let search = [
        "search",
        "zebra",
        "--people",
        "p_robin",
        "--clearance",
        "private",
    ];
    assert!(household.ok(&search, "").ends_with("1 found\n"));
    let holds = || {
        let index = fs::read(household.path("home/index.sqlite")).unwrap_or_default();
        index.windows(5).any(|w| w == b"zebra")
    };
    assert!(holds());
    let out = household.ok(&["purge", "--by", "p_robin"], "zebra-lamp\n");
    assert!(out.starts_with("removed from 1 files"), "{out}");
    assert!(!holds());
    assert_eq!(household.ok(&search, ""), "0 found\n");
    assert!(!holds());
}

#[test]
fn old_notes_can_be_imported() {
    let household = Household::new();
    let notes = household.path("notes");
    fs::create_dir(&notes).expect("a folder");
    fs::write(notes.join("tea.md"), "# Tea\n\nGreen tea at 80 degrees.\n").expect("a file");
    let notes = notes.to_str().expect("a path");
    let import = ["import", notes, "--source", "s_v1", "--people", "p_robin"];
    assert!(
        household
            .ok(&import, "")
            .starts_with("1 files, 1 new untrusted entries, 0")
    );
    assert!(
        household
            .ok(&import, "")
            .starts_with("1 files, 0 new untrusted entries, 1")
    );
}

#[test]
fn a_golden_set_can_be_run() {
    let folder = tempfile::TempDir::new().expect("a folder");
    let write = |name: &str, text: &str| fs::write(folder.path().join(name), text).expect("a file");
    write(
        "conversations.toml",
        "[[conversation]]\nsession = \"1\"\nat = \"2026-01-01T00:00:00Z\"\npeople = [\"p_robin\"]\n[[conversation.message]]\nkey = \"tea\"\nby = \"p_robin\"\ntext = \"likes tea\"\n",
    );
    let question = "[[question]]\nid = \"q\"\ncategory = \"c\"\nask = \"tea?\"\npeople = [\"p_robin\"]\nevidence = [\"tea\"]\n";
    write("questions.toml", question);
    let path = folder.path().to_str().expect("a path");
    let (status, out, err) = run(&["eval", path], "");
    assert_eq!(status, 0, "{err}");
    assert!(out.contains("| c | 0 of 1 | 1 of 1 | 1 of 1 |"), "{out}");
    write(
        "questions.toml",
        &format!("{question}forbidden = [\"tea\"]\n"),
    );
    assert_eq!(run(&["eval", path], "").0, 1);
}

#[test]
fn mistakes_are_explained() {
    for (args, problem) in [
        (&["dance"][..], "cannot run `dance` like that"),
        (&[], "no command was given"),
        (&["verify"], "--home is missing"),
        (&["verify", "--home"], "--home needs a value"),
        (&["verify", "--hom", "x"], "--hom is not an option"),
        (&["verify", "--home", "/nowhere/at all"], "NotAHome"),
    ] {
        let (status, _, err) = run(args, "");
        assert_eq!(status, 2);
        assert!(err.contains(problem), "{err}");
    }
    assert_eq!(run(&["--help"], "").0, 0);
}
