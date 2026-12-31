//! Saves what is said, in the space of exactly the people who heard it.

use std::collections::BTreeSet;
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

use muninn_disk::file::{sync_folder, write};
use muninn_disk::git;
use muninn_format::is_id;
use muninn_transcript::{Entry, Timestamp, Transcript};
use muninn_vocab::{Level, Origin, Trust};

use crate::session::{Past, new_episode, short_hash};
use crate::{Error, Locked, Result, Space, Visit};
use muninn_disk::secret::scrub;

/// A break longer than this many seconds starts a new episode.
pub const EPISODE_GAP: i64 = 2 * 60 * 60;

/// A person who types this much at once has probably pasted it.
const LONG: usize = 1000;

/// A message as a client sends it.
#[derive(Clone, Debug)]
pub struct NewEntry {
    /// Who said it. They must be present, unless it was imported.
    pub by: String,
    /// The words.
    pub text: String,
    /// How it arrived. `None` when a person sent it and the client cannot
    /// tell typing from pasting.
    pub origin: Option<Origin>,
    /// Which models may read it. `None` means private.
    pub level: Option<Level>,
    /// When it was said, if not now.
    pub at: Option<Timestamp>,
    /// The client's own ID for it.
    pub key: Option<String>,
}

/// What became of the messages.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Saved {
    /// The entries that were stored, as `EPISODE#m_NUMBER`.
    pub stored: Vec<String>,
    /// How many were stored already.
    pub duplicates: usize,
    /// The kinds of secret that were left out.
    pub secrets: Vec<&'static str>,
}

/// Saves messages in the order given. When this returns, they are on disk.
pub fn save(home: &Locked<'_>, visit: &Visit, new: Vec<NewEntry>, now: Timestamp) -> Result<Saved> {
    save_as(home, visit, new, false, now)
}

/// Saves messages like [`save`], when nobody vouches for who said what. An
/// agent may have written any of them, so all of them may repeat what it was
/// shown.
pub fn save_claimed(
    home: &Locked<'_>,
    visit: &Visit,
    new: Vec<NewEntry>,
    now: Timestamp,
) -> Result<Saved> {
    save_as(home, visit, new, true, now)
}

fn save_as(
    home: &Locked<'_>,
    visit: &Visit,
    new: Vec<NewEntry>,
    claimed: bool,
    now: Timestamp,
) -> Result<Saved> {
    visit.validate(home)?;
    for entry in &new {
        check_speaker(visit, entry)?;
    }
    let past = Past::read(home, visit)?;
    let mut writer = Writer {
        home,
        visit,
        now,
        level: past.level(),
        audience: past.audience(home, &visit.people)?,
        claimed,
        past,
        saved: Saved::default(),
    };
    writer.close_departed()?;
    let mut keys = BTreeSet::new();
    let mut batches: Vec<(BTreeSet<String>, Vec<Entry>)> = Vec::new();
    for entry in new {
        let repeated = entry
            .key
            .as_ref()
            .is_some_and(|key| !keys.insert(key.clone()) || writer.past.has(key));
        if repeated {
            writer.saved.duplicates += 1;
            continue;
        }
        let (audience, entry) = writer.prepare(entry);
        match batches.last_mut().filter(|(people, _)| *people == audience) {
            Some((_, entries)) => entries.push(entry),
            None => batches.push((audience, vec![entry])),
        }
    }
    for (audience, entries) in batches {
        writer.append(&audience, entries)?;
    }
    Ok(writer.saved)
}

/// Ends a conversation: closes its episodes and commits them.
pub fn end(home: &Locked<'_>, visit: &Visit, now: Timestamp) -> Result<usize> {
    visit.validate(home)?;
    let past = Past::read(home, visit)?;
    let mut closed = 0;
    for episode in past.episodes {
        if episode.transcript.closed.is_none() {
            close(&episode.space, &episode.path, &episode.transcript, now)?;
            closed += 1;
        }
    }
    Ok(closed)
}

/// Closes every episode that has been quiet for a long time, for programs
/// that stopped without saying goodbye.
pub fn settle(home: &Locked<'_>, now: Timestamp) -> Result<usize> {
    let mut closed = 0;
    for space in home.spaces()? {
        for path in space.transcripts()? {
            let transcript = Space::transcript(&path)?;
            if transcript.closed.is_none() && is_quiet(&transcript, now) {
                close(&space, &path, &transcript, now)?;
                closed += 1;
            }
        }
    }
    Ok(closed)
}

