//! Facts follow the same rules as the words they rest on.

use std::fs;

use muninn_format::{Fact, FactDate, Labels, Page};
use muninn_index::{Engine, Found, Index, Mode};
use muninn_store::{Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Flag, Level, PageType, Trust, Via};
use tempfile::TempDir;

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

/// A home where Robin has said one thing to nobody else.
struct Desk {
    _folder: TempDir,
    home: Home,
    /// Where Robin's words are.
    place: String,
}

impl Desk {
    fn new(level: Level) -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
        let lock = home.lock().expect("the lock");
        for id in ["p_robin", "p_sam"] {
            lock.add_person(id, id, at(0)).expect("a person");
        }
        let entry = NewEntry {
            by: "p_robin".to_owned(),
            text: "No meat for me since January".to_owned(),
            origin: None,
            level: Some(level),
            at: None,
            key: None,
        };
        let talk = visit("one", &["p_robin"], Level::KeepLocal);
        let saved = save(&lock, &talk, vec![entry], at(0)).expect("saved");
        end(&lock, &talk, at(0)).expect("closed");
        drop(lock);
        let place = saved.stored.first().expect("an entry").clone();
        Self {
            _folder: folder,
            home,
            place,
        }
    }

    fn labels(&self) -> Labels {
        Labels {
            since: FactDate::parse("2026-01"),
            until: None,
            learned: FactDate::parse("2026-10-18").expect("a date"),
            by: "p_robin".to_owned(),
            via: Via::Stated,
            conf: Confidence::High,
            written_level: Some(Level::Open),
            written_trust: Some(Trust::Trusted),
            ev: vec![self.place.clone()],
            seen: None,
            replaced_by: None,
            keep: None,
            flag: None,
        }
    }

    /// Writes Robin's page by hand, as a person could.
    fn write(&self, facts: &[(&str, Labels)]) {
        let mut page = Page::create("p_robin", PageType::Person, "Robin").expect("a page");
        for (n, (statement, labels)) in facts.iter().enumerate() {
            let fact = Fact::new(format!("f_{n}"), *statement, labels.clone());
            page.add_fact(&fact.expect("a fact"));
        }
        let folder = self.home.spaces().expect("spaces")[0].pages_folder();
        fs::create_dir_all(&folder).expect("a folder");
        fs::write(folder.join("robin.md"), page.to_string()).expect("a page");
    }

    fn recall(&self, visit: &Visit, question: &str, mode: Mode) -> Found {
        let lock = self.home.lock().expect("the lock");
        let index = Index::open(&lock, Engine::Words).expect("an index");
        let found = index.recall(&lock, visit, question, 5, mode, at(1));
        found.expect("an answer")
    }
}

const VEGETARIAN: &str = "Robin is a vegetarian";

#[cfg_attr(any(), bloomery("MUNINN-RECALL-FACT-001"))]
#[test]
fn a_fact_leads_to_words_that_the_question_does_not_use() {
    let desk = Desk::new(Level::Open);
    let robin = visit("two", &["p_robin"], Level::Open);
    let nothing = desk.recall(&robin, "Is anyone vegetarian?", Mode::Search);
    assert_eq!(nothing, Found::default());
    desk.write(&[(VEGETARIAN, desk.labels())]);
    let found = desk.recall(&robin, "Is anyone vegetarian?", Mode::Search);
    assert_eq!(found.entries[0].text, "No meat for me since January");
    assert_eq!(found.facts[0].text, VEGETARIAN);
    assert_eq!(found.facts[0].evidence, [desk.place.as_str()]);
    assert_eq!(found.facts[0].since.as_deref(), Some("2026-01"));
    let page = fs::read_to_string(desk.home.root().join(&found.facts[0].path)).expect("a page");
    let line = page.lines().nth(found.facts[0].line - 1).expect("a line");
    assert!(line.contains(VEGETARIAN), "{line}");
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-FACT-002"))]
#[test]
fn a_fact_is_never_less_private_than_its_words() {
    let desk = Desk::new(Level::Private);
    // The label says open, but the words are private.
    desk.write(&[(VEGETARIAN, desk.labels())]);
    let ask = |people: &[&str], clearance| {
        let found = desk.recall(&visit("two", people, clearance), "vegetarian", Mode::Search);
        found.facts.len() + found.entries.len()
    };
    assert_eq!(ask(&["p_robin"], Level::Private), 2);
    assert_eq!(ask(&["p_robin"], Level::Open), 0);
    assert_eq!(ask(&["p_robin", "p_sam"], Level::Private), 0);
    // A fact without words behind it is not shown.
    let labels = Labels {
        ev: vec!["ep_none#m_1".to_owned()],
        ..desk.labels()
    };
    desk.write(&[(VEGETARIAN, labels)]);
    assert_eq!(ask(&["p_robin"], Level::Private), 0);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-FACT-003"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-FACT-004"))]
