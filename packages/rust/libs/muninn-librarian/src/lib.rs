//! What Muninn does in a dream, once every night: it files what is waiting,
//! sums up the months that are over, and looks for pages that are about the
//! same thing.
//!
//! Summaries are written at once, because they add nothing new and name what
//! they rest on. A merge changes what is known, so a person decides about it.

mod directory;
mod merge;
mod proposal;
mod source;
mod summary;
pub mod trial;
mod twins;

use std::collections::BTreeMap;

use muninn_catalog::{Asker, Question, Summary, Usage, catalog_all, is_passing};
use muninn_model::Model;
use muninn_store::{Error, Home, Result};
use muninn_transcript::Timestamp;

pub use directory::{list_under, who_knows};
pub use merge::{accept, refuse, undo};
pub use proposal::{Proposal, State, proposals, proposals_in};

/// Something in a space.
pub type InSpace = (String, String);

/// What one dream did with a model.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Dream {
    /// What was filed.
    pub filed: Summary,
    /// The months and years that were summed up.
    pub summed_up: Vec<InSpace>,
    /// The IDs of new proposals.
    pub proposed: Vec<InSpace>,
    /// What is left for another dream, besides episodes.
    pub left: Vec<Left>,
    /// What all of this but the filing took, for each space.
    pub used: BTreeMap<String, Usage>,
    /// What was asked for all of this but the filing, for each space.
    pub asked: BTreeMap<String, Vec<Question>>,
}

/// Something that could not be done this time.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Left {
    /// The space it is in.
    pub space: String,
    /// The month or year, or nothing for the search for double pages.
    pub period: Option<String>,
    /// The name of the problem.
    pub code: &'static str,
    /// The problem in words, which may hold something that the model said.
    pub why: String,
}

/// Does everything that needs a model. The home is locked only while files
/// are read and written. What fails is tried again the next time, and `dream`
/// says what was done even when this returns an error.
pub fn dream(home: &Home, model: &dyn Model, dream: &mut Dream, now: Timestamp) -> Result<()> {
    catalog_all(home, model, &mut dream.filed, now)?;
    let mut asker = Asker::new(home, model, now)?;
    summary::sum_up(home, &mut asker, now, dream)?;
    twins::propose(home, &mut asker, now, dream)
}

impl Dream {
    /// What it cost, in millionths of a dollar.
    pub fn cost(&self) -> u64 {
        let other: u64 = self.used.values().map(|used| used.cost).sum();
        self.filed.cost + other
    }

    /// Counts what was asked about a space, and notes what a model could not
    /// do there. Every other problem ends the dream.
    fn note<T>(
        &mut self,
        asker: &mut Asker<'_>,
        (space, period): (&str, Option<&str>),
        result: Result<T>,
    ) -> Result<Option<T>> {
        let used = std::mem::take(&mut asker.used);
        if used != Usage::default() {
            *self.used.entry(space.to_owned()).or_default() += used;
        }
        let asked = std::mem::take(&mut asker.asked);
        if !asked.is_empty() {
            self.asked
                .entry(space.to_owned())
                .or_default()
                .extend(asked);
        }
        match result {
            Ok(done) => Ok(Some(done)),
            Err(Error::Refused(code, why)) if is_passing(&Error::Refused(code, String::new())) => {
                self.left.push(Left {
                    space: space.to_owned(),
                    period: period.map(str::to_owned),
                    code,
                    why,
                });
                Ok(None)
            }
            Err(error) => Err(error),
        }
    }
}
