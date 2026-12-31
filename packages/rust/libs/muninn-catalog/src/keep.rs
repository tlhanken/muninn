//! Facts that every conversation starts with, kept as soon as they are said.

use muninn_disk::git;
use muninn_format::{Fact, FactDate, Labels};
use muninn_store::{
    Error, Locked, NewEntry, Result, Said, Space, Standing, Visit, end, one_line, save, standing,
};
use muninn_transcript::Timestamp;
use muninn_vocab::{Confidence, Keep, Origin, PageType, Trust, Via};
use sha2::{Digest, Sha256};

use crate::correct::entry;
use crate::extract::{Name, plain};
use crate::sentence::find;
use crate::shelf::Shelf;

/// How many letters a kept fact may have.
pub const LONGEST: usize = 200;

/// A fact that was kept.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Kept {
    /// Its ID.
    pub id: String,
    /// The words of the person.
    pub text: String,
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
    let (said, text) = evidence(&standing, &text)?;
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
    if plain(&text).is_empty() || text.chars().count() > LONGEST || odd {
        return refuse("InvalidFact", "a kept fact is one line of 1 to 200 letters");
    }
    Ok(text)
}

/// The last message in which a person said this, and the words as they typed
/// them. What a tool or a paste said before is not theirs.
fn evidence<'a>(standing: &'a Standing, text: &str) -> Result<(&'a Said, String)> {
    let theirs = |said: &'a Said| {
        let found = find(&said.entry.text, text).filter(|_| is_persons(said));
        found.map(|words| (said, words))
    };
    let Some((said, words)) = standing.said.iter().rev().find_map(theirs) else {
        let message = "only whole sentences that a person typed in this conversation can be kept. \
                       A person can keep other words with `muninn keep`";
        return refuse("NoEvidence", message);
    };
    if words.contains(['?', '\u{ff1f}', '\u{37e}', '\u{61f}']) {
        return refuse("Question", "a question says nothing that could be kept");
    }
    if from_outside(standing, &words) {
        return refuse("OnlyOutsideText", "these words came from a tool or a paste");
    }
    Ok((said, checked(&words)?))
}

fn is_persons(said: &Said) -> bool {
    let origin = [Origin::Typed, Origin::Imported].contains(&said.entry.origin);
    origin && said.entry.by.starts_with("p_")
}

/// Whether a tool or a paste brought these words in before the person used
/// them. Only letters and digits count, so that no other spelling gets past.
/// Two episodes do not say which of two messages in one second came first, so
/// then it counts as before.
fn from_outside(standing: &Standing, words: &str) -> bool {
    let words = plain(words);
    let holds = |said: &&Said| plain(&said.entry.text).contains(&words);
    let anyones = |said: &&Said| {
        let origin = [Origin::Tool, Origin::Pasted].contains(&said.entry.origin);
        origin && said.entry.trust == Trust::Untrusted
    };
    if standing.shown.iter().filter(anyones).any(|s| holds(&s)) {
        return true;
    }
    let mut said = standing.said.iter();
    let first = said.position(|s| is_persons(s) && holds(&s));
    let first = first.and_then(|index| Some((index, standing.said.get(index)?)));
    let episode = |said: &Said| said.id.split_once('#').map(|(id, _)| id.to_owned());
    let mut said = standing.said.iter().enumerate();
    said.any(|(index, s)| {
        let tied = |f: &Said| s.entry.at == f.entry.at && episode(s) != episode(f);
        let before = first.is_none_or(|(place, f)| index < place || tied(f));
        before && anyones(&s) && holds(&s)
    })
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
    let mut shelf = Shelf::open(&space)?;
    let kept = shelf.keep(&who, fact, replaces)?;
    shelf.write()?;
    let message = format!("Keep {}\n\nActor: {actor}", kept.id());
    git::commit(space.path(), &message, now.unix())?;
    Ok(Kept {
        id: kept.id().to_owned(),
        text: kept.statement().to_owned(),
        trust: kept.labels().trust(),
    })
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
