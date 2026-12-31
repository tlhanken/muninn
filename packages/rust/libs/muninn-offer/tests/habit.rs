//! What use does to the order of memories.

use std::fs;

use muninn_index::{Engine, Found, Index, Item, Work};
use muninn_offer::{offer, preview, used};
use muninn_store::{Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};
use tempfile::TempDir;

fn day(days: i64) -> Timestamp {
    Timestamp::from_unix(1_800_000_000 + days * 86_400)
}

fn robin(session: &str) -> Visit {
    Visit {
        session: session.to_owned(),
        people: ["p_robin".to_owned()].into(),
        clearance: Level::KeepLocal,
    }
}

struct Desk {
    folder: TempDir,
    home: Home,
}

impl Desk {
    /// Three kites that fit the question equally well.
    fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), day(0)).expect("a home");
        let lock = home.lock().expect("the lock");
        lock.add_person("p_robin", "Robin", day(0))
            .expect("a person");
        for (n, text) in ["Red kite", "Tan kite", "Odd kite"].iter().enumerate() {
            let entry = NewEntry {
                by: "p_robin".to_owned(),
                text: (*text).to_owned(),
                origin: Some(Origin::Typed),
                level: None,
                at: None,
                key: None,
            };
            let talk = robin(&format!("said {n}"));
            save(&lock, &talk, vec![entry], day(0)).expect("saved");
            end(&lock, &talk, day(0)).expect("closed");
        }
        drop(lock);
        Self { folder, home }
    }

    fn with<T>(&self, work: impl FnOnce(&muninn_store::Locked<'_>, &Index<'_>) -> T) -> T {
        let lock = self.home.lock().expect("the lock");
        let index = Index::open(&lock, Engine::Words).expect("an index");
        work(&lock, &index)
    }

    /// One conversation that is offered kites, and says what it used.
    fn talk(&self, name: &str, uses: Option<&[String]>, days: i64) -> Found {
        self.with(|home, index| {
            let visit = robin(name);
            let found = offer(index, home, &visit, &kite(3), day(days)).expect("offered");
            if let Some(uses) = uses {
                used(index, home, &visit, uses, day(days)).expect("recorded");
            }
            found
        })
    }

    fn order(&self, days: i64) -> Vec<String> {
        let found = self.with(|home, index| {
            preview(index, home, &robin("last"), &kite(3), day(days)).expect("a preview")
        });
        ids(&found)
    }
}

fn kite(limit: usize) -> Work<'static> {
    Work {
        question: "kite",
        limit,
        ..Work::default()
    }
}

fn ids(found: &Found) -> Vec<String> {
    let hits = found.entries.iter().cloned();
    hits.map(|hit| Item::Entry(hit).id()).collect()
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HABIT-001"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-HABIT-004"))]
#[test]
fn what_helped_comes_up_sooner() {
    let desk = Desk::new();
    let start = desk.order(1);
    for n in 0..2 {
        desk.talk(&format!("a{n}"), Some(&start[2..]), 1);
    }
    let order = desk.order(1);
    assert_eq!(order[0], start[2], "{start:?} {order:?}");
    // Nothing of this is in the index only.
    fs::remove_file(desk.folder.path().join("home/index.sqlite")).expect("an index");
    assert_eq!(desk.order(1), order);
    let log = desk.folder.path().join("home/spaces/p_robin/recall");
    let log = fs::read_to_string(log.join(format!("{}.md", robin("a0").slug())));
    assert!(
        log.expect("a log")
            .contains(&format!(" used {}\n", start[2]))
    );
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-HABIT-002"))]
#[cfg_attr(any(), bloomery("MUNINN-RECALL-HABIT-003"))]
#[test]
fn what_never_helps_sinks_only_when_someone_says_so() {
    let desk = Desk::new();
    let start = desk.order(1);
    for n in 0..6 {
        desk.talk(&format!("silent {n}"), None, 1);
    }
    assert_eq!(desk.order(1), start);
    for n in 0..5 {
        desk.talk(&format!("b{n}"), Some(&start[1..]), 1);
    }
    let order = desk.order(1);
    assert_eq!(order[2], start[0], "{order:?}");

    // With a project it would be recommended, but no longer after five times.
    let work = Work {
        question: "Go on",
        project: Some("kite"),
        ..kite(0)
    };
    let found = desk.with(|home, index| {
        preview(index, home, &robin("last"), &work, day(1)).expect("a preview")
    });
    let recommended: Vec<_> = found.recommended.iter().map(|one| one.item.id()).collect();
    assert_eq!(recommended.len(), 2, "{recommended:?}");
    assert!(!recommended.contains(&start[0]));
}

#[test]
fn only_what_was_shown_can_be_used() {
    let desk = Desk::new();
    let count = desk.with(|home, index| {
        let ids = ["ep_nothing#m_1".to_owned(), "f_nothing".to_owned()];
        used(index, home, &robin("c"), &ids, day(1)).expect("recorded")
    });
    assert_eq!(count, 0);
}