/// Marks entries as trusted because a person has read and confirmed them.
/// An ID is `EPISODE#m_NUMBER`, or just `EPISODE` for all of it.
pub fn confirm(home: &Locked<'_>, ids: &[String], by: &str, now: Timestamp) -> Result<usize> {
    home.require_known(&BTreeSet::from([by.to_owned()]))?;
    if !by.starts_with("p_") {
        let message = "only a person can confirm an entry".to_owned();
        return Err(Error::Refused("NotAPerson", message));
    }
    let mut confirmed = 0;
    for space in home.spaces()?.iter().filter(|s| s.ids().contains(by)) {
        let before = confirmed;
        for path in space.transcripts()? {
            let transcript = Space::transcript(&path)?;
            let episode = transcript.page.field("id").unwrap_or_default();
            let wanted = |entry: &Entry| {
                let id = format!("{episode}#m_{}", entry.number);
                entry.trust == Trust::Untrusted && ids.iter().any(|i| *i == id || *i == episode)
            };
            let entries = transcript.entries.iter();
            let count = entries.filter(|r| r.intact && wanted(&r.entry)).count();
            if count > 0 {
                let text = transcript.rewrite(|entry| {
                    wanted(entry).then(|| Entry {
                        trust: Trust::Trusted,
                        confirmed: Some(by.to_owned()),
                        ..entry.clone()
                    })
                });
                write(&path, text.as_bytes())?;
                confirmed += count;
            }
        }
        if confirmed > before {
            git::commit(
                space.path(),
                &format!("Confirm entries\n\nActor: {by}"),
                now.unix(),
            )?;
        }
    }
    Ok(confirmed)
}

/// Only those present can speak, and only a person can type or paste.
fn check_speaker(visit: &Visit, entry: &NewEntry) -> Result<()> {
    let imported = entry.origin == Some(Origin::Imported);
    let refuse = |code, message| Err(Error::Refused(code, message));
    if !imported && !visit.people.contains(&entry.by) {
        return refuse("NotPresent", format!("`{}` is not present", entry.by));
    }
    let types = matches!(entry.origin, Some(Origin::Typed | Origin::Pasted));
    if types && !entry.by.starts_with("p_") {
        return refuse("NotAPerson", format!("`{}` cannot type or paste", entry.by));
    }
    if entry.origin == Some(Origin::Agent) && !entry.by.starts_with("a_") {
        return refuse("NotAnAgent", format!("`{}` is not an agent", entry.by));
    }
    let ids = [Some(&entry.by), entry.key.as_ref()];
    match ids.into_iter().flatten().find(|id| !is_id(id)) {
        Some(id) => refuse("InvalidId", format!("`{id}` cannot be an ID")),
        None => Ok(()),
    }
}

fn is_quiet(transcript: &Transcript, now: Timestamp) -> bool {
    let last = transcript.entries.last().map(|r| r.entry.at);
    last.is_none_or(|last| now.unix() - last.unix() > EPISODE_GAP)
}

fn close(space: &Space, path: &Path, transcript: &Transcript, now: Timestamp) -> Result<()> {
    let footer = Transcript::footer(now, transcript.entries.len());
    append(path, &footer)?;
    let id = transcript.page.field("id").unwrap_or_default();
    let message = format!("Close {id}\n\nOp: episode\nSpace: {}", space.name());
    git::commit(space.path(), &message, now.unix()).map(drop)
}

/// Adds text to a file and waits until it is on disk.
fn append(path: &Path, text: &str) -> Result<()> {
    let is_new = !path.exists();
    let torn = !is_new && !muninn_disk::file::read_bytes(path)?.ends_with(b"\n");
    let file = OpenOptions::new().create(true).append(true).open(path);
    let written = file.and_then(|mut file| {
        // A crash can cut the last line short. What follows needs its own line.
        let start = if torn { "\n" } else { "" };
        file.write_all(format!("{start}{text}").as_bytes())?;
        file.sync_all()
    });
    written.map_err(Error::io(path))?;
    if is_new {
        let mut folders = path.ancestors().skip(1).take(5);
        folders.try_for_each(sync_folder)?;
    }
    Ok(())
}

