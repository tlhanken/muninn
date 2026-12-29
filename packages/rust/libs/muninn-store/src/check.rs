//! Finds entries that were lost or changed.

use muninn_disk::git;
use muninn_transcript::{Entry, Transcript};

use crate::{Home, Result, Space};

/// Something wrong with a transcript.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Problem {
    /// A short, stable name.
    pub code: &'static str,
    /// The space.
    pub space: String,
    /// The file, relative to the space.
    pub path: String,
    /// The entry's number, when there is one.
    pub entry: Option<u32>,
    /// The line, when there is one.
    pub line: Option<usize>,
}

/// Checks every transcript against its own fingerprints and the last commit.
pub fn verify(home: &Home) -> Result<Vec<Problem>> {
    let mut problems = Vec::new();
    for space in home.spaces()? {
        let is_transcript = |path: &str| path.ends_with("transcript.md");
        let mut committed = git::committed(space.path(), is_transcript)?;
        for path in space.transcripts()? {
            let name = path.strip_prefix(space.path()).unwrap_or(&path);
            let name = name.to_string_lossy().replace('\\', "/");
            let mut report = Report {
                space: space.name(),
                path: &name,
                problems: &mut problems,
            };
            let before = committed.remove(&name);
            let before = before.and_then(|b| Transcript::parse(std::str::from_utf8(&b).ok()?).ok());
            match Space::transcript(&path) {
                Ok(now) => report.transcript(&now, before.as_ref()),
                Err(_) => report.add("UnreadableEpisode", None, None),
            }
        }
        for path in committed.keys() {
            let mut report = Report {
                space: space.name(),
                path,
                problems: &mut problems,
            };
            report.add("MissingEpisode", None, None);
        }
    }
    Ok(problems)
}

struct Report<'a> {
    space: &'a str,
    path: &'a str,
    problems: &'a mut Vec<Problem>,
}

impl Report<'_> {
    fn add(&mut self, code: &'static str, entry: Option<u32>, line: Option<usize>) {
        self.problems.push(Problem {
            code,
            space: self.space.to_owned(),
            path: self.path.to_owned(),
            entry,
            line,
        });
    }

    fn transcript(&mut self, now: &Transcript, before: Option<&Transcript>) {
        for line in &now.broken {
            self.add("UnreadableEntry", None, Some(*line));
        }
        for recorded in now.entries.iter().filter(|r| !r.intact) {
            self.add(
                "ChangedEntry",
                Some(recorded.entry.number),
                Some(recorded.line),
            );
        }
        let old = before.into_iter().flat_map(|b| &b.entries);
        for old in old.map(|r| &r.entry) {
            let same = |e: &Entry| {
                (&e.by, e.at, e.origin, &e.text) == (&old.by, old.at, old.origin, &old.text)
            };
            let changed = now
                .entries
                .iter()
                .find(|r| r.intact && r.entry.number == old.number && !same(&r.entry));
            if let Some(recorded) = changed {
                self.add("ChangedEntry", Some(old.number), Some(recorded.line));
            }
        }
        let has = |number| now.entries.iter().any(|r| r.entry.number == number);
        let highest = |t: &Transcript| t.entries.iter().map(|r| r.entry.number).max();
        // The footer and the last commit both know how many there should be.
        let counts = [
            highest(now),
            now.closed.map(|(_, count)| count),
            before.and_then(highest),
        ];
        let expected = counts.into_iter().flatten().max().unwrap_or(0);
        for number in (1..=expected).filter(|number| !has(*number)) {
            self.add("MissingEntry", Some(number), None);
        }
    }
}
