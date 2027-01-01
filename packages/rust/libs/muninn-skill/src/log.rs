//! What happened to a skill, one line each.

use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use muninn_disk::{Error, Result, file};
use muninn_transcript::Timestamp;

/// The name of the file in a skill's folder.
const FILE: &str = "log.md";

/// Something that happened.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum Event {
    /// An agent loaded it to follow it.
    Used,
    /// Work that followed it went well.
    Worked,
    /// Work that followed it failed.
    Failed,
    /// A version was taken back.
    Undone(u32),
    /// Its first version was taken back.
    Removed,
    /// It was put away because nobody used it.
    Archived,
    /// It became part of another skill.
    Merged,
    /// It came back, by a person or because a merge was undone.
    Restored,
    /// A person wants it kept, used or not.
    Kept,
    /// A person lets agents outside the sandbox use a version.
    Confirmed(u32),
}

impl Event {
    fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "used" => Self::Used,
            "worked" => Self::Worked,
            "failed" => Self::Failed,
            "removed" => Self::Removed,
            "archived" => Self::Archived,
            "merged" => Self::Merged,
            "restored" => Self::Restored,
            "kept" => Self::Kept,
            _ => {
                let (word, version) = text.split_once(':')?;
                let version = version.parse().ok()?;
                match word {
                    "undone" => Self::Undone(version),
                    "confirmed" => Self::Confirmed(version),
                    _ => return None,
                }
            }
        })
    }

    fn word(self) -> String {
        match self {
            Self::Used => "used".to_owned(),
            Self::Worked => "worked".to_owned(),
            Self::Failed => "failed".to_owned(),
            Self::Undone(version) => format!("undone:{version}"),
            Self::Removed => "removed".to_owned(),
            Self::Archived => "archived".to_owned(),
            Self::Merged => "merged".to_owned(),
            Self::Restored => "restored".to_owned(),
            Self::Kept => "kept".to_owned(),
            Self::Confirmed(version) => format!("confirmed:{version}"),
        }
    }
}

/// Everything that happened to one skill, oldest first.
#[derive(Clone, Debug, Default)]
pub(crate) struct Log(Vec<(Timestamp, Event)>);

impl Log {
    /// Reads the log. A line that cannot be read is passed over, because a
    /// person may write notes there.
    pub(crate) fn read(folder: &Path) -> Result<Self> {
        let path = folder.join(FILE);
        if !path.is_file() {
            return Ok(Self::default());
        }
        let text = file::read(&path)?;
        let line = |line: &str| {
            let mut words = line.strip_prefix("- ")?.split(' ');
            Some((
                Timestamp::parse(words.next()?)?,
                Event::parse(words.next()?)?,
            ))
        };
        Ok(Self(text.lines().filter_map(line).collect()))
    }

    /// Adds a line at the end.
    pub(crate) fn add(folder: &Path, event: Event, by: &str, now: Timestamp) -> Result<()> {
        let path = folder.join(FILE);
        let line = format!("- {now} {} by:{by}\n", event.word());
        let open = OpenOptions::new().create(true).append(true).open(&path);
        let write = open.and_then(|mut file| {
            file.write_all(line.as_bytes())?;
            file.sync_all()
        });
        write.map_err(Error::io(&path))
    }

    /// Whether a report with this key is there already.
    pub(crate) fn reported(folder: &Path, key: &str) -> Result<bool> {
        let path = folder.join(FILE);
        if !path.is_file() {
            return Ok(false);
        }
        let end = format!(" key:{key}");
        Ok(file::read(&path)?.lines().any(|line| line.ends_with(&end)))
    }

    /// The skill that this one became part of the last time.
    pub(crate) fn part_of(folder: &Path) -> Result<Option<String>> {
        let text = file::read(&folder.join(FILE))?;
        let name = |line: &str| Some(line.rsplit_once(" into:")?.1.to_owned());
        Ok(text.lines().rev().find_map(name))
    }

    pub(crate) fn count(&self, event: Event) -> usize {
        self.0.iter().filter(|(_, e)| *e == event).count()
    }

    /// Whether a version was taken back.
    pub(crate) fn undone(&self, version: u32) -> bool {
        self.count(Event::Undone(version)) > 0
    }

    /// Why it is not in use, if it is not.
    pub(crate) fn put_away(&self) -> Option<Event> {
        let state = |event: &Event| {
            matches!(
                event,
                Event::Archived | Event::Removed | Event::Merged | Event::Restored
            )
        };
        let last = self.0.iter().map(|(_, event)| *event).rfind(state);
        last.filter(|event| *event != Event::Restored)
    }

    /// When it was last used or brought back.
    pub(crate) fn last_active(&self) -> Option<Timestamp> {
        let active = |event: &Event| {
            matches!(
                event,
                Event::Used | Event::Worked | Event::Failed | Event::Restored
            )
        };
        self.0
            .iter()
            .filter(|(_, e)| active(e))
            .map(|(at, _)| *at)
            .max()
    }
}
