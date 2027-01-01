//! Dreams of a made-up household, and who may read about them.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;

use muninn_dream::{Done, Item, Seen, Shown, dream, last, read};
use muninn_index::{Engine, Index};
use muninn_librarian::{State, accept, proposals};
use muninn_model::{Ask, Model, Reply};
use muninn_store::{Error, Home, NewEntry, Result, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};
use serde_json::{Value, json};
use tempfile::TempDir;

/// What the stand-in does when it is asked.
#[derive(Clone, Copy, PartialEq)]
enum Mood {
    Good,
    Nonsense,
    Gone,
}

struct Standin {
    mood: Cell<Mood>,
    limit: u64,
}

impl Standin {
    fn new(mood: Mood, limit: u64) -> Self {
        Self {
            mood: Cell::new(mood),
            limit,
        }
    }
}

impl Model for Standin {
    fn name(&self) -> &str {
        "standin"
    }
    fn clearance(&self) -> Level {
        Level::Private
    }
    fn daily_limit(&self) -> u64 {
        self.limit
    }
    fn ask(&self, ask: &Ask<'_>) -> Result<Reply> {
        let text: Value = serde_json::from_str(ask.text).expect("JSON");
        let fact = |entry: &Value| {
            let said = entry["text"].as_str().expect("a text");
            let about = said.split(" is ").next().expect("a name");
            json!({
                "about": about, "statement": said, "since": null, "until": null,
                "entry": entry["entry"], "quote": said,
            })
        };
        let answer = match ask.name {
            "extraction" => {
                let entries = text["entries"].as_array().expect("entries");
                let facts: Vec<_> = entries.iter().map(fact).collect();
                let entity = |f: &Value| json!({"name": f["about"], "type": "thing"});
                let entities: Vec<_> = facts.iter().map(entity).collect();
                json!({"entities": entities, "facts": facts, "relations": []})
            }
            "summary" => json!({"lines": [{"text": "The garden was busy", "facts": [0, 1]}]}),
            "twins" => json!({"pairs": [{"pair": 0, "verdict": "same"}]}),
            _ => json!({"pairs": []}),
        };
        let answer = match self.mood.get() {
            Mood::Good => Ok(answer),
            Mood::Nonsense => Err("The teapot said xyzzy".to_owned()),
            Mood::Gone => {
                let message = "xyzzy does not answer".to_owned();
                return Err(Error::Refused("ModelGone", message));
            }
        };
        Ok(Reply {
            answer,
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

struct House {
    _folder: TempDir,
    home: Home,
}

const SPACE: &str = "a_muninn+p_robin";

impl House {
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), day(0)).expect("a home");
        let lock = home.lock().expect("the lock");
        for id in ["p_robin", "p_sam", "a_muninn"] {
            lock.add_person(id, &id[2..], day(0)).expect("a person");
        }
        drop(lock);
        Self {
            _folder: folder,
            home,
        }
    }

    fn say(&self, on: i64, texts: &[&str], level: Level) {
        let mut visit = visit("p_robin", Level::KeepLocal, &format!("{on} {texts:?}"));
        // Everyone in the space takes part.
        let spaces = self.home.spaces().expect("spaces");
        let space = spaces.iter().find(|s| s.name() == SPACE);
        visit
            .people
            .extend(space.map(|s| s.ids()).unwrap_or_default());
        let entry = |text: &&str| NewEntry {
            by: "p_robin".to_owned(),
            text: (*text).to_owned(),
            origin: Some(Origin::Typed),
            level: Some(level),
            at: None,
            key: None,
        };
        let lock = self.home.lock().expect("the lock");
        save(&lock, &visit, texts.iter().map(entry).collect(), day(on)).expect("saved");
        end(&lock, &visit, day(on)).expect("closed");
    }

    fn dream(&self, model: &Standin, on: i64) -> Result<Done> {
        dream(&self.home, Some(model), day(on))
    }

    fn log(&self, month: &str) -> String {
        let path = format!("spaces/{SPACE}/dreams/{month}.md");
        fs::read_to_string(self.home.root().join(path)).expect("a log")
    }

    fn read(&self, person: &str, clearance: Level) -> Vec<Shown> {
        let lock = self.home.lock().expect("the lock");
        let index = Index::open(&lock, Engine::Words).expect("an index");
        read(&index, &lock, &visit(person, clearance, "look"), 5).expect("dreams")
    }

    fn ended(&self) -> String {
        last(&self.home).expect("a list").expect("a dream").1
    }
}

fn visit(person: &str, clearance: Level, session: &str) -> Visit {
    Visit {
        session: session.to_owned(),
        people: BTreeSet::from([person.to_owned(), "a_muninn".to_owned()]),
        clearance,
    }
}

fn facts(shown: &[Shown]) -> Vec<String> {
    let items = shown.iter().flat_map(|one| &one.items);
    let fact = |seen: &Seen| match seen {
        Seen::Fact(fact) => Some(fact.text.clone()),
        _ => None,
    };
    let mut facts: Vec<_> = items.filter_map(fact).collect();
    facts.sort();
    facts
}

const GARDEN: [&str; 5] = [
    "Garden pump is old",
    "The pump is loud",
    "The shed is green",
    "The gate is open",
    "The hose is long",
];

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-003"))]
#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-004"))]
#[test]
fn a_dream_is_written_down_without_anyones_words() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    let model = Standin::new(Mood::Good, 1_000_000);
    house.dream(&model, 40).expect("a dream");

