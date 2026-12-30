//! Asks the index a question.

use muninn_rank::terms;
use muninn_store::{Locked, Recalled, Result, Space, Visit, log_recall};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin, Trust};
use rusqlite::params_from_iter;
use rusqlite::types::Value;

use crate::access::{Table, access};
use crate::{Index, sql};

/// Whether an agent asked, or Muninn offers.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Mode {
    /// The agent searches. Untrusted entries are found too, and marked.
    Search,
    /// Muninn offers memories by itself. Only trusted entries are offered,
    /// and none from the conversation that is going on.
    Automatic,
}

/// An entry that was found.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Hit {
    /// The space it is in.
    pub space: String,
    /// The file, relative to the home.
    pub path: String,
    /// The line it starts on.
    pub line: usize,
    /// The episode it is in.
    pub episode: String,
    /// Its number in the episode.
    pub number: u32,
    /// Who said it.
    pub by: String,
    /// When it was said.
    pub at: Timestamp,
    /// How it arrived.
    pub origin: Origin,
    /// Which models may read it.
    pub level: Level,
    /// Whether it is trusted.
    pub trust: Trust,
    /// The words.
    pub text: String,
}

impl Hit {
    /// Where it is, as `EPISODE#m_NUMBER`.
    pub(crate) fn place(&self) -> String {
        format!("{}#m_{}", self.episode, self.number)
    }
}

impl Index<'_> {
    /// Finds entries that share words with the question, best first, and
    /// records what was shown. Nothing hints at entries that were left out.
    pub fn find(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        question: &str,
        limit: usize,
        mode: Mode,
        now: Timestamp,
    ) -> Result<Vec<Hit>> {
        let hits = self.search(home, visit, question, limit, mode)?;
        let shown: Vec<_> = hits.iter().map(recalled).collect();
        log_recall(home, visit, &shown, mode == Mode::Automatic, now)?;
        Ok(hits)
    }

    pub(crate) fn search(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        question: &str,
        limit: usize,
        mode: Mode,
    ) -> Result<Vec<Hit>> {
        let Some(terms) = terms(question) else {
            return Ok(Vec::new());
        };
        self.matching(home, visit, terms, limit, mode)
    }

    /// Entries that match an FTS5 query.
    pub(crate) fn matching(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        terms: String,
        limit: usize,
        mode: Mode,
    ) -> Result<Vec<Hit>> {
        let access = access(home, visit, Table::Entries, mode)?;
        let mut values = vec![Value::Text(terms)];
        values.extend(access.values);
        values.push(Value::Integer(i64::try_from(limit).unwrap_or(i64::MAX)));
        let query = format!(
            "SELECT entry.space, entry.path, entry.line, entry.episode, entry.number
             FROM words JOIN entry ON entry.id = words.rowid
             WHERE words MATCH ? AND {}
             ORDER BY bm25(words), entry.at DESC, entry.id LIMIT ?",
            access.condition
        );
        self.read(home, &query, values)
    }

    /// The entries that a query names by space, path, line, episode and
    /// number. The query has to hold the condition from [`access`].
    pub fn read(&self, home: &Locked<'_>, query: &str, values: Vec<Value>) -> Result<Vec<Hit>> {
        let mut query = self.connection.prepare(query).map_err(sql)?;
        let rows = query
            .query_map(params_from_iter(values), |row| {
                let line: i64 = row.get(2)?;
                let place = (row.get(0)?, row.get(1)?, line, row.get(3)?, row.get(4)?);
                Ok(place)
            })
            .map_err(sql)?;
        let mut hits = Vec::new();
        for row in rows {
            let (space, path, line, episode, number): (String, String, i64, String, u32) =
                row.map_err(sql)?;
            // The words and labels come from the file. The index only says
            // where to look.
            let transcript = Space::transcript(&home.root().join(&path))?;
            let entry = transcript
                .entries
                .into_iter()
                .find(|r| r.entry.number == number);
            if let Some(entry) = entry.map(|r| r.entry) {
                hits.push(Hit {
                    space,
                    path,
                    line: usize::try_from(line).unwrap_or_default(),
                    episode,
                    number,
                    by: entry.by,
                    at: entry.at,
                    origin: entry.origin,
                    level: entry.level,
                    trust: entry.trust,
                    text: entry.text,
                });
            }
        }
        Ok(hits)
    }
}

pub(crate) fn recalled(hit: &Hit) -> Recalled {
    Recalled {
        space: hit.space.clone(),
        episode: hit.episode.clone(),
        number: hit.number,
        level: hit.level,
        trust: hit.trust,
    }
}
