//! What was true at some time, on made-up pages.

use std::fs;

use muninn_catalog::{confirm, correct, forget};
use muninn_format::FactDate;
use muninn_history::{Past, timeline};
use muninn_index::{Engine, Index};
use muninn_store::{Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};
use tempfile::TempDir;

fn at(days: i64) -> Timestamp {
    Timestamp::from_unix(1_792_310_400 + days * 86_400)
}

struct Desk {
    _folder: TempDir,
    home: Home,
}

fn visit(people: &[&str], clearance: Level) -> Visit {
    Visit {
        session: "s1".to_owned(),
        people: people.iter().map(|id| (*id).to_owned()).collect(),
        clearance,
    }
}

const BOTH: [&str; 2] = ["p_robin", "a_muninn"];

impl Desk {
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
        for (id, name) in [
            ("p_robin", "Robin"),
            ("p_kim", "Kim"),
            ("a_muninn", "Muninn"),
        ] {
            let lock = home.lock().expect("the lock");
            lock.add_person(id, name, at(0)).expect("a person");
        }
        Self {
            _folder: folder,
            home,
        }
    }

    /// Says something, and returns where it is.
    fn say(&self, text: &str, level: Level) -> String {
        let entry = NewEntry {
            by: "p_robin".to_owned(),
            text: text.to_owned(),
            origin: Some(Origin::Typed),
            level: Some(level),
            at: None,
            key: None,
        };
        let who = Visit {
            session: text.to_owned(),
            ..visit(&BOTH, Level::KeepLocal)
        };
        let lock = self.home.lock().expect("the lock");
        let saved = save(&lock, &who, vec![entry], at(1)).expect("saved");
        end(&lock, &who, at(1)).expect("ended");
        saved.stored[0].clone()
    }

    /// Writes a page by hand.
    fn page(&self, title: &str, facts: &str, relations: &str, history: &str) {
        let space = self.home.spaces().expect("spaces").remove(0);
        let name = title.to_lowercase();
        let kind = if title == "Oslo" { "place" } else { "person" };
        let text = format!(
            "---\nid: n_{name}\nformat: 1\ntype: {kind}\ntitle: {title}\naliases: [{title}y]\n---\n\n\
             ## Facts\n{facts}\n## Relations\n{relations}\n## History\n{history}"
        );
        fs::create_dir_all(space.pages_folder()).expect("a folder");
        fs::write(space.pages_folder().join(format!("{name}.md")), text).expect("a page");
    }

    fn ask(&self, who: &Visit, about: &str, on: Option<&str>) -> Vec<Past> {
        let lock = self.home.lock().expect("the lock");
        let index = Index::open(&lock, Engine::Words).expect("an index");
        let on = on.map(|on| FactDate::parse(on).expect("a date"));
        timeline(&index, &lock, who, about, on).expect("an answer")
    }

    fn texts(&self, who: &Visit, about: &str, on: Option<&str>) -> Vec<(String, bool)> {
        let all = self.ask(who, about, on).into_iter();
        all.map(|past| (past.fact.text, past.sure)).collect()
    }
}

fn line(id: &str, text: &str, more: &str, ev: &str) -> String {
    format!(
        "- [{id}] {text} {{{more} learned:2026-10-19 by:p_robin via:stated conf:high \
         level:private trust:yes ev:{ev}}}\n"
    )
}

fn sure(texts: &[&str]) -> Vec<(String, bool)> {
    texts.iter().map(|t| ((*t).to_owned(), true)).collect()
}

