//! Reminders that come up at the right time or topic.
//!
//! Each is a file in `intentions/` of the space of the people who may know
//! it. The end of the file says when it was shown and whether it is done.

mod note;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use muninn_disk::{Error, Result, file, git};
use muninn_rank::plain;
use muninn_store::{
    Locked, NewEntry, Recalled, Space, Visit, log_shown, one_line, save, scrub, standing,
};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin, Trust};
use sha2::{Digest, Sha256};

pub use note::{Event, Note};

const DAY: i64 = 86_400;
/// The most that come up at once.
const MOST: usize = 3;
/// How many conversations a reminder comes up in before it stops.
const CONVERSATIONS: usize = 3;
/// How many days a reminder comes up after its time.
const LATE: i64 = 30;
/// How many days a reminder waits for its topic.
const WAIT: i64 = 180;

/// What to be reminded of, and when.
#[derive(Clone, Debug, Default)]
pub struct Wish {
    /// What to do.
    pub text: String,
    /// The moment from which it comes up.
    pub due: Option<Timestamp>,
    /// Names or topics that bring it up.
    pub about: Vec<String>,
}

/// A reminder and where it is.
#[derive(Clone, Debug)]
pub struct Reminder {
    /// What the file says.
    pub note: Note,
    /// The space it is in.
    pub space: Space,
    path: PathBuf,
}

/// A reminder that came up.
#[derive(Clone, Debug)]
pub struct Due {
    /// The reminder.
    pub reminder: Reminder,
    /// Why now, in a few words.
    pub why: String,
}

/// Saves a reminder that a person typed, for everyone who is present.
pub fn remind(
    home: &Locked<'_>,
    visit: &Visit,
    wish: Wish,
    by: &str,
    now: Timestamp,
) -> Result<Note> {
    check(&wish)?;
    let entry = NewEntry {
        by: by.to_owned(),
        text: wish.text.clone(),
        origin: Some(Origin::Typed),
        level: None,
        at: None,
        key: None,
    };
    let stored = save(home, visit, vec![entry], now)?.stored;
    // Asking again after it is done is a new reminder, so this message counts
    // and not the first with these words.
    let said = standing(home, visit)?.said;
    let said = said.into_iter().find(|said| stored.contains(&said.id));
    let said = said.ok_or_else(|| refusal("NoEvidence", "the reminder was not saved"))?;
    muninn_store::end(home, visit, now)?;
    let space = home.space_for(&visit.people, now)?;
    let source = (said.id.as_str(), said.entry.by.as_str(), said.entry.trust);
    write(&space, wish, source, said.entry.level, now)
}

/// Saves a reminder that an agent noticed. It is as trusted as the message
/// that asks for it when it says the same in the same words. Otherwise it is
/// the agent's, and waits until a person confirms it.
pub fn notice(
    home: &Locked<'_>,
    visit: &Visit,
    wish: Wish,
    (agent, because): (&str, &str),
    now: Timestamp,
) -> Result<Note> {
    check(&wish)?;
    let mut standing = standing(home, visit)?;
    let said = standing.first(because).cloned();
    let said = said.ok_or_else(|| refusal("NoEvidence", "nobody said that here"))?;
    // Whatever an agent writes may repeat anything it has seen.
    standing.audience.insert(agent.to_owned());
    let level = standing.level.unwrap_or(Level::Private);
    if level > visit.clearance {
        let message = "the conversation is stricter than what the model may read, so the \
                       reminder could never come up. Nothing was saved";
        return Err(refusal("AboveClearance", message));
    }
    let space = home.space_for(&standing.audience, now)?;
    let source = if repeats(&said.entry.text, &wish.text) {
        (said.id.as_str(), said.entry.by.as_str(), said.entry.trust)
    } else {
        (said.id.as_str(), agent, Trust::Untrusted)
    };
    write(&space, wish, source, level.max(said.entry.level), now)
}

