//! Finding skills, and putting away those that nobody uses.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use muninn_disk::{Error, Result, file, git};
use muninn_rank::content_words;
use muninn_store::{Locked, Recalled, Space, Visit, log_shown};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Trust};

use crate::log::{Event, Log};
use crate::page::Page;

const DAY: i64 = 24 * 60 * 60;
/// A skill that nobody used for this many days is offered last.
pub const STALE_AFTER: i64 = 14;
/// A skill that nobody used for this many days is put away.
pub const ARCHIVED_AFTER: i64 = 30;
/// How many words a skill must share with the task, where one in its name or
/// description counts twice.
const FITS: usize = 2;

/// A skill with everything that is known about it.
#[derive(Clone, Debug)]
pub struct Skill {
    /// The version in use.
    pub page: Page,
    /// The space it is in.
    pub space: Space,
    pub(crate) folder: PathBuf,
    pub(crate) log: Log,
    /// The file was changed without Muninn.
    pub(crate) edited: bool,
}

impl Skill {
    /// Reads the skill in a folder.
    pub(crate) fn read(space: &Space, name: &str) -> Result<Option<Self>> {
        let folder = folder(space, name);
        let path = folder.join("skill.md");
        if !path.is_file() {
            return Ok(None);
        }
        let text = file::read(&path)?;
        let page = Page::parse(name, &text)?;
        let kept = version_path(&folder, page.version);
        let edited = !kept.is_file() || file::read(&kept)? != text;
        Ok(Some(Self {
            log: Log::read(&folder)?,
            space: space.clone(),
            page,
            folder,
            edited,
        }))
    }

    /// Whether agents outside the sandbox may use it.
    pub fn trusted(&self) -> bool {
        self.by_person()
            || self.page.trust == Trust::Trusted
            || self.log.count(Event::Confirmed(self.page.version)) > 0
    }

    /// Whether a person wrote or changed what it says now.
    pub fn by_person(&self) -> bool {
        self.edited || self.page.by_person()
    }

    /// Whether it is out of use, because nobody used it or it was undone.
    pub fn put_away(&self) -> bool {
        self.log.put_away().is_some()
    }

    /// How often agents loaded it to follow it.
    pub fn uses(&self) -> usize {
        self.log.count(Event::Used)
    }

    /// How often work that followed it failed.
    pub fn failures(&self) -> usize {
        self.log.count(Event::Failed)
    }

    /// Whether it is kept, used or not. What a person wrote always is.
    pub fn kept(&self) -> bool {
        self.by_person() || self.log.count(Event::Kept) > 0
    }

    /// Whether nobody used it for a while.
    pub fn stale(&self, now: Timestamp) -> bool {
        !self.kept() && self.idle(now) >= STALE_AFTER
    }

    /// Whole days since it was used or changed.
    fn idle(&self, now: Timestamp) -> i64 {
        let last = self.log.last_active().max(self.page.at);
        last.map_or(0, |last| (now.unix() - last.unix()) / DAY)
    }

    /// Every version that ever was, oldest first.
    pub fn versions(&self) -> Result<Vec<Page>> {
        let mut pages = Vec::new();
        for number in numbers(&self.folder)? {
            let text = file::read(&version_path(&self.folder, number))?;
            pages.push(Page::parse(&self.page.name, &text)?);
        }
        Ok(pages)
    }
}

/// A skill, and whether it fits the task.
pub type Listed = (Skill, bool);

/// The skills that one conversation may see.
#[derive(Debug)]
pub struct Shelf<'a> {
    pub(crate) home: &'a Locked<'a>,
    pub(crate) visit: &'a Visit,
    side: Side,
}

/// Which side of Gate a skill is asked for from.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Side {
    /// A person looks, and sees everything.
    Person,
    /// An agent that no sandbox holds.
    Outside,
    /// An agent in a sandbox, behind Gate.
    Sandbox,
}

impl<'a> Shelf<'a> {
    /// What these people and this model may see.
    pub fn new(home: &'a Locked<'a>, visit: &'a Visit, side: Side) -> Self {
        Self { home, visit, side }
    }

    /// How far a skill is trusted that is written from here.
    pub(crate) fn trust(&self) -> Trust {
        if self.side == Side::Sandbox {
            Trust::Untrusted
        } else {
            Trust::Trusted
        }
    }

    /// An agent in a sandbox may not change what agents outside it use.
    pub(crate) fn may_change(&self, skill: &Skill) -> Result<()> {
        if self.side != Side::Sandbox || skill.by_person() || !skill.trusted() {
            return Ok(());
        }
        let message = format!(
            "agents outside the sandbox use skill `{}`, so it cannot be changed from inside. \
             Save yours under another name",
            skill.page.name
        );
        Err(Error::Refused("UsedOutside", message))
    }

