//! Conversations, kept word for word.
//!
//! Every line of a message is written after `> `, so nothing a person or a
//! tool says can be mistaken for the start of another message.

use std::fmt;
use std::ops::Range;

use muninn_format::{LineError, Page, PageError, is_id};
use muninn_vocab::{Level, Origin, Trust};
use sha2::{Digest, Sha256};

use crate::Timestamp;

const START: &str = "## m_";
const CLOSED: &str = "<!-- closed ";

/// One message in a conversation.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    /// Its place in the episode, counted from 1.
    pub number: u32,
    /// Who said it.
    pub by: String,
    /// When it was said.
    pub at: Timestamp,
    /// How it arrived.
    pub origin: Origin,
    /// Which models may read it.
    pub level: Level,
    /// Whether it may be recalled without being asked for.
    pub trust: Trust,
    /// The client's own ID for it, so that sending it twice is harmless.
    pub key: Option<String>,
    /// Who confirmed it, when it was not trusted at first.
    pub confirmed: Option<String>,
    /// The words, exactly as they arrived.
    pub text: String,
}

impl Entry {
    /// A short fingerprint of who said what, when and how.
    pub fn sum(&self) -> String {
        let place = format!("{}|{}|{}|", self.by, self.at, self.origin);
        let digest = Sha256::new()
            .chain_update(place)
            .chain_update(&self.text)
            .finalize();
        digest.iter().take(8).map(|b| format!("{b:02x}")).collect()
    }

    /// Whether the entry can be written and read back unchanged.
    pub fn validate(&self) -> Result<(), LineError> {
        let ids = [Some(&self.by), self.key.as_ref(), self.confirmed.as_ref()];
        if ids.into_iter().flatten().any(|id| !is_id(id)) {
            return Err(LineError::InvalidText("ID"));
        }
        Ok(())
    }

    fn parse_heading(line: &str) -> Option<(Self, &str)> {
        let (number, rest) = line.strip_prefix(START)?.split_once(' ')?;
        let (by, labels) = rest.strip_suffix('}')?.split_once(" {")?;
        let label = |name: &str| {
            let pair = |word: &'_ str| word.split_once(':').is_some_and(|(n, _)| n == name);
            let word = labels.split(' ').find(|word| pair(word))?;
            Some(word.split_once(':')?.1)
        };
        let entry = Self {
            number: number.parse().ok()?,
            by: by.to_owned(),
            at: Timestamp::parse(label("at")?)?,
            origin: Origin::parse(label("source")?)?,
            // As with facts, a missing label means the careful value.
            level: label("level").map_or(Some(Level::Private), Level::parse)?,
            trust: label("trust").map_or(Some(Trust::Untrusted), Trust::parse)?,
            key: label("key").map(str::to_owned),
            confirmed: label("confirmed").map(str::to_owned),
            text: String::new(),
        };
        entry.validate().ok()?;
        Some((entry, label("sum")?))
    }
}

impl fmt::Display for Entry {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{START}{} {} {{at:{}", self.number, self.by, self.at)?;
        write!(f, " source:{} level:{}", self.origin, self.level)?;
        write!(f, " trust:{}", self.trust)?;
        if let Some(key) = &self.key {
            write!(f, " key:{key}")?;
        }
        if let Some(confirmed) = &self.confirmed {
            write!(f, " confirmed:{confirmed}")?;
        }
        writeln!(f, " sum:{}}}", self.sum())?;
        for line in self.text.split('\n') {
            writeln!(f, "> {line}")?;
        }
        writeln!(f)
    }
}

/// An entry with its place in the file.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Recorded {
    /// The entry.
    pub entry: Entry,
    /// The line of its heading, counted from 1.
    pub line: usize,
    /// Whether the words still match their fingerprint.
    pub intact: bool,
    bytes: Range<usize>,
}

