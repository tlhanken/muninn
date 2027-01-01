//! Removes a leaked secret for good.
//!
//! This is the one case where Muninn destroys something. It leaves a note in
//! each space it touched, without the secret.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use muninn_disk::file::{read, read_bytes, write};
use muninn_disk::forms::{still_named, without_fingerprints};
use muninn_disk::{git, kept};
use muninn_transcript::Timestamp;

use crate::backup::{self, Drill};
use crate::clean::clean;
use crate::{Error, Locked, Result, Space};

/// What a purge did, and what it could not reach.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Purged {
    /// How many files held the secret.
    pub files: usize,
    /// How many backups were made again without it.
    pub backups: usize,
    /// Places that may still hold it.
    pub unreachable: Vec<String>,
}

/// Removes every copy of `secret` from files, history and known backups. The
/// caller must throw the index away, before and after.
pub fn purge(home: &Locked<'_>, secret: &str, by: &str, now: Timestamp) -> Result<Purged> {
    if secret.trim().chars().count() < 6 {
        let message = "a secret needs at least 6 characters, or too much would match";
        return Err(Error::Refused("TooShort", message.to_owned()));
    }
    home.require_known(&[by.to_owned()].into())?;
    // They hold what people said, and nothing depends on them.
    kept::drop_all(home.root())?;
    let mut purged = Purged::default();
    for folder in home.repositories()? {
        purge_folder(&folder, secret, by, now, &mut purged)?;
    }
    for target in backup::backups(home)? {
        match backup::backup(home, Path::new(&target), now) {
            Ok(Drill { missing, .. }) if missing.is_empty() => purged.backups += 1,
            _ => purged.unreachable.push(target),
        }
    }
    Ok(purged)
}

/// Purges one repository: its files and its history.
fn purge_folder(
    folder: &Path,
    secret: &str,
    by: &str,
    now: Timestamp,
    purged: &mut Purged,
) -> Result<()> {
    git::settle(folder)?;
    // First only to look. Older versions can hold it when the current files do
    // not, so every history is read.
    let (found, hidden) = (Cell::new(0), Cell::new(false));
    let named = RefCell::new(BTreeSet::new());
    change_files(folder, folder, |path, bytes| {
        found.set(found.get() + usize::from(clean(path, bytes, secret).is_some()));
        None
    })?;
    git::rewrite(folder, |path, bytes| {
        let cleaned = clean(path, bytes, secret);
        let kept = cleaned.as_deref().unwrap_or(bytes);
        let places = still_named(folder, path, kept, secret);
        named.borrow_mut().extend(places);
        hidden.set(hidden.get() || cleaned.is_some());
        None
    })?;
    if found.get() > 0 || hidden.get() {
        // The secret goes last. If this is cut off, the next purge still finds
        // it and does the rest again.
        change_files(folder, folder, without_fingerprints)?;
        leave_note(folder, found.get(), by, now)?;
        git::rewrite(folder, |path, bytes| {
            let bare = without_fingerprints(path, bytes);
            let cleaned = clean(path, bare.as_deref().unwrap_or(bytes), secret);
            cleaned.or(bare)
        })?;
        change_files(folder, folder, |path, bytes| clean(path, bytes, secret))?;
        if git::has_remote(folder)? {
            let remote = format!("remote of {}", folder.display());
            purged.unreachable.push(remote);
        }
    }
    purged.unreachable.extend(named.into_inner());
    purged.files += found.get();
    Ok(())
}

/// Whether the files of a space were purged at this time or later.
pub fn purged_since(space: &Space, time: Timestamp) -> Result<bool> {
    let path = space.path().join("purges.md");
    if !path.exists() {
        return Ok(false);
    }
    let notes = read(&path)?;
    let at = |line: &str| Timestamp::parse(line.strip_prefix("- ")?.split(' ').next()?);
    Ok(notes.lines().filter_map(at).any(|at| at >= time))
}

/// Says who purged and when, without the secret.
fn leave_note(folder: &Path, found: usize, by: &str, now: Timestamp) -> Result<()> {
    let path = folder.join("purges.md");
    let mut notes = if path.exists() {
        read_bytes(&path)?
    } else {
        Vec::new()
    };
    notes.extend(format!("- {now} {by} purged a secret from {found} files\n").as_bytes());
    write(&path, &notes)?;
    let message = format!("Purge a secret\n\nActor: {by}");
    git::commit(folder, &message, now.unix()).map(drop)
}

/// Changes files that are there now. Returns how many.
fn change_files(
    root: &Path,
    folder: &Path,
    change: impl Fn(&str, &[u8]) -> Option<Vec<u8>> + Copy,
) -> Result<usize> {
    let mut found = 0;
    for file in fs::read_dir(folder).map_err(Error::io(folder))? {
        let file = file.map_err(Error::io(folder))?;
        let kind = file.file_type().map_err(Error::io(folder))?;
        let path = file.path();
        if file.file_name() == ".git" {
            continue;
        }
        if kind.is_dir() {
            found += change_files(root, &path, change)?;
        } else if kind.is_file() {
            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
            if let Some(bytes) = change(&name, &read_bytes(&path)?) {
                write(&path, &bytes)?;
                found += 1;
            }
        }
    }
    Ok(found)
}
