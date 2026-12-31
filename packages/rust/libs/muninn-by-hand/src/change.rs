//! How a person changes their memory.

use muninn_store::{self as store, Error, Home, Locked, NewEntry, Result, Visit, end, save};
use muninn_transcript::Timestamp;
use serde_json::json;

use crate::told::Told;

/// Entries and facts have different IDs.
fn is_fact(id: &str) -> bool {
    ["f_", "r_", "g_"].iter().any(|start| id.starts_with(start))
}

/// Saves something as a conversation of its own.
pub fn remember(home: &Home, visit: &Visit, entry: NewEntry, now: Timestamp) -> Result<Told> {
    if entry.text.trim().is_empty() {
        let message = "there is nothing to remember".to_owned();
        return Err(Error::Refused("Empty", message));
    }
    let home = home.lock()?;
    let saved = save(&home, visit, vec![entry], now)?;
    end(&home, visit, now)?;
    let id = saved.stored.first().cloned().unwrap_or_default();
    let mut text = format!("saved {id}\n");
    if !saved.secrets.is_empty() {
        text += &format!("left out: {}\n", saved.secrets.join(", "));
    }
    let json = json!({"saved": saved.stored, "secrets removed": saved.secrets});
    Ok(Told::new(text, json))
}

/// Marks entries and facts as trusted, both at once if need be.
pub fn confirm(home: &Locked<'_>, ids: Vec<String>, by: &str, now: Timestamp) -> Result<Told> {
    let (reminders, ids): (Vec<_>, Vec<_>) = ids.into_iter().partition(|id| id.starts_with("rem_"));
    let (facts, entries): (Vec<_>, Vec<_>) = ids.into_iter().partition(|id| is_fact(id));
    let mut count = muninn_remind::confirm(home, &reminders, by, now)?;
    if !entries.is_empty() {
        count += store::confirm(home, &entries, by, now)?;
    }
    if !facts.is_empty() {
        count += muninn_catalog::confirm(home, &facts, by, now)?;
    }
    let text = format!("confirmed {count}\n");
    Ok(Told::new(text, json!({"confirmed": count})))
}

/// Replaces a fact with better words.
pub fn correct(home: &Locked<'_>, id: &str, text: &str, by: &str, now: Timestamp) -> Result<Told> {
    let new = muninn_catalog::correct(home, id, text, by, now)?;
    let text = format!(
        "{new} replaces {id}, which is in History now. {by} was taken at their word, not checked.\n"
    );
    Ok(Told::new(text, json!({"replaced": id, "by": new})))
}

/// Hides facts, and says what was kept.
pub fn forget(home: &Locked<'_>, ids: &[String], by: &str, now: Timestamp) -> Result<Told> {
    if let Some(id) = ids.iter().find(|id| !is_fact(id)) {
        let message =
            format!("`{id}` is not a fact. `muninn purge` takes out words that were said");
        return Err(Error::Refused("NotAFact", message));
    }
    let count = muninn_catalog::forget(home, ids, by, now)?;
    let missing = count < ids.len();
    let mut text = format!("forgot {count}\n");
    if count > 0 {
        text += "They are no longer found or offered. Their lines stay on the page, marked, and\n\
            `muninn confirm` brings them back. What was said stays in its conversation.\n";
    }
    if missing {
        text += &format!("{} not found\n", ids.len() - count);
    }
    Ok(Told::new(text, json!({"forgotten": count})).unless(missing))
}