    let log = house.log("2027-02");
    for part in [
        "## 2027-02-10T01:00:00Z",
        "- Model standin, may read private: read ",
        "- Filed ep_",
        " 0 known already, 0 refused\n  - f_",
        "- Summed up [[2027-01]]",
        "- Proposed pr_",
    ] {
        assert!(log.contains(part), "{part} is not in {log}");
    }
    assert!(!log.contains("loud") && !log.contains("busy"), "{log}");
    let pages = house.home.root().join(format!("spaces/{SPACE}/pages"));
    let links = log.split("[[").skip(1);
    for page in links.map(|rest| rest.split("]]").next().expect("a name")) {
        assert!(pages.join(format!("{page}.md")).is_file(), "{page}");
    }
    assert_eq!(house.ended(), "ended");

    // A dream with nothing to do is only counted.
    house.dream(&model, 41).expect("a dream");
    assert_eq!(house.log("2027-02"), log);
    let marks = fs::read_to_string(house.home.root().join("registry/dreams.md")).expect("marks");
    assert_eq!(marks.lines().filter(|l| l.ends_with("Z ended")).count(), 2);

    // What the log says is what was done.
    let shown = house.read("p_robin", Level::Private);
    assert_eq!(shown.len(), 1);
    let asked = shown[0].asked.as_ref().expect("a model");
    assert_eq!((asked.used.input % 100, asked.used.cost % 40), (0, 0));
    assert!(asked.used.cost > 0);
    assert_eq!(facts(&shown).len(), 5);
    let done = |is: fn(&Seen) -> bool| shown[0].items.iter().any(is);
    assert!(done(|s| matches!(s, Seen::Filed(_, Some((0, 0))))));
    assert!(done(
        |s| matches!(s, Seen::Other(Item::SummedUp(p)) if p == "2027-01")
    ));
    assert!(done(
        |s| matches!(s, Seen::Proposal(_, p) if p.question.contains("pump"))
    ));
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-005"))]
#[test]
fn nobody_reads_about_what_they_may_not_see() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    let model = Standin::new(Mood::Good, 1_000_000);
    house.dream(&model, 40).expect("a dream");
    house.say(41, &["The lamp is broken"], Level::Open);
    let lock = house.home.lock().expect("the lock");
    lock.join(SPACE, "p_sam", day(50)).expect("joined");
    drop(lock);

    // Sam was not there then, and is told nothing of it.
    assert!(house.read("p_sam", Level::KeepLocal).is_empty());

    house.dream(&model, 51).expect("a dream");
    house.say(52, &["The kite is red", "The rope is thin"], Level::Open);
    house.dream(&model, 53).expect("a dream");
    let sam = house.read("p_sam", Level::KeepLocal);
    assert_eq!(facts(&sam), ["The kite is red", "The rope is thin"]);
    assert!(sam.iter().all(|one| one.asked.is_none()));
    let counted = |seen: &Seen| matches!(seen, Seen::Filed(_, Some(_)));
    assert!(!sam.iter().flat_map(|one| &one.items).any(counted));

