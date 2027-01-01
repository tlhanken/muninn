//! Facts with what decides who may see them.

use std::collections::BTreeMap;

use muninn_format::{Fact, Page, RelationLine};
use muninn_store::{Result, Space};
use muninn_transcript::Timestamp;
use muninn_vocab::{Flag, Level, Trust};

/// Facts that may be mixed: the same people and models may see all of them,
/// and they are equally trusted.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct Group {
    pub(crate) trust: Trust,
    pub(crate) level: Level,
    /// How many members joined after the oldest conversation behind it.
    joined: usize,
}

/// What the conversations of a space say about who may see a fact.
pub(crate) struct Said {
    /// When each conversation began.
    begun: BTreeMap<String, Timestamp>,
    /// How strict each entry is.
    levels: BTreeMap<String, Level>,
    joined: Vec<Timestamp>,
}

impl Group {
    /// Facts that anybody may see, for a trial.
    pub(crate) const MADE_UP: Self = Self {
        trust: Trust::Trusted,
        level: Level::Open,
        joined: 0,
    };
}

impl Said {
    pub(crate) fn read(space: &Space) -> Result<Self> {
        let since = space.members().iter();
        let mut said = Self {
            begun: BTreeMap::new(),
            levels: BTreeMap::new(),
            joined: since.filter_map(|m| Timestamp::parse(&m.since)).collect(),
        };
        for path in space.transcripts()? {
            let transcript = Space::transcript(&path)?;
            let id = transcript.page.field("id").unwrap_or_default();
            for entry in transcript.entries.iter().map(|r| &r.entry) {
                let place = format!("{id}#m_{}", entry.number);
                said.levels.insert(place, entry.level);
                let begun = said.begun.entry(id.clone()).or_insert(entry.at);
                *begun = (*begun).min(entry.at);
            }
        }
        Ok(said)
    }

    /// The group of a fact, or `None` when a part of what it rests on is gone.
    pub(crate) fn group(&self, fact: &Fact) -> Option<Group> {
        let labels = fact.labels();
        let mut group = Group {
            trust: labels.trust(),
            level: labels.level(),
            joined: 0,
        };
        for place in &labels.ev {
            group.level = group.level.max(*self.levels.get(place)?);
            let begun = self.begun.get(place.split_once('#')?.0)?;
            let later = self.joined.iter().filter(|since| *since > begun).count();
            group.joined = group.joined.max(later);
        }
        Some(group)
    }
}

pub(crate) fn facts(page: &Page) -> Vec<Fact> {
    let facts = page.facts().into_iter();
    facts.filter_map(|f| f.value.ok()).collect()
}

pub(crate) fn relations(page: &Page) -> Vec<RelationLine> {
    let relations = page.relations().into_iter();
    relations.filter_map(|r| r.value.ok()).collect()
}

/// Whether a person wants it gone.
pub(crate) fn forgotten(fact: &Fact) -> bool {
    fact.labels().flag == Some(Flag::Suppressed)
}

/// Whether a line is part of a summary.
pub(crate) fn is_summary(id: &str) -> bool {
    id.starts_with("g_")
}
