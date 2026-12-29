//! One relation on one line.

use std::fmt;

use crate::fact::split;
use crate::labels::is_id;
use crate::{Labels, LineError, WikiLink};

/// `- [ID] relation → [[Page]] {labels}`
///
/// The relation is kept as written, because a page may use one that the
/// vocabulary lacks. A `related_to` relation carries a note in quotes:
/// `related_to:"collects stamps with"`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RelationLine {
    id: String,
    relation: String,
    note: Option<String>,
    target: String,
    labels: Labels,
}

impl RelationLine {
    /// Builds a relation, refusing anything that could not be read back.
    pub fn new(
        id: impl Into<String>,
        relation: impl Into<String>,
        note: Option<String>,
        target: impl Into<String>,
        labels: Labels,
    ) -> Result<Self, LineError> {
        let line = Self {
            id: id.into(),
            relation: relation.into(),
            note,
            target: target.into(),
            labels,
        };
        if !is_id(&line.id) {
            return Err(LineError::InvalidText("ID"));
        }
        if !is_id(&line.relation) || line.relation.contains(':') {
            return Err(LineError::InvalidText("relation"));
        }
        let bad_note = |note: &String| note.is_empty() || note.contains(['"', '\n', '\r']);
        if line.note.as_ref().is_some_and(bad_note) {
            return Err(LineError::InvalidText("note"));
        }
        if WikiLink::parse(&line.target).is_none() || line.target.contains(['[', ']', '\n', '\r']) {
            return Err(LineError::InvalidText("target"));
        }
        line.labels.validate()?;
        Ok(line)
    }

    /// Reads a line, without its line ending, and reports every problem.
    pub fn parse(line: &str) -> Result<Self, Vec<LineError>> {
        let not_a_relation = || vec![LineError::NotARelation];
        let (id, text, labels) = split(line).ok_or_else(not_a_relation)?;
        let (relation, target) = split_arrow(text).ok_or_else(not_a_relation)?;
        let (relation, note) = split_note(relation).ok_or_else(not_a_relation)?;
        let labels = Labels::parse(labels)?;
        Self::new(id, relation, note, target, labels).map_err(|error| vec![error])
    }

    /// The permanent ID.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The name of the relation, as written.
    pub fn relation(&self) -> &str {
        &self.relation
    }

    /// The free text of a `related_to` relation.
    pub fn note(&self) -> Option<&str> {
        self.note.as_deref()
    }

    /// What stands between the double brackets.
    pub fn target(&self) -> &str {
        &self.target
    }

    /// The labels.
    pub const fn labels(&self) -> &Labels {
        &self.labels
    }
}

impl fmt::Display for RelationLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "- [{}] {}", self.id, self.relation)?;
        if let Some(note) = &self.note {
            write!(f, ":\"{note}\"")?;
        }
        write!(f, " → [[{}]] {}", self.target, self.labels)
    }
}

/// Splits `relation → [[Page]]`. `->` is accepted for hand edits. The last
/// arrow counts, so a note may contain one.
fn split_arrow(text: &str) -> Option<(&str, &str)> {
    let inside = text.trim_end().strip_suffix("]]")?;
    let (before, target) = inside.rsplit_once("[[")?;
    let before = before.trim_end();
    let relation = before
        .strip_suffix('→')
        .or_else(|| before.strip_suffix("->"))?;
    Some((relation.trim_end(), target))
}

fn split_note(text: &str) -> Option<(&str, Option<String>)> {
    match text.split_once(':') {
        None => Some((text, None)),
        Some((relation, note)) => {
            let note = note.trim_start().strip_prefix('"')?.strip_suffix('"')?;
            Some((relation, Some(note.to_owned())))
        }
    }
}
