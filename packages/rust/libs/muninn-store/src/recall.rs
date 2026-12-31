//! A plain-text record of what each conversation was shown.
//!
//! It says why an agent's words are kept private, and later which memories
//! turned out to be useful, so it must not exist only in the index.

use std::fs::OpenOptions;
use std::io::Write;

use muninn_disk::file;
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Trust};

use crate::{Error, Locked, Result, Space, Visit};

/// One entry shown to a conversation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recalled {
    /// The space it came from.
    pub space: String,
    /// The episode it is in.
    pub episode: String,
    /// Its number in the episode.
    pub number: u32,
    /// Its level when it was shown.
    pub level: Level,
    /// Its trust when it was shown.
    pub trust: Trust,
}

/// Records what a conversation is about to be shown, in the space of the
/// people who are present.
pub fn log_recall(
    store: &Locked<'_>,
    visit: &Visit,
    shown: &[Recalled],
    automatic: bool,
    now: Timestamp,
) -> Result<()> {
    visit.validate(store)?;
    if shown.is_empty() {
        return Ok(());
    }
    let space = store.space_for(&visit.people, now)?;
    let folder = space.path().join("recall");
    std::fs::create_dir_all(&folder).map_err(Error::io(&folder))?;
    let kind = if automatic { "automatic" } else { "search" };
    let mut lines = String::new();
    for item in shown {
        lines += &format!(
            "- {now} {kind} {}#m_{} {{space:{} level:{} trust:{}}}\n",
            item.episode, item.number, item.space, item.level, item.trust
        );
    }
    let path = folder.join(format!("{}.md", visit.slug()));
    let append = OpenOptions::new().create(true).append(true).open(&path);
    let write = append.and_then(|mut file| {
        file.write_all(lines.as_bytes())?;
        file.sync_all()
    });
    write.map_err(Error::io(&path))
}

/// Records what is not a memory but was shown all the same, such as a skill.
/// It is recorded once in each conversation.
pub fn log_shown(
    store: &Locked<'_>,
    visit: &Visit,
    shown: &[Recalled],
    now: Timestamp,
) -> Result<()> {
    visit.validate(store)?;
    let space = store.space_for(&visit.people, now)?;
    let known = read(&space, &visit.slug())?;
    let new: Vec<_> = shown
        .iter()
        .filter(|s| !known.contains(s))
        .cloned()
        .collect();
    log_recall(store, visit, &new, false, now)
}

fn read_all(space: &Space, slug: &str) -> Result<String> {
    let path = space.path().join("recall").join(format!("{slug}.md"));
    if path.is_file() {
        file::read(&path)
    } else {
        Ok(String::new())
    }
}

fn read_line(line: &str) -> Option<Recalled> {
    let (start, labels) = line.strip_suffix('}')?.split_once(" {")?;
    let (episode, number) = start.rsplit_once(' ')?.1.split_once("#m_")?;
    let mut labels = labels.split(' ').filter_map(|label| label.split_once(':'));
    let mut next = |name: &str| labels.next().filter(|l| l.0 == name).map(|l| l.1);
    Some(Recalled {
        space: next("space")?.to_owned(),
        episode: episode.to_owned(),
        number: number.parse().ok()?,
        level: Level::parse(next("level")?)?,
        trust: Trust::parse(next("trust")?)?,
    })
}

/// What a conversation was shown, read back. A line that cannot be read counts
/// as something nobody else may know.
pub(crate) fn read(space: &Space, slug: &str) -> Result<Vec<Recalled>> {
    let unknown = || Recalled {
        space: String::new(),
        episode: String::new(),
        number: 0,
        level: Level::KeepLocal,
        trust: Trust::Untrusted,
    };
    let text = read_all(space, slug)?;
    Ok(text
        .lines()
        .map(|line| read_line(line).unwrap_or_else(unknown))
        .collect())
}
