//! Looking around in a memory without asking a question.
//!
//! What a reader may see is decided by the same rule as in a search. Nothing
//! is logged, because nothing here is shown to an agent.

use std::collections::BTreeMap;

use muninn_index::{FactHit, Hit, Index, Mode, Table, access, sql};
use muninn_store::{Locked, Result, Visit};
use muninn_transcript::Timestamp;
use rusqlite::params_from_iter;
use rusqlite::types::Value;

/// A conversation, as far as the reader may see it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Conversation {
    /// Its ID.
    pub(crate) id: String,
    /// The space it is in.
    pub(crate) space: String,
    /// Its file, relative to the home.
    pub(crate) path: String,
    /// When the first visible message was sent.
    pub(crate) first: Timestamp,
    /// When the last one was sent.
    pub(crate) last: Timestamp,
    /// How many messages are visible.
    pub(crate) messages: usize,
}

/// A page, as far as the reader may see it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct Listed {
    /// Its title.
    pub(crate) title: String,
    /// The space it is in.
    pub(crate) space: String,
    /// Its file, relative to the home.
    pub(crate) path: String,
    /// How many facts and relations are visible.
    pub(crate) facts: usize,
}

/// Every conversation with something visible in it, newest first.
pub(crate) fn conversations(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
) -> Result<Vec<Conversation>> {
    let access = access(home, visit, Table::Entries, Mode::Search)?;
    let query = format!(
        "SELECT entry.episode, entry.space, entry.path, min(entry.at), max(entry.at), count(*)
         FROM entry WHERE {}
         GROUP BY entry.path ORDER BY max(entry.at) DESC, entry.path",
        access.condition
    );
    let mut query = index.connection().prepare(&query).map_err(sql)?;
    let rows = query.query_map(params_from_iter(access.values), |row| {
        let messages: i64 = row.get(5)?;
        Ok(Conversation {
            id: row.get(0)?,
            space: row.get(1)?,
            path: row.get(2)?,
            first: Timestamp::from_unix(row.get(3)?),
            last: Timestamp::from_unix(row.get(4)?),
            messages: usize::try_from(messages).unwrap_or_default(),
        })
    });
    rows.map_err(sql)?
        .collect::<rusqlite::Result<_>>()
        .map_err(sql)
}

/// Every page with something visible on it, by title.
pub(crate) fn pages(index: &Index<'_>, home: &Locked<'_>, visit: &Visit) -> Result<Vec<Listed>> {
    let mut pages: BTreeMap<String, Listed> = BTreeMap::new();
    for fact in facts(index, home, visit, ("TRUE", None))? {
        let page = pages.entry(fact.path.clone()).or_insert(Listed {
            title: fact.about,
            space: fact.space,
            path: fact.path,
            facts: 0,
        });
        page.facts += 1;
    }
    let mut pages: Vec<_> = pages.into_values().collect();
    pages.sort_by(|a, b| (&a.title, &a.path).cmp(&(&b.title, &b.path)));
    Ok(pages)
}

/// What has this ID: a fact or relation, a message as `EPISODE#m_NUMBER`, a
/// whole conversation, or all that is known about a person or a page's title.
/// Nothing tells apart what is hidden from what does not exist.
pub(crate) fn show(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    id: &str,
) -> Result<(Vec<FactHit>, Vec<Hit>)> {
    if let Some((episode, number)) = id.split_once("#m_") {
        let number = number.parse().unwrap_or(-1);
        let one = "entry.episode = ? AND entry.number = ?";
        let values = vec![Value::Text(episode.to_owned()), Value::Integer(number)];
        return Ok((Vec::new(), entries(index, home, visit, one, values)?));
    }
    let named = vec![Value::Text(id.to_owned())];
    let said = entries(index, home, visit, "entry.episode = ?", named)?;
    if !said.is_empty() {
        return Ok((Vec::new(), said));
    }
    let is_it = "? IN (entry.name, entry.about, entry.title)";
    let facts = facts(index, home, visit, (is_it, Some(id)))?;
    Ok((facts, Vec::new()))
}

fn facts(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    (condition, value): (&str, Option<&str>),
) -> Result<Vec<FactHit>> {
    let value = value.map(|value| Value::Text(value.to_owned()));
    let wanted = (condition, value.into_iter().collect());
    let order = "entry.path, entry.line";
    index.select(home, visit, Mode::Search, "", wanted, order, usize::MAX)
}

fn entries(
    index: &Index<'_>,
    home: &Locked<'_>,
    visit: &Visit,
    condition: &str,
    mut values: Vec<Value>,
) -> Result<Vec<Hit>> {
    let access = access(home, visit, Table::Entries, Mode::Search)?;
    values.extend(access.values);
    let query = format!(
        "SELECT entry.space, entry.path, entry.line, entry.episode, entry.number
         FROM entry WHERE {condition} AND {} ORDER BY entry.path, entry.number",
        access.condition
    );
    index.read(home, &query, values)
}