    // A reader with a lower clearance sees only what is open.
    let open = house.read("p_robin", Level::Open);
    assert_eq!(facts(&open).len(), 3, "{open:?}");
    assert!(open.iter().all(|one| one.asked.is_none()));

    // What is forgotten is gone from here too.
    let robin = house.read("p_robin", Level::Private);
    let shown = robin.iter().flat_map(|one| &one.items);
    let loud = shown.filter_map(|seen| match seen {
        Seen::Fact(fact) if fact.text.contains("loud") => Some(fact.id.clone()),
        _ => None,
    });
    let loud: Vec<_> = loud.collect();
    let lock = house.home.lock().expect("the lock");
    muninn_catalog::forget(&lock, &loud, "p_robin", day(54)).expect("forgotten");
    drop(lock);
    let after = facts(&house.read("p_robin", Level::Private));
    assert_eq!(after.len(), facts(&robin).len() - 1);
    assert!(!after.iter().any(|text| text.contains("loud")));
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-003"))]
#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-006"))]
#[test]
fn what_is_left_is_written_down_with_the_reason() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    house.say(2, &["The kite is red"], Level::Private);

    // Nobody answers, and that ends the dream.
    let model = Standin::new(Mood::Gone, 1_000_000);
    let error = house.dream(&model, 3).expect_err("nobody is there");
    assert_eq!((error.code(), &*house.ended()), ("ModelGone", "ModelGone"));
    assert!(house.log("2027-01").contains(": ModelGone\n"));

    model.mood.set(Mood::Nonsense);
    house.dream(&model, 4).expect("a dream");
    let log = house.log("2027-01");
    let why = ": the answer of the model made no sense\n";
    assert_eq!(log.matches(why).count(), 2, "{log}");
    assert!(!log.contains("xyzzy"), "{log}");

    // The limit is reached after one conversation. The other waits, and so
    // does the search for double pages.
    let poor = Standin::new(Mood::Good, 40);
    let done = house.dream(&poor, 5).expect("a dream");
    assert_eq!(done.asked.expect("a model").filed.episodes, 1);
    let log = house.log("2027-01");
    assert_eq!(
        log.matches("the daily limit was reached").count(),
        2,
        "{log}"
    );
    let shown = house.read("p_robin", Level::Private);
    assert_eq!((shown.len(), facts(&shown).len()), (3, 5));

    // Without a model there is still something to do, and a line about it.
    dream(&house.home, None, day(6)).expect("a dream");
    assert_eq!(house.ended(), "ended");
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-005"))]
#[test]
fn a_month_that_is_left_or_a_merge_gives_nothing_away() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    house.say(1, &["The pump is heavy"], Level::Open);
    house.say(1, &["Garden pump is red"], Level::Open);
    let model = Standin::new(Mood::Good, 1_000_000);
    house.dream(&model, 3).expect("a dream");
    let proposed = |clearance| {
        let shown = house.read("p_robin", clearance);
        let items = shown.into_iter().flat_map(|one| one.items);
        let states = items.filter_map(|seen| match seen {
            Seen::Proposal(_, p) => Some(p.state),
            _ => None,
        });
        states.collect::<Vec<_>>()
    };
    assert_eq!(proposed(Level::Private), [State::Open]);
    let lock = house.home.lock().expect("the lock");
    for proposal in proposals(&lock, "p_robin").expect("proposals") {
        accept(&lock, &proposal.id, "p_robin", day(4)).expect("one page");
    }
    drop(lock);
    assert_eq!(proposed(Level::Private), [State::Accepted]);
    assert_eq!(proposed(Level::Open), []);

    // The limit is reached before anything is asked about the month.
    let poor = Standin::new(Mood::Good, 0);
    house.dream(&poor, 40).expect("a dream");
    let left = |clearance| {
        let shown = house.read("p_robin", clearance);
        let mut items = shown.iter().flat_map(|one| &one.items);
        items.any(|seen| matches!(seen, Seen::Other(Item::LeftPeriod(..))))
    };
    assert!(left(Level::Private));
    assert!(!left(Level::Open));
}
