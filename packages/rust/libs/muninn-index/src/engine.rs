//! Lets QMD search, without ever letting it decide who may see what.
//!
//! QMD gets a copy of each memory in a small file of its own. The files are
//! sorted into folders by space, level and trust, so that a question goes only
//! to folders the conversation may read. Every result is then looked up in the
//! index under the one access rule, as if QMD had not been asked.

use std::collections::BTreeMap;
use std::time::Duration;

use muninn_qmd::{FOLDER, MEMORIES, Question, Searcher, file_name, lay_out};
use muninn_rank::content_words;
use muninn_store::{Home, Locked, Result, Visit};
use muninn_vocab::{Level, Trust};
use rusqlite::OptionalExtension;

use crate::access::{Table, access};
use crate::meaning::Alike;
use crate::{Index, Mode, sql};

/// How long QMD may read new memories while somebody waits.
pub(crate) const MOMENT: Duration = Duration::from_secs(2);

impl Index<'_> {
    /// Gives QMD what is new, and takes away what is gone.
    pub(crate) fn share(
        &self,
        home: &Home,
        qmd: &dyn Searcher,
        limit: Option<Duration>,
    ) -> Result<()> {
        let folder = home.root().join(FOLDER).join(MEMORIES);
        let done = "SELECT done FROM shared";
        let done = self.connection.query_row(done, [], |row| row.get(0));
        let done: Option<bool> = done.optional().map_err(sql)?;
        if done == Some(true) && folder.is_dir() {
            return Ok(());
        }
        if done.is_none() || !folder.is_dir() {
            lay_out(&folder, &self.memories(home)?)?;
        }
        let left = qmd.refresh(limit)?;
        // What is left is read the next time somebody asks.
        let note = "DELETE FROM shared; INSERT INTO shared (done) VALUES (";
        let note = format!("{note}{});", u8::from(left == 0));
        self.connection.execute_batch(&note).map_err(sql)
    }

    /// Every memory as a small Markdown file, with its place.
    fn memories(&self, home: &Home) -> Result<BTreeMap<String, String>> {
        let people = home.people()?;
        let name = |id: &str| {
            let person = people.iter().find(|person| person.id == id);
            person.map_or_else(|| id.to_owned(), |person| person.name.clone())
        };
        let query = "
            SELECT space, level, trust, episode || '#m_' || number, by, date(at, 'unixepoch'), text
            FROM entry JOIN words ON words.rowid = entry.id WHERE text <> ''
            UNION ALL
            SELECT space, level, trust, path || ':' || name, NULL, title, text FROM fact";
        let mut query = self.connection.prepare(query).map_err(sql)?;
        let mut rows = query.query([]).map_err(sql)?;
        let mut memories = BTreeMap::new();
        while let Some(row) = rows.next().map_err(sql)? {
            let memory = || -> rusqlite::Result<_> {
                let (space, level, trust): (String, u8, u8) =
                    (row.get(0)?, row.get(1)?, row.get(2)?);
                let (key, by): (String, Option<String>) = (row.get(3)?, row.get(4)?);
                let (about, text): (String, String) = (row.get(5)?, row.get(6)?);
                let head = by.map_or_else(|| about.clone(), |by| format!("{}, {about}", name(&by)));
                let place = format!("{}/{}.md", group(&space, level, trust), file_name(&key));
                Ok((place, format!("# {}\n\n{text}\n", head.replace('\n', " "))))
            };
            let (place, text) = memory().map_err(sql)?;
            memories.insert(place, text);
        }
        Ok(memories)
    }

    fn known(&self, name: &str) -> Result<Option<Known>> {
        let entry = "SELECT episode || '#m_' || number FROM entry WHERE doc = ?1";
        let entry = self.connection.query_row(entry, [name], |row| row.get(0));
        if let Some(place) = entry.optional().map_err(sql)? {
            return Ok(Some(Known::Entry(place)));
        }
        let fact = "SELECT id FROM fact WHERE doc = ?1";
        let fact = self.connection.query_row(fact, [name], |row| row.get(0));
        Ok(fact.optional().map_err(sql)?.map(Known::Fact))
    }

    /// Asks QMD, and keeps only what this conversation may see.
    pub(crate) fn ask(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        qmd: &dyn Searcher,
        question: &str,
        limit: usize,
        mode: Mode,
    ) -> Result<Alike> {
        let collections = allowed(home, visit, mode)?;
        let words = content_words(question).join(" ");
        let found = qmd.search(&Question {
            text: question,
            words: &words,
            collections: &collections,
            limit,
        })?;
        let mut alike = Alike::default();
        for list in [found.meaning, found.words] {
            let (mut entries, mut facts) = (Vec::new(), Vec::new());
            for name in list {
                match self.known(&name)? {
                    Some(Known::Entry(place)) => entries.push(place),
                    Some(Known::Fact(id)) => facts.push(id),
                    None => {}
                }
            }
            alike.entries.push(entries);
            alike.facts.push(facts);
        }
        Ok(alike)
    }
}

/// The folders that this conversation may read.
fn allowed(home: &Locked<'_>, visit: &Visit, mode: Mode) -> Result<Vec<String>> {
    let folder = home.root().join(FOLDER).join(MEMORIES);
    let trusted = |trust: &&Trust| mode != Mode::Automatic || **trust == Trust::Trusted;
    let mut groups = Vec::new();
    for space in access(home, visit, Table::Entries, mode)?.spaces {
        for level in Level::ALL.iter().filter(|level| **level <= visit.clearance) {
            for trust in Trust::ALL.iter().filter(trusted) {
                groups.push(group(&space, *level as u8, *trust as u8));
            }
        }
    }
    groups.retain(|group| folder.join(group).is_dir());
    Ok(groups)
}

/// A group of memories that the same conversations may see.
fn group(space: &str, level: u8, trust: u8) -> String {
    // A number that is not known counts as the strictest.
    let level = Level::ALL.get(usize::from(level));
    let level = level.unwrap_or(&Level::KeepLocal);
    let trust = Trust::ALL.get(usize::from(trust));
    let trust = if trust == Some(&Trust::Trusted) {
        "trusted"
    } else {
        "untrusted"
    };
    format!("{}-{level}-{trust}", file_name(space))
}

/// What a file stands for.
enum Known {
    Entry(String),
    Fact(i64),
}
