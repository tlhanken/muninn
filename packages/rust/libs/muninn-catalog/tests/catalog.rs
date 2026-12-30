//! Cataloging with a stand-in for the model, on made-up conversations.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, VecDeque};
use std::fs;

use muninn_catalog::{Summary, again, catalog, confirm, correct, forget, spent};
use muninn_format::{Fact, Page};
use muninn_model::{Ask, Model, Reply};
use muninn_store::{Home, NewEntry, Result, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Flag, Level, Origin, Trust, Via};
use serde_json::{Value, json};
use tempfile::TempDir;

/// Gives prepared answers and remembers what it was shown.
struct Standin {
    answers: RefCell<VecDeque<Value>>,
    /// The verdict on every pair.
    verdict: Cell<&'static str>,
    seen: RefCell<Vec<(String, Value)>>,
    clearance: Level,
    limit: u64,
}

impl Standin {
    fn new(answers: impl IntoIterator<Item = Value>) -> Self {
        Self {
            answers: RefCell::new(answers.into_iter().collect()),
            verdict: Cell::new("different"),
            seen: RefCell::default(),
            clearance: Level::Private,
            limit: 1_000_000,
        }
    }

    fn seen(&self, name: &str) -> Vec<Value> {
        let seen = self.seen.borrow();
        let seen = seen.iter().filter(|(n, _)| n == name);
        seen.map(|(_, text)| text.clone()).collect()
    }
}

impl Model for Standin {
    fn name(&self) -> &str {
        "standin"
    }
    fn clearance(&self) -> Level {
        self.clearance
    }
    fn daily_limit(&self) -> u64 {
        self.limit
    }
    fn ask(&self, ask: &Ask<'_>) -> Result<Reply> {
        let text: Value = serde_json::from_str(ask.text).expect("JSON");
        let answer = if ask.name == "comparison" {
            let pairs = text["pairs"].as_array().expect("pairs").len();
            let verdict = self.verdict.get();
            let pairs: Vec<_> = (0..pairs)
                .map(|n| json!({"pair": n, "verdict": verdict}))
                .collect();
            json!({ "pairs": pairs })
        } else {
            let next = self.answers.borrow_mut().pop_front();
            next.unwrap_or_else(|| answer(&[], &[], &[]))
        };
        self.seen.borrow_mut().push((ask.name.to_owned(), text));
        let answer = if answer.is_null() {
            Err("cut off".to_owned())
        } else {
            Ok(answer)
        };
        Ok(Reply {
            answer,
            input: 100,
            output: 10,
            cost: 40,
        })
    }
}

fn answer(entities: &[(&str, &str)], facts: &[Value], relations: &[Value]) -> Value {
    let entities: Vec<_> = entities
        .iter()
        .map(|(name, kind)| json!({"name": name, "type": kind}))
        .collect();
    json!({"entities": entities, "facts": facts, "relations": relations})
}

fn fact(about: &str, statement: &str, entry: u32, quote: &str) -> Value {
    json!({"about": about, "statement": statement, "since": null, "until": null, "entry": entry, "quote": quote})
}

fn relation(from: &str, relation: &str, to: &str, quote: &str) -> Value {
    json!({"from": from, "relation": relation, "note": null, "to": to, "entry": 1, "quote": quote})
}

const ROBIN: (&str, &str) = ("Robin", "person");

fn at(days: i64) -> Timestamp {
    Timestamp::from_unix(1_792_310_400 + days * 86_400)
}

struct Desk {
    _folder: TempDir,
    home: Home,
}

