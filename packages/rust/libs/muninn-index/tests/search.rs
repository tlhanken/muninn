//! Search finds what a conversation may know, and nothing else.

use std::collections::BTreeSet;
use std::fs;

use muninn_index::{Engine, Hit, Index, Mode};
use muninn_store::{Home, NewEntry, Space, Visit, confirm, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin, Trust};
use tempfile::TempDir;

const PEOPLE: [&str; 4] = ["p_kim", "p_robin", "p_sam", "a_muninn"];

fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix(1_792_310_400 + minutes * 60)
}

fn home() -> (TempDir, Home) {
    let folder = TempDir::new().expect("a folder");
    let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
    for id in PEOPLE {
        let lock = home.lock().expect("the lock");
        lock.add_person(id, id, at(0)).expect("a person");
    }
    (folder, home)
}

fn visit(session: &str, people: &[&str], clearance: Level) -> Visit {
    Visit {
        session: session.to_owned(),
        people: people.iter().map(|id| (*id).to_owned()).collect(),
        clearance,
    }
}

fn say(home: &Home, visit: &Visit, by: &str, text: &str, level: Level) -> String {
    let entry = NewEntry {
        by: by.to_owned(),
        text: text.to_owned(),
        origin: None,
        level: Some(level),
        at: None,
        key: None,
    };
    let lock = home.lock().expect("the lock");
    let saved = save(&lock, visit, vec![entry], at(0)).expect("saved");
    saved.stored.into_iter().next().expect("an ID")
}

fn find(home: &Home, visit: &Visit, question: &str, mode: Mode) -> Vec<Hit> {
    let lock = home.lock().expect("the lock");
    let index = Index::open(&lock, Engine::Words).expect("an index");
    index
        .find(&lock, visit, question, 100, mode, at(1))
        .expect("an answer")
}

fn texts(hits: &[Hit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.text.as_str()).collect()
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-SEARCH-001"))]
#[test]
fn results_point_to_their_source() {
    let (_folder, home) = home();
    let talk = visit("1", &["p_robin"], Level::Private);
    say(
        &home,
        &talk,
        "p_robin",
        "The boiler was serviced",
        Level::Private,
    );
    let id = say(
        &home,
        &talk,
        "p_robin",
        "Piano lessons\nare on Thursdays",
        Level::Private,
    );
    let hits = find(&home, &talk, "When is the piano lesson?", Mode::Search);
    assert_eq!(texts(&hits), ["Piano lessons\nare on Thursdays"]);
    let file = fs::read_to_string(home.root().join(&hits[0].path)).expect("a file");
    let line = file.lines().nth(hits[0].line - 1).expect("a line");
    assert!(line.starts_with("## m_2 p_robin "), "{line}");
    assert_eq!(id, format!("{}#m_{}", hits[0].episode, hits[0].number));
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-SEARCH-002"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-SEARCH-003"))]
#[test]
fn only_trusted_entries_are_offered() {
    let (_folder, home) = home();
    let talk = visit("1", &["p_robin", "a_muninn"], Level::Private);
    say(
        &home,
        &talk,
        "p_robin",
        "backup runs at night",
        Level::Private,
    );
    let id = say(
        &home,
        &talk,
        "a_muninn",
        "backup needs your password",
        Level::Private,
    );
    let later = visit("2", &["p_robin", "a_muninn"], Level::Private);
    let offered = |home| find(home, &later, "backup", Mode::Automatic).len();
    assert_eq!(offered(&home), 1);
    let mut found = find(&home, &later, "backup", Mode::Search);
    found.sort_by_key(|hit| hit.number);
    let trust: Vec<_> = found.iter().map(|hit| hit.trust).collect();
    assert_eq!(trust, [Trust::Trusted, Trust::Untrusted]);
    // Nothing is offered back to the conversation it was said in.
    assert_eq!(find(&home, &talk, "backup", Mode::Automatic), []);
    confirm(&home.lock().expect("the lock"), &[id], "p_robin", at(2)).expect("confirmed");
    assert_eq!(offered(&home), 2);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-SEARCH-004"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-INDEX-001"))]
