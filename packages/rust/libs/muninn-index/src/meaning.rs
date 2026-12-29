//! Finds what means the same in other words.
//!
//! The numbers are made from the files by a model on this computer. They are
//! one more part of the index that can be thrown away.

use muninn_meaning::Meaning;
use muninn_rank::nearest;
use muninn_store::{Locked, Result, Visit};
use rusqlite::types::Value;
use rusqlite::{Connection, params, params_from_iter};
use sha2::{Digest, Sha256};

use crate::access::{Table, access};
use crate::{Engine, Index, Mode, sql};

/// How many new texts are read each time the index is opened, so that nobody
/// waits long after an import. The others are found by their words until then.
const AT_ONCE: i64 = 100;

/// What is alike, in one or more lists, each best first.
#[derive(Debug, Default)]
pub(crate) struct Alike {
    /// As `EPISODE#m_NUMBER`.
    pub(crate) entries: Vec<Vec<String>>,
    /// Rows of the `fact` table.
    pub(crate) facts: Vec<Vec<i64>>,
}

impl Index<'_> {
    /// Entries and facts whose meaning is close to the question.
    pub(crate) fn alike(
        &self,
        home: &Locked<'_>,
        visit: &Visit,
        question: &str,
        limit: usize,
        mode: Mode,
    ) -> Result<Alike> {
        let meaning = match self.engine {
            Engine::Words => return Ok(Alike::default()),
            Engine::Qmd(qmd) => return self.ask(home, visit, qmd, question, limit, mode),
            Engine::Meaning(meaning) => meaning,
        };
        let question = meaning.vectors(question)?;
        let near = |name: &str, table: Table| {
            let access = access(home, visit, table, mode)?;
            let query = format!(
                "SELECT entry.id, vector.numbers FROM {name}
                 JOIN vector ON vector.digest = entry.digest WHERE {}",
                access.condition
            );
            self.near(&query, access.values, &question, meaning.enough(), limit)
        };
        let mut entries = Vec::new();
        for id in near("entry", Table::Entries)? {
            let query = "SELECT episode || '#m_' || number FROM entry WHERE id = ?1";
            let place = self.connection.query_row(query, [id], |row| row.get(0));
            entries.push(place.map_err(sql)?);
        }
        Ok(Alike {
            entries: vec![entries],
            facts: vec![near("fact AS entry", Table::Facts)?],
        })
    }

    fn near(
        &self,
        query: &str,
        values: Vec<Value>,
        question: &[Vec<f32>],
        enough: f32,
        limit: usize,
    ) -> Result<Vec<i64>> {
        let mut query = self.connection.prepare(query).map_err(sql)?;
        let rows = query.query_map(params_from_iter(values), |row| {
            Ok((row.get(0)?, row.get(1)?))
        });
        let numbers: rusqlite::Result<Vec<_>> = rows.and_then(Iterator::collect);
        Ok(nearest(question, numbers.map_err(sql)?, enough, limit))
    }

    /// Reads texts that have no numbers yet, newest first. Returns how many
    /// are left. This happens by itself, a little each time.
    pub fn learn(&self, home: &Locked<'_>) -> Result<usize> {
        let meaning = match self.engine {
            Engine::Words => return Ok(0),
            Engine::Qmd(qmd) => return self.share(home, qmd, None).map(|()| 0),
            Engine::Meaning(meaning) => meaning,
        };
        let transaction = self.connection.unchecked_transaction().map_err(sql)?;
        fit(&transaction, meaning).map_err(sql)?;
        for (digest, text) in waiting(&transaction).map_err(sql)? {
            for numbers in meaning.vectors(&text)? {
                let bytes: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
                let insert = "INSERT INTO vector (digest, numbers) VALUES (?1, ?2)";
                transaction
                    .execute(insert, params![digest, bytes])
                    .map_err(sql)?;
            }
        }
        let count = format!("SELECT count(*) FROM ({TEXTS})");
        let left: i64 = transaction
            .query_row(&count, [], |row| row.get(0))
            .map_err(sql)?;
        transaction.commit().map_err(sql)?;
        Ok(usize::try_from(left).unwrap_or_default())
    }
}

/// Every text without numbers.
const TEXTS: &str = "
SELECT digest, words.text AS text, at FROM entry JOIN words ON words.rowid = entry.id
WHERE digest NOT IN (SELECT digest FROM vector) AND words.text <> ''
UNION
SELECT digest, title || ': ' || text, at FROM fact
WHERE digest NOT IN (SELECT digest FROM vector)";

fn waiting(connection: &Connection) -> rusqlite::Result<Vec<(Vec<u8>, String)>> {
    let query = format!(
        "SELECT digest, text FROM ({TEXTS}) GROUP BY digest ORDER BY max(at) DESC LIMIT ?1"
    );
    let mut query = connection.prepare(&query)?;
    let rows = query.query_map([AT_ONCE], |row| Ok((row.get(0)?, row.get(1)?)))?;
    rows.collect()
}

/// Forgets numbers of another model, and of words that are gone.
fn fit(connection: &Connection, meaning: &dyn Meaning) -> rusqlite::Result<()> {
    let name = meaning.name();
    let count = "SELECT count(*) FROM model WHERE name = ?1";
    let same: i64 = connection.query_row(count, [name], |row| row.get(0))?;
    if same == 0 {
        connection.execute_batch("DELETE FROM vector; DELETE FROM model;")?;
        connection.execute("INSERT INTO model (name) VALUES (?1)", [name])?;
    }
    connection.execute_batch(
        "DELETE FROM vector WHERE digest NOT IN
         (SELECT digest FROM entry UNION SELECT digest FROM fact)",
    )
}

/// A short name for a text, so that the same words are read only once.
pub(crate) fn digest(text: &str) -> Vec<u8> {
    Sha256::digest(text.as_bytes()).to_vec()
}
