//! Everything a person does with their memory, from the command line.

use serde_json::{Value, json};

use crate::common::{Household, run};

const ALL: [&str; 4] = ["--people", "p_robin,a_muninn", "--clearance", "private"];

fn with<'a>(words: &[&'a str], more: &[&'a str]) -> Vec<&'a str> {
    [words, more].concat()
}

/// The document that a command prints, and its status.
fn document(household: &Household, args: &[&str], input: &str) -> (u8, Value) {
    let (status, out, err) = household.run(&with(args, &["--json"]), input);
    assert_eq!(err, "", "{args:?}");
    let document = serde_json::from_str(&out).unwrap_or_else(|_| panic!("{args:?}: {out}"));
    (status, document)
}

/// Saves something, and returns its ID.
fn remember(household: &Household, text: &str, more: &[&str], input: &str) -> String {
    let words = ["remember", text, "--people", "p_robin,a_muninn"];
    let (status, saved) = document(household, &with(&words, more), input);
    assert_eq!(status, 0, "{saved}");
    saved["saved"][0].as_str().expect("an ID").to_owned()
}

#[cfg_attr(any(), bloomery("MUNINN-CLI-CHANGE-001"))]
#[test]
fn what_is_remembered_by_hand_is_as_trusted_as_its_source() {
    let household = Household::new();
    let typed = remember(&household, "Tea at four", &["--by", "p_robin"], "");
    let piped = remember(&household, "-", &["--by", "p_robin"], "Tea at five\n");
    let sure = ["--by", "p_robin", "--source", "typed"];
    let sure = remember(&household, "-", &sure, "Tea at six\n");
    let agent = remember(&household, "Tea at seven", &["--by", "a_muninn"], "");
    let strict = ["--by", "p_robin", "--level", "keep-local"];
    let strict = remember(&household, "Tea at eight", &strict, "");
    let trusted = |id: &str| {
        let (_, found) = document(&household, &with(&["show", id], &ALL), "");
        found["entries"][0]["trusted"].clone()
    };
    assert_eq!(
        [&typed, &piped, &sure, &agent, &strict].map(|id| trusted(id)),
        [
            json!(true),
            json!(false),
            json!(true),
            json!(false),
            json!(null)
        ]
    );
    // Each one is a closed conversation, so it can be cataloged.
    assert_eq!(household.ok(&["settle"], ""), "closed 0 episodes\n");

    for wrong in [
        &["remember", "x", "--by", "p_robin"][..],
        &["remember", " ", "--by", "p_robin", "--people", "p_robin"],
        &["remember", "x", "--by", "p_sam", "--people", "p_robin"],
        &[
            "remember", "x", "--by", "a_muninn", "--people", "a_muninn", "--source", "typed",
        ],
        &[
            "remember", "x", "--by", "p_robin", "--people", "p_robin", "--level", "secret",
        ],
    ] {
        let (status, answer) = document(&household, wrong, "");
        assert!(status == 2 && answer["error"].is_string(), "{answer}");
    }
}

#[cfg_attr(any(), bloomery("MUNINN-CLI-LOOK-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CLI-LOOK-002"))]
#[test]
fn looking_shows_only_what_these_people_may_see() {
    let household = Household::new();
    let id = remember(
        &household,
        "The boiler code is zebra-lamp",
        &["--by", "p_robin"],
        "",
    );
    let episode = id.split_once('#').expect("a place").0;
    let hidden: [&[&str]; 3] = [
        &["--people", "p_robin,a_muninn"],
        &["--people", "p_sam", "--clearance", "keep-local"],
        &["--people", "p_robin,p_sam", "--clearance", "keep-local"],
    ];
    for command in [
        &["show", &id][..],
        &["show", episode],
        &["conversations"],
        &["recall", "boiler code"],
    ] {
        assert!(
            household.run(&with(command, &ALL), "").1.contains(episode),
            "{command:?}"
        );
        for people in hidden {
            let out = household.run(&with(command, people), "").1;
            let named = command.last() == Some(&&*id) || command.last() == Some(&episode);
            assert!(
                !out.contains("zebra") && (named || !out.contains(episode)),
                "{out}"
            );
        }
    }
    // Hidden and missing look the same.
    let missing = household.run(&with(&["show", "ep_none"], hidden[1]), "");
    let there = household.run(&with(&["show", episode], hidden[1]), "");
    assert_eq!(
        (missing.0, missing.1.replace("ep_none", episode)),
        (there.0, there.1)
    );
    // An agent saw none of this, so nothing says that it did.
    assert!(
        !household
            .path("home/spaces/a_muninn+p_robin/recall")
            .exists()
    );

    let (_, people) = document(&household, &["people"], "");
    assert_eq!(people["people"][1], json!({"id": "p_sam", "name": "Sam"}));
    household.ok(&["join", "a_muninn+p_robin", "p_sam"], "");
    let (_, spaces) = document(&household, &["spaces"], "");
    let members = &spaces["spaces"][0]["members"];
    assert!(
        members[1]["since"].is_null() && members[2]["since"].is_string(),
        "{spaces}"
    );
}

#[cfg_attr(any(), bloomery("MUNINN-CLI-SCRIPT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CLI-SCRIPT-002"))]
#[test]
fn every_command_gives_a_program_one_safe_document() {
    let household = Household::new();
    let trick = "Tea\u{1b}[2K at\u{202e} noon";
    let id = remember(&household, trick, &["--by", "a_muninn"], "");
    let copy = household.path("copy");
    let copy = copy.to_str().expect("a path");
    let pages = household.path("home/spaces");
    let pages = pages.to_str().expect("a path");
    let search = with(&["search", "tea"], &ALL);
    let commands: [(&[&str], u8); 15] = [
        (&search, 0),
        (&["person", "p_alex", "Alex"], 0),
        (&["space", "house", "p_alex", "p_sam"], 0),
        (&["join", "house", "p_robin"], 0),
        (
            &[
                "import", "/nowhere", "--source", "s_old", "--people", "p_sam",
            ],
            2,
        ),
        (&["confirm", &id, "--by", "p_robin"], 0),
        (&["settle"], 0),
        (&["learn"], 0),
        (&["verify"], 0),
        (&["ready"], 1),
        (&["backup", copy], 0),
        (&["ready"], 0),
        (&["check", pages], 0),
        (&["schema"], 0),
        (&["dance"], 2),
    ];
    for (command, wanted) in commands {
        let (status, answer) = document(&household, command, "");
        assert_eq!(
            (status, answer.is_object()),
            (wanted, true),
            "{command:?}: {answer}"
        );
        assert_eq!(answer["error"].is_string(), wanted == 2, "{answer}");
    }
    // The words are the same, but cannot touch the terminal.
    let (_, found) = document(&household, &search, "");
    assert_eq!(found["entries"][0]["text"], trick);
    for extra in [&[][..], &["--json"]] {
        let out = household.ok(&with(&search, extra), "");
        assert!(
            !out.contains('\u{1b}') && !out.contains('\u{202e}'),
            "{out}"
        );
    }
    assert_eq!(household.run(&["hook", "--json"], "{}").0, 2);
}

#[cfg_attr(any(), bloomery("MUNINN-CLI-SCRIPT-003"))]
#[test]
fn each_command_explains_itself() {
    let help = |args: &[&str]| run(args, "");
    let (status, all, _) = help(&["--help"]);
    assert_eq!(status, 0);
    let (status, one, _) = help(&["remember", "--help"]);
    assert!(
        status == 0 && one.contains("remember TEXT") && !one.contains("confirm"),
        "{one}"
    );
    assert_eq!(help(&["help", "remember"]).1, one);
    assert!(help(&["--version"]).1.starts_with("muninn "));
    for command in [
        "search",
        "recall",
        "show",
        "conversations",
        "pages",
        "people",
        "spaces",
        "remember",
        "confirm",
        "correct",
        "forget",
    ] {
        assert!(all.contains(&format!("\n  {command} ")), "{command}");
    }
}
