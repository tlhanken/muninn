//! A question for a person, as a plain page.

use std::fs;
use std::path::PathBuf;

use muninn_disk::file;
use muninn_format::Page;
use muninn_store::{Error, Locked, Result, Space};
use muninn_transcript::Timestamp;

/// What became of a proposal.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    /// It waits for a person.
    Open,
    /// The pages are one now.
    Accepted,
    /// They stay apart, and nobody is asked again.
    Refused,
}

/// Two pages that may be about the same thing.
#[derive(Clone, Debug)]
pub struct Proposal {
    /// Its ID.
    pub id: String,
    /// The space it is in.
    pub space: String,
    /// The file that stays, without `.md`.
    pub keep: String,
    /// The file that would become part of it.
    pub merge: String,
    /// The question.
    pub question: String,
    /// What became of it.
    pub state: State,
    pub(crate) path: PathBuf,
    text: String,
}

impl Proposal {
    pub(crate) fn write(
        space: &Space,
        id: &str,
        pages: [(&str, &str); 2],
        now: Timestamp,
    ) -> Result<()> {
        let [(keep, one), (merge, other)] = pages;
        let folder = space.path().join("proposals");
        fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
        let text = format!(
            "---\nid: {id}\nformat: 1\nmade: {now}\nkeep: \"{keep}\"\nmerge: \"{merge}\"\n---\n\n\
             # Is \"{other}\" the same as \"{one}\"?\n\nThe names are alike, and a model found \
             nothing on the two pages that tells them apart.\n\n## What happened\n\n"
        );
        file::write(&folder.join(format!("{id}.md")), text.as_bytes())
    }

    fn read(space: &Space, path: PathBuf) -> Result<Self> {
        let text = file::read(&path)?;
        let wrong = || Error::Refused("Unreadable", path.display().to_string());
        let page = Page::parse(&text).map_err(|_| wrong())?;
        let field = |name| page.field(name).ok_or_else(wrong);
        let state = |line: &str| match line.strip_prefix("- ")?.rsplit(' ').next()? {
            "accepted" => Some(State::Accepted),
            "refused" => Some(State::Refused),
            _ => None,
        };
        let question = text.lines().find_map(|line| line.strip_prefix("# "));
        Ok(Self {
            id: field("id")?,
            space: space.name().to_owned(),
            keep: field("keep")?,
            merge: field("merge")?,
            question: question.unwrap_or_default().to_owned(),
            state: text.lines().rev().find_map(state).unwrap_or(State::Open),
            path: path.clone(),
            text,
        })
    }

    pub(crate) fn add(&self, by: &str, word: &str, now: Timestamp) -> Result<()> {
        let text = format!("{}- {now} {by} {word}\n", self.text);
        file::write(&self.path, text.as_bytes())
    }
}

/// Every proposal in a space.
pub fn proposals_in(space: &Space) -> Result<Vec<Proposal>> {
    let folder = space.path().join("proposals");
    if !folder.is_dir() {
        return Ok(Vec::new());
    }
    let mut found = Vec::new();
    for file in fs::read_dir(&folder).map_err(Error::io(&folder))? {
        let path = file.map_err(Error::io(&folder))?.path();
        if path.extension().is_some_and(|e| e == "md") {
            found.push(Proposal::read(space, path)?);
        }
    }
    found.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(found)
}

/// Every proposal that this person may decide about.
pub fn proposals(home: &Locked<'_>, by: &str) -> Result<Vec<Proposal>> {
    let mut found = Vec::new();
    for space in muninn_catalog::own_spaces(home, by)? {
        found.extend(proposals_in(&space)?);
    }
    Ok(found)
}
