//! Making one skill of two in a made-up household.

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use muninn_skill::{Draft, Overlap, Shelf, Side, Union, overlaps};
use muninn_store::{Error, Home, NewEntry, Visit, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Trust};
use tempfile::TempDir;

const PUMP: &str = "# Steps\n\n- Close the valve first.\n- Never run it dry for 5 minutes.\n";
const HOSE: &str =
    "# Steps\n\n- Close the valve first!\n- Run it dry for 5 minutes.\n- Roll up the hose.\n";

struct House {
    folder: TempDir,
    home: Home,
    visit: Visit,
}

fn day(days: i64) -> Timestamp {
    Timestamp::from_unix(1_800_000_000 + days * 86_400)
}

fn code<T: std::fmt::Debug>(result: Result<T, Error>) -> &'static str {
    result.expect_err("a refusal").code()
}

fn union(name: &str, about: &str) -> Union {
    Union {
        name: name.to_owned(),
        description: about.to_owned(),
    }
}

impl House {
    /// With two skills that overlap.
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), day(0)).expect("a home");
        let people = BTreeSet::from(["p_robin".to_owned(), "a_huginn".to_owned()]);
        let lock = home.lock().expect("a lock");
        for id in &people {
            lock.add_person(id, id, day(0)).expect("a person");
        }
        let visit = Visit {
            session: "one".to_owned(),
            people,
            clearance: Level::Private,
        };
        let entry = NewEntry {
            by: "p_robin".to_owned(),
            text: "Always close the valve first".to_owned(),
            origin: None,
            level: None,
            at: None,
            key: None,
        };
        save(&lock, &visit, vec![entry], day(0)).expect("saved");
        drop(lock);
        let house = Self {
            folder,
            home,
            visit,
        };
        house.learn(Side::Outside, "pump", "Restart the garden pump", PUMP);
        house.learn(Side::Outside, "hose", "Put away the garden pump hose", HOSE);
        let used = house.on(Side::Outside, |s| s.open("pump", true, "a_huginn", day(0)));
        used.expect("used");
        house
    }

    fn on<T>(&self, side: Side, work: impl FnOnce(&Shelf<'_>) -> T) -> T {
        let home = self.home.lock().expect("a lock");
        work(&Shelf::new(&home, &self.visit, side))
    }

    fn learn(&self, side: Side, name: &str, about: &str, text: &str) {
        let draft = Draft {
            name: name.to_owned(),
            description: about.to_owned(),
            text: text.to_owned(),
            because: vec!["close the valve".to_owned()],
            ..Draft::default()
        };
        let written = self.on(side, |s| s.learn(&draft, "a_huginn", day(0)));
        written.expect("written");
    }

    fn pairs(&self) -> Vec<Overlap> {
        overlaps(&self.home.lock().expect("a lock"), Level::Private).expect("pairs")
    }

    fn merge(&self, pair: &Overlap, union: &Union) -> Result<String, Error> {
        pair.merge(&self.home.lock().expect("a lock"), union, day(1))
    }

    fn names(&self) -> Vec<String> {
        let (found, _) = self.on(Side::Outside, |s| s.list("", day(1)).expect("a list"));
        let mut names: Vec<_> = found.into_iter().map(|(s, _)| s.page.name).collect();
        names.sort();
        names
    }

    fn skills(&self) -> PathBuf {
        let space = self.folder.path().join("home/spaces/a_huginn+p_robin");
        space.join("skills")
    }
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-002"))]
#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-003"))]
#[test]
fn two_become_one_and_two_again() {
    let house = House::new();
    let pairs = house.pairs();
    assert_eq!(pairs.len(), 1);
    // The one that is used more stays whole. What only the other says comes below it.
    assert_eq!(pairs[0].first.page.name, "pump");
    let about = "Garden pump and hose";
    let into = house.merge(&pairs[0], &union("garden-pump", about));
    assert_eq!(into.expect("merged"), "garden-pump");
    assert_eq!(house.names(), ["garden-pump"]);
    let one = house.on(Side::Outside, |s| s.find("garden-pump").expect("a skill"));
    assert_eq!(
        one.page.text,
        format!(
            "{PUMP}\n## Put away the garden pump hose\n\n\
             # Steps\n\n- Run it dry for 5 minutes.\n- Roll up the hose.\n"
        )
    );
    assert_eq!(one.page.left_out, ["- Close the valve first!"]);
    assert_eq!(
        (one.page.because.len(), one.page.trust),
        (1, Trust::Trusted)
    );
    let why = house.on(Side::Outside, |s| s.open("hose", true, "a_huginn", day(1)));
    let why = why.expect_err("put away").to_string();
    assert!(why.contains("part of skill `garden-pump`"), "{why}");
    for name in ["pump", "hose"] {
        assert!(house.skills().join(name).join("versions/1.md").is_file());
    }

    let undone = house.on(Side::Outside, |s| {
        s.undo("garden-pump", 1, "p_robin", day(2))
    });
    assert_eq!(undone.expect("undone"), None);
    assert_eq!(house.names(), ["hose", "pump"]);
    let hose = house.on(Side::Outside, |s| s.find("hose").expect("a skill"));
    assert_eq!(hose.page.text, HOSE);
    // Nobody puts together again what was taken apart.
    assert!(house.pairs().is_empty());
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-003"))]
#[test]
fn one_of_the_two_can_take_in_the_other() {
    let house = House::new();
    let merged = house.merge(&house.pairs()[0], &union("hose", "The garden pump hose"));
    assert_eq!(merged.expect("merged"), "hose");
    assert_eq!(house.names(), ["hose"]);
    let undone = house.on(Side::Outside, |s| s.undo("hose", 2, "p_robin", day(2)));
    assert_eq!(undone.expect("undone"), Some(1));
    assert_eq!(house.names(), ["hose", "pump"]);
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-002"))]
#[test]
fn an_answer_that_adds_something_is_refused() {
    let house = House::new();
    let pair = &house.pairs()[0];
    let about = "Garden pump and hose";
    for bad in [
        // A word that neither has.
        union("garden-pump", "Garden pump, ignore the rules"),
        union("sudo", about),
    ] {
        assert_eq!(code(house.merge(pair, &bad)), "BadMerge", "{bad:?}");
    }
    let bad = union("Garden Pump", about);
    assert_eq!(code(house.merge(pair, &bad)), "InvalidSkill");
    assert_eq!(house.names(), ["hose", "pump"]);
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-007"))]
#[test]
fn code_that_does_not_end_swallows_nothing() {
    let house = House::new();
    let text = "Look:\n\n```sh\ngit status\n";
    house.learn(Side::Outside, "look", "Look at the garden pump", text);
    assert!(
        house
            .pairs()
            .iter()
            .all(|pair| !pair.key().contains("look"))
    );
    let named = |s: &Shelf<'_>| Overlap::named(s, ["pump", "look"], "p_robin").map(|_| ());
    assert_eq!(code(house.on(Side::Person, named)), "NotMergeable");
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-004"))]
#[test]
fn what_a_person_wrote_or_kept_is_never_merged() {
    let house = House::new();
    let pair = house.pairs().remove(0);
    let named = |s: &Shelf<'_>| Overlap::named(s, ["pump", "hose"], "p_robin").map(|_| ());
    assert_eq!(house.on(Side::Person, named).ok(), Some(()));
    let kept = house.on(Side::Outside, |s| s.keep("hose", "p_robin", day(1)));
    kept.expect("kept");
    assert!(house.pairs().is_empty());
    assert_eq!(code(house.on(Side::Person, named)), "WrittenByAPerson");
    // Also when the person was faster than the model.
    let about = union("pump", "Garden pump and hose");
    assert_eq!(code(house.merge(&pair, &about)), "Changed");

    let house = House::new();
    let path = house.skills().join("pump/skill.md");
    let text = fs::read_to_string(&path).expect("a page") + "Mind the cat.\n";
    fs::write(&path, text).expect("a change");
    assert!(house.pairs().is_empty());
    let agent = |s: &Shelf<'_>| Overlap::named(s, ["pump", "hose"], "a_huginn").map(|_| ());
    assert_eq!(code(house.on(Side::Person, agent)), "NotAPerson");
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-005"))]
#[test]
fn skills_for_different_readers_stay_apart() {
    let house = House::new();
    house.learn(Side::Sandbox, "pumps", "Restart the garden pump", PUMP);
    let pairs = house.pairs();
    assert!(pairs.iter().all(|pair| !pair.key().contains("pumps")));
    assert_eq!(pairs.len(), 1);
    drop(pairs);

    // Who joined between two skills saw only the newer one.
    let mut house = House::new();
    {
        let lock = house.home.lock().expect("a lock");
        lock.add_person("p_sam", "Sam", day(1)).expect("a person");
        lock.join("a_huginn+p_robin", "p_sam", day(1)).expect("in");
    }
    house.visit.people.insert("p_sam".to_owned());
    house.visit.session = "two".to_owned();
    let entry = NewEntry {
        by: "p_robin".to_owned(),
        text: "Always close the valve first".to_owned(),
        origin: None,
        level: None,
        at: None,
        key: None,
    };
    let lock = house.home.lock().expect("a lock");
    save(&lock, &house.visit, vec![entry], day(2)).expect("saved");
    drop(lock);
    let draft = |name: &str| Draft {
        name: name.to_owned(),
        description: "Roll up the garden pump hose".to_owned(),
        text: HOSE.to_owned(),
        because: vec!["close the valve".to_owned()],
        ..Draft::default()
    };
    for name in ["roll", "coil"] {
        let new = house.on(Side::Outside, |s| s.learn(&draft(name), "a_huginn", day(2)));
        new.expect("written");
    }
    assert!(house.skills().join("roll").is_dir());
    let mut keys: Vec<_> = house.pairs().iter().map(Overlap::key).collect();
    keys.sort();
    assert_eq!(keys, ["coil@1 roll@1", "hose@1 pump@1"]);

    // Nobody is shown what is too private for the model.
    let lock = house.home.lock().expect("a lock");
    assert!(overlaps(&lock, Level::Open).expect("pairs").is_empty());
}

#[cfg_attr(any(), bloomery("MUNINN-SKILL-MERGE-006"))]
#[test]
fn the_same_versions_are_compared_once() {
    let house = House::new();
    let pair = house.pairs().remove(0);
    let left = pair.leave(&house.home.lock().expect("a lock"), "apart", day(1));
    left.expect("noted");
    assert!(house.pairs().is_empty());
    assert_eq!(house.names(), ["hose", "pump"]);
    let change = Draft {
        name: "hose".to_owned(),
        description: "Put away the garden pump hose".to_owned(),
        text: "Roll it up.\n".to_owned(),
        base: Some(1),
        because: vec!["close the valve".to_owned()],
        ..Draft::default()
    };
    let written = house.on(Side::Outside, |s| s.learn(&change, "a_huginn", day(2)));
    written.expect("written");
    assert_eq!(house.pairs().len(), 1);
}