impl Desk {
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
        for (id, name) in [
            ("p_robin", "Robin"),
            ("p_sam", "Sam"),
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

    /// A whole conversation between Robin and the agent. Returns its ID.
    fn talk(&self, day: i64, entries: &[(&str, &str, Option<Origin>, Level)]) -> String {
        let visit = Visit {
            session: format!("day {day}"),
            people: BTreeSet::from(["p_robin".to_owned(), "a_muninn".to_owned()]),
            clearance: Level::Private,
        };
        let entries = entries.iter().map(|(by, text, origin, level)| NewEntry {
            by: (*by).to_owned(),
            text: (*text).to_owned(),
            origin: *origin,
            level: Some(*level),
            at: None,
            key: None,
        });
        let lock = self.home.lock().expect("the lock");
        let saved = save(&lock, &visit, entries.collect(), at(day)).expect("saved");
        end(&lock, &visit, at(day)).expect("closed");
        let id = saved.stored.first().expect("an entry");
        id.split_once('#').expect("a place").0.to_owned()
    }

    fn say(&self, day: i64, text: &str) -> String {
        self.talk(day, &[("p_robin", text, None, Level::Private)])
    }

    fn catalog(&self, model: &Standin, day: i64) -> Summary {
        catalog(&self.home, model, 100, at(day)).expect("a summary")
    }

    fn pages(&self) -> Vec<(String, Page)> {
        let spaces = self.home.spaces().expect("spaces");
        let pages = spaces.iter().map(|space| space.pages().expect("pages"));
        pages.flatten().collect()
    }

    fn facts(&self) -> Vec<Fact> {
        let pages = self.pages();
        let facts = pages.iter().flat_map(|(_, page)| page.facts());
        facts.map(|f| f.value.expect("a fact")).collect()
    }

    fn record(&self) -> String {
        let spaces = self.home.spaces().expect("spaces");
        let paths = spaces.iter().flat_map(|s| s.transcripts().expect("paths"));
        let texts = paths.map(|p| fs::read_to_string(p.with_file_name("catalog.md")));
        texts.filter_map(std::result::Result::ok).collect()
    }
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-FACT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CATALOG-FACT-004"))]
#[test]
fn a_fact_keeps_its_source() {
    let desk = Desk::new();
    let episode = desk.say(0, "I drink tea\nin the morning.");
    let tea = fact(
        "Robin",
        "Robin drinks tea in the morning",
        1,
        "drink tea in the morning",
    );
    let model = Standin::new([answer(&[ROBIN], &[tea], &[])]);
    let done = desk.catalog(&model, 1);
    assert_eq!((done.episodes, done.kept, done.refused), (1, 1, 0));
    let facts = desk.facts();
    let labels = facts[0].labels();
    assert_eq!(labels.ev, [format!("{episode}#m_1")]);
    assert_eq!((labels.by.as_str(), labels.via), ("p_robin", Via::Stated));
    assert_eq!(labels.conf, Confidence::High);
    assert_eq!(labels.learned.to_string(), at(0).date());
    assert_eq!(
        (labels.level(), labels.trust()),
        (Level::Private, Trust::Trusted)
    );
    let (_, page) = &desk.pages()[0];
    assert_eq!(page.field("id").as_deref(), Some("p_robin"));
    assert!(desk.record().contains(facts[0].id()));
    // Nothing is left to do.
    assert_eq!(desk.catalog(&model, 2), Summary::default());
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-FACT-002"))]
#[cfg_attr(any(), bloomery("MUNINN-CATALOG-FACT-003"))]
#[test]
fn what_nobody_said_is_refused() {
    let desk = Desk::new();
    desk.say(0, "The attic drive holds 4 TB of backups.");
    let said = "attic drive holds 4 TB";
    let drive = ("attic drive", "thing");
    let facts = [
        fact("attic drive", "It is full", 1, "the drive is full"),
        fact("attic drive", "It is there", 2, said),
        fact("attic drive", "It is a drive", 1, "drive"),
        fact("attic drive", "It holds 8 TB", 1, said),
        fact("the cellar", "It holds a drive", 1, said),
        fact("attic drive", "It holds 4 TB", 1, said),
    ];
    let odd = relation("attic drive", "child_of", "Robin", said);
    let model = Standin::new([answer(&[drive, ROBIN], &facts, &[odd])]);
    let done = desk.catalog(&model, 1);
    assert_eq!((done.kept, done.refused), (1, 6));
    assert_eq!(desk.facts()[0].statement(), "It holds 4 TB");
    let record = desk.record();
    for reason in [
        "a quote that nobody said",
        "an entry the model was not shown",
        "a quote that is too short",
        "a number that nobody said",
        "a name without a type",
        "a relation that cannot join these two",
    ] {
        assert!(record.contains(reason), "{reason} is not in:\n{record}");
    }
    // Nothing is made for a fact that was refused.
    assert_eq!(desk.pages().len(), 1);
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-TRUST-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CATALOG-TRUST-002"))]
#[test]
fn a_model_sees_only_what_it_may_and_never_mixes_trust() {
    let desk = Desk::new();
    desk.talk(
        0,
        &[
            ("p_robin", "The server is called freya.", None, Level::Open),
            (
                "a_muninn",
                "A page says freya needs new firmware.",
                Some(Origin::Tool),
                Level::Private,
            ),
            (
                "p_robin",
                "The alarm code is on the fridge.",
                None,
                Level::KeepLocal,
            ),
        ],
    );
    let server = ("freya", "thing");
    let model = Standin::new([
        answer(
            &[server],
            &[fact(
                "freya",
                "freya is a server",
                1,
                "server is called freya",
            )],
            &[],
        ),
        answer(
            &[server],
            &[fact(
                "freya",
                "freya needs new firmware",
                2,
                "freya needs new firmware",
            )],
            &[],
        ),
    ]);
    desk.catalog(&model, 1);
    let seen = model.seen("extraction");
    let numbers = |n: usize| seen[n]["entries"].as_array().map(Vec::len);
    assert_eq!((seen.len(), numbers(0), numbers(1)), (2, Some(1), Some(1)));
    assert!(!format!("{seen:?}").contains("alarm"));
    // The two are on one page and are not compared.
    assert_eq!(model.seen("comparison"), Vec::<Value>::new());
    let facts = desk.facts();
    let labels: Vec<_> = facts.iter().map(Fact::labels).collect();
    assert_eq!(
        (labels[0].trust(), labels[0].level()),
        (Trust::Trusted, Level::Open)
    );
    assert_eq!(
        (labels[1].trust(), labels[1].via),
        (Trust::Untrusted, Via::Read)
    );
    assert_eq!(
        (labels[1].conf, labels[1].flag),
        (Confidence::Medium, Some(Flag::Claim))
    );
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-TRUST-003"))]
#[test]
fn a_fact_is_as_private_as_everything_the_model_saw() {
    let desk = Desk::new();
    desk.talk(
        0,
        &[
            ("p_robin", "The server is called freya.", None, Level::Open),
            (
                "p_robin",
                "I am looking for a new job.",
                None,
                Level::Private,
            ),
        ],
    );
    let freya = fact("freya", "freya is a server", 1, "server is called freya");
    desk.catalog(
        &Standin::new([answer(&[("freya", "thing")], &[freya], &[])]),
        1,
    );
    assert_eq!(desk.facts()[0].labels().level(), Level::Private);
}

/// Robin says one thing on day 0 and another on day 5.
fn changed(verdict: &'static str) -> (Desk, Standin) {
    let desk = Desk::new();
    desk.say(0, "I work at the library.");
    desk.say(5, "I work at the museum now.");
    let model = Standin::new([
        answer(
            &[ROBIN],
            &[fact(
                "Robin",
                "Robin works at the library",
                1,
                "work at the library",
            )],
            &[],
        ),
        answer(
            &[ROBIN],
            &[fact(
                "Robin",
                "Robin works at the museum",
                1,
                "work at the museum",
            )],
            &[],
        ),
    ]);
    model.verdict.set(verdict);
    assert_eq!(desk.catalog(&model, 6).episodes, 2);
    (desk, model)
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-CHANGE-001"))]
#[test]
fn a_newer_fact_ends_the_older_one() {
    let (desk, model) = changed("replaces");
    assert_eq!(model.seen("comparison").len(), 1);
    let text = desk.pages()[0].1.to_string();
    let history = text.find("## History").expect("a history");
    assert!(text.find("library") > Some(history), "{text}");
    assert!(text.find("museum") < Some(history), "{text}");
    let facts = desk.facts();
    let old = facts.iter().find(|f| f.statement().contains("library"));
    let labels = old.expect("the old fact").labels();
    assert_eq!(labels.until.map(|d| d.to_string()), Some(at(5).date()));
    let new = facts.iter().find(|f| f.statement().contains("museum"));
    assert_eq!(labels.replaced_by.as_deref(), new.map(Fact::id));
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-CHANGE-002"))]
#[test]
fn a_conflict_is_kept_and_marked() {
    let (desk, _) = changed("conflicts");
    let facts = desk.facts();
    assert_eq!(facts.len(), 2);
    assert_eq!(facts[1].labels().flag, Some(Flag::Contested));
    assert!(facts.iter().all(|f| f.labels().replaced_by.is_none()));
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-CHANGE-003"))]
#[test]
fn a_repeated_fact_gains_evidence() {
    let (desk, _) = changed("same");
    let facts = desk.facts();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].labels().ev.len(), 2);
    assert_eq!(
        facts[0].labels().seen.map(|d| d.to_string()),
        Some(at(5).date())
    );
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-CHANGE-004"))]
#[test]
fn nothing_replaces_what_a_person_confirmed() {
    let desk = Desk::new();
    desk.say(0, "I work at the library.");
    let first = fact(
        "Robin",
        "Robin works at the library",
        1,
        "work at the library",
    );
    desk.catalog(&Standin::new([answer(&[ROBIN], &[first], &[])]), 1);
    let id = desk.facts()[0].id().to_owned();
    let lock = desk.home.lock().expect("the lock");
    let error = confirm(&lock, std::slice::from_ref(&id), "a_muninn", at(1));
    assert_eq!(error.expect_err("an agent").code(), "NotAPerson");
    // Sam is not in this space.
    let ids = [id];
    assert_eq!(confirm(&lock, &ids, "p_sam", at(1)).expect("a count"), 0);
    assert_eq!(confirm(&lock, &ids, "p_robin", at(1)).expect("a count"), 1);
    drop(lock);

    desk.say(5, "I work at the museum now.");
    let second = fact(
        "Robin",
        "Robin works at the museum",
        1,
        "work at the museum",
    );
    let model = Standin::new([answer(&[ROBIN], &[second], &[])]);
    model.verdict.set("replaces");
    desk.catalog(&model, 6);
    let facts = desk.facts();
    assert_eq!(facts[0].labels().conf, Confidence::Confirmed);
    assert_eq!(facts[0].labels().replaced_by, None);
    assert_eq!(facts[1].labels().flag, Some(Flag::Contested));
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-CHANGE-005"))]
#[test]
fn cataloging_again_undoes_the_first_time() {
    let (desk, _) = changed("replaces");
    let before = desk.pages()[0].1.to_string();
    let facts = desk.facts();
    let new = facts.iter().find(|f| f.statement().contains("museum"));
    let place = new.expect("the new fact").labels().ev[0].clone();
    let episode = place.split_once('#').expect("a place").0;
    let lock = desk.home.lock().expect("the lock");
    assert!(again(&lock, episode).expect("an answer"));
    assert!(!again(&lock, "e_none").expect("an answer"));
    drop(lock);
    // This time the model finds nothing, so the old fact is true again.
    desk.catalog(&Standin::new([]), 7);
    let facts = desk.facts();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].labels().until, None);
    assert_ne!(desk.pages()[0].1.to_string(), before);
}

/// One fact on Robin's page, learned from a message with this level.
fn known(level: Level) -> (Desk, String, String) {
    let desk = Desk::new();
    let said = [("p_robin", "I work at the library.", None, level)];
    let episode = desk.talk(0, &said);
    let mut model = Standin::new([library()]);
    model.clearance = Level::KeepLocal;
    desk.catalog(&model, 1);
    let id = desk.facts()[0].id().to_owned();
    (desk, episode, id)
}

fn library() -> Value {
    let words = ("Robin works at the library", "work at the library");
    answer(&[ROBIN], &[fact("Robin", words.0, 1, words.1)], &[])
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-HAND-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CATALOG-HAND-002"))]
#[test]
fn a_correction_replaces_the_fact_and_rests_on_what_was_said() {
    for level in [Level::Open, Level::Private, Level::KeepLocal] {
        let (desk, episode, old) = known(level);
        let lock = desk.home.lock().expect("the lock");
        let new = correct(&lock, &old, "Robin runs the library", "p_robin", at(2));
        let new = new.expect("a new fact");
        let facts = desk.facts();
        let find = |id: &str| facts.iter().find(|f| f.id() == id).expect("a fact").clone();
        assert_eq!(find(&old).labels().replaced_by.as_ref(), Some(&new));
        let fact = find(&new);
        let labels = fact.labels();
        assert_eq!(fact.statement(), "Robin runs the library");
        assert_eq!(
            (labels.conf, labels.level()),
            (Confidence::Confirmed, level)
        );
        assert_eq!(
            (labels.by.as_str(), labels.trust()),
            ("p_robin", Trust::Trusted)
        );
        assert_eq!(labels.ev.len(), 2);
        assert_eq!(labels.ev[1], format!("{episode}#m_1"));

        // Cataloging again what the correction was said in does not undo it.
        let place = labels.ev[0].split_once('#').expect("a place").0;
        assert!(again(&lock, place).expect("an answer"));
        drop(lock);
        desk.catalog(&Standin::new([]), 3);
        assert!(desk.facts().iter().any(|f| f.id() == new));
    }
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-HAND-003"))]
#[test]
fn a_correction_that_is_refused_saves_nothing() {
    let (desk, _, id) = known(Level::Private);
    let refused = |id: &str, text: &str, by: &str| {
        let lock = desk.home.lock().expect("the lock");
        let error = correct(&lock, id, text, by, at(2)).expect_err("refused");
        let spaces = desk.home.spaces().expect("spaces");
        let count = spaces[0].transcripts().expect("paths").len();
        (error.code(), count)
    };
    assert_eq!(refused(&id, "x", "a_muninn"), ("NotAPerson", 1));
    assert_eq!(refused(&id, "x", "p_sam"), ("UnknownFact", 1));
    assert_eq!(refused("f_none", "x", "p_robin"), ("UnknownFact", 1));
    assert_eq!(refused(&id, "two\nlines", "p_robin"), ("Unwritable", 1));

    let lock = desk.home.lock().expect("the lock");
    forget(&lock, std::slice::from_ref(&id), "p_robin", at(2)).expect("a count");
    drop(lock);
    assert_eq!(refused(&id, "x", "p_robin"), ("NotCurrent", 1));
    let lock = desk.home.lock().expect("the lock");
    confirm(&lock, std::slice::from_ref(&id), "p_robin", at(2)).expect("a count");
    // Sam would read the new words, but was not there for the old ones.
    lock.join("a_muninn+p_robin", "p_sam", at(2))
        .expect("a member");
    drop(lock);
    assert_eq!(refused(&id, "x", "p_robin"), ("JoinedLater", 1));
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-HAND-004"))]
#[test]
fn a_forgotten_fact_does_not_come_back_by_itself() {
    let (desk, episode, id) = known(Level::Private);
    let ids = [id];
    let lock = desk.home.lock().expect("the lock");
    let error = forget(&lock, &ids, "a_muninn", at(2)).expect_err("an agent");
    assert_eq!(error.code(), "NotAPerson");
    assert_eq!(forget(&lock, &ids, "p_sam", at(2)).expect("a count"), 0);
    assert_eq!(forget(&lock, &ids, "p_robin", at(2)).expect("a count"), 1);
    assert!(again(&lock, &episode).expect("an answer"));
    drop(lock);
    desk.catalog(&Standin::new([library()]), 3);
    let facts = desk.facts();
    assert_eq!(facts.len(), 1);
    assert_eq!(facts[0].labels().flag, Some(Flag::Suppressed));

    // Only a person brings it back.
    let lock = desk.home.lock().expect("the lock");
    assert_eq!(confirm(&lock, &ids, "p_robin", at(4)).expect("a count"), 1);
    assert_eq!(desk.facts()[0].labels().flag, None);
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-PAGE-001"))]
#[cfg_attr(any(), bloomery("MUNINN-CATALOG-PAGE-002"))]
#[test]
fn names_find_their_page_and_links_are_written_once() {
    let desk = Desk::new();
    desk.say(0, "Alex is my child.");
    desk.say(1, "Alex is my child, and I am a parent.");
    let people = [ROBIN, ("Alex", "person")];
    let model = Standin::new([
        answer(
            &people,
            &[],
            &[relation("Alex", "child_of", "Robin", "Alex is my child")],
        ),
        answer(
            &people,
            &[],
            &[relation("robin", "parent_of", "ALEX", "Alex is my child")],
        ),
    ]);
    // The second time a name has another case, and the link is turned around.
    let entities = answer(&[("robin", "person"), ("ALEX", "person")], &[], &[]);
    model.answers.borrow_mut()[1]["entities"] = entities["entities"].clone();
    let done = desk.catalog(&model, 2);
    assert_eq!((done.kept, done.repeated, done.refused), (1, 1, 0));
    let pages = desk.pages();
    let names: Vec<_> = pages.iter().map(|(name, _)| name.as_str()).collect();
    assert_eq!(names, ["alex", "robin"]);
    let relations: Vec<_> = pages.iter().flat_map(|(_, p)| p.relations()).collect();
    assert_eq!(relations.len(), 1);
    let line = relations[0].value.as_ref().expect("a relation");
    assert_eq!((line.relation(), line.target()), ("child_of", "robin"));
    assert_eq!(line.labels().ev.len(), 2);
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-PAGE-003"))]
#[test]
fn a_name_that_fits_two_pages_is_refused() {
    let desk = Desk::new();
    desk.say(0, "The lamp in the hall is broken.");
    let lamp = || {
        fact(
            "lamp",
            "The lamp is broken",
            1,
            "lamp in the hall is broken",
        )
    };
    desk.catalog(
        &Standin::new([answer(&[("lamp", "thing")], &[lamp()], &[])]),
        1,
    );
    let space = &desk.home.spaces().expect("spaces")[0];
    let folder = space.pages_folder();
    let text = fs::read_to_string(folder.join("lamp.md")).expect("a page");
    fs::write(folder.join("other.md"), text.replace("n_lamp", "n_other")).expect("a copy");
    desk.say(1, "The lamp in the hall is broken.");
    let done = desk.catalog(
        &Standin::new([answer(&[("lamp", "thing")], &[lamp()], &[])]),
        2,
    );
    assert_eq!((done.kept, done.repeated, done.refused), (0, 0, 1));
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-COST-001"))]
#[test]
fn spending_stops_at_the_daily_limit() {
    let desk = Desk::new();
    desk.say(0, "I drink tea in the morning.");
    desk.say(1, "I drink water at night.");
    let mut model = Standin::new([]);
    model.limit = 40;
    let error = catalog(&desk.home, &model, 100, at(2)).expect_err("the limit");
    assert_eq!(error.code(), "DailyLimit");
    assert_eq!(model.seen("extraction").len(), 1);
    assert_eq!(spent(&desk.home, at(2)).expect("a sum"), 40);
    // The first episode is done, and the next day the other one can go on.
    assert_eq!(desk.catalog(&model, 3).episodes, 1);
}

#[cfg_attr(any(), bloomery("MUNINN-CATALOG-COST-002"))]
#[test]
fn an_unusable_answer_leaves_the_episode_waiting() {
    let desk = Desk::new();
    desk.say(0, "I drink tea in the morning.");
    desk.say(1, "I drink water at night.");
    let water = fact(
        "Robin",
        "Robin drinks water at night",
        1,
        "drink water at night",
    );
    let model = Standin::new([Value::Null, answer(&[ROBIN], &[water], &[])]);
    let done = desk.catalog(&model, 2);
    assert_eq!((done.episodes, done.failed.len(), done.cost), (1, 1, 80));
    assert_eq!(desk.catalog(&model, 2).episodes, 1);
}