/// Every reminder these people and this model may see, soonest first. Damaged
/// files are left out.
pub fn list(home: &Locked<'_>, visit: &Visit) -> Result<Vec<Reminder>> {
    let mut found = Vec::new();
    if visit.people.is_empty() {
        return Ok(found);
    }
    for space in home.spaces()? {
        let Some(since) = space.readable_since(&visit.people) else {
            continue;
        };
        for reminder in read(&space)? {
            let note = &reminder.note;
            if note.level <= visit.clearance && note.created >= since {
                found.push(reminder);
            }
        }
    }
    found.sort_by_key(|r| (r.note.due.is_none(), r.note.due, r.note.created));
    Ok(found)
}

/// What comes up now, and records that it did. A reminder comes up once in a
/// conversation, and in three conversations at most.
pub fn come_up(home: &Locked<'_>, visit: &Visit, said: &str, now: Timestamp) -> Result<Vec<Due>> {
    let talk = visit.slug();
    let mut due = Vec::new();
    for reminder in list(home, visit)? {
        let note = &reminder.note;
        let talks: BTreeSet<_> = note.shown().collect();
        let tired = talks.len() >= CONVERSATIONS || talks.contains(talk.as_str());
        if note.trust == Trust::Untrusted || note.over() || late(note, now) || tired {
            continue;
        }
        if let Some(why) = reason(note, said, now) {
            due.push(Due { reminder, why });
        }
        if due.len() == MOST {
            break;
        }
    }
    let shown: Vec<_> = due.iter().map(|due| recalled(&due.reminder)).collect();
    if !shown.is_empty() {
        log_shown(home, visit, &shown, now)?;
    }
    for due in &due {
        Event::Shown(talk.clone()).add(&due.reminder.path, now)?;
    }
    Ok(due)
}

/// Marks a reminder as done.
pub fn finish(
    home: &Locked<'_>,
    visit: &Visit,
    id: &str,
    by: &str,
    now: Timestamp,
) -> Result<Note> {
    let all = list(home, visit)?.into_iter();
    let found = all.filter(|r| !r.note.over()).find(|r| r.note.id == id);
    let missing = || refusal("UnknownReminder", &format!("no reminder `{id}` is open"));
    let reminder = found.ok_or_else(missing)?;
    Event::Done(by.to_owned()).add(&reminder.path, now)?;
    commit(&reminder.space, &format!("Finish {id}"), by, now)?;
    Ok(reminder.note)
}

/// Lets reminders that an agent noticed come up by themselves. Returns how
/// many there were.
pub fn confirm(home: &Locked<'_>, ids: &[String], by: &str, now: Timestamp) -> Result<usize> {
    let mut count = 0;
    let own = BTreeSet::from([by.to_owned()]);
    for space in &home.spaces()? {
        let Some(since) = space.readable_since(&own) else {
            continue;
        };
        for reminder in read(space)? {
            // Whoever joined later has not seen what was saved before.
            let seen = reminder.note.created >= since;
            let waits = seen && reminder.note.trust == Trust::Untrusted;
            if by.starts_with("p_") && waits && ids.contains(&reminder.note.id) {
                let text = file::read(&reminder.path)?;
                let text = text.replacen("\ntrust: no\n", "\ntrust: yes\n", 1);
                file::write(&reminder.path, text.as_bytes())?;
                commit(space, &format!("Confirm {}", reminder.note.id), by, now)?;
                count += 1;
            }
        }
    }
    Ok(count)
}

fn read(space: &Space) -> Result<Vec<Reminder>> {
    let folder = space.path().join("intentions");
    let mut found = Vec::new();
    if !folder.is_dir() {
        return Ok(found);
    }
    for entry in fs::read_dir(&folder).map_err(Error::io(&folder))? {
        let path = entry.map_err(Error::io(&folder))?.path();
        if path.extension().is_some_and(|e| e == "md")
            && let Some(note) = Note::parse(&file::read(&path)?)
        {
            found.push(Reminder {
                note,
                space: space.clone(),
                path,
            });
        }
    }
    Ok(found)
}

/// Whether a message holds these words next to each other, in any case.
fn repeats(message: &str, words: &str) -> bool {
    let small = |text: &str| one_line(text).to_lowercase();
    let words = small(words);
    let words = words.trim_matches(|c: char| !c.is_alphanumeric());
    !words.is_empty() && small(message).contains(words)
}

