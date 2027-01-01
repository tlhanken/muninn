//! Asks a language model for an answer in a fixed shape.
//!
//! Everything about a model is in one settings file, so changing to another
//! one, or to one on the owner's own hardware, changes no code.

mod cloud;
mod settings;

use muninn_disk::Result;
use muninn_vocab::Level;
use serde_json::Value;

pub use cloud::Cloud;
pub use settings::Settings;

/// One question for a model.
#[derive(Clone, Copy, Debug)]
pub struct Ask<'a> {
    /// A short name for the kind of question.
    pub name: &'a str,
    /// What the model should do. Never contains anyone's words.
    pub task: &'a str,
    /// The words to work on.
    pub text: &'a str,
    /// The JSON Schema of the answer.
    pub schema: &'a Value,
}

/// What came back, and what it cost.
#[derive(Clone, Debug, PartialEq)]
pub struct Reply {
    /// The answer, or why it cannot be used.
    pub answer: std::result::Result<Value, String>,
    /// Tokens read.
    pub input: u64,
    /// Tokens written.
    pub output: u64,
    /// Millionths of a dollar.
    pub cost: u64,
}

/// A language model.
pub trait Model {
    /// Its name.
    fn name(&self) -> &str;

    /// The strictest words it may read.
    fn clearance(&self) -> Level;

    /// What may be spent in one day, in millionths of a dollar.
    fn daily_limit(&self) -> u64;

    /// Whether the owner wants to keep full questions and answers for a while.
    fn keeps_questions(&self) -> bool {
        false
    }

    /// Whether the owner wants skills that overlap to be merged in dreams.
    fn merges_skills(&self) -> bool {
        false
    }

    /// Asks one question. An error means that there was no answer to pay for.
    fn ask(&self, ask: &Ask<'_>) -> Result<Reply>;
}
