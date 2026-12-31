//! Brings in older notes. They start untrusted, whoever wrote them.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};

use crate::session::short_hash;
use crate::{Error, Locked, NewEntry, Result, Visit, end, save};

/// What an import did.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Imported {
    /// How many files were read.
    pub files: usize,
    /// How many entries are new.
    pub stored: usize,
    /// How many were there already.
    pub duplicates: usize,
    /// Files that are not text.
    pub skipped: Vec<PathBuf>,
}

/// Imports every `.md`, `.qmd` and `.txt` file in a folder, one episode for
/// each file and one entry for each section. The folder is only read.
pub fn import(
    home: &Locked<'_>,
    folder: &Path,
    source: &str,
    people: &BTreeSet<String>,
    now: Timestamp,
) -> Result<Imported> {
    let mut files = Vec::new();
    find(folder, &mut files)?;
    files.sort();
    let mut imported = Imported::default();
    for file in files {
        let bytes = muninn_disk::file::read_bytes(&file)?;
        let Ok(text) = String::from_utf8(bytes) else {
            imported.skipped.push(file);
            continue;
        };
        let name = file.strip_prefix(folder).unwrap_or(&file).to_string_lossy();
        let visit = Visit {
            session: format!("import {source} {name}"),
            people: people.clone(),
            clearance: Level::Open,
        };
        let written = written(&text, now);
        let entry = |(place, section): (usize, &str)| NewEntry {
            by: source.to_owned(),
            text: section.to_owned(),
            origin: Some(Origin::Imported),
            level: None,
            at: written,
            // The same section imported again is not stored again.
            key: Some(format!("{place}-{}", short_hash(section))),
        };
        let entries = sections(&text).into_iter().enumerate().map(entry);
        let saved = save(home, &visit, entries.collect(), now)?;
        end(home, &visit, now)?;
        imported.files += 1;
        imported.stored += saved.stored.len();
        imported.duplicates += saved.duplicates;
    }
    Ok(imported)
}

/// When a note says that it was written. Without this, everything in it would
/// seem to be from the day of the import.
fn written(text: &str, now: Timestamp) -> Option<Timestamp> {
    let page = muninn_format::Page::parse(text).ok()?;
    let mut dates = ["updated", "date", "created"].iter().filter_map(|name| {
        let day = page.field(name)?;
        Timestamp::parse(&format!("{}T00:00:00Z", day.get(..10)?))
    });
    // Members may read what was said since 1970, so an older date would hide
    // the note from everyone.
    let start = Timestamp::from_unix(0);
    dates.next().filter(|at| *at >= start).map(|at| at.min(now))
}

/// Splits a page before each heading. Joined again, the parts are the page.
fn sections(text: &str) -> Vec<&str> {
    let mut parts = Vec::new();
    let (mut start, mut at, mut fenced) = (0, 0, false);
    for line in text.split_inclusive('\n') {
        if line.starts_with("```") || line.starts_with("~~~") {
            fenced = !fenced;
        }
        let heading = line.starts_with('#') && line.trim_start_matches('#').starts_with(' ');
        if heading && !fenced && at > start {
            parts.push(&text[start..at]);
            start = at;
        }
        at += line.len();
    }
    if at > start {
        parts.push(&text[start..at]);
    }
    parts
}

fn find(folder: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
    for entry in fs::read_dir(folder).map_err(Error::io(folder))? {
        let entry = entry.map_err(Error::io(folder))?;
        let kind = entry.file_type().map_err(Error::io(folder))?;
        let path = entry.path();
        let hidden = entry.file_name().to_string_lossy().starts_with('.');
        let is_text = path
            .extension()
            .is_some_and(|e| e == "md" || e == "qmd" || e == "txt");
        if kind.is_dir() && !hidden {
            find(&path, files)?;
        } else if kind.is_file() && is_text {
            files.push(path);
        }
    }
    Ok(())
}