/// Sam lived in Bergen, and has lived in Oslo since March 2025.
fn moved(level: Level) -> Desk {
    let desk = Desk::new();
    let old = desk.say("Sam lives in Bergen", Level::Private);
    let new = desk.say("Sam moved to Oslo", level);
    desk.page("Oslo", "", "", "");
    desk.page(
        "Sam",
        &line("f_new", "lives in Oslo", "since:2025-03", &new),
        &line("r_1", "likes → [[Oslo]]", "", &new),
        &line(
            "f_old",
            "lives in Bergen",
            "since:2020 until:2025-03 replaced_by:f_new",
            &old,
        ),
    );
    desk
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-001"))]
#[test]
fn changes_come_in_order() {
    let desk = moved(Level::Private);
    let who = visit(&BOTH, Level::Private);
    let all = desk.ask(&who, "sam", None);
    let texts: Vec<_> = all.iter().map(|past| past.fact.text.as_str()).collect();
    assert_eq!(
        texts,
        ["lives in Bergen", "lives in Oslo", "Sam likes Oslo"]
    );
    assert_eq!(all[0].replaced_by.as_deref(), Some("f_new"));
    assert_eq!(all[0].fact.until.as_deref(), Some("2025-03"));
    assert_eq!(all[0].fact.evidence.len(), 1);
    // By another name, by ID, and from the page a relation points to.
    assert_eq!(desk.ask(&who, "Samy", None), all);
    assert_eq!(desk.ask(&who, "n_sam", None), all);
    assert_eq!(desk.texts(&who, "Oslo", None), sure(&["Sam likes Oslo"]));
    assert!(desk.ask(&who, "Nobody", None).is_empty());
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-002"))]
#[test]
fn a_date_finds_what_was_true_then() {
    let desk = moved(Level::Private);
    let who = visit(&BOTH, Level::Private);
    let likes = ("Sam likes Oslo".to_owned(), false);
    let mut then = sure(&["lives in Bergen"]);
    then.push(likes.clone());
    assert_eq!(desk.texts(&who, "Sam", Some("2023-05-01")), then);
    let mut then = sure(&["lives in Oslo"]);
    then.push(likes);
    assert_eq!(desk.texts(&who, "Sam", Some("2026-01")), then);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-003"))]
#[test]
fn nothing_hidden_shows_through() {
    let desk = moved(Level::KeepLocal);
    // What replaced it is stricter, so not even the old fact is told.
    let who = visit(&BOTH, Level::Private);
    assert!(desk.ask(&who, "Sam", None).is_empty());
    let local = visit(&BOTH, Level::KeepLocal);
    assert_eq!(desk.ask(&local, "Sam", None).len(), 3);
    for people in [&["p_kim", "a_muninn"][..], &["p_robin", "p_kim"], &[]] {
        let who = visit(people, Level::KeepLocal);
        assert!(desk.ask(&who, "Sam", None).is_empty(), "{people:?}");
    }
    let lock = desk.home.lock().expect("the lock");
    forget(&lock, &["f_old".to_owned()], "p_robin", at(2)).expect("forgotten");
    drop(lock);
    let left = sure(&["lives in Oslo", "Sam likes Oslo"]);
    assert_eq!(desk.texts(&local, "Sam", None), left);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-004"))]
#[test]
fn a_mistake_was_never_true() {
    let desk = moved(Level::Private);
    let lock = desk.home.lock().expect("the lock");
    let fix = |id: &str, text| correct(&lock, id, text, "p_robin", at(3)).expect("corrected");
    let first = fix("f_new", "lives in Osslo");
    fix(&first, "lives in Oslo, in the east");
    drop(lock);
    let who = visit(&BOTH, Level::Private);
    let then = desk.texts(&who, "Sam", Some("2025-06"));
    assert_eq!(then[0], ("lives in Oslo, in the east".to_owned(), true));
    assert_eq!(then.len(), 2);
    let all = desk.ask(&who, "Sam", None);
    assert_eq!(all[1].fact.since.as_deref(), Some("2025-03"));
    assert_eq!(all.len(), 3);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-003"))]
#[test]
fn a_forgotten_mistake_keeps_its_dates() {
    let desk = moved(Level::Private);
    let lock = desk.home.lock().expect("the lock");
    let text = "lives in Oslo, in the east";
    correct(&lock, "f_new", text, "p_robin", at(3)).expect("corrected");
    forget(&lock, &["f_new".to_owned()], "p_robin", at(4)).expect("forgotten");
    drop(lock);
    let all = desk.ask(&visit(&BOTH, Level::Private), "Sam", None);
    let past = all.iter().find(|past| past.fact.text == text);
    let past = past.expect("the correction");
    assert_eq!(
        (&past.fact.since, past.learned.as_str()),
        (&None, "2026-10-21")
    );
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HISTORY-004"))]
#[test]
fn a_change_that_was_confirmed_is_no_correction() {
    let desk = Desk::new();
    let first = desk.say("I live in Oslo", Level::Private);
    let second = desk.say("I lived in Bergen. Oslo is home.", Level::Private);
    // Oslo was heard twice, the second time where Bergen was heard too.
    let twice = format!("{first},{second}");
    let ended = "since:2020 until:2025-03 replaced_by:f_new";
    let new = line("f_new", "lives in Oslo", "", &twice);
    let old = line("f_old", "lives in Bergen", ended, &second);
    desk.page("Sam", &new, "", &old);
    let who = visit(&BOTH, Level::Private);
    let before = desk.ask(&who, "Sam", None);
    let lock = desk.home.lock().expect("the lock");
    confirm(&lock, &["f_new".to_owned()], "p_robin", at(3)).expect("confirmed");
    drop(lock);
    let after = desk.ask(&who, "Sam", None);
    assert_eq!((before.len(), after.len()), (2, 2));
    assert!(after.iter().any(|past| past.fact.since.is_none()));
}
