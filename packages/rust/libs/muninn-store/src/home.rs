//! The folder that holds everything.

use std::collections::BTreeSet;
use std::fs::{self, File};
use std::io::Write;
use std::path::{Path, PathBuf};

use muninn_format::{Timestamp, is_id};
use serde::{Deserialize, Serialize};

use crate::{Error, Result, Space, git};

const REGISTRY: &str = "registry";
const PEOPLE: &str = "registry/people.toml";
const SPACES: &str = "spaces";

/// A folder that holds everything Muninn knows.
#[derive(Clone, Debug)]
pub struct Home {
    root: PathBuf,
}

/// A home that no other program can change until this is dropped.
#[derive(Debug)]
pub struct Locked<'a> {
    home: &'a Home,
    _file: File,
}

impl std::ops::Deref for Locked<'_> {
    type Target = Home;

    fn deref(&self) -> &Home {
        self.home
    }
}

/// Someone who can take part in a conversation.
#[derive(Clone, Debug, Deserialize, Eq, PartialEq, Serialize)]
#[serde(deny_unknown_fields)]
pub struct Person {
    /// `p_` and a name for a person, `a_` and a name for an agent. It never
    /// changes.
    pub id: String,
    /// The name to show, which may change.
    pub name: String,
}

#[derive(Default, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Registry {
    #[serde(default)]
    person: Vec<Person>,
}

impl Home {
    /// Makes a new home in an empty or missing folder. Only its owner's
    /// account can open the folder.
    pub fn create(root: &Path, now: Timestamp) -> Result<Self> {
        fs::create_dir_all(root).map_err(Error::io(root))?;
        let mut entries = fs::read_dir(root).map_err(Error::io(root))?;
        if entries.next().is_some() {
            let message = format!("{} is not empty", root.display());
            return Err(Error::Refused("NotEmpty", message));
        }
        private(root)?;
        let home = Self {
            root: root.to_owned(),
        };
        for folder in [REGISTRY, SPACES] {
            let path = root.join(folder);
            fs::create_dir(&path).map_err(Error::io(&path))?;
        }
        write(&root.join(PEOPLE), b"")?;
        git::commit(&root.join(REGISTRY), "Start the registry", now)?;
        Ok(home)
    }

    /// Opens an existing home.
    pub fn open(root: &Path) -> Result<Self> {
        if !root.join(PEOPLE).is_file() {
            let message = format!("{} is not a Muninn home", root.display());
            return Err(Error::Refused("NotAHome", message));
        }
        Ok(Self {
            root: root.to_owned(),
        })
    }

    /// Waits until no other program is changing the home, then holds it.
    pub fn lock(&self) -> Result<Locked<'_>> {
        let path = self.root.join(".lock");
        let file = File::create(&path).map_err(Error::io(&path))?;
        file.lock().map_err(Error::io(&path))?;
        Ok(Locked {
            home: self,
            _file: file,
        })
    }

    /// The folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Everyone Muninn knows.
    pub fn people(&self) -> Result<Vec<Person>> {
        let path = self.root.join(PEOPLE);
        Ok(read_toml::<Registry>(&path)?.person)
    }

    /// Every space, by name.
    pub fn spaces(&self) -> Result<Vec<Space>> {
        let folder = self.root.join(SPACES);
        let mut spaces = Vec::new();
        for entry in fs::read_dir(&folder).map_err(Error::io(&folder))? {
            let path = entry.map_err(Error::io(&folder))?.path();
            if path.join(Space::FILE).is_file() {
                spaces.push(Space::open(&path)?);
            }
        }
        spaces.sort_by(|a, b| a.name().cmp(b.name()));
        Ok(spaces)
    }

    /// Every folder that is a Git repository.
    pub(crate) fn repositories(&self) -> Result<Vec<PathBuf>> {
        let spaces = self.spaces()?.into_iter();
        let mut folders: Vec<_> = spaces.map(|space| space.path().to_owned()).collect();
        folders.push(self.root.join(REGISTRY));
        Ok(folders)
    }
}

