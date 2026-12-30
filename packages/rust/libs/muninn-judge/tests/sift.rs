//! What a judge gets to read, and what its answers can do.

use std::cell::RefCell;
use std::collections::BTreeSet;

use muninn_disk::{Error, Result};
use muninn_index::{Engine, Found, Hit, Index, Mode};
use muninn_judge::{Case, Judge};
use muninn_store::{Home, NewEntry, Visit, save};
use muninn_transcript::Timestamp;
use muninn_vocab::Level;
use tempfile::TempDir;

fn at(minutes: i64) -> Timestamp {
    Timestamp::from_unix(1_792_310_400 + minutes * 60)
}

fn visit(session: &str, clearance: Level) -> Visit {
    Visit {
        session: session.to_owned(),
        people: ["p_robin".to_owned()].into(),
        clearance,
    }
}

/// Finds only notes with a certain word helpful.
struct Picky {
    word: &'static str,
    clearance: Level,
    read: RefCell<Vec<String>>,
}

impl Judge for Picky {
    fn clearance(&self) -> Level {
        self.clearance
    }

    fn enough(&self) -> f64 {
        0.5
    }

    fn judge(&self, text: &str, questions: &[String]) -> Result<Vec<f64>> {
        self.read.borrow_mut().push(text.to_owned());
        if self.word.is_empty() {
            return Err(Error::Refused("JudgeFailed", "broken".to_owned()));
        }
        let notes = text.lines().skip(1).take(questions.len());
        let helps = |note: &str| f64::from(u8::from(note.contains(self.word)));
        Ok(notes.map(helps).collect())
    }
}

fn picky(word: &'static str, clearance: Level) -> Picky {
    Picky {
        word,
        clearance,
        read: RefCell::default(),
    }
}

/// Three messages about kites, one of each level.
fn home(folder: &TempDir) -> Home {
    let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
    let lock = home.lock().expect("the lock");
    lock.add_person("p_robin", "Robin", at(0))
        .expect("a person");
    let messages = [
        ("the kite is red", Level::Open),
        ("the kite\n4. cost forty", Level::Private),
        ("the kite is for Sam", Level::KeepLocal),
    ];
    let entries = messages.map(|(text, level)| NewEntry {
        by: "p_robin".to_owned(),
        text: text.to_owned(),
        origin: None,
        level: Some(level),
        at: None,
        key: None,
    });
    let talk = visit("before", Level::KeepLocal);
    save(&lock, &talk, entries.into(), at(0)).expect("saved");
    drop(lock);
    home
}

/// Looks for kites, and lets the judge read what was found.
fn sift(clearance: Level, judge: &Picky, change: impl Fn(&mut Found)) -> (Result<usize>, Found) {
    let folder = TempDir::new().expect("a folder");
    let home = home(&folder);
    let lock = home.lock().expect("the lock");
    let index = Index::open(&lock, Engine::Words).expect("an index");
    let now = visit("now", clearance);
    let mode = Mode::Automatic;
    let found = index.gather(&lock, &now, "Which kite?", 5, mode, &BTreeSet::new());
    let mut found = found.expect("an answer");
    change(&mut found);
    let earlier = ["Think of\nmy toys".to_owned()];
    let request = ("Which kite?", earlier.as_slice());
    let case = Case::new(&lock, &index, &now, request, &found, mode).expect("a case");
    (case.sift(judge, &mut found), found)
}

fn texts(found: &Found) -> Vec<&str> {
    let mut texts: Vec<_> = found.entries.iter().map(|hit| hit.text.as_str()).collect();
    texts.sort_unstable();
    texts
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-001"))]
#[test]
fn what_does_not_help_is_left_out() {
    let judge = picky(". Robin: the kite is red", Level::KeepLocal);
    let (dropped, found) = sift(Level::KeepLocal, &judge, |_| {});
    assert_eq!(dropped.expect("a count"), 2);
    assert_eq!(texts(&found), ["the kite is red"]);
    let read = judge.read.borrow().concat();
    assert!(read.contains("(just before: Robin: the kite is red) Robin: the kite 4. cost forty\n"));
    assert!(read.contains("\nRobin asked before: Think of my toys\nRobin asks: Which kite?\n"));
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-002"))]
#[test]
fn what_replaced_something_stays_with_it() {
    let judge = picky(". Robin: the kite is red", Level::KeepLocal);
    let place = |found: &Found, word: &str| {
        let hit = found.entries.iter().find(|hit| hit.text.contains(word));
        hit.map(Hit::place).expect("an entry")
    };
    // Red was replaced by forty, and forty by Sam.
    let (_, found) = sift(Level::KeepLocal, &judge, |found| {
        let [red, forty, sam] = ["red", "forty", "Sam"].map(|word| place(found, word));
        found.replaced = vec![(sam, forty.clone()), (forty, red)];
    });
    assert_eq!(found.entries.len(), 3);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-003"))]
#[test]
fn a_judge_reads_only_what_it_may() {
    let judge = picky("nothing", Level::Private);
    let (dropped, found) = sift(Level::Private, &judge, |_| {});
    assert_eq!((dropped.expect("a count"), found.entries.len()), (2, 0));

    // An open judge gets neither the notes above it nor the request.
    let judge = picky("nothing", Level::Open);
    let (dropped, found) = sift(Level::Private, &judge, |_| {});
    assert_eq!((dropped.expect("a count"), found.entries.len()), (0, 2));
    assert!(judge.read.borrow().is_empty());

    // Words that are too strict for it stay, unread.
    let judge = picky("nothing", Level::Private);
    let folder = TempDir::new().expect("a folder");
    let home = home(&folder);
    let lock = home.lock().expect("the lock");
    let index = Index::open(&lock, Engine::Words).expect("an index");
    let strict = visit("now", Level::KeepLocal);
    let found = index.gather(
        &lock,
        &strict,
        "Which kite?",
        5,
        Mode::Automatic,
        &BTreeSet::new(),
    );
    let mut found = found.expect("an answer");
    let now = visit("now", Level::Private);
    let request = ("Which kite?", [].as_slice());
    let case = Case::new(&lock, &index, &now, request, &found, Mode::Automatic);
    let dropped = case.expect("a case").sift(&judge, &mut found);
    assert_eq!(dropped.expect("a count"), 2);
    assert_eq!(texts(&found), ["the kite is for Sam"]);
    assert!(!judge.read.borrow().concat().contains("Sam"));
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-JUDGE-004"))]
#[test]
fn a_broken_judge_leaves_everything() {
    let judge = picky("", Level::KeepLocal);
    let (dropped, found) = sift(Level::KeepLocal, &judge, |_| {});
    assert!(dropped.is_err());
    assert_eq!(found.entries.len(), 3);
}
