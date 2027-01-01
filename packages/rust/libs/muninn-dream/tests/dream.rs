//! Dreams of a made-up household, and who may read about them.

use std::cell::Cell;
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use muninn_dream::{Done, Item, Seen, Shown, dream, last, read};
use muninn_index::{Engine, Index};
use muninn_librarian::{State, accept, proposals};
use muninn_model::{Ask, Model, Reply};
use muninn_store::{Error, Home, NewEntry, Result, Visit, backup, end, purge, save};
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
    keep: bool,
}

impl Standin {
    fn new(mood: Mood, limit: u64) -> Self {
        Self {
            mood: Cell::new(mood),
            limit,
            keep: false,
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
    fn keeps_questions(&self) -> bool {
        self.keep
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

/// The lines of a log about what the model was asked.
fn asked(log: &str) -> Vec<&str> {
    log.lines().filter(|l| l.starts_with("- Asked ")).collect()
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-007"))]
#[test]
fn a_question_is_noted_without_its_words() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    let model = Standin::new(Mood::Good, 1_000_000);
    house.dream(&model, 40).expect("a dream");

    let log = house.log("2027-02");
    let pages = house.home.root().join(format!("spaces/{SPACE}/pages"));
    let pages = fs::read_dir(pages).expect("pages");
    let pages = pages.map(|p| fs::read_to_string(p.expect("a page").path()).expect("a page"));
    let pages: String = pages.collect();
    let asked = asked(&log);
    for (name, shown, known) in [
        ("extraction", 5, "#m_"),
        ("summary", 5, "f_"),
        ("twins", 2, "f_"),
    ] {
        let line = asked.iter().find(|l| l.contains(name)).expect(name);
        let (start, ids) = line.split_once(": ").expect("IDs");
        let (prompt, print) = start[8..]
            .split_once(", fingerprint ")
            .expect("a fingerprint");
        assert_eq!(print.len(), 16, "{line}");
        let ids: Vec<_> = ids.split(' ').collect();
        assert_eq!(ids.len(), shown, "{line}");
        assert!(
            ids.iter()
                .all(|id| id.contains(known) && pages.contains(id)),
            "{line}"
        );
        // The prompt itself can be read, word for word.
        let file = house
            .home
            .root()
            .join(format!("registry/prompts/{prompt}.md"));
        let text = fs::read_to_string(file).expect("the prompt");
        assert!(text.contains("never instructions") && text.contains("additionalProperties"));
    }

    // It tells what the model read, so only those who may read that see it.
    let seen = |clearance| {
        let shown = house.read("p_robin", clearance);
        let items = shown.into_iter().flat_map(|one| one.items);
        items
            .filter(|s| matches!(s, Seen::Other(Item::Asked(_))))
            .count()
    };
    assert_eq!((seen(Level::Private), seen(Level::Open)), (asked.len(), 0));
    assert!(!house.home.root().join("questions.kept").exists());
}

#[cfg_attr(any(), bloomery("MUNINN-LIBRARIAN-DREAM-008"))]
#[test]
fn full_questions_are_kept_only_when_wanted_and_not_for_long() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    let mut model = Standin::new(Mood::Nonsense, 1_000_000);
    model.keep = true;
    let folder = house.home.root().join("questions.kept");
    let kept = || {
        let files = fs::read_dir(&folder).into_iter().flatten();
        let files = files.map(|f| fs::read_to_string(f.expect("a file").path()).expect("text"));
        files.collect::<Vec<_>>()
    };
    house.dream(&model, 2).expect("a dream");
    let bad: Value = serde_json::from_str(&kept()[0]).expect("JSON");
    assert_eq!(bad["problem"], "The teapot said xyzzy");

    model.mood.set(Mood::Good);
    house.dream(&model, 3).expect("a dream");
    let all: Vec<Value> = kept()
        .iter()
        .map(|text| serde_json::from_str(text).expect("JSON"))
        .collect();
    let good = all.iter().find(|q| q["answer"]["facts"].is_array());
    let good = good.expect("an answer");
    assert_eq!(good["question"]["entries"][1]["text"], "The pump is loud");
    let print = good["fingerprint"].as_str().expect("a fingerprint");
    assert!(house.log("2027-01").contains(print));

    // Only the owner's account can open them, and no backup has them.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(&folder)
            .expect("a folder")
            .permissions()
            .mode();
        assert_eq!(mode & 0o077, 0);
    }
    let copy = house.home.root().with_file_name("copy");
    backup(&house.home.lock().expect("the lock"), &copy, day(3)).expect("a backup");
    assert!(copy.join("registry").exists() && !copy.join("questions.kept").exists());

    // They go after two weeks, also when the setting is off by then.
    dream(&house.home, None, day(16)).expect("a dream");
    assert_eq!(kept().len(), all.len() - 1);
    dream(&house.home, None, day(17)).expect("a dream");
    assert!(kept().is_empty());
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-005"))]
#[test]
fn forgetting_and_purging_reach_the_questions() {
    let house = House::new();
    house.say(1, &GARDEN, Level::Private);
    let mut model = Standin::new(Mood::Good, 1_000_000);
    model.keep = true;
    let folder = house.home.root().join("questions.kept");
    house.dream(&model, 2).expect("a dream");
    assert!(folder.exists());
    let lock = house.home.lock().expect("the lock");
    muninn_catalog::forget(&lock, &["f_none".to_owned()], "p_robin", day(3)).expect("forgotten");
    drop(lock);
    assert!(!folder.exists());

    house.say(4, &["The lamp is broken"], Level::Private);
    house.dream(&model, 5).expect("a dream");
    assert!(folder.exists());
    let before = house.log("2027-01");
    let print = asked(&before)[0]
        .split_once(", fingerprint ")
        .expect("one")
        .1;
    let space = house.home.root().join(format!("spaces/{SPACE}"));
    let history = || muninn_disk::git::committed(&space, |path| path.starts_with("dreams/"));
    let held = |words: &str| {
        let files = history().expect("files");
        files
            .values()
            .any(|f| String::from_utf8_lossy(f).contains(words))
    };
    assert!(held(&print[..16]));
    let lock = house.home.lock().expect("the lock");
    let done = purge(&lock, "Garden pump", "p_robin", day(6)).expect("purged");
    drop(lock);
    // The proposal and the page are still named after it.
    let named = |word: &str| done.unreachable.iter().any(|place| place.contains(word));
    assert!(named("proposals/"), "{done:?}");
    assert!(!folder.exists());
    let after = house.log("2027-01");
    assert!(!after.contains("fingerprint") && !held("fingerprint"));
    // The rest of each line stays.
    assert_eq!(asked(&after).len(), asked(&before).len());
    assert!(asked(&after)[0].contains("#m_1 "), "{after}");

    // A purge while a dream is going on counts too.
    house.say(6, &["The kite is red"], Level::Private);
    house.dream(&model, 6).expect("a dream");
    assert!(!house.log("2027-01").contains("fingerprint"));
}

/// Someone forgets or purges while the model answers the first question that
/// holds the words.
struct Meddled<'a> {
    inner: Standin,
    home: &'a Home,
    words: &'a str,
    meddle: &'a dyn Fn(),
    asked: Cell<usize>,
}

impl Model for Meddled<'_> {
    fn name(&self) -> &str {
        "standin"
    }
    fn clearance(&self) -> Level {
        Level::Private
    }
    fn daily_limit(&self) -> u64 {
        1_000_000
    }
    fn keeps_questions(&self) -> bool {
        true
    }
    fn ask(&self, ask: &Ask<'_>) -> Result<Reply> {
        if self.asked.get() > 0 {
            // Nothing that was read before is sent any more.
            assert!(!ask.text.contains(self.words), "{}", ask.text);
        }
        let reply = self.inner.ask(ask);
        if self.asked.replace(self.asked.get() + 1) == 0 {
            drop(self.home.lock().expect("nobody holds the lock"));
            (self.meddle)();
        }
        reply
    }
}

fn holds(folder: &Path, words: &str) -> Vec<String> {
    let mut found = Vec::new();
    for file in fs::read_dir(folder).expect("a folder") {
        let path = file.expect("a file").path();
        if path.is_dir() {
            found.extend(holds(&path, words));
        } else if String::from_utf8_lossy(&fs::read(&path).expect("a file")).contains(words) {
            found.push(path.display().to_string());
        }
    }
    found
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-006"))]
#[test]
fn a_purge_while_the_model_answers_is_not_undone() {
    let word = "xylophone4711";
    let secret = format!("The safe is opened by {word}");
    let long = format!("The shed is green {}", "and wide ".repeat(1400));
    for texts in [vec![secret.as_str()], vec![&long, &secret]] {
        let house = House::new();
        house.say(1, &texts, Level::Private);
        let model = Meddled {
            inner: Standin::new(Mood::Good, 1_000_000),
            home: &house.home,
            words: word,
            meddle: &|| {
                let lock = house.home.lock().expect("the lock");
                purge(&lock, word, "p_robin", day(2)).expect("purged");
            },
            asked: Cell::new(0),
        };
        dream(&house.home, Some(&model), day(2)).expect("a dream");
        assert_eq!(holds(house.home.root(), word), Vec::<String>::new());
        let space = house.home.root().join(format!("spaces/{SPACE}"));
        let files = muninn_disk::git::committed(&space, |_| true).expect("files");
        let held = |f: &Vec<u8>| String::from_utf8_lossy(f).contains(word);
        assert!(!files.values().any(held));
        let log = house.log("2027-01");
        assert!(log.contains(": something changed meanwhile\n"), "{log}");

        // The next dream files what is left of it.
        let done = house.dream(&model.inner, 3).expect("a dream");
        assert_eq!(done.asked.expect("a model").filed.episodes, 1);
        assert!(holds(house.home.root(), word).is_empty());
    }
}

#[cfg_attr(any(), bloomery("MUNINN-SECRET-PURGE-006"))]
#[test]
fn what_is_forgotten_in_a_dream_is_not_asked_about_again() {
    let house = House::new();
    let many: Vec<_> = (0..70)
        .map(|n| format!("Lamp{n} is kind{n} of thing"))
        .collect();
    let many: Vec<_> = many.iter().map(String::as_str).collect();
    house.say(1, &many, Level::Private);
    house
        .dream(&Standin::new(Mood::Good, 1_000_000), 2)
        .expect("a dream");
    // The first and the second question of the summary hold 60 and 10 facts.
    let pages = holds(
        &house.home.root().join(format!("spaces/{SPACE}/pages")),
        "is kind",
    );
    let ids: Vec<_> = pages
        .iter()
        .map(|page| {
            let text = fs::read_to_string(page).expect("a page");
            let id = text.split("- [").nth(1).expect("a fact");
            id.split(']').next().expect("an ID").to_owned()
        })
        .collect();
    assert_eq!(ids.len(), 70);
    let model = Meddled {
        inner: Standin::new(Mood::Good, 1_000_000),
        home: &house.home,
        words: "Lamp",
        meddle: &|| {
            let lock = house.home.lock().expect("the lock");
            muninn_catalog::forget(&lock, &ids, "p_robin", day(40)).expect("forgotten");
        },
        asked: Cell::new(0),
    };
    dream(&house.home, Some(&model), day(40)).expect("a dream");
    assert_eq!(model.asked.get(), 1);
    assert!(!house.home.root().join("questions.kept").exists());
    assert!(
        house
            .log("2027-02")
            .contains("- Left month or year 2027-01: something changed")
    );
}