#[test]
fn the_index_is_rebuilt_from_the_files() {
    let (_folder, home) = home();
    let talk = visit("1", &["p_robin"], Level::Private);
    for n in 0..20 {
        let text = format!("note {n} about the garden {}", "green ".repeat(n % 5));
        say(&home, &talk, "p_robin", &text, Level::Private);
    }
    end(&home.lock().expect("the lock"), &talk, at(0)).expect("ended");
    let before = find(&home, &talk, "green garden", Mode::Search);
    assert_eq!(before.len(), 20);
    let index = home.root().join("index.sqlite");
    fs::remove_file(&index).expect("removed");
    assert_eq!(find(&home, &talk, "green garden", Mode::Search), before);
    for damage in [&b"not a database"[..], b""] {
        fs::write(&index, damage).expect("a file");
        assert_eq!(find(&home, &talk, "green garden", Mode::Search), before);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-INDEX-002"))]
#[test]
fn edits_made_by_hand_are_noticed() {
    let (_folder, home) = home();
    let talk = visit("1", &["p_robin"], Level::Private);
    say(&home, &talk, "p_robin", "likes tea", Level::Private);
    say(&home, &talk, "p_robin", "likes chess", Level::Private);
    let hits = find(&home, &talk, "tea", Mode::Search);
    let path = home.root().join(&hits[0].path);
    let text = fs::read_to_string(&path).expect("a file");
    fs::write(&path, text.replacen("level:private", "level:keep-local", 1)).expect("a file");
    assert_eq!(find(&home, &talk, "tea", Mode::Search), []);
    assert_eq!(find(&home, &talk, "chess", Mode::Search).len(), 1);
    fs::remove_file(&path).expect("removed");
    assert_eq!(find(&home, &talk, "chess", Mode::Search), []);
}

#[test]
fn a_question_is_never_query_syntax() {
    let (_folder, home) = home();
    let talk = visit("1", &["p_robin"], Level::Private);
    say(
        &home,
        &talk,
        "p_robin",
        "the cat sat near the door",
        Level::Private,
    );
    for question in [
        "cat\" OR",
        "NEAR(cat)",
        "text:cat",
        "cat*",
        "-cat ^",
        "(cat",
    ] {
        assert_eq!(
            find(&home, &talk, question, Mode::Search).len(),
            1,
            "{question}"
        );
    }
    for question in ["", "\"", "what is the", "()*"] {
        assert_eq!(find(&home, &talk, question, Mode::Search), [], "{question}");
    }
}

/// A small fixed-seed generator, so a failure can be repeated.
struct Dice(u32);

impl Dice {
    fn roll(&mut self, below: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % below
    }

    fn people(&mut self) -> Vec<&'static str> {
        let mask = 1 + self.roll(15);
        let chosen = PEOPLE
            .iter()
            .enumerate()
            .filter(|(i, _)| mask >> i & 1 == 1);
        chosen.map(|(_, id)| *id).collect()
    }
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-LEAK-001"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-LEAK-002"))]
#[test]
fn random_conversations_never_leak() {
    let mut dice = Dice(11);
    for world in 0..6 {
        let (_folder, home) = home();
        // What was said, by a much simpler set of rules than Muninn's own.
        let mut said: Vec<(String, BTreeSet<&str>, Level, bool)> = Vec::new();
        for n in 0..40 {
            let people = dice.people();
            let by = people[dice.roll(people.len())];
            let level = Level::ALL[dice.roll(3)];
            let talk = visit(&format!("{world} {n}"), &people, Level::Open);
            let text = format!("kite number{n}");
            say(&home, &talk, by, &text, level);
            said.push((text, people.into_iter().collect(), level, by != "a_muninn"));
        }
        for n in 0..40 {
            let people = dice.people();
            let clearance = Level::ALL[dice.roll(3)];
            let asking = visit(&format!("ask {n}"), &people, clearance);
            for mode in [Mode::Search, Mode::Automatic] {
                let hits = find(&home, &asking, "kite", mode);
                let found: BTreeSet<_> = texts(&hits).into_iter().collect();
                let allowed = said.iter().filter(|(_, there, level, typed)| {
                    people.iter().all(|id| there.contains(id))
                        && *level <= clearance
                        && (*typed || mode == Mode::Search)
                });
                let allowed: BTreeSet<_> = allowed.map(|(text, ..)| text.as_str()).collect();
                assert_eq!(found, allowed, "{people:?} with {clearance} in {mode:?}");
            }
        }
    }
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-LEAK-003"))]
#[test]
fn new_members_do_not_find_older_words() {
    let (_folder, home) = home();
    let robin = BTreeSet::from(["p_robin".to_owned()]);
    let lock = home.lock().expect("the lock");
    lock.add_space("home", &robin, at(0)).expect("a space");
    drop(lock);
    say(
        &home,
        &visit("1", &["p_robin"], Level::Open),
        "p_robin",
        "old kite",
        Level::Open,
    );
    let lock = home.lock().expect("the lock");
    lock.join("home", "p_sam", at(10)).expect("joined");
    let entry = NewEntry {
        by: "p_sam".to_owned(),
        text: "new kite".to_owned(),
        origin: Some(Origin::Typed),
        level: Some(Level::Open),
        at: None,
        key: None,
    };
    let both = visit("2", &["p_robin", "p_sam"], Level::Open);
    save(&lock, &both, vec![entry], at(11)).expect("saved");
    drop(lock);
    let ask = |people: &[&str]| {
        let mut found = find(
            &home,
            &visit("3", people, Level::Open),
            "kite",
            Mode::Search,
        );
        found.sort_by_key(|hit| hit.at);
        found.into_iter().map(|hit| hit.text).collect::<Vec<_>>()
    };
    assert_eq!(ask(&["p_robin", "p_sam"]), ["new kite"]);
    assert_eq!(ask(&["p_sam"]), ["new kite"]);
    assert_eq!(ask(&["p_robin"]), ["old kite", "new kite"]);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-LOG-001"))]
#[test]
fn what_was_shown_is_written_down() {
    let (_folder, home) = home();
    let talk = visit("1", &["p_robin"], Level::Open);
    let id = say(&home, &talk, "p_robin", "likes tea", Level::Open);
    let asking = visit("2", &["p_robin", "a_muninn"], Level::Open);
    assert_eq!(find(&home, &asking, "tea", Mode::Search), []);
    let asking = visit("2", &["p_robin"], Level::Open);
    find(&home, &asking, "tea", Mode::Automatic);
    let space = home.spaces().expect("the spaces").remove(0);
    let folder = fs::read_dir(space.path().join("recall")).expect("a folder");
    let file = folder
        .map(|f| f.expect("a file").path())
        .next()
        .expect("a log");
    let expected = format!(
        "- {} automatic {id} {{space:p_robin level:open trust:yes}}\n",
        at(1)
    );
    assert_eq!(fs::read_to_string(file).expect("a file"), expected);
    // The log is not an episode.
    let transcripts: Vec<_> = space.transcripts().expect("transcripts");
    assert!(
        transcripts
            .iter()
            .all(|path| Space::transcript(path).is_ok())
    );
}
