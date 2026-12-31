//! The commands a person types.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::thread::{JoinHandle, spawn};

use serde_json::{Value, json};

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
        "confirmed 1\n"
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
    // QMD's copy of the memories can be made again.
    fs::create_dir_all(household.path("home/index.qmd/memories")).expect("a folder");
    household.ok(&["backup", copy.to_str().expect("a path")], "");
    assert!(!copy.join("index.qmd").exists());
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

/// Answers one request after another as a model provider would, and returns
/// what was sent.
pub fn provider(answers: Vec<Value>) -> (String, JoinHandle<Vec<String>>) {
    let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
    let address = format!("http://{}/v1", listener.local_addr().expect("an address"));
    let serve = move |answer: Value| {
        let (stream, _) = listener.accept().expect("a request");
        let mut reader = BufReader::new(stream);
        let (mut length, mut line) = (0, String::new());
        while reader.read_line(&mut line).expect("a header") > 2 {
            if let Some(value) = line.to_lowercase().strip_prefix("content-length:") {
                length = value.trim().parse().expect("a length");
            }
            line.clear();
        }
        let mut request = vec![0; length];
        reader.read_exact(&mut request).expect("a body");
        let body = json!({
            "choices": [{"message": {"content": answer.to_string()}, "finish_reason": "stop"}],
            "usage": {"prompt_tokens": 10, "completion_tokens": 5, "cost": 0.00015},
        })
        .to_string();
        let size = body.len();
        let head = format!("HTTP/1.1 200 OK\r\nconnection: close\r\ncontent-length: {size}");
        write!(reader.get_mut(), "{head}\r\n\r\n{body}").expect("sent");
        String::from_utf8(request).expect("text")
    };
    (
        address,
        spawn(move || answers.into_iter().map(serve).collect()),
    )
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-FACT-005"))]
#[cfg_attr(any(), bloomery("MUNINN-CLI-CHANGE-002"))]
#[cfg_attr(any(), bloomery("MUNINN-CLI-LOOK-003"))]
#[test]
fn facts_are_filed_and_found_from_the_command_line() {
    let household = Household::new();
    talk(&household);
    let boiler = json!([{"name": "boiler", "type": "thing"}]);
    let fact = json!({
        "about": "boiler", "statement": "The heating password is zebra-lamp",
        "since": null, "until": null, "entry": 1, "quote": "boiler code is zebra-lamp",
    });
    let (address, served) = provider(vec![
        json!({"entities": boiler, "facts": [fact], "relations": []}),
        json!({"entities": [], "facts": [], "relations": []}),
    ]);
    let settings = format!(
        "address = \"{address}\"\nmodel = \"standin\"\nclearance = \"private\"\n\
         daily_limit_usd = 0.5\ninput_usd = 1.0\noutput_usd = 1.0\n"
    );
    fs::write(household.path("home/registry/model.toml"), settings).expect("the settings");
    assert_eq!(
        household.ok(&["catalog"], ""),
        "1 episodes, 1 new facts, 0 known already, 0 refused, $0.000300\n"
    );
    // The person's words and the agent's are asked about apart.
    let sent = served.join().expect("requests");
    assert!(sent[0].contains("zebra-lamp") && !sent[0].contains("manual"));
    assert!(!sent[1].contains("zebra-lamp") && sent[1].contains("manual"));

    let people = ["--people", "p_robin,a_muninn", "--clearance", "private"];
    let search = [
        "search", "heating", people[0], people[1], people[2], people[3],
    ];
    let out = household.ok(&search, "");
    let id = out.split_whitespace().find(|word| word.starts_with("f_"));
    let id = id.unwrap_or_else(|| panic!("no fact in {out}"));
    assert!(
        out.contains("pages/boiler.md:") && out.ends_with("2 found\n"),
        "{out}"
    );
    let confirm = household.ok(&["confirm", id, "--by", "p_robin"], "");
    assert_eq!(confirm, "confirmed 1\n");
    assert!(household.ok(&search, "").contains(" confirmed\n"));
    // What was written passes Muninn's own checker.
    let pages = household.path("home/spaces/a_muninn+p_robin/pages");
    let (status, out, _) = run(&["check", pages.to_str().expect("a UTF-8 path")], "");
    assert_eq!(status, 0, "{out}");
    assert_eq!(household.ok(&["verify"], ""), "0 problems\n");
    a_person_changes(&household, id);
}

/// Corrects this fact and then forgets it.
fn a_person_changes(household: &Household, id: &str) {
    let people = ["--people", "p_robin,a_muninn", "--clearance", "private"];
    let look = |words: &[&str]| household.run(&[words, &people].concat(), "").1;
    assert!(look(&["pages"]).contains("pages/boiler.md  boiler  1 facts\n"));
    assert!(look(&["show", "boiler"]).contains(id));

    let text = "The heating password is zebra-torch";
    let out = household.ok(&["correct", id, text, "--by", "p_robin"], "");
    assert!(out.contains("taken at their word"), "{out}");
    let new = out.split_whitespace().next().expect("the new ID");
    let shown = look(&["show", new]);
    assert!(
        shown.contains(text) && shown.contains("from: ep_"),
        "{shown}"
    );
    let offered = look(&["recall", "What is the heating password?"]);
    assert!(offered.contains(new) && !offered.contains(id), "{offered}");

    let out = household.ok(&["forget", new, "--by", "p_robin"], "");
    assert!(
        out.starts_with("forgot 1\n") && out.contains("brings them back"),
        "{out}"
    );
    for words in [
        &["search", "heating password"][..],
        &["recall", "heating password"],
    ] {
        assert!(!look(words).contains(new), "{words:?}");
    }
    assert_eq!(
        household
            .run(&["forget", "f_none", "--by", "p_robin"], "")
            .0,
        1
    );
    assert_eq!(
        household
            .run(&["forget", "ep_1#m_1", "--by", "p_robin"], "")
            .0,
        2
    );
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-005"))]
#[test]
fn search_does_not_quietly_go_on_without_its_model() {
    let household = Household::new();
    talk(&household);
    assert_eq!(household.ok(&["learn"], ""), "everything has been read\n");
    let settings = household.path("home/registry/meaning.toml");
    fs::write(&settings, "folder = \"/nowhere\"\n").expect("the settings");
    let search = ["search", "boiler", "--people", "p_robin"];
    let (status, _, err) = household.run(&search, "");
    assert_eq!(status, 2);
    assert!(err.contains("/nowhere/model.onnx"), "{err}");
}
