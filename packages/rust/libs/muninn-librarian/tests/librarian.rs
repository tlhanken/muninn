//! Dreams of a made-up household, with a stand-in for the model.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fs;

use muninn_catalog::{correct, forget};
use muninn_format::{Fact, Page};
use muninn_librarian::{
    Dream, Proposal, State, accept, dream, list_under, proposals, refuse, undo, who_knows,
};
use muninn_model::{Ask, Model, Reply};
use muninn_store::{Error, Home, NewEntry, Result, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Level, Origin, Trust, Via};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Files every message as a fact about the thing before ` is `, and sums up
/// with one good line and three bad ones.
struct Standin {
    seen: RefCell<Vec<(String, Value)>>,
    verdict: Cell<&'static str>,
}

impl Standin {
    fn new() -> Self {
        Self {
            seen: RefCell::default(),
            verdict: Cell::new("same"),
        }
    }

    fn seen(&self, name: &str) -> Vec<Value> {
        let seen = self.seen.borrow();
        let seen = seen.iter().filter(|(n, _)| n == name);
        seen.map(|(_, text)| text.clone()).collect()
    }
}

fn file(entry: &Value) -> (Value, Value) {
    let text = entry["text"].as_str().expect("a text");
    let about = text.split(" is ").next().expect("a name");
    let entity = json!({"name": about, "type": "thing"});
    let fact = json!({
        "about": about, "statement": text, "since": null, "until": null,
        "entry": entry["entry"], "quote": text,
    });
    (entity, fact)
}

impl Model for Standin {
    fn name(&self) -> &str {
        "standin"
    }
    fn clearance(&self) -> Level {
        Level::Private
    }
    fn daily_limit(&self) -> u64 {
        1_000_000
    }
    fn ask(&self, ask: &Ask<'_>) -> Result<Reply> {
        let text: Value = serde_json::from_str(ask.text).expect("JSON");
        self.seen
            .borrow_mut()
            .push((ask.name.to_owned(), text.clone()));
        let count = |name: &str| text[name].as_array().expect("a list").len();
        let answer = match ask.name {
            "extraction" => {
                let entries = text["entries"].as_array().expect("entries").iter();
                let (entities, facts): (Vec<_>, Vec<_>) = entries.map(file).unzip();
                json!({"entities": entities, "facts": facts, "relations": []})
            }
            "summary" => json!({"lines": [
                {"text": "The garden was busy", "facts": [0, 1]},
                {"text": "There were 99 kites", "facts": [0]},
                {"text": "Nobody knows why", "facts": []},
                {"text": "A made-up thing", "facts": [count("facts")]},
            ]}),
            "comparison" => json!({"pairs": []}),
            _ => {
                let verdict = |n| json!({"pair": n, "verdict": self.verdict.get()});
                json!({"pairs": (0..count("pairs")).map(verdict).collect::<Vec<_>>()})
            }
        };
        Ok(Reply {
            answer: Ok(answer),
            input: 100,
            output: 10,
            cost: 40,
        })
    }
}

/// 1 January 2027 and later.
fn day(days: i64) -> Timestamp {
    Timestamp::from_unix(1_798_761_600 + 3600 + days * 86_400)
}

struct Desk {
    folder: TempDir,
    home: Home,
}

impl Desk {
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), day(0)).expect("a home");
        let lock = home.lock().expect("the lock");
        for (id, name) in [
            ("p_robin", "Robin"),
            ("p_sam", "Sam"),
            ("a_muninn", "Muninn"),
        ] {
            lock.add_person(id, name, day(0)).expect("a person");
        }
        drop(lock);
        Self { folder, home }
    }

    fn say(&self, on: i64, texts: &[&str], level: Level, origin: Origin) {
        let visit = Visit {
            session: format!("day {on} {texts:?}"),
            people: BTreeSet::from(["p_robin".to_owned(), "a_muninn".to_owned()]),
            clearance: Level::KeepLocal,
        };
        let entry = |text: &&str| NewEntry {
            by: "p_robin".to_owned(),
            text: (*text).to_owned(),
            origin: Some(origin),
            level: Some(level),
            at: None,
            key: None,
        };
        let lock = self.home.lock().expect("the lock");
        save(&lock, &visit, texts.iter().map(entry).collect(), day(on)).expect("saved");
        end(&lock, &visit, day(on)).expect("closed");
    }

    fn typed(&self, on: i64, texts: &[&str]) {
        self.say(on, texts, Level::Private, Origin::Typed);
    }

    fn dream(&self, model: &Standin, on: i64) -> Dream {
        let mut done = Dream::default();
        dream(&self.home, model, &mut done, day(on)).expect("a dream");
        done
    }

    fn page(&self, name: &str) -> Option<Page> {
        let space = self.home.spaces().expect("spaces").remove(0);
        let pages = space.pages().expect("pages").into_iter();
        pages
            .filter(|(n, _)| n == name)
            .map(|(_, page)| page)
            .next()
    }

    fn facts(&self, name: &str) -> Vec<Fact> {
        let page = self.page(name).expect("a page");
        let facts = page.facts().into_iter();
        facts.map(|f| f.value.expect("a fact")).collect()
    }

    fn open(&self) -> Vec<Proposal> {
        let lock = self.home.lock().expect("the lock");
        let mut all = proposals(&lock, "p_robin").expect("proposals");
        all.retain(|p| p.state == State::Open);
        all
    }

    fn text(&self, path: &str) -> String {
        let path = self
            .folder
            .path()
            .join("home/spaces/a_muninn+p_robin")
            .join(path);
        fs::read_to_string(path).expect("a file")
    }
}