/// Writes a reminder that rests on a message, given with who is asking and how
/// far they are trusted. One that is there already is left as it is, so a
/// second try neither opens it again nor changes what a person confirmed.
fn write(
    space: &Space,
    wish: Wish,
    (from, by, trust): (&str, &str, Trust),
    level: Level,
    now: Timestamp,
) -> Result<Note> {
    let folder = space.path().join("intentions");
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    let text = scrub(&one_line(&wish.text)).0;
    let due = wish.due.map(|due| due.to_string()).unwrap_or_default();
    let note = Note {
        id: format!(
            "rem_{}",
            number(&[from, &text, &due, &wish.about.join(",")])
        ),
        text,
        by: by.to_owned(),
        created: now,
        due: wish.due,
        about: wish.about,
        level,
        trust,
        from: from.to_owned(),
        log: Vec::new(),
    };
    let path = folder.join(format!("{}.md", note.id));
    if path.exists() {
        let old = Note::parse(&file::read(&path)?);
        return old.ok_or_else(|| refusal("Unreadable", "this reminder's file is damaged"));
    }
    file::write(&path, note.to_string().as_bytes())?;
    commit(space, &format!("Remember {}", note.id), &note.by, now)?;
    Ok(note)
}

fn check(wish: &Wish) -> Result<()> {
    let empty = |text: &String| {
        plain(text).is_empty() || text.contains(|c: char| c.is_control() || "\",\\".contains(c))
    };
    if wish.text.trim().is_empty() || wish.text.chars().count() > 300 {
        let message = "a reminder has 1 to 300 characters";
        return Err(refusal("InvalidReminder", message));
    }
    if wish.about.len() > 10 || wish.about.iter().any(empty) {
        let message = "a reminder has at most 10 topics, without commas or quotes";
        return Err(refusal("InvalidReminder", message));
    }
    if wish.due.is_none() && wish.about.is_empty() {
        let message = "a reminder needs a time or a topic to come up";
        return Err(refusal("InvalidReminder", message));
    }
    Ok(())
}

/// A number that differs between reminders, and does not tell how many others
/// there are. It is long enough that nobody finds two with the same.
fn number(parts: &[&str]) -> String {
    let digest = Sha256::digest(parts.join("\n"));
    digest.iter().take(16).map(|b| format!("{b:02x}")).collect()
}

fn late(note: &Note, now: Timestamp) -> bool {
    let due = |due: Timestamp| (due.max(note.created), LATE);
    let (from, days) = note.due.map_or((note.created, WAIT), due);
    now.unix() - from.unix() > days * DAY
}

/// Why a reminder comes up now. With a time and a topic it waits for both.
fn reason(note: &Note, said: &str, now: Timestamp) -> Option<String> {
    if note.due.is_some_and(|due| due > now) {
        return None;
    }
    let said = format!(" {} ", plain(said));
    let topic = note
        .about
        .iter()
        .find(|topic| said.contains(&format!(" {} ", plain(topic))));
    match (note.due, topic) {
        (_, Some(topic)) => Some(format!("{topic} came up")),
        (Some(due), None) if note.about.is_empty() => Some(format!("due {due}")),
        _ => None,
    }
}

fn recalled(reminder: &Reminder) -> Recalled {
    let note = &reminder.note;
    let number = note.id.strip_prefix("rem_");
    let number = number.and_then(|n| u32::from_str_radix(n.get(..8)?, 16).ok());
    Recalled {
        space: reminder.space.name().to_owned(),
        episode: "reminder".to_owned(),
        number: number.unwrap_or_default(),
        level: note.level,
        trust: note.trust,
    }
}

fn commit(space: &Space, message: &str, by: &str, now: Timestamp) -> Result<()> {
    let message = format!("{message}\n\nActor: {by}");
    git::commit(space.path(), &message, now.unix()).map(drop)
}

fn refusal(code: &'static str, message: &str) -> Error {
    Error::Refused(code, message.to_owned())
}
