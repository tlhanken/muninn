//! A person says that a fact is right, or that it should be forgotten.

use std::collections::BTreeSet;

use muninn_disk::{git, kept};
use muninn_format::Labels;
use muninn_store::{Error, Locked, Result, Space};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Flag, Keep, Trust};

use crate::shelf::Shelf;

const FORGET: &str = "Forget facts";

/// Marks facts and relations as confirmed. Only a member of their space can.
/// Returns how many there were.
pub fn confirm(home: &Locked<'_>, ids: &[String], by: &str, now: Timestamp) -> Result<usize> {
    relabel(home, ids, by, now, "Confirm facts", |labels| {
        labels.written_trust = Some(Trust::Trusted);
        labels.conf = Confidence::Confirmed;
        labels.flag = None;
    })
}

/// Marks facts and relations as suppressed, so that they are neither found nor
/// offered. The line stays on its page, which is what keeps the same fact from
/// being filed again. Confirming it brings it back. Returns how many there
/// were.
pub fn forget(home: &Locked<'_>, ids: &[String], by: &str, now: Timestamp) -> Result<usize> {
    let count = relabel(home, ids, by, now, FORGET, |labels| {
        labels.flag = Some(Flag::Suppressed);
    })?;
    // They may repeat what should be forgotten.
    kept::drop_all(home.root())?;
    Ok(count)
}

/// Pins facts, so that every conversation starts with them, or takes them off
/// that list. A pinned fact is confirmed too. Returns how many there were.
pub fn pin(home: &Locked<'_>, ids: &[String], on: bool, by: &str, now: Timestamp) -> Result<usize> {
    relabel(home, ids, by, now, "Pin facts", |labels| {
        if on {
            labels.written_trust = Some(Trust::Trusted);
            labels.conf = Confidence::Confirmed;
            labels.flag = None;
        }
        labels.keep = on.then_some(Keep::Pinned);
    })
}

/// The spaces that someone may change: those they have been in from the start.
/// Someone who joined later may not know what they are deciding about.
pub fn own_spaces(home: &Locked<'_>, by: &str) -> Result<Vec<Space>> {
    let known = home.people()?.iter().any(|person| person.id == by);
    if !known || !by.starts_with("p_") {
        let message = "only a registered person can decide about a fact".to_owned();
        return Err(Error::Refused("NotAPerson", message));
    }
    let by = BTreeSet::from([by.to_owned()]);
    let start = Some(Timestamp::from_unix(0));
    let mut spaces = home.spaces()?;
    spaces.retain(|space| space.readable_since(&by) == start);
    Ok(spaces)
}

fn relabel(
    home: &Locked<'_>,
    ids: &[String],
    by: &str,
    now: Timestamp,
    what: &str,
    change: impl Fn(&mut Labels),
) -> Result<usize> {
    let mut changed = 0;
    for space in own_spaces(home, by)? {
        let mut shelf = Shelf::open(&space)?;
        let mut here = 0;
        for id in ids {
            if what == FORGET {
                shelf.drop_summaries(id);
                shelf.restore_replaced(id);
            }
            here += usize::from(shelf.relabel(id, &change)?);
        }
        if here > 0 {
            shelf.write()?;
            let message = format!("{what}\n\nActor: {by}");
            git::commit(space.path(), &message, now.unix())?;
            changed += here;
        }
    }
    Ok(changed)
}
