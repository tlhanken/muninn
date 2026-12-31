//! Finds what a conversation may know.
//!
//! The index is one SQLite file next to the spaces. It holds nothing that the
//! files do not say, so it can be deleted at any time.

mod access;
mod engine;
mod fact;
mod meaning;
mod query;
mod recall;
mod recommend;
mod sync;

use std::fs;
use std::path::{Path, PathBuf};

use muninn_meaning::Meaning;
use muninn_qmd::Searcher;
use muninn_store::{Error, Home, Locked, Result};
use rusqlite::Connection;

pub use access::{Access, Table, access};
pub use fact::FactHit;
pub use query::{Hit, Mode};
pub use recall::{Found, log};
pub use recommend::{Item, Recommended, Work};

const FILE: &str = "index.sqlite";
/// Raise this when a table changes. An index with another number is rebuilt.
const VERSION: i64 = 6;

const TABLES: &str = "
CREATE TABLE file (
  path TEXT PRIMARY KEY, space TEXT NOT NULL, size INTEGER NOT NULL, changed TEXT NOT NULL
) WITHOUT ROWID;
CREATE TABLE entry (
  id INTEGER PRIMARY KEY, path TEXT NOT NULL, space TEXT NOT NULL, episode TEXT NOT NULL,
  session TEXT NOT NULL, number INTEGER NOT NULL, line INTEGER NOT NULL, by TEXT NOT NULL,
  at INTEGER NOT NULL, origin TEXT NOT NULL, level INTEGER NOT NULL, trust INTEGER NOT NULL,
  digest BLOB NOT NULL, doc TEXT NOT NULL
);
CREATE INDEX entry_doc ON entry (doc);
CREATE INDEX entry_path ON entry (path);
CREATE INDEX entry_place ON entry (episode, number);
CREATE TABLE fact (
  id INTEGER PRIMARY KEY, path TEXT NOT NULL, space TEXT NOT NULL, line INTEGER NOT NULL,
  name TEXT NOT NULL, about TEXT NOT NULL, title TEXT NOT NULL, text TEXT NOT NULL,
  since TEXT, until TEXT, conf INTEGER NOT NULL, at INTEGER NOT NULL, level INTEGER NOT NULL,
  trust INTEGER NOT NULL, digest BLOB NOT NULL, doc TEXT NOT NULL,
  names TEXT NOT NULL, target TEXT, keep INTEGER NOT NULL, confirmed TEXT NOT NULL
);
CREATE INDEX fact_about ON fact (about);
CREATE INDEX fact_doc ON fact (doc);
CREATE TABLE shared (done INTEGER NOT NULL);
CREATE TABLE model (name TEXT NOT NULL);
CREATE TABLE vector (digest BLOB NOT NULL, numbers BLOB NOT NULL);
CREATE INDEX vector_digest ON vector (digest);
CREATE TABLE evidence (fact INTEGER NOT NULL, entry INTEGER NOT NULL);
CREATE INDEX evidence_fact ON evidence (fact);
CREATE TABLE replaced (entry TEXT NOT NULL, name TEXT NOT NULL, by TEXT NOT NULL);
CREATE VIRTUAL TABLE fact_words USING fts5(text, tokenize = 'porter unicode61 remove_diacritics 2');
CREATE VIRTUAL TABLE words USING fts5(text, tokenize = 'porter unicode61 remove_diacritics 2');
";

/// What searches, besides the index itself.
#[derive(Clone, Copy, Debug, Default)]
pub enum Engine<'a> {
    /// Nothing: only words are searched.
    #[default]
    Words,
    /// A small model inside Muninn, for meaning.
    Meaning(&'a dyn Meaning),
    /// QMD, for words and meaning.
    Qmd(&'a dyn Searcher),
}

/// The search index of one home.
#[derive(Debug)]
pub struct Index<'a> {
    connection: Connection,
    engine: Engine<'a>,
}

impl<'a> Index<'a> {
    /// Opens the index and brings it up to date with the files. A missing,
    /// damaged or outdated index is built again. The engine gets a little time
    /// to read what is new.
    pub fn open(home: &Locked<'_>, engine: Engine<'a>) -> Result<Self> {
        let index = Self {
            connection: Self::fresh(home)?,
            engine,
        };
        match engine {
            Engine::Words => {}
            Engine::Meaning(_) => drop(index.learn(home)?),
            Engine::Qmd(qmd) => index.share(home, qmd, Some(engine::MOMENT))?,
        }
        Ok(index)
    }

    fn fresh(home: &Locked<'_>) -> Result<Connection> {
        let path = file(home);
        let index = match Self::connect(&path) {
            Ok(index) => index,
            Err(_) => {
                Self::delete(home)?;
                Self::connect(&path).map_err(sql)?
            }
        };
        match sync::sync(&index, home) {
            Ok(()) => Ok(index),
            // Damage can also show only once a page is read.
            Err(Error::Refused("Index", _)) => {
                drop(index);
                Self::delete(home)?;
                let index = Self::connect(&path).map_err(sql)?;
                sync::sync(&index, home)?;
                Ok(index)
            }
            Err(error) => Err(error),
        }
    }

    /// Where to ask, with the condition from [`access`].
    pub const fn connection(&self) -> &Connection {
        &self.connection
    }

    /// Throws the index away, with everything that QMD made.
    pub fn delete(home: &Locked<'_>) -> Result<()> {
        for end in ["", "-journal", "-wal", "-shm"] {
            let path = home.root().join(format!("{FILE}{end}"));
            if path.exists() {
                fs::remove_file(&path).map_err(|error| Error::Io(path, error))?;
            }
        }
        let folder = home.root().join(muninn_qmd::FOLDER);
        if folder.exists() {
            fs::remove_dir_all(&folder).map_err(|error| Error::Io(folder, error))?;
        }
        Ok(())
    }

    fn connect(path: &Path) -> rusqlite::Result<Connection> {
        let connection = Connection::open(path)?;
        let version: i64 = connection.pragma_query_value(None, "user_version", |r| r.get(0))?;
        if version == 0 {
            connection.execute_batch(TABLES)?;
            connection.pragma_update(None, "user_version", VERSION)?;
        } else if version != VERSION {
            return Err(rusqlite::Error::InvalidQuery);
        }
        Ok(connection)
    }
}

fn file(home: &Home) -> PathBuf {
    home.root().join(FILE)
}

/// Names an error of SQLite as one of the index.
pub fn sql(error: rusqlite::Error) -> Error {
    Error::Refused("Index", error.to_string())
}