    /// Every skill that may be seen, and the problems of those that cannot be
    /// read. What fits the task comes first, and then what was used last.
    pub fn list(&self, task: &str, now: Timestamp) -> Result<(Vec<Listed>, Vec<String>)> {
        let words = content_words(task);
        let mut found = Vec::new();
        let mut problems = Vec::new();
        let mut seen = BTreeSet::new();
        for (space, _) in self.spaces()? {
            for name in names(&space)? {
                match Skill::read(&space, &name) {
                    Ok(Some(skill)) if self.may_see(&skill) => {
                        if !skill.put_away() && seen.insert(name) {
                            found.push((score(&words, &skill.page), skill));
                        }
                    }
                    Ok(_) => {}
                    Err(error) => problems.push(error.to_string()),
                }
            }
        }
        let order = |(score, skill): &(usize, Skill)| {
            let last = skill.log.last_active().max(skill.page.at);
            let last = last.map_or(0, Timestamp::unix);
            (
                skill.stale(now),
                if *score >= FITS { *score } else { 0 },
                last,
            )
        };
        found.sort_by(|a, b| {
            let (a, b) = (order(a), order(b));
            // What fits is worth more than what is fresh.
            (b.1, a.0, b.2).cmp(&(a.1, b.0, a.2))
        });
        let found = found.into_iter().map(|(score, s)| (s, score >= FITS));
        Ok((found.collect(), problems))
    }

    /// The skill with this name, even when it was put away.
    pub fn find(&self, name: &str) -> Result<Skill> {
        let missing = || Error::Refused("UnknownSkill", format!("there is no skill `{name}`"));
        // A name decides which folder is opened, so it is checked first.
        if !is_name(name) {
            return Err(missing());
        }
        let mut away = None;
        for (space, _) in self.spaces()? {
            let skill = Skill::read(&space, name)?.filter(|skill| self.may_see(skill));
            match skill {
                Some(skill) if skill.put_away() => away = away.or(Some(skill)),
                Some(skill) => return Ok(skill),
                None => {}
            }
        }
        away.ok_or_else(missing)
    }

    /// Loads a skill for an agent. `using` counts it as used.
    pub fn open(&self, name: &str, using: bool, by: &str, now: Timestamp) -> Result<Skill> {
        let skill = self.in_use(name)?;
        self.shown([&skill], now)?;
        if using {
            Log::add(&skill.folder, Event::Used, by, now)?;
        }
        Ok(skill)
    }

    /// Remembers that the agent has seen these. What it writes from now on may
    /// repeat them, so it goes only to those who may know them too.
    pub(crate) fn shown<'s>(
        &self,
        skills: impl IntoIterator<Item = &'s Skill>,
        now: Timestamp,
    ) -> Result<()> {
        let shown = skills.into_iter().map(|skill| Recalled {
            space: skill.space.name().to_owned(),
            episode: format!("skill_{}", skill.page.name),
            number: skill.page.version,
            level: skill.page.level,
            trust: Trust::Untrusted,
        });
        log_shown(self.home, self.visit, &shown.collect::<Vec<_>>(), now)
    }

    /// Records how work with a skill went. A key that was used before for this
    /// skill changes nothing. Returns whether it was new.
    pub fn report(
        &self,
        name: &str,
        worked: bool,
        (by, key): (&str, Option<&str>),
        now: Timestamp,
    ) -> Result<bool> {
        let event = if worked { Event::Worked } else { Event::Failed };
        let folder = self.in_use(name)?.folder;
        let Some(key) = key else {
            return Log::add(&folder, event, by, now).map(|()| true);
        };
        check_key(key)?;
        if Log::reported(&folder, key)? {
            return Ok(false);
        }
        Log::add(&folder, event, &format!("{by} key:{key}"), now)?;
        Ok(true)
    }

    /// Keeps a skill, whether anyone uses it or not.
    pub fn keep(&self, name: &str, by: &str, now: Timestamp) -> Result<()> {
        self.person(by)?;
        let skill = self.in_use(name)?;
        Log::add(&skill.folder, Event::Kept, by, now)?;
        commit(&skill.space, &format!("Keep skill {name}"), by, now)
    }

    /// Lets agents outside the sandbox use the version in use now.
    pub fn confirm(&self, name: &str, version: u32, by: &str, now: Timestamp) -> Result<()> {
        self.person(by)?;
        let skill = self.in_use(name)?;
        if skill.page.version != version {
            let message = format!("version {} of `{name}` is in use", skill.page.version);
            return Err(Error::Refused("MovedOn", message));
        }
        Log::add(&skill.folder, Event::Confirmed(version), by, now)?;
        commit(&skill.space, &format!("Confirm skill {name}"), by, now)
    }

    /// Brings back a skill that was put away.
    pub fn restore(&self, name: &str, by: &str, now: Timestamp) -> Result<Skill> {
        self.person(by)?;
        let skill = self.find(name)?;
        if !skill.put_away() {
            let message = format!("skill `{name}` is in use already");
            return Err(Error::Refused("InUse", message));
        }
        Log::add(&skill.folder, Event::Restored, by, now)?;
        commit(&skill.space, &format!("Restore skill {name}"), by, now)?;
        Ok(skill)
    }

    pub(crate) fn in_use(&self, name: &str) -> Result<Skill> {
        let skill = self.find(name)?;
        let why = match skill.log.put_away() {
            None => return Ok(skill),
            Some(Event::Removed) => "was undone".to_owned(),
            Some(Event::Merged) => {
                let name = Log::part_of(&skill.folder)?.unwrap_or_default();
                format!("is part of skill `{name}` now. Use that one")
            }
            Some(_) => "was put away because nobody used it".to_owned(),
        };
        let message = format!("skill `{name}` {why}. A person can bring it back");
        Err(Error::Refused("PutAway", message))
    }

    pub(crate) fn person(&self, id: &str) -> Result<()> {
        if id.starts_with("p_") && self.visit.people.contains(id) {
            return Ok(());
        }
        let message = format!("`{id}` is not a person who is present");
        Err(Error::Refused("NotAPerson", message))
    }

    /// The spaces that everyone present may read, smallest first, because
    /// what few people share is the most particular.
    pub(crate) fn spaces(&self) -> Result<Vec<(Space, Timestamp)>> {
        let mut spaces = Vec::new();
        if self.visit.people.is_empty() {
            return Ok(spaces);
        }
        for space in self.home.spaces()? {
            if let Some(since) = space.readable_since(&self.visit.people) {
                spaces.push((space, since));
            }
        }
        spaces.sort_by_key(|(space, _)| space.members().len());
        Ok(spaces)
    }

    /// Whoever joined a space later may not see what was learned before.
    fn may_see(&self, skill: &Skill) -> bool {
        let since = skill.space.readable_since(&self.visit.people);
        let start = Timestamp::from_unix(0);
        let created = skill.page.created.unwrap_or(start);
        let used_here = self.side != Side::Outside || skill.trusted();
        used_here
            && skill.page.level <= self.visit.clearance
            && since.is_some_and(|since| created >= since)
    }
}

