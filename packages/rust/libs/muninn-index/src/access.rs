//! The only place that decides which entries a conversation may see.

use muninn_store::{Home, Result, Visit};
use muninn_transcript::Timestamp;
use rusqlite::types::Value;

/// A condition on the `entry` table, with its values.
#[derive(Debug)]
pub(crate) struct Access {
    pub(crate) condition: String,
    pub(crate) values: Vec<Value>,
}

/// Everyone present must be a member of the space and have been one when the
/// entry was said, and the model must be allowed to read the entry's level.
pub(crate) fn access(home: &Home, visit: &Visit) -> Result<Access> {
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
    Ok(Access {
        condition: format!("entry.level <= ? AND ({spaces})"),
        values,
    })
}
