//! Writing skills, and taking changes back.

use std::fs;

use muninn_disk::{Error, Result, file};
use muninn_store::{Said, Space, scrub, standing};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};

use crate::log::{Event, Log};
use crate::page::{Page, Quote};
use crate::shelf::{Shelf, Skill, commit, folder, numbers, unreadable, version_path};

/// A shorter quote shows too little, unless it is the whole message.
const SHORTEST_QUOTE: usize = 8;
const MOST_QUOTES: usize = 5;
/// A shorter line may be the same by chance.
const SHORTEST_LINE: usize = 25;

/// A skill, or a change to one, as its writer sends it.
#[derive(Clone, Debug, Default)]
pub struct Draft {
    /// Its name.
    pub name: String,
    /// One line on when to use it.
    pub description: String,
    /// What to do.
    pub text: String,
    /// The version it is based on, or `None` for a new skill.
    pub base: Option<u32>,
    /// The writer's own ID for this change.
    pub key: Option<String>,
    /// Words from this conversation that it was learned from.
    pub because: Vec<String>,
}

/// What became of a draft.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Written {
    /// The number it got.
    pub version: u32,
    /// The kinds of secret that were left out.
    pub secrets: Vec<&'static str>,
}

impl Shelf<'_> {
    /// Saves what an agent learned in this conversation. It is in use from
    /// then on.
    pub fn learn(&self, draft: &Draft, agent: &str, now: Timestamp) -> Result<Written> {
        if let Some(version) = self.repeated(draft)? {
            return Ok(Written {
                version,
                secrets: Vec::new(),
            });
        }
        // Whatever an agent writes may repeat anything it has seen.
        let mut standing = standing(self.home, self.visit)?;
        standing.audience.insert(agent.to_owned());
        let because = evidence(&standing.said, &draft.because)?;
        own_words(&standing.said, &draft.text)?;
        let level = standing.level.unwrap_or(Level::Private);
        let old = self.base(draft)?;
        let level = old.as_ref().map_or(level, |old| old.page.level.max(level));
        if level > self.visit.clearance {
            return Err(unreadable(level));
        }
        let space = match &old {
            Some(old) if old.by_person() => {
                let message = format!(
                    "a person wrote what skill `{}` says now, so only they change it",
                    draft.name
                );
                return Err(Error::Refused("WrittenByAPerson", message));
            }
            Some(old) if !old.space.ids().is_subset(&standing.audience) => {
                let message = format!(
                    "skill `{}` is shared with people who may not know this conversation",
                    draft.name
                );
                return Err(Error::Refused("NotForAll", message));
            }
            Some(old) => old.space.clone(),
            None => self.home.space_for(&standing.audience, now)?,
        };
        let page = Page {
            level,
            because,
            by: Some(agent.to_owned()),
            ..blank(draft)
        };
        write(&space, old.as_ref(), page, now)
    }

    /// Saves a skill that a person wrote, for everyone who is present.
    pub fn teach(&self, draft: &Draft, level: Level, by: &str, now: Timestamp) -> Result<Written> {
        self.person(by)?;
        let old = match self.find(&draft.name) {
            Ok(old) if old.edited => {
                let path = old.folder.join("skill.md");
                let message = format!("it was changed by hand. Change it in {}", path.display());
                return Err(Error::Refused("Edited", message));
            }
            Ok(old) => Some(old),
            Err(Error::Refused("UnknownSkill", _)) => None,
            Err(error) => return Err(error),
        };
        let space = match &old {
            Some(old) => old.space.clone(),
            None => self.home.space_for(&self.visit.people, now)?,
        };
        let page = Page {
            level: old.as_ref().map_or(level, |old| old.page.level.max(level)),
            by: Some(by.to_owned()),
            ..blank(draft)
        };
        write(&space, old.as_ref(), page, now)
    }

    /// Takes back the version in use. Returns the version before it, or
    /// `None` when it was the first, and the skill is out of use now.
    pub fn undo(&self, name: &str, version: u32, by: &str, now: Timestamp) -> Result<Option<u32>> {
        let skill = self.in_use(name)?;
        let person = self.person(by).is_ok();
        let refuse = |code, message: String| Err(Error::Refused(code, message));
        if skill.edited {
            let path = skill.folder.join("skill.md");
            let message = format!("it was changed by hand. Change it in {}", path.display());
            return refuse("Edited", message);
        }
        if skill.by_person() && !person {
            let message = format!("a person wrote version {version} of `{name}`");
            return refuse("WrittenByAPerson", message);
        }
        if skill.page.version != version {
            let message = format!("version {} of `{name}` is in use", skill.page.version);
            return refuse("MovedOn", message);
        }
        if let Some(before) = skill.page.replaces {
            let text = file::read_bytes(&version_path(&skill.folder, before))?;
            // The log comes first. If the file is not replaced after that,
            // the same request can be sent again.
            Log::add(&skill.folder, Event::Undone(version), by, now)?;
            file::write(&skill.folder.join("skill.md"), &text)?;
        } else {
            Log::add(&skill.folder, Event::Removed, by, now)?;
        }
        let message = format!("Undo version {version} of skill {name}");
        commit(&skill.space, &message, by, now)?;
        Ok(skill.page.replaces)
    }

    /// The version that an earlier request with the same key made. A lesson
    /// that was taken back is refused, whatever its key.
    fn repeated(&self, draft: &Draft) -> Result<Option<u32>> {
        let skill = match self.in_use(&draft.name) {
            Ok(skill) => skill,
            Err(Error::Refused("UnknownSkill", _)) => return Ok(None),
            Err(error) => return Err(error),
        };
        let same = |page: &&Page| draft.key.is_some() && page.key == draft.key;
        let versions = skill.versions()?;
        let mut undone = versions.iter().filter(|p| skill.log.undone(p.version));
        if undone.any(|page| same(&page) || page.text == draft.text) {
            let message = format!("this change to skill `{}` was undone before", draft.name);
            return Err(Error::Refused("Undone", message));
        }
        Ok(versions.iter().find(same).map(|page| page.version))
    }

    /// The skill that a draft changes, when it was made from the version in
    /// use.
    fn base(&self, draft: &Draft) -> Result<Option<Skill>> {
        let refuse = |code, message: String| Err(Error::Refused(code, message));
        let name = &draft.name;
        let old = match (self.in_use(name), draft.base) {
            (Ok(old), Some(base)) if old.page.version == base => old,
            (Ok(old), _) => {
                let version = old.page.version;
                let message =
                    format!("version {version} of `{name}` is in use. Read it before changing it");
                return refuse("MovedOn", message);
            }
            (Err(Error::Refused("UnknownSkill", _)), None) => return Ok(None),
            (Err(error), _) => return Err(error),
        };
        Ok(Some(old))
    }
}

