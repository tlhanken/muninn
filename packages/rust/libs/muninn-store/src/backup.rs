//! Copies of a home, and proof that they can be used.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use muninn_disk::file::{private, read, sync_folder, write};
use muninn_disk::{git, kept};
use muninn_transcript::Timestamp;

use crate::{Error, Home, Locked, Result, Space, save};

/// The list of backups, so that a purge can reach them.
const LIST: &str = "backups.txt";
/// Marks a folder that a backup may replace.
const MARK: &str = "muninn-backup.txt";

/// The result of comparing a copy with the original.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Drill {
    /// How many entries are the same.
    pub same: usize,
    /// Entries that are missing from the copy or differ there.
    pub missing: Vec<String>,
}

/// Copies the home to a folder, replacing an earlier backup there, and then
/// opens the copy and compares every entry.
pub fn backup(home: &Locked<'_>, target: &Path, now: Timestamp) -> Result<Drill> {
    save::settle(home, now)?;
    let target = std::path::absolute(target).map_err(Error::io(target))?;
    let root = std::path::absolute(home.root()).map_err(Error::io(home.root()))?;
    if target.starts_with(&root) || root.starts_with(&target) {
        let message = "a backup must be outside the home".to_owned();
        return Err(Error::Refused("InsideHome", message));
    }
    if target.exists() && !target.join(MARK).is_file() {
        let message = format!("{} is not a Muninn backup", target.display());
        return Err(Error::Refused("NotABackup", message));
    }
    remember(home, &target)?;
    for folder in home.repositories()? {
        // An old history may hold what was purged.
        git::settle(&folder)?;
    }
    let new = beside(&target, "new");
    remove(&new)?;
    copy(home.root(), &new)?;
    write(&new.join(MARK), format!("Copied {now}\n").as_bytes())?;
    let drill = compare(home, &Home::open(&new)?)?;
    if drill.missing.is_empty() {
        // The earlier backup goes only after the new one has been checked.
        let old = beside(&target, "old");
        remove(&old)?;
        if target.exists() {
            fs::rename(&target, &old).map_err(Error::io(&target))?;
        }
        fs::rename(&new, &target).map_err(Error::io(&target))?;
        remove(&old)?;
        target.parent().map_or(Ok(()), sync_folder)?;
    }
    Ok(drill)
}

/// Copies a backup into an empty or missing folder and opens it.
pub fn restore(backup: &Path, target: &Path) -> Result<Home> {
    Home::open(backup)?;
    let occupied = fs::read_dir(target).is_ok_and(|mut files| files.next().is_some());
    if occupied {
        let message = format!("{} is not empty", target.display());
        return Err(Error::Refused("NotEmpty", message));
    }
    copy(backup, target)?;
    remove_file(&target.join(MARK))?;
    Home::open(target)
}

/// Compares every entry and every space of a copy with the original.
pub fn compare(original: &Home, copy: &Home) -> Result<Drill> {
    let (original, copy) = (contents(original)?, contents(copy)?);
    let mut drill = Drill::default();
    for (id, words) in original {
        if copy.get(&id) == Some(&words) {
            drill.same += 1;
        } else {
            drill.missing.push(id);
        }
    }
    Ok(drill)
}

/// The backups made so far.
pub fn backups(home: &Home) -> Result<Vec<String>> {
    let path = home.root().join(LIST);
    let list = if path.is_file() {
        read(&path)?
    } else {
        String::new()
    };
    Ok(list.lines().map(str::to_owned).collect())
}

fn remember(home: &Locked<'_>, target: &Path) -> Result<()> {
    let mut list = backups(home)?;
    let target = target.to_string_lossy().into_owned();
    if !list.contains(&target) {
        list.push(target);
        write(&home.root().join(LIST), (list.join("\n") + "\n").as_bytes())?;
    }
    Ok(())
}

fn contents(home: &Home) -> Result<BTreeMap<String, String>> {
    let mut contents = BTreeMap::new();
    for space in home.spaces()? {
        contents.insert(space.name().to_owned(), format!("{:?}", space.members()));
        for path in space.transcripts()? {
            for recorded in Space::transcript(&path)?.entries {
                let place = path.strip_prefix(home.root()).unwrap_or(&path);
                let id = format!("{}:{}", place.display(), recorded.line);
                contents.insert(id, recorded.entry.to_string());
            }
        }
    }
    Ok(contents)
}

fn copy(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).map_err(Error::io(to))?;
    private(to)?;
    for file in fs::read_dir(from).map_err(Error::io(from))? {
        let file = file.map_err(Error::io(from))?;
        let name = file.file_name();
        let text = name.to_string_lossy();
        // The index is made again from the files, and the lock is not data.
        // Kept questions could not be reached there when something is forgotten.
        let skipped = [".lock", "index.qmd", kept::FOLDER].contains(&&*text);
        if text.starts_with("index.sqlite") || skipped {
            continue;
        }
        let target = to.join(&name);
        let kind = file.file_type().map_err(Error::io(from))?;
        if kind.is_dir() {
            copy(&file.path(), &target)?;
        } else if kind.is_file() {
            fs::copy(file.path(), &target).map_err(Error::io(&target))?;
        }
    }
    sync_folder(to)
}

fn beside(target: &Path, word: &str) -> PathBuf {
    let mut name = target.file_name().unwrap_or_default().to_owned();
    name.push(format!(".muninn-{word}"));
    target.with_file_name(name)
}

fn remove(folder: &Path) -> Result<()> {
    if folder.exists() {
        fs::remove_dir_all(folder).map_err(Error::io(folder))?;
    }
    Ok(())
}

fn remove_file(path: &Path) -> Result<()> {
    if path.exists() {
        fs::remove_file(path).map_err(Error::io(path))?;
    }
    Ok(())
}
