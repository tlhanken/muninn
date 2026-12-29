//! Search with QMD, with a stand-in that returns every file it may look at.

use std::cell::{Cell, RefCell};
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use muninn_disk::Result;
use muninn_index::{Engine, Found, Index, Mode};
use muninn_qmd::{Answer, FOLDER, MEMORIES, Question, Searcher};
use muninn_store::{Home, NewEntry, Visit, end, save};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};
use tempfile::TempDir;

/// Finds everything in the folders it is given, or else in all of them.
#[derive(Debug)]
struct Standin {
    memories: PathBuf,
    /// Ignores which folders it was told to search.
    careless: bool,
    refreshed: Cell<usize>,
    left: Cell<usize>,
    asked: RefCell<Vec<String>>,
}

impl Searcher for Standin {
    fn refresh(&self, limit: Option<Duration>) -> Result<usize> {
        self.refreshed.set(self.refreshed.get() + 1);
        Ok(if limit.is_some() { self.left.get() } else { 0 })
    }

    fn search(&self, question: &Question<'_>) -> Result<Answer> {
        self.asked.replace(question.collections.to_vec());
        let mut meaning = vec!["0000".to_owned()];
        for group in fs::read_dir(&self.memories).expect("folders") {
            let group = group.expect("a folder");
            let name = group.file_name().into_string().expect("a name");
            if !self.careless && !question.collections.contains(&name) {
                continue;
            }
            for file in fs::read_dir(group.path()).expect("files") {
                let path = file.expect("a file").path();
                let name = path.file_stem().expect("a name").to_string_lossy();
                meaning.push(name.into_owned());
            }
        }
        let words = Vec::new();
        Ok(Answer { meaning, words })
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

struct Desk {
    _folder: TempDir,
    home: Home,
    qmd: Standin,
}

impl Desk {
    fn new(careless: bool) -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
        let lock = home.lock().expect("the lock");
        for id in ["p_robin", "p_sam"] {
            lock.add_person(id, id, at(0)).expect("a person");
        }
        drop(lock);
        let qmd = Standin {
            memories: home.root().join(FOLDER).join(MEMORIES),
            careless,
            refreshed: Cell::new(0),
            left: Cell::new(0),
            asked: RefCell::default(),
        };
        Self {
            _folder: folder,
            home,
            qmd,
        }
    }

    fn say(&self, session: &str, people: &[&str], level: Level, origin: Option<Origin>) {
        let entry = NewEntry {
            by: "p_robin".to_owned(),
            text: format!("said in {session}"),
            origin,
            level: Some(level),
            at: None,
            key: None,
        };
        let lock = self.home.lock().expect("the lock");
        let talk = visit(session, people, Level::KeepLocal);
        save(&lock, &talk, vec![entry], at(0)).expect("saved");
        end(&lock, &talk, at(0)).expect("closed");
    }

    fn recall(&self, visit: &Visit, mode: Mode) -> Found {
        let lock = self.home.lock().expect("the lock");
        let index = Index::open(&lock, Engine::Qmd(&self.qmd)).expect("an index");
        let found = index.recall(&lock, visit, "Anything else?", 9, mode, at(1));
        found.expect("an answer")
    }

    /// Every memory file as `FOLDER/FILE`, with its text.
    fn files(&self) -> Vec<(String, String)> {
        let mut files = Vec::new();
        for group in fs::read_dir(&self.qmd.memories).expect("folders") {
            for file in fs::read_dir(group.expect("a folder").path()).expect("files") {
                let path = file.expect("a file").path();
                let place = path.strip_prefix(&self.qmd.memories).expect("inside");
                let text = fs::read_to_string(&path).expect("a text");
                files.push((place.to_string_lossy().into_owned(), text));
            }
        }
        files.sort_unstable();
        files
    }
}

fn texts(found: &Found) -> Vec<&str> {
    let mut texts: Vec<_> = found.entries.iter().map(|e| e.text.as_str()).collect();
    texts.sort_unstable();
    texts
}

/// Robin alone, Robin with Sam, private, from a web page, and going on now.
fn household(careless: bool) -> Desk {
    let desk = Desk::new(careless);
    desk.say("alone", &["p_robin"], Level::Open, None);
    desk.say("both", &["p_robin", "p_sam"], Level::Open, None);
    desk.say("private", &["p_robin"], Level::Private, None);
    desk.say("web", &["p_robin"], Level::Open, Some(Origin::Tool));
    desk.say("now", &["p_robin"], Level::Open, None);
    desk
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-QMD-001"))]
#[test]
fn qmd_searches_only_what_the_conversation_may_see() {
    let desk = household(false);
    let robin = visit("now", &["p_robin"], Level::Open);
    let found = desk.recall(&robin, Mode::Search);
    let all = [
        "said in alone",
        "said in both",
        "said in now",
        "said in web",
    ];
    assert_eq!(texts(&found), all);
    let groups = desk.qmd.asked.borrow().clone();
    assert_eq!(groups.len(), 3);
    assert!(groups.iter().all(|group| group.contains("-open-")));
    let found = desk.recall(&robin, Mode::Automatic);
    assert_eq!(texts(&found), ["said in alone", "said in both"]);
    let groups = desk.qmd.asked.borrow().clone();
    assert!(groups.iter().all(|group| group.ends_with("-trusted")));
    let both = visit("now", &["p_robin", "p_sam"], Level::Private);
    assert_eq!(texts(&desk.recall(&both, Mode::Search)), ["said in both"]);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-QMD-002"))]
#[test]
fn a_careless_qmd_shows_nothing_more() {
    let (careful, careless) = (household(false), household(true));
    for people in [&["p_robin"][..], &["p_sam"], &["p_robin", "p_sam"]] {
        for clearance in [Level::Open, Level::Private] {
            for mode in [Mode::Search, Mode::Automatic] {
                let visit = visit("now", people, clearance);
                let found = careless.recall(&visit, mode);
                assert_eq!(texts(&found), texts(&careful.recall(&visit, mode)));
            }
        }
    }
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-QMD-003"))]
#[test]
fn the_files_are_a_copy_that_can_be_made_again() {
    let desk = household(false);
    let robin = visit("now", &["p_robin"], Level::Private);
    let first = desk.recall(&robin, Mode::Search);
    let files = desk.files();
    assert_eq!(files.len(), 5);
    // The names say nothing about what is inside.
    for (place, text) in &files {
        assert!(
            !place.contains("robin") && !place.contains("said"),
            "{place}"
        );
        assert!(text.starts_with("# p_robin, 2026-10-"), "{text}");
    }
    desk.recall(&robin, Mode::Search);
    assert_eq!(desk.qmd.refreshed.get(), 1);
    // A file that does not belong is taken away with the next change.
    let extra = desk
        .qmd
        .memories
        .join(&files[0].0)
        .with_file_name("extra.md");
    fs::write(&extra, "stray").expect("a file");
    desk.say("more", &["p_robin"], Level::Open, None);
    desk.recall(&robin, Mode::Search);
    assert!(!extra.exists());
    assert_eq!((desk.files().len(), desk.qmd.refreshed.get()), (6, 2));

    let lock = desk.home.lock().expect("the lock");
    Index::delete(&lock).expect("deleted");
    drop(lock);
    assert!(!desk.home.root().join(FOLDER).exists());
    let again = desk.recall(&robin, Mode::Search);
    assert_eq!(texts(&again).len(), texts(&first).len() + 1);
}

#[cfg_attr(any(), bloomery("MUNINN-RECALL-QMD-004"))]
#[test]
fn what_qmd_has_not_read_yet_is_read_later() {
    let desk = household(false);
    let robin = visit("now", &["p_robin"], Level::Open);
    desk.qmd.left.set(3);
    desk.recall(&robin, Mode::Search);
    desk.recall(&robin, Mode::Search);
    assert_eq!(desk.qmd.refreshed.get(), 2);
    let lock = desk.home.lock().expect("the lock");
    let index = Index::open(&lock, Engine::Qmd(&desk.qmd)).expect("an index");
    assert_eq!(index.learn(&lock).expect("a count"), 0);
    drop(index);
    drop(lock);
    let before = desk.qmd.refreshed.get();
    desk.recall(&robin, Mode::Search);
    assert_eq!(desk.qmd.refreshed.get(), before);
}
