//! One fact on one line.

use std::fmt;

use crate::labels::is_id;
use crate::{Labels, LineError};

/// `- [ID] statement {labels}`
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Fact {
    id: String,
    statement: String,
    labels: Labels,
}

impl Fact {
    /// Builds a fact, refusing anything that could not be read back.
    pub fn new(
        id: impl Into<String>,
        statement: impl Into<String>,
        labels: Labels,
    ) -> Result<Self, LineError> {
        let (id, statement) = (id.into(), statement.into());
        if !is_id(&id) {
            return Err(LineError::InvalidText("ID"));
        }
        if !is_one_line(&statement) {
            return Err(LineError::InvalidText("statement"));
        }
        labels.validate()?;
        Ok(Self {
            id,
            statement,
            labels,
        })
    }

    /// Reads a line, without its line ending, and reports every problem.
    pub fn parse(line: &str) -> Result<Self, Vec<LineError>> {
        let (id, statement, labels) = split(line).ok_or_else(|| vec![LineError::NotAFact])?;
        let labels = Labels::parse(labels)?;
        Self::new(id, statement, labels).map_err(|error| vec![error])
    }

    /// The permanent ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The statement, exactly as written.
    pub fn statement(&self) -> &str {
        &self.statement
    }

    /// The labels.
    pub const fn labels(&self) -> &Labels {
        &self.labels
    }
}

impl fmt::Display for Fact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "- [{}] {} {}", self.id, self.statement, self.labels)
    }
}

/// Splits `- [ID] text {labels}`. The label block is the last one on the line,
/// so the text may contain braces of its own.
pub(crate) fn split(line: &str) -> Option<(&str, &str, &str)> {
    let (id, rest) = line.strip_prefix("- [")?.split_once("] ")?;
    let (text, labels) = rest.trim_end().strip_suffix('}')?.rsplit_once(" {")?;
    (is_id(id) && !text.trim().is_empty()).then_some((id, text, labels))
}

fn is_one_line(text: &str) -> bool {
    !text.is_empty() && text.trim() == text && !text.chars().any(|c| c == '\n' || c == '\r')
}