struct Writer<'a> {
    home: &'a Locked<'a>,
    visit: &'a Visit,
    now: Timestamp,
    past: Past,
    /// The strictest level said or shown so far.
    level: Option<Level>,
    /// Those present who may know everything the agent has been shown.
    audience: BTreeSet<String>,
    /// Nobody vouches for who said what.
    claimed: bool,
    saved: Saved,
}

impl Writer<'_> {
    /// Closes episodes with someone who is no longer present.
    fn close_departed(&mut self) -> Result<()> {
        for episode in &mut self.past.episodes {
            let people: BTreeSet<_> = episode.transcript.people().into_iter().collect();
            if episode.transcript.closed.is_none() && !people.is_subset(&self.visit.people) {
                close(&episode.space, &episode.path, &episode.transcript, self.now)?;
                episode.transcript.closed = Some((self.now, 0));
            }
        }
        Ok(())
    }

    /// Decides who may know an entry, which models may read it and whether it
    /// is trusted.
    fn prepare(&mut self, new: NewEntry) -> (BTreeSet<String>, Entry) {
        let agent = new.by.starts_with("a_");
        let origin = new
            .origin
            .unwrap_or(match (agent, new.text.chars().count()) {
                (true, _) => Origin::Agent,
                (false, length) if length > LONG => Origin::Pasted,
                (false, _) => Origin::Typed,
            });
        let own = new.level.unwrap_or(Level::Private);
        let (audience, level) = if self.claimed || (agent && origin != Origin::Imported) {
            // Whatever an agent writes may repeat anything it has seen.
            let mut audience = self.audience.clone();
            if agent {
                audience.insert(new.by.clone());
            }
            (audience, self.level.map_or(own, |seen| seen.max(own)))
        } else {
            (self.visit.people.clone(), own)
        };
        self.level = self.level.max(Some(level));
        let (text, secrets) = scrub(&new.text);
        self.saved.secrets.extend(secrets);
        let entry = Entry {
            number: 0,
            by: new.by,
            at: new.at.unwrap_or(self.now),
            origin,
            level,
            trust: origin.trust(),
            key: new.key,
            confirmed: None,
            text,
        };
        (audience, entry)
    }

    /// Writes entries to the open episode of these people, or a new one.
    fn append(&mut self, people: &BTreeSet<String>, entries: Vec<Entry>) -> Result<()> {
        let space = self.home.space_for(people, self.now)?;
        let first = entries.first().map_or(self.now, |entry| entry.at);
        let mut count = 0;
        let mut open: Option<(PathBuf, Transcript)> = None;
        for episode in &mut self.past.episodes {
            if episode.space.name() != space.name() {
                continue;
            }
            count += 1;
            if episode.transcript.closed.is_some() {
                continue;
            }
            if is_quiet(&episode.transcript, first) {
                close(&episode.space, &episode.path, &episode.transcript, self.now)?;
                episode.transcript.closed = Some((self.now, 0));
            } else {
                open = Some((episode.path.clone(), episode.transcript.clone()));
            }
        }
        let (path, mut text, id, mut number) = match open {
            Some((path, transcript)) => {
                let numbers = transcript.entries.iter().map(|r| r.entry.number);
                let last = numbers.max().unwrap_or(0);
                let id = transcript.page.field("id").unwrap_or_default();
                (path, String::new(), id, last)
            }
            None => {
                let date = first.date();
                let path = new_episode(&space, self.visit, &date, count + 1)?;
                let place = format!("{}/{}.{count}", space.name(), self.visit.session);
                let id = format!("ep_{}_{}", date.replace('-', ""), short_hash(&place));
                let ids: Vec<_> = people.iter().cloned().collect();
                let header = Transcript::header(&id, &self.visit.slug(), &ids, first);
                (path, header, id, 0)
            }
        };
        let mut stored = Vec::new();
        for mut entry in entries {
            number += 1;
            entry.number = number;
            text += &entry.to_string();
            stored.push(format!("{id}#m_{number}"));
        }
        append(&path, &text)?;
        self.saved.stored.extend(stored);
        // Later batches in this call must find the episode.
        let transcript = Space::transcript(&path)?;
        self.past.episodes.retain(|episode| episode.path != path);
        self.past.episodes.push(crate::session::Episode {
            space,
            path,
            transcript,
        });
        Ok(())
    }
}
