//! What Muninn does every night: it files what is waiting, sums up the months
//! that are over, and looks for pages that are about the same thing.
//!
//! Summaries are written at once, because they add nothing new and name what
//! they rest on. A merge changes what is known, so a person decides about it.

mod directory;
mod merge;
mod proposal;
mod source;
mod summary;
mod twins;

use muninn_catalog::{Asker, Summary, catalog};
use muninn_model::Model;
use muninn_store::{Error, Home, Result};
use muninn_transcript::Timestamp;

pub use directory::{list_under, who_knows};
pub use merge::{accept, refuse, undo};
pub use proposal::{Proposal, State, proposals};

/// What one night did.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub struct Night {
    /// What was filed.
    pub filed: Summary,
    /// The months and years that were summed up, with their spaces.
    pub summed_up: Vec<String>,
    /// The IDs of new proposals.
    pub proposed: Vec<String>,
    /// What is left for another night, with the reason.
    pub left: Vec<String>,
    /// What all of it cost, in millionths of a dollar.
    pub cost: u64,
}

/// Does the work of one night. The home is locked only while files are read
/// and written. What fails is tried again the next night.
pub fn night(home: &Home, model: &dyn Model, now: Timestamp) -> Result<Night> {
    let mut night = Night::default();
    match catalog(home, model, usize::MAX, now) {
        Ok(filed) => night.filed = filed,
        Err(error) => night.leave(error)?,
    }
    let mut asker = Asker::new(home, model, now);
    if night.left.is_empty() {
        let done = summary::sum_up(home, &mut asker, now, &mut night);
        done.or_else(|error| night.leave(error))?;
    }
    if night.left.is_empty() {
        let done = twins::propose(home, &mut asker, now, &mut night.proposed);
        done.or_else(|error| night.leave(error))?;
    }
    night.cost = night.filed.cost + asker.cost;
    Ok(night)
}

impl Night {
    /// Notes what a model could not do. Every other problem ends the night.
    fn leave(&mut self, error: Error) -> Result<()> {
        match error {
            Error::Refused("ModelAnswer" | "DailyLimit", reason) => {
                self.left.push(reason);
                Ok(())
            }
            error => Err(error),
        }
    }
}
