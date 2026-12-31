//! Search by meaning, with a stand-in for the model.

use std::cell::Cell;
use std::fs;

use muninn_disk::Result;
use muninn_format::{Fact, FactDate, Labels, Page};
use muninn_index::{Engine, Found, Index, Mode};
use muninn_meaning::Meaning;
use muninn_store::{Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Level, Origin, PageType, Trust, Via};
use tempfile::TempDir;

/// Knows that a few words are about the same thing.
#[derive(Debug)]
struct Standin {
    name: &'static str,
    read: Cell<usize>,
}

impl Standin {
    fn new(name: &'static str) -> Self {
        let read = Cell::new(0);
        Self { name, read }
    }
}

impl Meaning for Standin {
    fn name(&self) -> &str {
        self.name
    }
    fn enough(&self) -> f32 {
        0.5
    }
    fn vectors(&self, text: &str) -> Result<Vec<Vec<f32>>> {
        self.read.set(self.read.get() + 1);
        let has = |words: &[&str]| words.iter().any(|word| text.contains(word));
        let pet = has(&["dog", "puppy", "pet"]);
        // Two parts, as for a long text. Only the second says something.
        let sign = if pet { 1.0 } else { 0.0 };
        Ok(vec![vec![0.0, 0.0], vec![sign, 0.0]])
    }
}

fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix(1_792_310_400 + minutes * 60)
}

fn visit(session: &str, people: &[&str], clearance: Level) -> Visit {
    Visit {
        session: session.to_owned(),
        people: people.iter().map(|id| (*id).to_owned()).collect(),
        clearance,
    }
}

fn home() -> (TempDir, Home) {
    let folder = TempDir::new().expect("a folder");
    let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
    let lock = home.lock().expect("the lock");
    for id in ["p_robin", "p_sam"] {
        lock.add_person(id, id, at(0)).expect("a person");
    }
    drop(lock);
    (folder, home)
}

fn say(home: &Home, session: &str, text: &str, level: Level, origin: Option<Origin>) -> String {
    let entry = NewEntry {
        by: "p_robin".to_owned(),
        text: text.to_owned(),
        origin,
        level: Some(level),
        at: None,
        key: None,
    };
    let lock = home.lock().expect("the lock");
    let talk = visit(session, &["p_robin"], Level::KeepLocal);
    let saved = save(&lock, &talk, vec![entry], at(0)).expect("saved");
    end(&lock, &talk, at(0)).expect("closed");
    saved.stored.first().expect("an entry").clone()
}

fn recall(home: &Home, model: Option<&dyn Meaning>, visit: &Visit, mode: Mode) -> Found {
    let lock = home.lock().expect("the lock");
    let index = Index::open(&lock, model.map_or(Engine::Words, Engine::Meaning)).expect("an index");
    let found = index.recall(&lock, visit, "Any pet here?", 5, mode, at(1));
    found.expect("an answer")
}

