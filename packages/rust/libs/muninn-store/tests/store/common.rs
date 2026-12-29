//! A made-up household shared by the tests.

use std::collections::BTreeSet;
use std::path::Path;

use muninn_store::{Home, Locked, NewEntry, Saved, Space, Visit, save};
use muninn_transcript::{Entry, Timestamp};
use muninn_vocab::Level;
use tempfile::TempDir;

/// A home that is removed when the test ends.
pub struct Household {
    pub folder: TempDir,
    pub home: Home,
}

/// Minutes after the morning the tests take place in.
pub fn at(minutes: i64) -> Timestamp {
    let morning = Timestamp::parse("2026-10-18T08:00:00Z").expect("a moment");
    Timestamp::from_unix(morning.unix() + minutes * 60)
}

pub fn people(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|id| (*id).to_owned()).collect()
}

pub fn visit(session: &str, ids: &[&str]) -> Visit {
    Visit {
        session: session.to_owned(),
        people: people(ids),
        clearance: Level::KeepLocal,
    }
}

pub fn said(by: &str, text: &str) -> NewEntry {
    NewEntry {
        by: by.to_owned(),
        text: text.to_owned(),
        origin: None,
        level: None,
        at: None,
        key: None,
    }
}

impl Household {
    pub fn new() -> Self {
        let folder = TempDir::new().expect("a folder");
        let home = Home::create(&folder.path().join("home"), at(0)).expect("a home");
        let household = Self { folder, home };
        for (id, name) in [
            ("p_robin", "Robin"),
            ("p_sam", "Sam"),
            ("a_muninn", "Muninn"),
        ] {
            household
                .lock()
                .add_person(id, name, at(0))
                .expect("a person");
        }
        household
    }

    pub fn lock(&self) -> Locked<'_> {
        self.home.lock().expect("the lock")
    }

    pub fn save(&self, visit: &Visit, entry: NewEntry, minutes: i64) -> Saved {
        save(&self.lock(), visit, vec![entry], at(minutes)).expect("saved")
    }

    /// Every entry, with the name of its space.
    pub fn entries(&self) -> Vec<(String, Entry)> {
        entries(&self.home)
    }

    pub fn spaces(&self) -> Vec<Space> {
        self.home.spaces().expect("the spaces")
    }

    /// The only transcript in the home.
    pub fn transcript(&self) -> std::path::PathBuf {
        let mut found = Vec::new();
        for space in self.spaces() {
            found.extend(space.transcripts().expect("transcripts"));
        }
        assert_eq!(found.len(), 1, "{found:?}");
        found.remove(0)
    }
}

pub fn entries(home: &Home) -> Vec<(String, Entry)> {
    let mut all = Vec::new();
    for space in home.spaces().expect("the spaces") {
        for path in space.transcripts().expect("transcripts") {
            let transcript = Space::transcript(&path).expect("a transcript");
            let entries = transcript.entries.into_iter();
            all.extend(entries.map(|r| (space.name().to_owned(), r.entry)));
        }
    }
    all
}

/// The number of commits, and every object Git holds as text.
pub fn history(space: &Path) -> (usize, String) {
    let repo = gix::open(space).expect("a repository");
    let mut text = String::new();
    let mut count = 0;
    let mut objects = vec![space.join(".git/objects")];
    while let Some(folder) = objects.pop() {
        for file in std::fs::read_dir(folder).expect("a folder") {
            let path = file.expect("a file").path();
            if path.is_dir() {
                objects.push(path);
                continue;
            }
            let parts: Vec<_> = path
                .iter()
                .rev()
                .take(2)
                .map(|p| p.to_string_lossy())
                .collect();
            let id = format!("{}{}", parts[1], parts[0]);
            let id = gix::ObjectId::from_hex(id.as_bytes()).expect("an object");
            let object = repo.find_object(id).expect("an object");
            count += usize::from(object.kind == gix::objs::Kind::Commit);
            text += &String::from_utf8_lossy(&object.data);
        }
    }
    (count, text)
}