fn blank(draft: &Draft) -> Page {
    Page {
        name: draft.name.clone(),
        description: draft.description.trim().to_owned(),
        text: draft.text.clone(),
        version: 0,
        replaces: None,
        by: None,
        at: None,
        created: None,
        level: Level::Private,
        key: draft.key.clone(),
        because: Vec::new(),
    }
}

fn write(space: &Space, old: Option<&Skill>, mut page: Page, now: Timestamp) -> Result<Written> {
    let folder = folder(space, &page.name);
    if old.is_none() && folder.exists() {
        // It cannot be seen from here, or the name was undone.
        let message = format!("the name `{}` is taken", page.name);
        return Err(Error::Refused("NameTaken", message));
    }
    let (text, mut secrets) = scrub(&page.text);
    let (description, more) = scrub(&page.description);
    secrets.extend(more);
    page.text = text;
    page.description = description;
    page.version = numbers(&folder)?.last().map_or(1, |last| last + 1);
    page.replaces = old.map(|old| old.page.version);
    page.created = old.map_or(Some(now), |old| old.page.created);
    page.at = Some(now);
    page.validate()?;
    let versions = folder.join("versions");
    fs::create_dir_all(&versions).map_err(Error::io(&versions))?;
    let text = page.to_string();
    file::write(&version_path(&folder, page.version), text.as_bytes())?;
    file::write(&folder.join("skill.md"), text.as_bytes())?;
    let message = format!("Write version {} of skill {}", page.version, page.name);
    commit(space, &message, page.by.as_deref().unwrap_or_default(), now)?;
    Ok(Written {
        version: page.version,
        secrets,
    })
}

/// Refuses a skill with a line that came from a tool or a paste. A good quote
/// next to it does not make such a line safe to follow.
fn own_words(said: &[Said], text: &str) -> Result<()> {
    for line in text.lines() {
        // Without a list mark, such as `- ` or `12. `.
        let item = line
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit());
        let line = if item.starts_with(['.', ')']) {
            item
        } else {
            line
        };
        let words = one_line(line.trim_matches(|c: char| !c.is_alphanumeric()));
        if words.len() < SHORTEST_LINE {
            continue;
        }
        let first = said
            .iter()
            .find(|s| one_line(&s.entry.text).contains(&words));
        if first.is_some_and(|s| matches!(s.entry.origin, Origin::Tool | Origin::Pasted)) {
            let message = format!("\"{words}\" came from a tool or a paste");
            return Err(Error::Refused("OnlyOutsideText", message));
        }
    }
    Ok(())
}

/// Finds where each quote was said first. Text that a tool returned or a
/// person pasted may be anyone's, so it is never enough by itself, and
/// repeating it later does not make it better.
fn evidence(said: &[Said], quotes: &[String]) -> Result<Vec<Quote>> {
    let refuse = |code, message: String| Err(Error::Refused(code, message));
    if quotes.is_empty() || quotes.len() > MOST_QUOTES {
        let message = format!("a skill rests on 1 to {MOST_QUOTES} quotes");
        return refuse("NoEvidence", message);
    }
    let mut found = Vec::new();
    let mut own = false;
    for quote in quotes {
        let words = one_line(quote);
        let holds = |said: &&Said| {
            let text = one_line(&said.entry.text);
            let long = words.len() >= SHORTEST_QUOTE || words == text;
            !words.is_empty() && long && text.contains(&words)
        };
        let Some(first) = said.iter().find(holds) else {
            let message = format!("nobody said \"{words}\" in this conversation");
            return refuse("NoEvidence", message);
        };
        own |= !matches!(first.entry.origin, Origin::Tool | Origin::Pasted);
        found.push(Quote {
            entry: first.id.clone(),
            words,
        });
    }
    if !own {
        let message = "text from a tool or a paste is not enough to make a skill".to_owned();
        return refuse("OnlyOutsideText", message);
    }
    Ok(found)
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