/// One episode: a conversation between the same people without a long break.
#[derive(Clone, Debug)]
pub struct Transcript {
    /// The page, for its header.
    pub page: Page,
    /// The messages, in the order they are written.
    pub entries: Vec<Recorded>,
    /// When it was closed, and how many messages it had then.
    pub closed: Option<(Timestamp, u32)>,
    /// Lines that start a message but cannot be read.
    pub broken: Vec<usize>,
}

impl Transcript {
    /// The first lines of a new episode.
    pub fn header(id: &str, session: &str, people: &[String], started: Timestamp) -> String {
        let people = people.join(", ");
        format!(
            "---\nid: {id}\nformat: 1\ntype: episode\ntitle: Conversation {id}\nsession: {session}\npeople: [{people}]\nstarted: {started}\n---\n\n"
        )
    }

    /// The last line of an episode.
    pub fn footer(closed: Timestamp, entries: usize) -> String {
        format!("{CLOSED}{closed} entries:{entries} -->\n")
    }

    /// Reads an episode. Damaged entries are kept and marked.
    pub fn parse(text: &str) -> Result<Self, PageError> {
        let page = Page::parse(text)?;
        let mut transcript = Self {
            page,
            entries: Vec::new(),
            closed: None,
            broken: Vec::new(),
        };
        let mut reader = Reader::default();
        let mut start = 0;
        for (index, line) in text.split_inclusive('\n').enumerate() {
            let end = start + line.len();
            let content = line.strip_suffix('\n').unwrap_or(line);
            if content.starts_with(START) {
                transcript.entries.extend(reader.finish());
                if !reader.begin(content, index + 1, start..end) {
                    transcript.broken.push(index + 1);
                }
            } else if let Some(words) = content.strip_prefix('>') {
                reader.add(words.strip_prefix(' ').unwrap_or(words), end);
            } else if let Some(rest) = content.strip_prefix(CLOSED) {
                transcript.closed = parse_footer(rest);
            }
            start = end;
        }
        transcript.entries.extend(reader.finish());
        Ok(transcript)
    }

    /// A header list, such as `people`.
    pub fn people(&self) -> Vec<String> {
        self.page.list("people")
    }

    /// The text with some entries changed. Everything else stays as it is.
    pub fn rewrite(&self, change: impl Fn(&Entry) -> Option<Entry>) -> String {
        let mut text = self.page.to_string();
        for recorded in self.entries.iter().rev() {
            if let Some(entry) = change(&recorded.entry) {
                let written = entry.to_string();
                // The blank line after an entry is not part of its range.
                let written = written.strip_suffix('\n').unwrap_or(&written);
                text.replace_range(recorded.bytes.clone(), written);
            }
        }
        text
    }
}

fn parse_footer(rest: &str) -> Option<(Timestamp, u32)> {
    let (at, entries) = rest.strip_suffix(" -->")?.split_once(" entries:")?;
    Some((Timestamp::parse(at)?, entries.parse().ok()?))
}

/// The entry being read.
#[derive(Default)]
struct Reader {
    current: Option<(Recorded, String)>,
    lines: Vec<String>,
}

impl Reader {
    fn begin(&mut self, heading: &str, line: usize, bytes: Range<usize>) -> bool {
        self.lines.clear();
        self.current = Entry::parse_heading(heading).map(|(entry, sum)| {
            let recorded = Recorded {
                entry,
                line,
                intact: false,
                bytes,
            };
            (recorded, sum.to_owned())
        });
        self.current.is_some()
    }

    fn add(&mut self, words: &str, end: usize) {
        if let Some((recorded, _)) = &mut self.current {
            self.lines.push(words.to_owned());
            recorded.bytes.end = end;
        }
    }

    fn finish(&mut self) -> Option<Recorded> {
        let (mut recorded, sum) = self.current.take()?;
        recorded.entry.text = self.lines.join("\n");
        recorded.intact = !self.lines.is_empty() && recorded.entry.sum() == sum;
        self.lines.clear();
        Some(recorded)
    }
}
