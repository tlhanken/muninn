//! A person says what a fact should have said.

use muninn_disk::git;
use muninn_format::{Fact, FactDate, Labels};
use muninn_store::{Error, Locked, NewEntry, Result, Space, Visit, end, save};
use muninn_transcript::{Entry, Timestamp};
use muninn_vocab::{Confidence, Flag, Keep, Level, Origin, Trust, Via};
use sha2::{Digest, Sha256};

use crate::confirm::own_spaces;
use crate::shelf::Shelf;

fn refuse<T>(code: &'static str, message: String) -> Result<T> {
    Err(Error::Refused(code, message))
}

/// Replaces a fact with better words and returns the ID of the new one. The
/// words are kept as something this person said, and the old fact goes to
/// History.
///
/// The new fact rests on the old evidence too. So it is as strict as the old
/// one, and hidden from everyone that one was hidden from.
pub fn correct(
    home: &Locked<'_>,
    id: &str,
    text: &str,
    by: &str,
    now: Timestamp,
) -> Result<String> {
    for space in own_spaces(home, by)? {
        let mut shelf = Shelf::open(&space)?;
        let Some(old) = shelf.find(id) else { continue };
        let is_old = old.labels().replaced_by.is_some();
        if is_old || old.labels().flag == Some(Flag::Suppressed) {
            return refuse("NotCurrent", format!("`{id}` was replaced or forgotten"));
        }
        let level = may_be_told(&space, old.labels())?;
        // Tried first, so that nothing is saved when it cannot be filed.
        let place = format!("{id}#new");
        file(&old, text, by, level, place, now)?;

        let place = say(home, &space, id, text, by, level, now)?;
        // What was said may lack a secret that was left out.
        let said = entry(&space, &place)?.text;
        let new = file(&old, &said, by, level, place, now)?;
        let name = new.id().to_owned();
        shelf.drop_summaries(id);
        shelf.replace(&old, &new)?;
        shelf.write()?;
        let message = format!("Correct {id}\n\nActor: {by}");
        git::commit(space.path(), &message, now.unix())?;
        return Ok(name);
    }
    refuse(
        "UnknownFact",
        format!("`{by}` has no fact `{id}` to correct"),
    )
}

/// How strict the old fact is, with what it rests on. Everyone in the space
/// will be able to read the new words, so all of them have to know the old
/// ones.
fn may_be_told(space: &Space, labels: &Labels) -> Result<Level> {
    let mut level = labels.level();
    for path in space.transcripts()? {
        let transcript = Space::transcript(&path)?;
        let episode = transcript.page.field("id").unwrap_or_default();
        let entries: Vec<&Entry> = transcript.entries.iter().map(|r| &r.entry).collect();
        let place = |entry: &Entry| format!("{episode}#m_{}", entry.number);
        let mut said = entries.iter().filter(|e| labels.ev.contains(&place(e)));
        let Some(strictest) = said.by_ref().map(|e| e.level).max() else {
            continue;
        };
        level = level.max(strictest);
        let start = entries.iter().map(|e| e.at).min();
        let since = |id: &String| space.readable_since(&[id.clone()].into());
        if let Some(late) = space.ids().iter().find(|id| since(id) > start) {
            let message = format!("`{late}` joined later and may not know this, but would read it");
            return refuse("JoinedLater", message);
        }
    }
    Ok(level)
}

/// Saves the words as a conversation of its own.
fn say(
    home: &Locked<'_>,
    space: &Space,
    id: &str,
    text: &str,
    by: &str,
    level: Level,
    now: Timestamp,
) -> Result<String> {
    let people = space.ids();
    // Saving looks for the space of exactly these people.
    let mut same = home.spaces()?.into_iter().filter(|s| s.ids() == people);
    if same.next().is_none_or(|found| found.name() != space.name()) {
        let message = "another space has the same members, so the words would go there".to_owned();
        return refuse("TwoSpaces", message);
    }
    let visit = Visit {
        session: format!("correct {id} {now}"),
        people,
        clearance: level,
    };
    let entry = NewEntry {
        by: by.to_owned(),
        text: text.to_owned(),
        origin: Some(Origin::Typed),
        level: Some(level),
        at: None,
        key: None,
    };
    let saved = save(home, &visit, vec![entry], now)?;
    end(home, &visit, now)?;
    let nothing = || Error::Refused("NotSaved", "the words were not saved".to_owned());
    saved.stored.into_iter().next().ok_or_else(nothing)
}

pub(crate) fn entry(space: &Space, place: &str) -> Result<Entry> {
    for path in space.transcripts()? {
        let transcript = Space::transcript(&path)?;
        let episode = transcript.page.field("id").unwrap_or_default();
        let is_it = |entry: &Entry| format!("{episode}#m_{}", entry.number) == place;
        let mut entries = transcript.entries.into_iter().map(|r| r.entry);
        if let Some(entry) = entries.find(is_it) {
            return Ok(entry);
        }
    }
    refuse("NotSaved", format!("`{place}` is not in {}", space.name()))
}

fn file(
    old: &Fact,
    text: &str,
    by: &str,
    level: Level,
    place: String,
    now: Timestamp,
) -> Result<Fact> {
    let unwritable = |why: String| Error::Refused("Unwritable", why);
    let learned = FactDate::parse(&now.date());
    let learned = learned.ok_or_else(|| unwritable("today has no date".to_owned()))?;
    let digest = Sha256::digest(format!("{place}|{}|{text}", old.id()).as_bytes());
    let digest: String = digest.iter().take(5).map(|b| format!("{b:02x}")).collect();
    let mut ev = vec![place];
    ev.extend(old.labels().ev.iter().cloned());
    let labels = Labels {
        since: None,
        until: None,
        learned,
        by: by.to_owned(),
        via: Via::Stated,
        conf: Confidence::Confirmed,
        written_level: Some(level),
        written_trust: Some(Trust::Trusted),
        ev,
        seen: None,
        replaced_by: None,
        // A person wrote these words, so they stay.
        keep: old.labels().keep.map(|_| Keep::Pinned),
        flag: None,
    };
    let fact = Fact::new(format!("f_{digest}"), text.trim(), labels);
    fact.map_err(|error| unwritable(error.to_string()))
}
