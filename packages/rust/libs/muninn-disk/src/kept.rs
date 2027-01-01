//! Full questions to a model with their answers, for tuning.
//!
//! They hold what people said, so they are kept only when the owner turns
//! that on, outside every space, its history, the index and the backups. They
//! go after two weeks, and all at once when anything is forgotten or purged.
//! Whoever changes them holds the lock of the home.

use std::fs;
use std::path::{Path, PathBuf};

use crate::file::{private, read, write};
use crate::{Error, Result};

/// The folder in the home.
pub const FOLDER: &str = "questions.kept";
/// Counts how often something was forgotten or purged.
const COUNT: &str = "questions.dropped";
/// How long a question is kept.
const SECONDS: i64 = 14 * 86_400;

/// Starts a file for a question, and returns where it is. Times are seconds
/// since 1970.
pub fn start(home: &Path, name: &str, text: &str, now: i64) -> Result<PathBuf> {
    drop_old(home, now)?;
    let folder = home.join(FOLDER);
    fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    private(&folder)?;
    let mut number = 1;
    loop {
        // The time comes first, because it tells how old the file is.
        let path = folder.join(format!("{}-{number:03}-{name}.json", now));
        if !path.exists() {
            write(&path, text.as_bytes())?;
            return Ok(path);
        }
        number += 1;
    }
}

/// Deletes questions that are two weeks old. Returns how many.
pub fn drop_old(home: &Path, now: i64) -> Result<usize> {
    let folder = home.join(FOLDER);
    if !folder.is_dir() {
        return Ok(0);
    }
    let mut dropped = 0;
    for file in fs::read_dir(&folder).map_err(Error::io(&folder))? {
        let file = file.map_err(Error::io(&folder))?;
        let name = file.file_name().to_string_lossy().into_owned();
        let at = name.split('-').next().and_then(|at| at.parse::<i64>().ok());
        // A file whose age nobody can tell goes too.
        if at.is_none_or(|at| at + SECONDS <= now) {
            fs::remove_file(file.path()).map_err(Error::io(&file.path()))?;
            dropped += 1;
        }
    }
    Ok(dropped)
}

/// How often something was forgotten or purged. When this differs from what it
/// was before, words that were read then may be gone by now.
pub fn drops(home: &Path) -> Result<u64> {
    let path = home.join(COUNT);
    if !path.exists() {
        return Ok(0);
    }
    let wrong = || Error::Refused("Unreadable", path.display().to_string());
    read(&path)?.trim().parse().map_err(|_| wrong())
}

/// Deletes every question that was kept, and counts it.
pub fn drop_all(home: &Path) -> Result<()> {
    // Counted first, so that no cut can leave it out.
    let count = drops(home)?.wrapping_add(1);
    write(&home.join(COUNT), format!("{count}\n").as_bytes())?;
    let folder = home.join(FOLDER);
    if folder.exists() {
        fs::remove_dir_all(&folder).map_err(Error::io(&folder))?;
    }
    Ok(())
}
