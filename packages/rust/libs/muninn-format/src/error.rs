//! What can be wrong with a page.

use std::fmt;

/// A problem with a page as a whole.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum PageError {
    /// The page uses a format this version of Muninn does not know.
    UnsupportedFormat {
        /// The format number in the file, as written.
        found: String,
        /// The newest format this version can read.
        supported: u32,
    },
    /// The header is opened with `---` and never closed.
    UnclosedHeader,
    /// A required header field is missing or empty.
    MissingField(&'static str),
}

impl PageError {
    /// A short, stable name for the problem.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::UnsupportedFormat { .. } => "UnsupportedFormat",
            Self::UnclosedHeader => "UnclosedHeader",
            Self::MissingField(_) => "MissingField",
        }
    }
}

impl fmt::Display for PageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnsupportedFormat { found, supported } => write!(
                f,
                "the page uses format {found}, and this version reads up to {supported}"
            ),
            Self::UnclosedHeader => f.write_str("the header has no closing ---"),
            Self::MissingField(field) => write!(f, "the header has no {field}"),
        }
    }
}

impl std::error::Error for PageError {}

/// A problem with one fact or relation line.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum LineError {
    /// The line does not have the shape of a fact.
    NotAFact,
    /// The line does not have the shape of a relation.
    NotARelation,
    /// A required label is missing.
    MissingLabel(&'static str),
    /// A label Muninn does not know, or text that is not a label.
    UnknownLabel(String),
    /// The same label appears twice.
    DuplicateLabel(String),
    /// The level is not open, private or keep-local.
    InvalidLevel(String),
    /// Trust is not yes or no.
    InvalidTrust(String),
    /// Confidence is not one of the four words.
    InvalidConfidence(String),
    /// An untrusted fact is marked high or confirmed.
    ConfidenceTooHigh,
    /// Another label has a value it cannot have.
    InvalidValue {
        /// The label.
        label: &'static str,
        /// The value as written.
        value: String,
    },
    /// The text cannot be written on one line without changing its meaning.
    InvalidText(&'static str),
}

impl LineError {
    /// A short, stable name for the problem.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::NotAFact => "NotAFact",
            Self::NotARelation => "NotARelation",
            Self::MissingLabel(_) => "MissingLabel",
            Self::UnknownLabel(_) => "UnknownLabel",
            Self::DuplicateLabel(_) => "DuplicateLabel",
            Self::InvalidLevel(_) => "InvalidLevel",
            Self::InvalidTrust(_) => "InvalidTrust",
            Self::InvalidConfidence(_) => "InvalidConfidence",
            Self::ConfidenceTooHigh => "ConfidenceTooHigh",
            Self::InvalidValue { .. } => "InvalidValue",
            Self::InvalidText(_) => "InvalidText",
        }
    }
}

impl fmt::Display for LineError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotAFact => {
                f.write_str("expected `- [ID] statement {labels}`; the line is kept as it is")
            }
            Self::NotARelation => f.write_str(
                "expected `- [ID] relation → [[Page]] {labels}`; the line is kept as it is",
            ),
            Self::MissingLabel(label) => write!(f, "the {label} label is missing"),
            Self::UnknownLabel(label) => write!(f, "`{label}` is not a label"),
            Self::DuplicateLabel(label) => write!(f, "the {label} label appears twice"),
            Self::InvalidLevel(value) => {
                write!(f, "level is `{value}`; use open, private or keep-local")
            }
            Self::InvalidTrust(value) => write!(f, "trust is `{value}`; use yes or no"),
            Self::InvalidConfidence(value) => {
                write!(f, "conf is `{value}`; use confirmed, high, medium or low")
            }
            Self::ConfidenceTooHigh => {
                f.write_str("an untrusted fact can be medium at most until its owner confirms it")
            }
            Self::InvalidValue { label, value } => write!(f, "{label} cannot be `{value}`"),
            Self::InvalidText(part) => write!(f, "the {part} cannot be written on one line"),
        }
    }
}

impl std::error::Error for LineError {}
