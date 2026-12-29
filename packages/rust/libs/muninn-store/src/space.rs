//! What one exact set of people may know.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use muninn_disk::file::{private, read, read_toml, sync_folder, write_toml};
use muninn_disk::git;
use muninn_format::Page;
use muninn_transcript::{Timestamp, Transcript};
use serde::{Deserialize, Serialize};

use crate::{Error, Locked, Result};

/// A folder and the people who may know what is in it.
#[derive(Clone, Debug)]
pub struct Space {
    path: PathBuf,
    name: String,
    members: Vec<Member>,
}

/// Someone who may read a space.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    /// The person or agent.
    pub id: String,
    /// They may read only what was said from this moment on.
    pub since: String,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Settings {
    member: Vec<Member>,
}

impl Space {
    pub(crate) const FILE: &str = "space.toml";

    pub(crate) fn open(path: &Path) -> Result<Self> {
        let settings: Settings = read_toml(&path.join(Self::FILE))?;
        let bad = |member: &&Member| Timestamp::parse(&member.since).is_none();
        if let Some(member) = settings.member.iter().find(bad) {
            let message = format!("{}: {} has no valid `since`", path.display(), member.id);
            return Err(Error::Refused("Unreadable", message));
        }
        let name = path.file_name().unwrap_or_default().to_string_lossy();
        Ok(Self {
            path: path.to_owned(),
            name: name.into_owned(),
            members: settings.member,
        })
    }

    pub(crate) fn create(path: &Path, ids: &BTreeSet<String>, now: Timestamp) -> Result<Self> {
        if path.exists() {
            let message = format!("{} already exists", path.display());
            return Err(Error::Refused("AlreadyExists", message));
        }
        // The first members may read everything, including older entries that
        // arrive late or are imported.
        let start = Timestamp::from_unix(0).to_string();
        let member = |id: &String| Member {
            id: id.clone(),
            since: start.clone(),
        };
        let member = ids.iter().map(member).collect();
        fs::create_dir(path).map_err(Error::io(path))?;
        private(path)?;
        write_toml(&path.join(Self::FILE), &Settings { member })?;
        git::commit(path, "Start the space", now.unix())?;
        path.parent().map_or(Ok(()), sync_folder)?;
        Self::open(path)
    }

    /// The name, which is also the folder's name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The folder.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Everyone who may read it.
    pub fn members(&self) -> &[Member] {
        &self.members
    }

    /// The IDs of everyone who may read it.
    pub fn ids(&self) -> BTreeSet<String> {
        self.members.iter().map(|m| m.id.clone()).collect()
    }

    /// The moment from which all of these people may read the space, or
    /// `None` when one of them may not read it at all.
    pub fn readable_since(&self, people: &BTreeSet<String>) -> Option<Timestamp> {
        let since = |id: &String| {
            let member = self.members.iter().find(|m| m.id == *id)?;
            Timestamp::parse(&member.since)
        };
        let since: Option<Vec<_>> = people.iter().map(since).collect();
        since?.into_iter().max()
    }

    /// Every transcript in the space.
    pub fn transcripts(&self) -> Result<Vec<PathBuf>> {
        let mut found = Vec::new();
        let episodes = self.path.join("episodes");
        if episodes.is_dir() {
            find(&episodes, &mut found)?;
        }
        found.sort();
        Ok(found)
    }

    /// The folder of the pages about people and things.
    pub fn pages_folder(&self) -> PathBuf {
        self.path.join("pages")
    }

    /// Every page about a person or thing, by file name without `.md`.
    pub fn pages(&self) -> Result<Vec<(String, Page)>> {
        let folder = self.pages_folder();
        let mut pages = Vec::new();
        if !folder.is_dir() {
            return Ok(pages);
        }
        for file in fs::read_dir(&folder).map_err(Error::io(&folder))? {
            let path = file.map_err(Error::io(&folder))?.path();
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let Some(name) = name.strip_suffix(".md").filter(|n| !n.starts_with('.')) else {
                continue;
            };
            let page = Page::parse(&read(&path)?).map_err(|error| {
                let message = format!("{}: {error}", path.display());
                Error::Refused("Unreadable", message)
            })?;
            pages.push((name.to_owned(), page));
        }
        pages.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(pages)
    }

    /// Reads one transcript.
    pub fn transcript(path: &Path) -> Result<Transcript> {
        Transcript::parse(&read(path)?).map_err(|error| {
            let message = format!("{}: {error}", path.display());
            Error::Refused("Unreadable", message)
        })
    }
}

impl Locked<'_> {
    /// Lets someone read a space from now on, but nothing said before.
    pub fn join(&self, space: &str, id: &str, now: Timestamp) -> Result<Space> {
        self.require_known(&BTreeSet::from([id.to_owned()]))?;
        let mut space = self.space(space)?;
        if space.ids().contains(id) {
            let message = format!("`{id}` is already in {}", space.name);
            return Err(Error::Refused("AlreadyKnown", message));
        }
        space.members.push(Member {
            id: id.to_owned(),
            since: now.to_string(),
        });
        let member = space.members.clone();
        write_toml(&space.path.join(Space::FILE), &Settings { member })?;
        git::commit(&space.path, &format!("Add {id}"), now.unix())?;
        Ok(space)
    }

    /// The space with this name.
    pub(crate) fn space(&self, name: &str) -> Result<Space> {
        let found = self.spaces()?.into_iter().find(|s| s.name == name);
        found.ok_or_else(|| Error::Refused("UnknownSpace", format!("there is no space `{name}`")))
    }
}

fn find(folder: &Path, found: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder).map_err(Error::io(folder))? {
        let entry = entry.map_err(Error::io(folder))?;
        let kind = entry.file_type().map_err(Error::io(folder))?;
        if kind.is_dir() {
            find(&entry.path(), found)?;
        } else if kind.is_file() && entry.file_name() == "transcript.md" {
            found.push(entry.path());
        }
    }
    Ok(())
}
