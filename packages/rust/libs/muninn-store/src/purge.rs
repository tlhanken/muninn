//! Removes a leaked secret for good.
//!
//! This is the one case where Muninn destroys something. It leaves a note in
//! each space it touched, without the secret.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use muninn_disk::file::{read_bytes, write};
use muninn_disk::{forms, git};
use muninn_transcript::{Entry, Timestamp, Transcript};

use crate::backup::{self, Drill};
use crate::{Error, Locked, Result};

const MARK: &str = "[purged]";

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
    let mut purged = Purged::default();
    for folder in home.repositories()? {
        let found = purge_files(&folder, &folder, secret)?;
        // Older versions can hold it when the current files do not, so every
        // history is rewritten.
        let hidden = Cell::new(false);
        let named = RefCell::new(BTreeSet::new());
        git::rewrite(&folder, |path, bytes| {
            let cleaned = clean(path, bytes, secret);
            if forms::names(path, secret) {
                let name = folder.join(path);
                named
                    .borrow_mut()
                    .insert(format!("the name of {}", name.display()));
            }
            if forms::links(cleaned.as_deref().unwrap_or(bytes), secret) {
                let file = folder.join(path);
                named
                    .borrow_mut()
                    .insert(format!("a link in {}", file.display()));
            }
            hidden.set(hidden.get() || cleaned.is_some());
            cleaned
        })?;
        if found > 0 || hidden.get() {
            leave_note(&folder, found, by, now)?;
            if git::has_remote(&folder)? {
                purged
                    .unreachable
                    .push(format!("remote of {}", folder.display()));
            }
        }
        purged.unreachable.extend(named.into_inner());
        purged.files += found;
    }
    for target in backup::backups(home)? {
        match backup::backup(home, Path::new(&target), now) {
            Ok(Drill { missing, .. }) if missing.is_empty() => purged.backups += 1,
            _ => purged.unreachable.push(target),
        }
    }
    Ok(purged)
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

fn purge_files(root: &Path, folder: &Path, secret: &str) -> Result<usize> {
    let mut found = 0;
    for file in fs::read_dir(folder).map_err(Error::io(folder))? {
        let file = file.map_err(Error::io(folder))?;
        let kind = file.file_type().map_err(Error::io(folder))?;
        let path = file.path();
        if file.file_name() == ".git" {
            continue;
        }
        if kind.is_dir() {
            found += purge_files(root, &path, secret)?;
        } else if kind.is_file() {
            let name = path.strip_prefix(root).unwrap_or(&path).to_string_lossy();
            if let Some(bytes) = clean(&name, &read_bytes(&path)?, secret) {
                write(&path, &bytes)?;
                found += 1;
            }
        }
    }
    Ok(found)
}

/// The content without the secret, or `None` when it was not there.
fn clean(path: &str, bytes: &[u8], secret: &str) -> Option<Vec<u8>> {
    let mut content = bytes.to_vec();
    if path.ends_with("transcript.md")
        && let Ok(text) = std::str::from_utf8(bytes)
        && let Ok(transcript) = Transcript::parse(text)
    {
        // The words are searched as they were said, so a secret that spans
        // lines is found too, and the fingerprint is made again. A
        // fingerprint of the old words could be used to guess the secret.
        let change = |entry: &Entry| {
            let text = forms::replace(entry.text.as_bytes(), secret, MARK);
            let text = String::from_utf8_lossy(&text).into_owned();
            (text != entry.text).then(|| Entry {
                text,
                ..entry.clone()
            })
        };
        content = transcript.rewrite(change).into_bytes();
    }
    let content = forms::replace(&content, secret, MARK);
    (content != bytes).then_some(content)
}