#[test]
fn what_is_known_about_those_present_is_offered() {
    let desk = Desk::new(Level::Open);
    let untrusted = Labels {
        written_trust: Some(Trust::Untrusted),
        conf: Confidence::Medium,
        ..desk.labels()
    };
    let suppressed = Labels {
        flag: Some(Flag::Suppressed),
        ..desk.labels()
    };
    let old = Labels {
        replaced_by: Some("f_0".to_owned()),
        keep: None,
        until: FactDate::parse("2026-02"),
        ..desk.labels()
    };
    desk.write(&[
        (VEGETARIAN, desk.labels()),
        ("Robin sells meat", untrusted),
        ("Robin wants no reminders", suppressed),
        ("Robin eats everything", old),
    ]);
    let robin = |session| visit(session, &["p_robin"], Level::Open);
    let found = desk.recall(&robin("two"), "hello", Mode::Automatic);
    let profile: Vec<_> = found.profile.iter().map(|f| f.text.as_str()).collect();
    assert_eq!(profile, [VEGETARIAN]);
    // The conversation it comes from already knows.
    let same = desk.recall(&robin("one"), "hello", Mode::Automatic);
    assert_eq!(same.profile, []);
    // Asking finds the untrusted one, but not what is over or suppressed.
    let found = desk.recall(&robin("two"), "Robin", Mode::Search);
    let mut texts: Vec<_> = found.facts.iter().map(|f| f.text.as_str()).collect();
    texts.sort_unstable();
    assert_eq!(texts, [VEGETARIAN, "Robin sells meat"]);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-FACT-005"))]
#[test]
fn what_replaced_old_words_comes_before_them() {
    let desk = Desk::new(Level::Open);
    let say = |text: &str, level| {
        let entry = NewEntry {
            by: "p_robin".to_owned(),
            text: text.to_owned(),
            origin: None,
            level: Some(level),
            at: None,
            key: None,
        };
        let lock = desk.home.lock().expect("the lock");
        let talk = visit(text, &["p_robin"], Level::KeepLocal);
        let saved = save(&lock, &talk, vec![entry], at(0)).expect("saved");
        end(&lock, &talk, at(0)).expect("closed");
        saved.stored.first().expect("an entry").clone()
    };
    let fact = |place: &str, by: Option<&str>| Labels {
        ev: vec![place.to_owned()],
        replaced_by: by.map(str::to_owned),
        keep: None,
        ..desk.labels()
    };
    let first = say("The gym is on Tuesdays", Level::Open);
    let second = say("Now Fridays instead", Level::Open);
    let third = say("Sundays from now on", Level::Private);
    let ask = |clearance| {
        let robin = visit("two", &["p_robin"], clearance);
        let found = desk.recall(&robin, "When is the gym?", Mode::Search);
        let texts = found.entries.iter().map(|entry| entry.text.clone());
        texts.collect::<Vec<_>>()
    };
    assert_eq!(ask(Level::Private), ["The gym is on Tuesdays"]);
    // The newest is found over two steps.
    desk.write(&[
        ("Tuesdays", fact(&first, Some("f_1"))),
        ("Fridays", fact(&second, Some("f_2"))),
        ("Sundays", fact(&third, None)),
    ]);
    let newest = ["Sundays from now on", "The gym is on Tuesdays"];
    assert_eq!(ask(Level::Private), newest);
    // Whoever may not see it does not learn that there is something.
    assert_eq!(ask(Level::Open), ["The gym is on Tuesdays"]);
}