/// Puts away what agents made and nobody used for a month. Nothing is
/// deleted. Returns the space and name of each.
pub fn tidy(home: &Locked<'_>, now: Timestamp) -> Result<Vec<(String, String)>> {
    let mut archived = Vec::new();
    for space in home.spaces()? {
        for name in names(&space)? {
            // One damaged file must not stop the others.
            let Ok(Some(skill)) = Skill::read(&space, &name) else {
                continue;
            };
            if skill.kept() || skill.put_away() || skill.idle(now) < ARCHIVED_AFTER {
                continue;
            }
            Log::add(&skill.folder, Event::Archived, "muninn", now)?;
            commit(&space, &format!("Put away skill {name}"), "muninn", now)?;
            archived.push((space.name().to_owned(), name));
        }
    }
    Ok(archived)
}

fn score(words: &[String], page: &Page) -> usize {
    let near = content_words(&format!("{} {}", page.name, page.description));
    let far = content_words(&page.text);
    let hits = |all: &[String]| words.iter().filter(|w| all.contains(w)).count();
    2 * hits(&near) + hits(&far)
}

pub(crate) fn commit(space: &Space, message: &str, by: &str, now: Timestamp) -> Result<()> {
    let message = format!("{message}\n\nActor: {by}");
    git::commit(space.path(), &message, now.unix()).map(drop)
}

pub(crate) fn folder(space: &Space, name: &str) -> PathBuf {
    space.path().join("skills").join(name)
}

pub(crate) fn version_path(folder: &Path, number: u32) -> PathBuf {
    folder.join("versions").join(format!("{number}.md"))
}

/// The numbers of all versions, in order.
pub(crate) fn numbers(folder: &Path) -> Result<Vec<u32>> {
    let names = listed(&folder.join("versions"))?;
    let number = |name: &String| name.strip_suffix(".md")?.parse().ok();
    let mut numbers: Vec<_> = names.iter().filter_map(number).collect();
    numbers.sort_unstable();
    Ok(numbers)
}

pub(crate) fn names(space: &Space) -> Result<Vec<String>> {
    let mut names = listed(&space.path().join("skills"))?;
    names.retain(|name| is_name(name));
    names.sort();
    Ok(names)
}

/// A key stands in a header and in the log, so it is one plain word.
pub(crate) fn check_key(key: &str) -> Result<()> {
    let plain = |c: char| c.is_ascii_alphanumeric() || "-_.:/".contains(c);
    if key.is_empty() || key.len() > 200 || !key.chars().all(plain) {
        let message = "a key is up to 200 letters, digits and - _ . : /".to_owned();
        return Err(Error::Refused("InvalidKey", message));
    }
    Ok(())
}

fn is_name(name: &str) -> bool {
    let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    !name.is_empty() && name.chars().all(plain)
}

fn listed(folder: &Path) -> Result<Vec<String>> {
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    for entry in fs::read_dir(folder).map_err(Error::io(folder))? {
        let name = entry.map_err(Error::io(folder))?.file_name();
        names.extend(name.into_string());
    }
    Ok(names)
}

/// The level of what a model may read, written out for a refusal.
pub(crate) fn unreadable(level: Level) -> Error {
    let message = format!(
        "this would be {level}, because the conversation is, and the model may not read that. \
         Nothing was saved"
    );
    Error::Refused("AboveClearance", message)
}