fn texts(found: &Found) -> Vec<&str> {
    found.entries.iter().map(|e| e.text.as_str()).collect()
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-001"))]
#[test]
fn other_words_with_the_same_meaning_are_found() {
    let (_folder, home) = home();
    say(&home, "1", "The dog sleeps", Level::Open, None);
    say(&home, "2", "The oven is hot", Level::Open, None);
    let robin = visit("3", &["p_robin"], Level::Open);
    // Without a model, only words count.
    assert_eq!(recall(&home, None, &robin, Mode::Search), Found::default());
    let model = Standin::new("a");
    let found = recall(&home, Some(&model), &robin, Mode::Search);
    assert_eq!(texts(&found), ["The dog sleeps"]);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-002"))]
#[test]
fn meaning_follows_the_same_access_rules() {
    let (_folder, home) = home();
    say(&home, "1", "The dog is private", Level::Private, None);
    say(
        &home,
        "2",
        "A dog that was pasted",
        Level::Open,
        Some(Origin::Pasted),
    );
    let model = Standin::new("a");
    let ask = |session, people: &[&str], clearance, mode| {
        let visit = visit(session, people, clearance);
        let found = recall(&home, Some(&model), &visit, mode);
        texts(&found).join(", ")
    };
    let robin: &[&str] = &["p_robin"];
    let all = ask("3", robin, Level::Private, Mode::Search);
    assert!(all.contains("private") && all.contains("pasted"), "{all}");
    assert_eq!(
        ask("3", robin, Level::Open, Mode::Search),
        "A dog that was pasted"
    );
    assert_eq!(
        ask("3", &["p_robin", "p_sam"], Level::Private, Mode::Search),
        ""
    );
    // By itself, only trusted words from other conversations.
    assert_eq!(
        ask("3", robin, Level::Private, Mode::Automatic),
        "The dog is private"
    );
    assert_eq!(ask("1", robin, Level::Private, Mode::Automatic), "");
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-003"))]
#[test]
fn numbers_are_made_once_and_can_be_thrown_away() {
    let (_folder, home) = home();
    say(&home, "1", "The dog sleeps", Level::Open, None);
    let robin = visit("3", &["p_robin"], Level::Open);
    let model = Standin::new("a");
    let first = recall(&home, Some(&model), &robin, Mode::Search);
    assert_eq!(model.read.replace(0), 2);
    // Now only the question is read.
    recall(&home, Some(&model), &robin, Mode::Search);
    assert_eq!(model.read.replace(0), 1);
    // Another model starts over, and so does an index that was deleted.
    let other = Standin::new("b");
    recall(&home, Some(&other), &robin, Mode::Search);
    assert_eq!(other.read.replace(0), 2);
    Index::delete(&home.lock().expect("the lock")).expect("deleted");
    assert_eq!(recall(&home, Some(&other), &robin, Mode::Search), first);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-004"))]
#[test]
fn a_large_import_is_read_in_parts() {
    let (_folder, home) = home();
    let entries = (0..150).map(|n| NewEntry {
        by: "p_robin".to_owned(),
        text: format!("dog number {n}"),
        origin: None,
        level: Some(Level::Open),
        at: None,
        key: None,
    });
    let lock = home.lock().expect("the lock");
    let talk = visit("1", &["p_robin"], Level::Open);
    save(&lock, &talk, entries.collect(), at(0)).expect("saved");
    let model = Standin::new("a");
    let index = Index::open(&lock, Engine::Meaning(&model)).expect("an index");
    assert_eq!(model.read.get(), 100);
    assert_eq!(index.learn(&lock).expect("a count"), 0);
    assert_eq!(model.read.get(), 150);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-MEANING-001"))]
#[test]
fn facts_are_found_by_meaning_too() {
    let (_folder, home) = home();
    let place = say(&home, "1", "We call him Biscuit", Level::Open, None);
    let labels = Labels {
        since: None,
        until: None,
        learned: FactDate::parse("2026-10-18").expect("a date"),
        by: "p_robin".to_owned(),
        via: Via::Stated,
        conf: Confidence::High,
        written_level: Some(Level::Open),
        written_trust: Some(Trust::Trusted),
        ev: vec![place],
        seen: None,
        replaced_by: None,
        keep: None,
        flag: None,
    };
    let mut page = Page::create("n_biscuit", PageType::Thing, "Biscuit").expect("a page");
    page.add_fact(&Fact::new("f_1", "Biscuit is a puppy", labels).expect("a fact"));
    let folder = home.spaces().expect("spaces")[0].pages_folder();
    fs::create_dir_all(&folder).expect("a folder");
    fs::write(folder.join("biscuit.md"), page.to_string()).expect("a page");
    let robin = visit("3", &["p_robin"], Level::Open);
    let found = recall(&home, Some(&Standin::new("a")), &robin, Mode::Search);
    assert_eq!(found.facts[0].text, "Biscuit is a puppy");
    assert_eq!(texts(&found), ["We call him Biscuit"]);
}
