//! One version of a skill, as a file.

use std::fmt::{self, Display};

use muninn_disk::{Error, Result};
use muninn_format::{CURRENT_FORMAT, Page as Header};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, PageType, Trust};

/// The most characters in a description, so that a list of skills stays
/// short.
pub const LONGEST_DESCRIPTION: usize = 60;
/// The most bytes in the text of a skill.
pub const LONGEST_TEXT: usize = 16_000;
const LONGEST_NAME: usize = 64;

/// Words that a change was learned from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Quote {
    /// The entry that holds them, as `EPISODE#m_NUMBER`.
    pub entry: String,
    /// The words.
    pub words: String,
}

/// A version of a skill. A file that a person wrote by hand may leave out
/// everything but the description and the text.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Page {
    /// Its name, which is also its folder's name.
    pub name: String,
    /// One line on when to use it.
    pub description: String,
    /// What to do, exactly as it was written.
    pub text: String,
    /// Its number. Numbers are never used again.
    pub version: u32,
    /// The version it was made from.
    pub replaces: Option<u32>,
    /// Who wrote this version, or `None` when the file does not say.
    pub by: Option<String>,
    /// When this version was written.
    pub at: Option<Timestamp>,
    /// When the first version was written.
    pub created: Option<Timestamp>,
    /// Which models may read it.
    pub level: Level,
    /// Whether agents outside the sandbox may use it. What an agent behind
    /// Gate learned may be anything, because only its sandbox protects us.
    pub trust: Trust,
    /// The writer's own ID for this change.
    pub key: Option<String>,
    /// What it was learned from.
    pub because: Vec<Quote>,
    /// The skills it was made of, as `NAME@VERSION`, when Muninn merged two.
    pub merged: Vec<String>,
    /// What the merge left out, because another part says the same.
    pub left_out: Vec<String>,
}

impl Page {
    /// Reads a file. `name` is the name of its folder.
    pub fn parse(name: &str, file: &str) -> Result<Self> {
        let bad = |problem: &str| {
            let message = format!("skill `{name}`: {problem}");
            Error::Refused("Unreadable", message)
        };
        let header = Header::parse(file).map_err(|error| bad(&error.to_string()))?;
        let number = |field: &str| header.field(field).and_then(|value| value.parse().ok());
        let time = |field: &str| header.field(field).and_then(|v| Timestamp::parse(&v));
        let level = match header.field("level") {
            None => Level::Private,
            Some(word) => Level::parse(&word).ok_or_else(|| bad("unknown level"))?,
        };
        // An agent's page always says so. A person's may leave it out.
        let by_agent = header.field("by").is_some_and(|by| by.starts_with("a_"));
        let trust = match header.field("trust").and_then(|t| Trust::parse(&t)) {
            Some(trust) => trust,
            None if by_agent => Trust::Untrusted,
            None => Trust::Trusted,
        };
        let quote = |item: String| {
            let (entry, words) = item.split_once(": ")?;
            Some(Quote {
                entry: entry.to_owned(),
                words: words.to_owned(),
            })
        };
        let page = Self {
            name: name.to_owned(),
            description: header.field("description").unwrap_or_default(),
            text: body(file).ok_or_else(|| bad("no header"))?.to_owned(),
            version: number("version").unwrap_or(1),
            replaces: number("replaces"),
            by: header.field("by"),
            at: time("at"),
            created: time("created"),
            level,
            trust,
            key: header.field("key"),
            because: header
                .list("because")
                .into_iter()
                .filter_map(quote)
                .collect(),
            merged: header.list("merged"),
            left_out: header.list("left_out"),
        };
        page.validate()?;
        Ok(page)
    }

    /// Refuses what could not be listed, stored or loaded.
    pub(crate) fn validate(&self) -> Result<()> {
        let refuse = |message: String| Err(Error::Refused("InvalidSkill", message));
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit();
        let named = self.name.len() <= LONGEST_NAME
            && self.name.starts_with(plain)
            && self.name.chars().all(|c| plain(c) || c == '-');
        if !named {
            return refuse(format!(
                "a skill's name has only a-z, 0-9 and -, and at most {LONGEST_NAME} of them"
            ));
        }
        let description = self.description.trim();
        let length = description.chars().count();
        if length == 0 || length > LONGEST_DESCRIPTION || description.contains(char::is_control) {
            return refuse(format!(
                "a description is one line of 1 to {LONGEST_DESCRIPTION} characters, not {length}"
            ));
        }
        if self.text.trim().is_empty() || self.text.len() > LONGEST_TEXT {
            return refuse(format!(
                "a skill's text has 1 to {LONGEST_TEXT} bytes, not {}",
                self.text.len()
            ));
        }
        Ok(())
    }

    /// Whether a person wrote this version. A file that does not say is a
    /// person's too, because agents always leave their name.
    pub(crate) fn by_person(&self) -> bool {
        !self.by.as_ref().is_some_and(|by| by.starts_with("a_"))
    }
}

impl Display for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(f, "---\nid: skill_{}\nformat: {CURRENT_FORMAT}", self.name)?;
        writeln!(f, "type: {}\ntitle: {}", PageType::Procedure, self.name)?;
        writeln!(f, "description: {}", quoted(&self.description))?;
        writeln!(f, "version: {}", self.version)?;
        if let Some(replaces) = self.replaces {
            writeln!(f, "replaces: {replaces}")?;
        }
        if let Some(by) = &self.by {
            writeln!(f, "by: {by}")?;
        }
        if let Some(at) = self.at {
            writeln!(f, "at: {at}")?;
        }
        if let Some(created) = self.created {
            writeln!(f, "created: {created}")?;
        }
        writeln!(f, "level: {}\ntrust: {}", self.level, self.trust)?;
        if let Some(key) = &self.key {
            writeln!(f, "key: {}", quoted(key))?;
        }
        if !self.because.is_empty() {
            writeln!(f, "because:")?;
            for quote in &self.because {
                let line = format!("{}: {}", quote.entry, quote.words);
                writeln!(f, "  - {}", quoted(&line))?;
            }
        }
        for (field, list) in [("merged", &self.merged), ("left_out", &self.left_out)] {
            if !list.is_empty() {
                writeln!(f, "{field}:")?;
            }
            for item in list {
                writeln!(f, "  - {}", quoted(item))?;
            }
        }
        write!(f, "---\n\n{}", self.text)
    }
}

/// Text in quotes. It never starts a new line, because what follows could
/// then end the header.
fn quoted(text: &str) -> String {
    let text = text.replace(char::is_control, " ");
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// What follows the header, without the empty line between them.
fn body(file: &str) -> Option<&str> {
    let mut at = 0;
    let mut marks = 0;
    for line in file.split_inclusive('\n') {
        at += line.len();
        if line.trim_end() == "---" {
            marks += 1;
        } else if marks == 0 {
            return None;
        }
        if marks == 2 {
            let rest = &file[at..];
            let rest = rest.strip_prefix('\n').or(rest.strip_prefix("\r\n"));
            return Some(rest.unwrap_or(&file[at..]));
        }
    }
    None
}
