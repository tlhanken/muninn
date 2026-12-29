//! A person says that a fact is right.

use std::collections::BTreeSet;

use muninn_disk::git;
use muninn_store::{Error, Locked, Result};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Trust};

use crate::shelf::Shelf;

/// Marks facts and relations as confirmed. Only a member of their space can.
/// Returns how many there were.
pub fn confirm(home: &Locked<'_>, ids: &[String], by: &str, now: Timestamp) -> Result<usize> {
    let known = home.people()?.iter().any(|person| person.id == by);
    if !known || !by.starts_with("p_") {
        let message = "only a registered person can confirm a fact".to_owned();
        return Err(Error::Refused("NotAPerson", message));
    }
    let mut confirmed = 0;
    for space in home.spaces()? {
        // Someone who joined later may not know what they are confirming.
        let start = space.readable_since(&BTreeSet::from([by.to_owned()]));
        if start != Some(Timestamp::from_unix(0)) {
            continue;
        }
        let mut shelf = Shelf::open(&space)?;
        let mut here = 0;
        for id in ids {
            here += usize::from(shelf.relabel(id, |labels| {
                labels.written_trust = Some(Trust::Trusted);
                labels.conf = Confidence::Confirmed;
                labels.flag = None;
            })?);
        }
        if here > 0 {
            shelf.write()?;
            let message = format!("Confirm facts\n\nActor: {by}");
            git::commit(space.path(), &message, now.unix())?;
            confirmed += here;
        }
    }
    Ok(confirmed)
}
