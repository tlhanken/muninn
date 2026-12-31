//! Facts that every conversation starts with, kept as soon as they are said.

use muninn_disk::git;
use muninn_format::{Fact, FactDate, Labels};
use muninn_skill::is_outside;
use muninn_store::{
    Error, Locked, NewEntry, Result, Said, Space, Standing, Visit, end, one_line, save, standing,
};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Keep, Origin, PageType, Trust, Via};
use sha2::{Digest, Sha256};

use crate::correct::entry;
use crate::extract::Name;
use crate::shelf::Shelf;

/// How many letters a kept fact may have.
pub const LONGEST: usize = 200;

/// A fact that was kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kept {
    /// Its ID.
    pub id: String,
    /// An untrusted one waits until a person confirms it.
    pub trust: Trust,
}

fn refuse<T>(code: &'static str, message: &str) -> Result<T> {
    Err(Error::Refused(code, message.to_owned()))
}

/// Keeps what a person typed in this conversation, for an agent that noticed
/// it. The text has to be whole sentences of theirs, because it will stand in
/// front of every conversation and an agent may have been misled.
pub fn keep(
    home: &Locked<'_>,
    visit: &Visit,
    text: &str,
    replaces: Option<&str>,
    agent: &str,
    now: Timestamp,
) -> Result<Kept> {
    let text = checked(text)?;
    let standing = standing(home, visit)?;
    let said = evidence(&standing, &text)?;
    file(home, said, &text, (Keep::Listed, replaces, agent), now)
}

/// Keeps what a person writes down by hand, for everyone present. It is
/// pinned.
pub fn write_down(
    home: &Locked<'_>,
    visit: &Visit,
    text: &str,
    by: &str,
    now: Timestamp,
) -> Result<Kept> {
    let entry = NewEntry {
        by: by.to_owned(),
        text: checked(text)?,
        origin: Some(Origin::Typed),
        level: None,
        at: None,
        key: None,
    };
    let stored = save(home, visit, vec![entry], now)?.stored;
    let said = standing(home, visit)?.said;
    let said = said.iter().find(|said| stored.contains(&said.id));
    let Some(said) = said else {
        return refuse("NotSaved", "the words were not saved");
    };
    end(home, visit, now)?;
    // What was saved may lack a secret that was left out.
    file(home, said, &said.entry.text, (Keep::Pinned, None, by), now)
}

fn checked(text: &str) -> Result<String> {
    let text = one_line(text);
    let odd = text.chars().any(char::is_control);
    if sentences(&text).is_empty() || text.chars().count() > LONGEST || odd {
        return refuse("InvalidFact", "a kept fact is one line of 1 to 200 letters");
    }
    Ok(text)
}

/// The last message in which a person said this. What a tool or a paste said
/// before is not theirs.
fn evidence<'a>(standing: &'a Standing, text: &str) -> Result<&'a Said> {
    let wanted = sentences(text);
    let theirs = |said: &&Said| {
        let origin = [Origin::Typed, Origin::Imported].contains(&said.entry.origin);
        origin && said.entry.by.starts_with("p_") && says(&said.entry.text, &wanted)
    };
    let Some(said) = standing.said.iter().rev().find(theirs) else {
        let message = "only whole sentences that a person typed in this conversation can be kept. \
                       A person can keep other words with `muninn keep`";
        return refuse("NoEvidence", message);
    };
    if is_outside(standing, text) {
        return refuse("OnlyOutsideText", "these words came from a tool or a paste");
    }
    Ok(said)
}

/// Whether a message has these sentences, one after the other. With quotation
/// marks in it, somebody else's words cannot be told apart, so then only the
/// whole message counts.
fn says(message: &str, wanted: &[String]) -> bool {
    let said = sentences(message);
    if message.contains([
        '"', '\u{201c}', '\u{201d}', '\u{201e}', '\u{ab}', '\u{bb}', '`', '>',
    ]) {
        return said == wanted;
    }
    said.windows(wanted.len()).any(|here| here == wanted)
}

/// Sentences without case and end marks. A new line ends none, because it may
/// go on with a list.
fn sentences(text: &str) -> Vec<String> {
    let mut found = vec![String::new()];
    for word in text.split_whitespace() {
        if let Some(last) = found.last_mut() {
            last.push(' ');
            last.push_str(word);
        }
        if word.ends_with(['.', '!', '?']) {
            found.push(String::new());
        }
    }
    let bare = |s: String| {
        let s = s.trim_end_matches(['.', '!', '?']);
        s.trim().to_lowercase()
    };
    let found = found.into_iter().map(bare);
    found
        .filter(|s| s.chars().any(char::is_alphanumeric))
        .collect()
}

fn file(
    home: &Locked<'_>,
    said: &Said,
    text: &str,
    (keep, replaces, actor): (Keep, Option<&str>, &str),
    now: Timestamp,
) -> Result<Kept> {
    let here = |space: &Space| entry(space, &said.id).is_ok();
    let Some(space) = home.spaces()?.into_iter().find(here) else {
        return refuse("NotSaved", "the message is gone");
    };
    let mut people = home.people()?.into_iter();
    let Some(person) = people.find(|person| person.id == said.entry.by) else {
        return refuse("NotAPerson", "nobody by that ID is registered");
    };
    let who = Name {
        text: person.name,
        kind: PageType::Person,
        id: Some(person.id),
    };
    let fact = line(said, text, keep, now)?;
    let trust = fact.labels().trust();
    let mut shelf = Shelf::open(&space)?;
    let id = shelf.keep(&who, fact, replaces)?;
    shelf.write()?;
    let message = format!("Keep {id}\n\nActor: {actor}");
    git::commit(space.path(), &message, now.unix())?;
    Ok(Kept { id, trust })
}

fn line(said: &Said, text: &str, keep: Keep, now: Timestamp) -> Result<Fact> {
    let Some(learned) = FactDate::parse(&now.date()) else {
        return refuse("Unwritable", "today has no date");
    };
    let trust = said.entry.trust;
    let (via, conf) = match (keep, trust) {
        (Keep::Pinned, Trust::Trusted) => (Via::Stated, Confidence::Confirmed),
        (_, Trust::Trusted) => (Via::Stated, Confidence::High),
        _ => (Via::Reported, Confidence::Medium),
    };
    let digest = Sha256::digest(format!("keep|{}|{text}", said.id).as_bytes());
    let digest: String = digest.iter().take(5).map(|b| format!("{b:02x}")).collect();
    let labels = Labels {
        since: None,
        until: None,
        learned,
        by: said.entry.by.clone(),
        via,
        conf,
        written_level: Some(said.entry.level),
        written_trust: Some(trust),
        ev: vec![said.id.clone()],
        seen: None,
        replaced_by: None,
        keep: Some(keep),
        flag: None,
    };
    let fact = Fact::new(format!("f_{digest}"), text, labels);
    fact.map_err(|error| Error::Refused("Unwritable", error.to_string()))
}
