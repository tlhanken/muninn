//! The only place that decides which entries a conversation may see.

use muninn_store::{Home, Result, Visit};
use muninn_transcript::Timestamp;
use muninn_vocab::Trust;
use rusqlite::types::Value;

use crate::Mode;

/// What a condition is for.
#[derive(Clone, Copy, Debug)]
pub enum Table {
    /// Things that were said.
    Entries,
    /// What is known. The table has to be called `entry` in the query.
    Facts,
}

/// A condition on the `entry` table, with its values.
#[derive(Debug)]
pub struct Access {
    /// SQL, with a question mark for each value.
    pub condition: String,
    /// The values, in order.
    pub values: Vec<Value>,
    /// The names of the spaces that may be read, at least in part.
    pub(crate) spaces: Vec<String>,
}

/// Everyone present must be a member of the space and have been one when the
/// entry was said, and the model must be allowed to read the entry's level.
/// What is offered automatically is also trusted, and not from the
/// conversation that is going on.
pub fn access(home: &Home, visit: &Visit, table: Table, mode: Mode) -> Result<Access> {
    let mut readable: Vec<(String, Timestamp)> = Vec::new();
    // Nobody present means nobody to show anything to.
    if !visit.people.is_empty() {
        for space in home.spaces()? {
            if let Some(since) = space.readable_since(&visit.people) {
                readable.push((space.name().to_owned(), since));
            }
        }
    }
    let mut values = vec![Value::Integer(visit.clearance as i64)];
    let names = readable.iter().map(|(name, _)| name.clone()).collect();
    let mut spaces = Vec::new();
    for (name, since) in readable {
        spaces.push("(entry.space = ? AND entry.at >= ?)");
        values.push(Value::Text(name));
        values.push(Value::Integer(since.unix()));
    }
    // With no readable space this is `FALSE`, so nothing is found.
    let spaces = if spaces.is_empty() {
        "FALSE".to_owned()
    } else {
        spaces.join(" OR ")
    };
    let mut condition = format!("entry.level <= ? AND ({spaces})");
    if mode == Mode::Automatic {
        condition.push_str(match table {
            Table::Entries => " AND entry.trust = ? AND entry.session <> ?",
            Table::Facts => {
                // What a summary rests on is offered already.
                " AND entry.name NOT GLOB 'g_*' AND entry.trust = ? AND NOT EXISTS (
                   SELECT 1 FROM evidence JOIN entry AS said ON said.id = evidence.entry
                   WHERE evidence.fact = entry.id AND said.session = ?)"
            }
        });
        values.push(Value::Integer(Trust::Trusted as i64));
        values.push(Value::Text(visit.slug()));
    }
    Ok(Access {
        condition,
        values,
        spaces: names,
    })
}