const JANUARY: [&str; 5] = [
    "Kiln is hot",
    "Pump is old",
    "Ladder is red",
    "Fence is new",
    "Shed is full",
];

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-SUMMARY-001"))]
#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-SUMMARY-002"))]
#[test]
fn a_month_that_is_over_is_summed_up() {
    let desk = Desk::new();
    let model = Standin::new();
    desk.typed(3, &JANUARY);
    // A thing with such a name must not keep the month from its page.
    desk.say(3, &["2027-01 is loud"], Level::Private, Origin::Tool);
    let first = desk.dream(&model, 4);
    assert_eq!((first.filed.kept, first.summed_up.len()), (6, 0));
    assert_eq!(desk.facts("about-2027-01").len(), 1);
    assert_eq!(
        desk.dream(&model, 31).summed_up,
        [("a_muninn+p_robin".to_owned(), "2027-01".to_owned())]
    );

    let lines = desk.facts("2027-01");
    assert_eq!(lines.len(), 1, "what goes too far is left out");
    let labels = lines[0].labels();
    assert_eq!(lines[0].statement(), "The garden was busy");
    assert_eq!((labels.ev.len(), labels.via), (2, Via::Inferred));
    assert_eq!(
        (labels.conf, labels.trust()),
        (Confidence::Low, Trust::Trusted)
    );

    // Nothing has changed, so nothing is asked again.
    let asked = model.seen("summary").len();
    assert_eq!(desk.dream(&model, 32), Dream::default());
    assert_eq!(model.seen("summary").len(), asked);
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-SUMMARY-003"))]
#[test]
fn a_summary_never_mixes_what_different_readers_may_see() {
    let desk = Desk::new();
    let model = Standin::new();
    desk.typed(1, &JANUARY);
    desk.say(2, &["Alarm is 4417"], Level::KeepLocal, Origin::Typed);
    desk.say(2, &["Gate is broken"], Level::Private, Origin::Tool);
    desk.say(2, &["Attic is dry"], Level::Open, Origin::Typed);
    let lock = desk.home.lock().expect("the lock");
    lock.join("a_muninn+p_robin", "p_sam", day(3))
        .expect("joined");
    drop(lock);
    desk.typed(1, &["Cellar is wet"]);
    desk.dream(&model, 31);
    let seen = model.seen("summary");
    assert_eq!(seen.len(), 1);
    let text = seen[0].to_string();
    for other in ["4417", "Gate", "Attic"] {
        assert!(!text.contains(other), "{text}");
    }
    assert_eq!(desk.facts("2027-01")[0].labels().level(), Level::Private);
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-SUMMARY-004"))]
#[test]
fn a_summary_goes_when_its_facts_are_forgotten_or_corrected() {
    for wrong in [false, true] {
        let desk = Desk::new();
        let model = Standin::new();
        desk.typed(3, &JANUARY);
        desk.typed(5, &["Hose is long"]);
        desk.dream(&model, 31);
        let ev = desk.facts("2027-01")[0].labels().ev[0].clone();
        let pages = ["kiln", "pump", "ladder", "fence", "shed"];
        let facts = pages.iter().flat_map(|name| desk.facts(name));
        let fact = facts.into_iter().find(|f| f.labels().ev[0] == ev);
        let (id, text) = fact
            .map(|f| (f.id().to_owned(), f.statement().to_owned()))
            .expect("a fact");
        let lock = desk.home.lock().expect("the lock");
        if wrong {
            correct(&lock, &id, "It was cold", "p_robin", day(32)).expect("corrected");
        } else {
            forget(&lock, &[id], "p_robin", day(32)).expect("forgotten");
        }
        drop(lock);
        assert!(desk.facts("2027-01").is_empty());
        desk.dream(&model, 33);
        let last = model.seen("summary").pop().expect("a question").to_string();
        assert!(!last.contains(&text), "{last}");
        assert_eq!(desk.facts("2027-01").len(), 1);
    }
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-MERGE-001"))]
#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-MERGE-002"))]
#[test]
fn a_merge_waits_for_a_person_and_can_be_undone() {
    let desk = Desk::new();
    let model = Standin::new();
    desk.typed(
        1,
        &[
            "Garden pump is old",
            "The pump is loud",
            "Room 1 is dry",
            "Room 2 is wet",
        ],
    );
    desk.typed(2, &["Kiln is hot"]);
    let done = desk.dream(&model, 3);
    assert_eq!(done.proposed.len(), 1);
    assert_eq!(
        desk.facts("garden-pump").len() + desk.facts("the-pump").len(),
        2
    );
    let open = desk.open().remove(0);
    let before = desk.text(&format!("pages/{}.md", open.merge));

    let lock = desk.home.lock().expect("the lock");
    let stranger = accept(&lock, &open.id, "p_sam", day(4));
    assert_eq!(stranger.expect_err("a refusal").code(), "UnknownProposal");
    accept(&lock, &open.id, "p_robin", day(4)).expect("accepted");
    drop(lock);
    assert!(desk.page(&open.merge).is_none());
    assert_eq!(desk.facts(&open.keep).len(), 2);
    assert_eq!(desk.text(&format!("merged/{}.md", open.merge)), before);

    // The other name now leads to the page that stayed.
    desk.typed(5, &["The pump is blue", "Garden pump is big"]);
    desk.dream(&model, 6);
    assert_eq!(desk.facts(&open.keep).len(), 4);

    let lock = desk.home.lock().expect("the lock");
    undo(&lock, &open.id, "p_robin", day(7)).expect("undone");
    drop(lock);
    assert_eq!(desk.text(&format!("pages/{}.md", open.merge)), before);
    assert_eq!(desk.facts(&open.keep).len(), 3);
    assert!(desk.dream(&model, 8).proposed.is_empty());
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-MERGE-003"))]
#[test]
fn nobody_is_asked_twice() {
    let desk = Desk::new();
    let model = Standin::new();
    desk.typed(1, &["Garden pump is old", "The pump is loud"]);
    model.verdict.set("unsure");
    assert!(desk.dream(&model, 2).proposed.is_empty());
    model.verdict.set("same");
    assert_eq!(desk.dream(&model, 3).proposed.len(), 1);
    let id = desk.open().remove(0).id;
    let lock = desk.home.lock().expect("the lock");
    refuse(&lock, &id, "p_robin", day(3)).expect("refused");
    drop(lock);
    assert!(desk.open().is_empty());
    assert!(desk.dream(&model, 4).proposed.is_empty());
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DIRECTORY-001"))]
#[test]
fn only_those_who_said_so_are_named() {
    let desk = Desk::new();
    desk.typed(1, &["Garden pump is old"]);
    let who = |question: &str| who_knows(&desk.home, question).expect("an answer");
    assert!(who("the garden pump").is_empty());
    let lock = desk.home.lock().expect("the lock");
    let list = |topic: &str, by: &str, listed| list_under(&lock, topic, by, listed, day(2));
    assert!(list("garden pumps", "p_robin", true).expect("listed"));
    assert!(!list("garden pumps", "p_robin", true).expect("listed"));
    let refused = |result: Result<bool>| result.map_err(|e: Error| e.code().to_owned());
    assert_eq!(
        refused(list("the", "p_robin", true)),
        Err("InvalidTopic".to_owned())
    );
    assert_eq!(
        refused(list("kilns", "a_muninn", true)),
        Err("NotAPerson".to_owned())
    );
    let robin = [("Robin".to_owned(), "garden pumps".to_owned())];
    assert_eq!(who("Who knows about garden pumps?"), robin);
    assert!(who("garden").is_empty());
    assert!(list("garden pumps", "p_robin", false).expect("taken off"));
    assert!(who("garden pumps").is_empty());
}
