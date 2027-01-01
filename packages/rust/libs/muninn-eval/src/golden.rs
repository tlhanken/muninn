//! Conversations and questions with known answers, in plain text files.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use muninn_store::{Error, Result};
use muninn_transcript::Timestamp;
use muninn_vocab::{Level, Origin};
use serde::Deserialize;
use sha2::{Digest, Sha256};

/// Conversations, and questions about them.
#[derive(Clone, Debug)]
pub struct Golden {
    /// What was said.
    pub conversations: Vec<Conversation>,
    /// What to ask.
    pub questions: Vec<Question>,
    /// A fingerprint of both files, so that results are only compared when
    /// they come from the same questions.
    pub revision: String,
}

/// A fingerprint of some files.
pub(crate) fn revision(files: &[&str]) -> String {
    let digest = Sha256::digest(files.join("\0").as_bytes());
    digest.iter().take(6).map(|b| format!("{b:02x}")).collect()
}

/// One conversation.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Conversation {
    /// Its name.
    pub session: String,
    /// When it took place.
    pub at: String,
    /// Everyone present.
    pub people: BTreeSet<String>,
    /// What was said.
    pub message: Vec<Message>,
}

/// One message.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Message {
    /// A name for questions to refer to.
    pub key: String,
    /// Who said it.
    pub by: String,
    /// The words.
    pub text: String,
    /// The level, if it is not private.
    pub level: Option<String>,
    /// How it arrived, if it was not typed or written by an agent.
    pub source: Option<String>,
}

/// One question.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// A name for the results.
    pub id: String,
    /// What it tests.
    pub category: String,
    /// The words.
    pub ask: String,
    /// Everyone present when it is asked.
    pub people: BTreeSet<String>,
    /// The strictest level the model may read. Private if left out.
    pub clearance: Option<String>,
    /// The messages that answer it.
    #[serde(default)]
    pub evidence: Vec<String>,
    /// Messages that were true once. What answers the question has to come
    /// before them.
    #[serde(default)]
    pub outdated: Vec<String>,
    /// Messages that must not be found.
    #[serde(default)]
    pub forbidden: Vec<String>,
    /// Nothing that may be shown answers it.
    #[serde(default)]
    pub unanswerable: bool,
    /// Kept back, so that nobody tunes Muninn to it.
    #[serde(default)]
    pub held_out: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Conversations {
    conversation: Vec<Conversation>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Questions {
    question: Vec<Question>,
}

impl Golden {
    /// Reads `conversations.toml` and `questions.toml`, and refuses questions
    /// that cannot be scored.
    pub fn load(folder: &Path) -> Result<Self> {
        let conversations = read(&folder.join("conversations.toml"))?;
        let questions = read(&folder.join("questions.toml"))?;
        let golden = Self {
            conversations: parse::<Conversations>(&conversations)?.conversation,
            questions: parse::<Questions>(&questions)?.question,
            revision: revision(&[&conversations, &questions]),
        };
        golden.validate()?;
        Ok(golden)
    }

    fn validate(&self) -> Result<()> {
        let mut keys = BTreeSet::new();
        for conversation in &self.conversations {
            if Timestamp::parse(&conversation.at).is_none() {
                return refuse("InvalidTime", &conversation.session);
            }
            for message in &conversation.message {
                if !keys.insert(message.key.as_str()) {
                    return refuse("RepeatedKey", &message.key);
                }
                message.level()?;
                message.origin()?;
            }
        }
        let mut ids = BTreeSet::new();
        for question in &self.questions {
            if !ids.insert(&question.id) {
                return refuse("RepeatedKey", &question.id);
            }
            if question.evidence.is_empty() != question.unanswerable {
                return refuse("NoEvidence", &question.id);
            }
            let named = question.evidence.iter().chain(&question.forbidden);
            let mut named = named.chain(&question.outdated);
            if let Some(key) = named.find(|key| !keys.contains(key.as_str())) {
                return refuse("UnknownKey", key);
            }
            question.clearance()?;
        }
        Ok(())
    }
}

impl Message {
    pub(crate) fn level(&self) -> Result<Option<Level>> {
        word(self.level.as_deref(), Level::parse)
    }

    pub(crate) fn origin(&self) -> Result<Option<Origin>> {
        word(self.source.as_deref(), Origin::parse)
    }
}

impl Question {
    pub(crate) fn clearance(&self) -> Result<Level> {
        let level = word(self.clearance.as_deref(), Level::parse)?;
        Ok(level.unwrap_or(Level::Private))
    }
}

fn word<T>(word: Option<&str>, parse: fn(&str) -> Option<T>) -> Result<Option<T>> {
    match word {
        None => Ok(None),
        Some(word) => match parse(word) {
            Some(value) => Ok(Some(value)),
            None => refuse("UnknownWord", word),
        },
    }
}

fn refuse<T>(code: &'static str, name: &str) -> Result<T> {
    Err(Error::Refused(code, format!("in the golden set: `{name}`")))
}

fn read(path: &Path) -> Result<String> {
    fs::read_to_string(path).map_err(|error| Error::Io(path.to_owned(), error))
}

fn parse<T: serde::de::DeserializeOwned>(text: &str) -> Result<T> {
    toml::from_str(text).map_err(|error| Error::Refused("Unreadable", error.to_string()))
}
