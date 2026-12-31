//! One reminder, as a file.

use std::fmt::{self, Display};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::Path;

use muninn_disk::{Error, Result};
use muninn_format::{CURRENT_FORMAT, Page};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, PageType, Trust};

/// What a reminder's file says.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Note {
    /// Its ID, which is also its file's name.
    pub id: String,
    /// What to do.
    pub text: String,
    /// Who asked for it.
    pub by: String,
    /// When it was saved.
    pub created: Timestamp,
    /// The moment from which it comes up.
    pub due: Option<Timestamp>,
    /// Names or topics that bring it up.
    pub about: Vec<String>,
    /// Which models may read it.
    pub level: Level,
    /// Whether it may come up by itself.
    pub trust: Trust,
    /// The entry that asks for it, as `EPISODE#m_NUMBER`.
    pub from: String,
    /// What happened to it, oldest first.
    pub log: Vec<Event>,
}

/// Something that happened to a reminder.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Event {
    /// It came up in this conversation.
    Shown(String),
    /// Somebody marked it as done.
    Done(String),
}

impl Event {
    fn parse(line: &str) -> Option<Self> {
        let mut words = line.strip_prefix("- ")?.split(' ');
        Timestamp::parse(words.next()?)?;
        match (words.next()?, words.next()?.to_owned()) {
            ("shown", talk) => Some(Self::Shown(talk)),
            ("done", by) => Some(Self::Done(by)),
            _ => None,
        }
    }

    /// Adds a line at the end of a reminder's file.
    pub(crate) fn add(&self, path: &Path, now: Timestamp) -> Result<()> {
        let line = match self {
            Self::Shown(talk) => format!("- {now} shown {talk}\n"),
            Self::Done(by) => format!("- {now} done {by}\n"),
        };
        let write = OpenOptions::new()
            .append(true)
            .open(path)
            .and_then(|mut f| {
                f.write_all(line.as_bytes())?;
                f.sync_all()
            });
        write.map_err(Error::io(path))
    }
}

impl Note {
    /// Reads a file, or returns `None` when it is not a reminder.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let page = Page::parse(text).ok()?;
        let time = |name: &str| page.field(name).and_then(|t| Timestamp::parse(&t));
        // A date that cannot be read must not make it come up at once.
        if page.field("due").is_some() && time("due").is_none() {
            return None;
        }
        let trust = page.field("trust").and_then(|t| Trust::parse(&t));
        let level = page.field("level").map(|l| Level::parse(&l));
        Some(Self {
            id: page.field("id")?,
            text: page.field("title")?,
            by: page.field("by")?,
            created: time("created")?,
            due: time("due"),
            about: page.list("about"),
            level: level.unwrap_or(Some(Level::Private))?,
            trust: trust.unwrap_or(Trust::Untrusted),
            from: page.field("from").unwrap_or_default(),
            log: text.lines().filter_map(Event::parse).collect(),
        })
    }

    /// Whether it is done.
    pub fn over(&self) -> bool {
        self.log.iter().any(|event| matches!(event, Event::Done(_)))
    }

    /// The conversations in which it came up.
    pub(crate) fn shown(&self) -> impl Iterator<Item = &str> {
        self.log.iter().filter_map(|event| match event {
            Event::Shown(talk) => Some(talk.as_str()),
            Event::Done(_) => None,
        })
    }
}

impl Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let title = self.text.replace('\\', "\\\\").replace('"', "\\\"");
        writeln!(f, "---\nid: {}\nformat: {CURRENT_FORMAT}", self.id)?;
        writeln!(f, "type: {}\ntitle: \"{title}\"", PageType::Intention)?;
        writeln!(f, "by: {}\ncreated: {}", self.by, self.created)?;
        if let Some(due) = self.due {
            writeln!(f, "due: {due}")?;
        }
        if !self.about.is_empty() {
            writeln!(f, "about: [\"{}\"]", self.about.join("\", \""))?;
        }
        writeln!(f, "level: {}\ntrust: {}", self.level, self.trust)?;
        writeln!(f, "from: {}\n---\n\n# {}\n\n## Log\n", self.from, self.text)
    }
}