impl Locked<'_> {
    /// Registers a person or agent.
    pub fn add_person(&self, id: &str, name: &str, now: Timestamp) -> Result<()> {
        let valid = is_id(id) && !id.contains('+') && !id.contains(['/', '\\', ':', ',']);
        let named = id.strip_prefix("p_").or_else(|| id.strip_prefix("a_"));
        if !valid || named.is_none_or(str::is_empty) {
            let message = format!("`{id}` should be p_ or a_ and a short name");
            return Err(Error::Refused("InvalidId", message));
        }
        let mut person = self.people()?;
        if person.iter().any(|known| known.id == id) {
            let message = format!("`{id}` is already registered");
            return Err(Error::Refused("AlreadyKnown", message));
        }
        person.push(Person {
            id: id.to_owned(),
            name: name.to_owned(),
        });
        write_toml(&self.root.join(PEOPLE), &Registry { person })?;
        git::commit(&self.root.join(REGISTRY), &format!("Register {id}"), now)?;
        Ok(())
    }

    /// Makes a named space that is expected to last, such as a household.
    pub fn add_space(
        &self,
        name: &str,
        members: &BTreeSet<String>,
        now: Timestamp,
    ) -> Result<Space> {
        self.require_known(members)?;
        let valid = !name.is_empty()
            && !name.starts_with('.')
            && name
                .chars()
                .all(|c| c.is_alphanumeric() || "+-_.".contains(c));
        if !valid {
            let message = format!("`{name}` cannot be a folder name");
            return Err(Error::Refused("InvalidName", message));
        }
        Space::create(&self.root.join(SPACES).join(name), members, now)
    }

    /// The space whose members are exactly these people. It is made the first
    /// time they talk.
    pub(crate) fn space_for(&self, people: &BTreeSet<String>, now: Timestamp) -> Result<Space> {
        let found = self.spaces()?.into_iter().find(|s| s.ids() == *people);
        if let Some(space) = found {
            return Ok(space);
        }
        let name = people.iter().cloned().collect::<Vec<_>>().join("+");
        let name = if name.len() > 100 {
            format!("group-{}", crate::session::short_hash(&name))
        } else {
            name
        };
        self.add_space(&name, people, now)
    }

    /// Refuses anyone who is not in the registry.
    pub(crate) fn require_known(&self, people: &BTreeSet<String>) -> Result<()> {
        let known = self.people()?;
        match people.iter().find(|id| !known.iter().any(|p| p.id == **id)) {
            Some(id) => Err(Error::Refused(
                "UnknownPerson",
                format!("`{id}` is not registered"),
            )),
            None => Ok(()),
        }
    }
}

pub(crate) fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(Error::io(path))
}

/// Replaces a file in one step, so a crash leaves either the old or the new.
pub(crate) fn write(path: &Path, bytes: &[u8]) -> Result<()> {
    let new = path.with_extension("muninn-new");
    let result = File::create(&new).and_then(|mut file| {
        file.write_all(bytes)?;
        file.sync_all()?;
        fs::rename(&new, path)
    });
    result.map_err(Error::io(path))?;
    path.parent().map_or(Ok(()), sync_folder)
}

/// Makes sure that a new or renamed file is still there after a power cut.
pub(crate) fn sync_folder(folder: &Path) -> Result<()> {
    let sync = File::open(folder).and_then(|folder| folder.sync_all());
    sync.map_err(Error::io(folder))
}

pub(crate) fn read_toml<T: serde::de::DeserializeOwned>(path: &Path) -> Result<T> {
    toml::from_str(&read(path)?).map_err(|error| {
        let message = format!("{}: {}", path.display(), error.message());
        Error::Refused("Unreadable", message)
    })
}

pub(crate) fn write_toml(path: &Path, value: &impl Serialize) -> Result<()> {
    let text =
        toml::to_string(value).map_err(|error| Error::Refused("Unwritable", error.to_string()))?;
    write(path, text.as_bytes())
}

#[cfg(unix)]
pub(crate) fn private(folder: &Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    let owner_only = fs::Permissions::from_mode(0o700);
    fs::set_permissions(folder, owner_only).map_err(Error::io(folder))
}

#[cfg(not(unix))]
pub(crate) fn private(_: &Path) -> Result<()> {
    Ok(())
}

pub(crate) fn read_bytes(path: &Path) -> Result<Vec<u8>> {
    fs::read(path).map_err(Error::io(path))
}
